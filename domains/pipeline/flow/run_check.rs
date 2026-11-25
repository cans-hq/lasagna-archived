use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use kernel_ir::idl::module_ir::{DomainGraph, ModuleCacheHook, ParsedModule};
use kernel_ir::idl::telemetry::{
    CheckOptions, CheckReport, Diagnostic, LayerStatus, PipelineLayer, TraceSpan,
};
use kernel_ir::idl::workspace::{BaselineFile, UnitId, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{
    HookBundle, RepoMapSummary, RepoMapUnitEntry, ScopeVerifyHook,
};

use crate::core::report_plan::{
    apply_baseline_ratchet, build_check_report, build_repo_map_markdown, prune_resolved_baseline,
    split_l1_l2_l3_health,
};
use crate::core::stage_plan::{compute_affected_units, filter_modules_by_units, scoped_unit_ids};
use crate::flow::stage_dispatch::{
    collect_cst_modules, has_errors, layer_status_from, run_l0_integrity, run_l1_l2_static,
    run_l3_static, run_l4_compiler, run_l5_tests, run_l6_containment,
};
use crate::ports::workspace_io::{
    CstPoolPort, DelegateRunnerPort, WorkspaceIoError, WorkspaceReaderPort, WorkspaceWriterPort,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PipelineError {
    NotImplemented,
    SnapshotFault(String),
    LockTamper(String),
    DelegateFault(String),
}

impl From<WorkspaceIoError> for PipelineError {
    fn from(err: WorkspaceIoError) -> Self {
        match err {
            WorkspaceIoError::NotImplemented => Self::NotImplemented,
            WorkspaceIoError::SnapshotFault(s) => Self::SnapshotFault(s),
            WorkspaceIoError::LockTamper(s) => Self::LockTamper(s),
            WorkspaceIoError::DelegateFault(s) => Self::DelegateFault(s),
        }
    }
}

pub struct PipelinePorts<'a> {
    pub(crate) reader: &'a dyn WorkspaceReaderPort,
    pub(crate) runner: &'a dyn DelegateRunnerPort,
    pub(crate) cst_pool: Option<&'a dyn CstPoolPort>,
    pub(crate) writer: Option<&'a dyn WorkspaceWriterPort>,
}

impl<'a> PipelinePorts<'a> {
    pub fn new(
        reader: &'a dyn WorkspaceReaderPort,
        runner: &'a dyn DelegateRunnerPort,
        cst_pool: Option<&'a dyn CstPoolPort>,
        writer: Option<&'a dyn WorkspaceWriterPort>,
    ) -> Self {
        Self { reader, runner, cst_pool, writer }
    }
}

pub fn load_workspace_snapshot(root: &Path, ports: &PipelinePorts<'_>) -> Result<WorkspaceSnapshot, PipelineError> {
    Ok(ports.reader.load_snapshot(root)?)
}

pub fn collect_workspace_modules(snap: &WorkspaceSnapshot, ports: &PipelinePorts<'_>) -> Result<Vec<ParsedModule>, PipelineError> {
    Ok(ports.reader.collect_modules(snap)?)
}

pub fn execute_check(
    root: &Path,
    opts: &CheckOptions,
    ports: &PipelinePorts<'_>,
    hooks: &HookBundle<'_>,
) -> Result<CheckReport, PipelineError> {
    execute_check_full(root, opts, ports, hooks, None, None)
}

#[allow(clippy::too_many_arguments)]
fn finish_report(
    started: Instant,
    opts: &CheckOptions,
    snap: Option<&WorkspaceSnapshot>,
    baseline: Option<&BaselineFile>,
    health: [LayerStatus; 7],
    diags: Vec<Diagnostic>,
    git_ref: Option<String>,
    git_sha: Option<String>,
    cache_hit_pct: Option<f64>,
    stopped_at: Option<PipelineLayer>,
) -> CheckReport {
    let (final_diags, debt, frozen) = match (snap, baseline) {
        (Some(s), Some(b)) => apply_baseline_ratchet(diags, b, s),
        _ => (diags, 0, false),
    };
    let ms = started.elapsed().as_millis() as u64;
    build_check_report(
        opts.trace_id, opts, snap, health, &final_diags, git_ref, git_sha, ms, cache_hit_pct,
        debt, frozen, stopped_at,
    )
}

fn resolve_affected(
    root: &Path,
    opts: &CheckOptions,
    snap: &WorkspaceSnapshot,
    scope_guard: Option<&dyn ScopeVerifyHook>,
) -> Result<Option<BTreeSet<UnitId>>, PipelineError> {
    if !snap.config.pipeline.affected_pruning {
        return Ok(None);
    }
    let Some(base) = &opts.base_ref else {
        return Ok(None);
    };
    let dirty = match scope_guard {
        Some(g) => g.dirty_paths(root, Some(base)).map_err(|e| PipelineError::LockTamper(e.message))?,
        None => Vec::new(),
    };
    Ok(Some(compute_affected_units(snap, &dirty).into_iter().map(UnitId).collect()))
}

fn read_head_meta(
    root: &Path,
    scope_guard: Option<&dyn ScopeVerifyHook>,
) -> Result<(Option<String>, Option<String>), PipelineError> {
    match scope_guard {
        Some(g) => g.head_metadata(root).map(|(r, s)| (Some(r), Some(s))).map_err(|e| PipelineError::LockTamper(e.message)),
        None => Ok((None, None)),
    }
}

fn persist_pass_artifacts(
    root: &Path,
    opts: &CheckOptions,
    snap: &WorkspaceSnapshot,
    baseline: &BaselineFile,
    all_diags: &[Diagnostic],
    hooks: &HookBundle<'_>,
    writer: Option<&dyn WorkspaceWriterPort>,
) -> Result<(), PipelineError> {
    if has_errors(all_diags) { return Ok(()); }
    let Some(w) = writer else { return Ok(()); };
    if opts.prune_baseline {
        w.write_baseline(root, &prune_resolved_baseline(baseline, all_diags))?;
    }
    if !opts.no_sync && !opts.strict {
        if let Some(sync) = hooks.sync {
            let units = snap.units.values().map(|u| RepoMapUnitEntry {
                unit: UnitId(u.manifest.id.0.clone()),
                phase: u.manifest.phase.clone(),
                depends_on: u.manifest.depends_on.iter().map(|d| d.contract_id.clone()).collect(),
            }).collect();
            let body = sync.render_fence(&RepoMapSummary { units, config: snap.config.clone() });
            let updates: Vec<(PathBuf, String)> = sync.target_files(root).into_iter().map(|p| (p, body.clone())).collect();
            w.write_harnesses(&updates)?;
        }
    }
    Ok(w.write_repo_map(root, &build_repo_map_markdown(snap), opts.strict)?)
}

fn emit_check_span(telemetry: Option<&dyn kernel_ir::idl::telemetry::TelemetrySink>, trace_id: [u8; 16], elapsed_ms: u64) {
    let Some(sink) = telemetry else { return };
    sink.record_span(TraceSpan {
        trace_id, span_id: [0u8; 8], parent_span_id: None,
        operation: "pipeline.check".into(), start_ns: 0,
        duration_ns: elapsed_ms.saturating_mul(1_000_000), attributes: BTreeMap::new(),
    });
}

fn run_static_stages(
    root: &Path,
    opts: &CheckOptions,
    ports: &PipelinePorts<'_>,
    hooks: &HookBundle<'_>,
    snap: &WorkspaceSnapshot,
    unit_ids: &BTreeSet<UnitId>,
    cache: Option<&dyn ModuleCacheHook>,
    health: &mut [LayerStatus; 7],
    all_diags: &mut Vec<Diagnostic>,
) -> Result<(Vec<ParsedModule>, DomainGraph, Option<f64>, PipelineLayer), PipelineError> {
    let raw_light = ports.reader.collect_modules(snap)?;
    let light = filter_modules_by_units(&raw_light, unit_ids);
    let l1_l2 = run_l1_l2_static(hooks, &light, snap);
    let [l1, l2, _] = split_l1_l2_l3_health(&l1_l2);
    health[1] = l1;
    health[2] = l2;
    all_diags.extend(l1_l2);
    if opts.fail_fast && has_errors(all_diags) {
        let stop = if l1 == LayerStatus::Fail { PipelineLayer::L1 } else { PipelineLayer::L2 };
        return Ok((Vec::new(), DomainGraph { nodes: Vec::new(), edges: Vec::new() }, None, stop));
    }
    let (modules, hit_pct) = if ports.cst_pool.is_some() {
        let (all_mods, pct) = collect_cst_modules(ports, hooks, snap, cache)?;
        (filter_modules_by_units(&all_mods, unit_ids), pct)
    } else {
        (light, None)
    };
    let (l3_diags, graph) = run_l3_static(root, hooks, &modules, snap)?;
    health[3] = split_l1_l2_l3_health(&l3_diags)[2];
    all_diags.extend(l3_diags);
    Ok((modules, graph, hit_pct, PipelineLayer::L3))
}

pub fn execute_check_full(
    root: &Path,
    opts: &CheckOptions,
    ports: &PipelinePorts<'_>,
    hooks: &HookBundle<'_>,
    scope_guard: Option<&dyn ScopeVerifyHook>,
    cache: Option<&dyn ModuleCacheHook>,
) -> Result<CheckReport, PipelineError> {
    let started = Instant::now();
    let mut health = [LayerStatus::Skip; 7];
    let mut all_diags = run_l0_integrity(scope_guard, root, &opts.hard_control_locks)?;
    health[0] = layer_status_from(&all_diags);
    if opts.fail_fast && has_errors(&all_diags) {
        let report = finish_report(started, opts, None, None, health, all_diags, None, None, None, Some(PipelineLayer::L0));
        emit_check_span(hooks.telemetry, opts.trace_id, report.elapsed_ms);
        return Ok(report);
    }

    let snap = ports.reader.load_snapshot(root)?;
    let baseline = ports.reader.load_baseline(root)?;
    let (git_ref, git_sha) = read_head_meta(root, scope_guard)?;
    let scoped_units = scoped_unit_ids(&snap, &opts.scope);
    let affected_units = resolve_affected(root, opts, &snap, scope_guard)?;
    let (modules, graph, cache_hit_pct, stop_layer) =
        run_static_stages(root, opts, ports, hooks, &snap, &scoped_units, cache, &mut health, &mut all_diags)?;
    if opts.fail_fast && has_errors(&all_diags) {
        let report = finish_report(started, opts, Some(&snap), Some(&baseline), health, all_diags, git_ref, git_sha, cache_hit_pct, Some(stop_layer));
        emit_check_span(hooks.telemetry, opts.trace_id, report.elapsed_ms);
        return Ok(report);
    }

    let l4_diags = run_l4_compiler(ports, hooks, &snap, &modules, &graph, &scoped_units, affected_units.as_ref())?;
    health[4] = layer_status_from(&l4_diags);
    all_diags.extend(l4_diags);
    if opts.fail_fast && has_errors(&all_diags) {
        let report = finish_report(started, opts, Some(&snap), Some(&baseline), health, all_diags, git_ref, git_sha, cache_hit_pct, Some(PipelineLayer::L4));
        emit_check_span(hooks.telemetry, opts.trace_id, report.elapsed_ms);
        return Ok(report);
    }

    let l5_diags = run_l5_tests(ports, hooks, &snap, &scoped_units, affected_units.as_ref())?;
    health[5] = layer_status_from(&l5_diags);
    all_diags.extend(l5_diags);
    if opts.fail_fast && has_errors(&all_diags) {
        let report = finish_report(started, opts, Some(&snap), Some(&baseline), health, all_diags, git_ref, git_sha, cache_hit_pct, Some(PipelineLayer::L5));
        emit_check_span(hooks.telemetry, opts.trace_id, report.elapsed_ms);
        return Ok(report);
    }

    let l6_diags = run_l6_containment(root, &opts.scope, &snap, scope_guard)?;
    health[6] = layer_status_from(&l6_diags);
    all_diags.extend(l6_diags);
    persist_pass_artifacts(root, opts, &snap, &baseline, &all_diags, hooks, ports.writer)?;
    let report = finish_report(started, opts, Some(&snap), Some(&baseline), health, all_diags, git_ref, git_sha, cache_hit_pct, None);
    emit_check_span(hooks.telemetry, opts.trace_id, report.elapsed_ms);
    Ok(report)
}
