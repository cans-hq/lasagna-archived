use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Instant;

use kernel_ir::idl::module_ir::{ModuleCacheHook, ParsedModule};
use kernel_ir::idl::telemetry::{
    CheckOptions, CheckReport, Diagnostic, LayerStatus, PipelineLayer, TraceSpan,
};
use kernel_ir::idl::workspace::{BaselineFile, UnitId, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{HookBundle, ScopeVerifyHook};

use crate::core::stage_plan::{
    apply_baseline_ratchet, build_check_report, compute_affected_units, filter_modules_by_units,
    scoped_unit_ids, split_l1_l2_l3_health,
};
use crate::flow::stage_dispatch::{
    collect_cst_modules, has_errors, layer_status_from, run_l0_integrity, run_l1_to_l3_static,
    run_l4_compiler, run_l5_tests, run_l6_containment,
};
use crate::ports::workspace_io::{CstPoolPort, DelegateRunnerPort, WorkspaceIoError, WorkspaceReaderPort};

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
    let Some(base) = &opts.base_ref else {
        return Ok(None);
    };
    let dirty = match scope_guard {
        Some(g) => g.dirty_paths(root, Some(base)).map_err(|e| PipelineError::LockTamper(e.message))?,
        None => Vec::new(),
    };
    Ok(Some(compute_affected_units(snap, &dirty).into_iter().map(UnitId).collect()))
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
        return Ok(finish_report(started, opts, None, None, health, all_diags, None, None, None, Some(PipelineLayer::L0)));
    }

    let snap = ports.reader.load_snapshot(root)?;
    let baseline = ports.reader.load_baseline(root).unwrap_or(BaselineFile { schema_version: 1, entries: Vec::new() });
    let (git_ref, git_sha) = scope_guard
        .and_then(|g| g.head_metadata(root).ok())
        .map(|(r, s)| (Some(r), Some(s)))
        .unwrap_or((None, None));
    let affected_units = resolve_affected(root, opts, &snap, scope_guard)?;
    let (all_modules, cache_hit_pct) = collect_cst_modules(ports, hooks, &snap, cache)?;
    let unit_ids = scoped_unit_ids(&snap, &opts.scope);
    let modules = filter_modules_by_units(&all_modules, &unit_ids);
    let (static_diags, graph) = run_l1_to_l3_static(root, hooks, &modules, &snap)?;
    let [l1, l2, l3] = split_l1_l2_l3_health(&static_diags);
    health[1] = l1;
    health[2] = l2;
    health[3] = l3;
    all_diags.extend(static_diags);
    if opts.fail_fast && has_errors(&all_diags) {
        return Ok(finish_report(started, opts, Some(&snap), Some(&baseline), health, all_diags, git_ref, git_sha, cache_hit_pct, Some(PipelineLayer::L3)));
    }

    let l4_diags = run_l4_compiler(ports, hooks, &snap, &modules, &graph, affected_units.as_ref())?;
    health[4] = layer_status_from(&l4_diags);
    all_diags.extend(l4_diags);
    if opts.fail_fast && has_errors(&all_diags) {
        return Ok(finish_report(started, opts, Some(&snap), Some(&baseline), health, all_diags, git_ref, git_sha, cache_hit_pct, Some(PipelineLayer::L4)));
    }

    let l5_diags = run_l5_tests(ports, hooks, &snap, affected_units.as_ref())?;
    health[5] = layer_status_from(&l5_diags);
    all_diags.extend(l5_diags);

    let l6_diags = run_l6_containment(root, &opts.scope, &snap, scope_guard)?;
    health[6] = layer_status_from(&l6_diags);
    all_diags.extend(l6_diags);
    let report = finish_report(started, opts, Some(&snap), Some(&baseline), health, all_diags, git_ref, git_sha, cache_hit_pct, None);

    if let Some(sink) = hooks.telemetry {
        sink.record_span(TraceSpan {
            trace_id: opts.trace_id,
            span_id: [0u8; 8],
            parent_span_id: None,
            operation: "pipeline.check".into(),
            start_ns: 0,
            duration_ns: report.elapsed_ms.saturating_mul(1_000_000),
            attributes: BTreeMap::new(),
        });
    }

    Ok(report)
}
