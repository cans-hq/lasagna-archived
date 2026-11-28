use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use kernel_ir::idl::audit::{ActorIdentity, AuditCategory, AuditEvent, AuditOutcome, RepoContext, TraceSpan};
use kernel_ir::idl::module_ir::{DomainGraph, ModuleCacheHook, ParsedModule};
use kernel_ir::idl::reports::CheckReport;
use kernel_ir::idl::telemetry::{
    CheckOptions, Diagnostic, LayerStatus, PipelineLayer,
};
use kernel_ir::idl::workspace::{BaselineFile, UnitId, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{
    HookBundle, LifecyclePlugin, RepoMapSummary, RepoMapUnitEntry, ScopeVerifyHook,
};

use crate::core::report_plan::{
    apply_baseline_ratchet, build_baseline_debt_diagnostics, build_check_report,
    build_link_violation_diagnostics,
    normalized_ast_hash, prune_resolved_baseline,
};
use crate::core::stage_plan::{
    compute_affected_units, filter_diagnostics_by_scope, lifecycle_describe_config,
    scoped_unit_ids, validate_frozen_snapshot,
};
use crate::adapters::file_stage::{stage_module, StagedFile};
use crate::flow::stage_dispatch::{
    collect_grammars, has_errors, layer_status_from, run_l0_integrity, run_l1_static, run_l2_static,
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
    RepoMapDrift(String),
    DelegateFault(String),
}

impl From<WorkspaceIoError> for PipelineError {
    fn from(err: WorkspaceIoError) -> Self {
        match err {
            WorkspaceIoError::NotImplemented => Self::NotImplemented,
            WorkspaceIoError::SnapshotFault(s) => Self::SnapshotFault(s),
            WorkspaceIoError::LockTamper(s) => Self::LockTamper(s),
            WorkspaceIoError::RepoMapDrift(s) => Self::RepoMapDrift(s),
            WorkspaceIoError::DelegateFault(s) => Self::DelegateFault(s),
            WorkspaceIoError::CstFault(s) => Self::DelegateFault(s),
        }
    }
}

pub struct PipelinePorts<'a> {
    pub(crate) reader: &'a dyn WorkspaceReaderPort,
    pub(crate) runner: &'a dyn DelegateRunnerPort,
    pub(crate) cst_pool: Option<&'a dyn CstPoolPort>,
    pub(crate) writer: Option<&'a dyn WorkspaceWriterPort>,
    pub(crate) preset_snapshot: Option<WorkspaceSnapshot>,
    /// The caller already ran L0 for this invocation (CLI `prepare`); the
    /// pipeline must not re-run it — L0 runs once per invocation.
    pub(crate) skip_l0: bool,
    /// L0 diagnostics a caller already computed (P3 WO A1 task 4): the
    /// CLI's `prepare()` verifies L0 once and records them here so
    /// `layer_health[0]` and the diagnostics page reflect the REAL L0
    /// state under `--no-fail-fast` instead of an empty `Pass`, without
    /// the pipeline running L0 a second time.
    pub(crate) l0_diags: Option<Vec<Diagnostic>>,
    /// `--affected` dirty-worktree mode: with no `--base`, prune L4/L5 to
    /// the dirty-worktree closure instead of running them globally.
    pub(crate) affected_dirty: bool,
}

impl<'a> PipelinePorts<'a> {
    pub fn new(
        reader: &'a dyn WorkspaceReaderPort,
        runner: &'a dyn DelegateRunnerPort,
        cst_pool: Option<&'a dyn CstPoolPort>,
        writer: Option<&'a dyn WorkspaceWriterPort>,
        preset_snapshot: Option<WorkspaceSnapshot>,
    ) -> Self {
        Self {
            reader,
            runner,
            cst_pool,
            writer,
            preset_snapshot,
            skip_l0: false,
            l0_diags: None,
            affected_dirty: false,
        }
    }

    /// Mark L0 as already verified by the caller for this invocation.
    /// No diagnostics are recorded — the caller discards L0 findings.
    pub fn with_l0_verified(mut self) -> Self {
        self.skip_l0 = true;
        self
    }

    /// Mark L0 as verified by the caller AND pass the diagnostics the
    /// caller's own L0 pass produced: the report then records the real
    /// L0 state (layer health + diagnostics page) without re-running L0.
    pub fn with_l0_diags(mut self, diags: Vec<Diagnostic>) -> Self {
        self.skip_l0 = true;
        self.l0_diags = Some(diags);
        self
    }

    /// Enable `--affected` dirty-worktree pruning for this invocation.
    pub fn with_affected_dirty(mut self, dirty: bool) -> Self {
        self.affected_dirty = dirty;
        self
    }
}

pub fn load_workspace_snapshot(root: &Path, ports: &PipelinePorts<'_>) -> Result<WorkspaceSnapshot, PipelineError> {
    Ok(ports.reader.load_snapshot(root)?)
}

pub fn collect_workspace_modules(
    snap: &WorkspaceSnapshot,
    ports: &PipelinePorts<'_>,
    langs: &[&dyn plugin_abi::idl::hooks::LanguagePlugin],
) -> Result<Vec<ParsedModule>, PipelineError> {
    Ok(ports.reader.collect_modules(snap, langs)?)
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
    scoped_units: &BTreeSet<UnitId>,
    baseline: Option<&BaselineFile>,
    module_hashes: &BTreeMap<PathBuf, String>,
    modules: &[ParsedModule],
    health: [LayerStatus; 7],
    diags: Vec<Diagnostic>,
    git_ref: Option<String>,
    git_sha: Option<String>,
    cache_hit_pct: Option<f64>,
    stopped_at: Option<PipelineLayer>,
) -> CheckReport {
    let scoped_diags = match snap {
        Some(s) => filter_diagnostics_by_scope(diags, s, scoped_units, opts.strict),
        None => diags,
    };
    let (final_diags, debt, frozen) = match (snap, baseline) {
        (Some(s), Some(b)) => apply_baseline_ratchet(scoped_diags, b, s, module_hashes),
        _ => (scoped_diags, 0, false),
    };
    let ms = started.elapsed().as_millis() as u64;
    build_check_report(
        opts.trace_id, opts, snap, health, &final_diags, modules, git_ref, git_sha, ms,
        cache_hit_pct, debt, frozen, stopped_at,
    )
}

fn ratchet_has_errors(
    diags: &[Diagnostic],
    baseline: &BaselineFile,
    snap: &WorkspaceSnapshot,
    module_hashes: &BTreeMap<PathBuf, String>,
) -> bool {
    has_errors(&apply_baseline_ratchet(diags.to_vec(), baseline, snap, module_hashes).0)
}

fn module_hashes_of(modules: &[ParsedModule]) -> BTreeMap<PathBuf, String> {
    modules
        .iter()
        .map(|module| (module.path.clone(), normalized_ast_hash(module)))
        .collect()
}

fn resolve_affected(
    root: &Path,
    opts: &CheckOptions,
    snap: &WorkspaceSnapshot,
    scope_guard: Option<&dyn ScopeVerifyHook>,
    affected_dirty: bool,
) -> Result<Option<BTreeSet<UnitId>>, PipelineError> {
    if !snap.config.pipeline.affected_pruning {
        return Ok(None);
    }
    // Without a scope guard there is no trustworthy dirty set; pruning to
    // an empty closure would silently skip L4/L5, so do not prune at all.
    let Some(guard) = scope_guard else {
        return Ok(None);
    };
    let dirty = match &opts.base_ref {
        Some(base) => guard
            .dirty_paths(root, Some(base))
            .map_err(|e| PipelineError::LockTamper(e.message))?,
        // `--affected` dirty-worktree mode (ARCH §6.4): no `--base` means
        // the uncommitted worktree itself is the dirty set.
        None if affected_dirty => guard
            .dirty_paths(root, None)
            .map_err(|e| PipelineError::LockTamper(e.message))?,
        None => return Ok(None),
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

/// Sync-harness fence injection (ARCH §6.1): skipped under `--no-sync`
/// and under `--strict`, where harness writes would mutate the tree the
/// check is supposed to leave alone.
fn sync_harness_fences(
    root: &Path,
    snap: &WorkspaceSnapshot,
    hooks: &HookBundle<'_>,
    ports: &PipelinePorts<'_>,
    w: &dyn WorkspaceWriterPort,
) -> Result<(), PipelineError> {
    let Some(sync) = hooks.sync else {
        return Ok(());
    };
    let units = snap.units.values().map(|u| RepoMapUnitEntry {
        unit: UnitId(u.manifest.id.0.clone()),
        phase: u.manifest.phase.clone(),
        depends_on: u.manifest.depends_on.iter().map(|d| d.contract_id.clone()).collect(),
    }).collect();
    let body = sync.render_fence(&RepoMapSummary { units, config: snap.config.clone() });
    let mut updates: Vec<(PathBuf, String)> = Vec::new();
    for path in sync.target_files(root) {
        let existing = ports.reader.read_text_file(&path);
        updates.push((path, sync.inject_fence(&existing, &body)));
    }
    w.write_harnesses(&updates)?;
    Ok(())
}

fn persist_pass_artifacts(
    root: &Path,
    opts: &CheckOptions,
    snap: &WorkspaceSnapshot,
    baseline: &BaselineFile,
    modules: &[ParsedModule],
    all_diags: &[Diagnostic],
    evaluated_units: &BTreeSet<UnitId>,
    hooks: &HookBundle<'_>,
    ports: &PipelinePorts<'_>,
    scope_guard: Option<&dyn ScopeVerifyHook>,
    git_sha: Option<&str>,
) -> Result<(), PipelineError> {
    let module_hashes = module_hashes_of(modules);
    if ratchet_has_errors(all_diags, baseline, snap, &module_hashes) { return Ok(()); }
    let Some(w) = ports.writer else { return Ok(()); };
    // Baseline pruning is an explicit, reasoned mutation (ARCH §4.1
    // `--prune-baseline --reason <txt>`): without a non-empty reason the
    // audit trail cannot justify the ratchet, so nothing is pruned. The
    // prune itself is restricted to units & stages the run actually
    // evaluated and verifies `normalized_ast_hash` (P3 WO A1 task 4) —
    // `--scope <unit>` / `--affected` runs must not delete other units'
    // baselined debt.
    if opts.prune_baseline
        && opts.prune_reason.as_deref().is_some_and(|reason| !reason.trim().is_empty())
    {
        w.write_baseline(
            root,
            &prune_resolved_baseline(baseline, all_diags, snap, evaluated_units, &module_hashes),
        )?;
        emit_prune_audit(hooks.telemetry, opts, git_sha.unwrap_or(""));
    }
    if !opts.no_sync && !opts.strict {
        sync_harness_fences(root, snap, hooks, ports, w)?;
    }
    // The repo map is the sync plugin's canonical rendering (ARCH §8.2):
    // the pipeline never duplicates the markdown layout. Without a sync
    // plugin bound there is no canonical map to write, so the artifact is
    // skipped rather than fabricated.
    let Some(sync) = hooks.sync else {
        return Ok(());
    };
    let units = snap.units.values().map(|u| RepoMapUnitEntry {
        unit: UnitId(u.manifest.id.0.clone()),
        phase: u.manifest.phase.clone(),
        depends_on: u.manifest.depends_on.iter().map(|d| d.contract_id.clone()).collect(),
    }).collect();
    let map_md = sync.render_repo_map(&RepoMapSummary { units, config: snap.config.clone() });
    let main_worktree = scope_guard.is_some_and(|guard| guard.is_main_worktree(root));
    Ok(w.write_repo_map(root, &map_md, opts.strict, main_worktree)?)
}

fn emit_prune_audit(
    telemetry: Option<&dyn kernel_ir::idl::audit::TelemetrySink>,
    opts: &CheckOptions,
    head_sha: &str,
) {
    let Some(sink) = telemetry else { return };
    sink.record_audit(AuditEvent {
        event_id: [0u8; 16],
        timestamp_utc_ns: 0,
        trace_id: opts.trace_id,
        span_id: [0u8; 8],
        actor: ActorIdentity { key_fingerprint: None },
        repo_state: RepoContext {
            repo_id: String::new(), branch: String::new(), head_sha: head_sha.into(),
            worktree: String::new(), lock_hash: [0u8; 32],
        },
        category: AuditCategory::ToolingMutation,
        outcome: AuditOutcome::Allow,
        exit_code: 0,
        forced: false,
        reason: opts.prune_reason.clone(),
        target_domain: None,
        transition: None,
        supply_chain: None,
        artifacts: Vec::new(),
    });
}

fn emit_check_span(telemetry: Option<&dyn kernel_ir::idl::audit::TelemetrySink>, trace_id: [u8; 16], elapsed_ms: u64) {
    let Some(sink) = telemetry else { return };
    sink.record_span(TraceSpan {
        trace_id, span_id: [0u8; 8], parent_span_id: None,
        operation: "pipeline.check".into(), start_ns: 0,
        duration_ns: elapsed_ms.saturating_mul(1_000_000), attributes: BTreeMap::new(),
    });
}

fn resolve_lifecycle_schema(
    mut snap: WorkspaceSnapshot,
    lifecycle: Option<&dyn LifecyclePlugin>,
) -> Result<WorkspaceSnapshot, PipelineError> {
    let Some(lc) = lifecycle else { return Ok(snap) };
    let cfg = lifecycle_describe_config(&snap);
    snap.lifecycle_schema = lc.describe(&cfg).map_err(|e| PipelineError::SnapshotFault(e.message))?;
    Ok(snap)
}

fn run_l1_l2_stages(
    root: &Path,
    opts: &CheckOptions,
    hooks: &HookBundle<'_>,
    snap: &WorkspaceSnapshot,
    baseline: &BaselineFile,
    light: &[ParsedModule],
    health: &mut [LayerStatus; 7],
    all_diags: &mut Vec<Diagnostic>,
) -> Option<PipelineLayer> {
    let hashes = module_hashes_of(light);
    let mut l1_diags = run_l1_static(hooks, light, snap);
    l1_diags.extend(build_baseline_debt_diagnostics(snap, baseline));
    // Git-tracked symlink/hardlink law (P3 WO A1 task 2): flagged during
    // the snapshot/L1 discovery walk per
    // `topology.reject_symlinks_and_hardlinks`.
    l1_diags.extend(build_link_violation_diagnostics(root, snap));
    health[1] = layer_status_from(&l1_diags);
    all_diags.extend(l1_diags);
    if opts.fail_fast && ratchet_has_errors(all_diags, baseline, snap, &hashes) {
        return Some(PipelineLayer::L1);
    }
    let l2_diags = run_l2_static(hooks, light, snap);
    health[2] = layer_status_from(&l2_diags);
    all_diags.extend(l2_diags);
    if opts.fail_fast && ratchet_has_errors(all_diags, baseline, snap, &hashes) {
        return Some(PipelineLayer::L2);
    }
    None
}

fn run_static_stages(
    root: &Path,
    opts: &CheckOptions,
    ports: &PipelinePorts<'_>,
    hooks: &HookBundle<'_>,
    snap: &WorkspaceSnapshot,
    baseline: &BaselineFile,
    cache: Option<&dyn ModuleCacheHook>,
    health: &mut [LayerStatus; 7],
    all_diags: &mut Vec<Diagnostic>,
) -> Result<(Vec<ParsedModule>, DomainGraph, Option<f64>, Option<PipelineLayer>), PipelineError> {
    // ARCH §6.1 stage order: L1/L2 run on the light pass first; the CST stage
    // (which parses every file) only runs once the cheap gates pass.
    // Single I/O pass (WO Agent 3 task 5): when a CST pool is bound, the
    // workspace is staged once (metadata-only: hash, byte length, pragmas)
    // and the light modules derive from that staging — the reader's
    // `collect_modules` pass no longer re-reads and re-hashes every file
    // ahead of `parse_staged`, and no whole-repo byte buffer survives
    // into L1/L2 (WO A1 task 6).
    let langs: Vec<&dyn plugin_abi::idl::hooks::LanguagePlugin> =
        hooks.languages.iter().copied().collect();
    let staged: Option<Vec<StagedFile>> = match ports.cst_pool {
        Some(pool) => Some(pool.stage_workspace(snap, &langs)?),
        None => None,
    };
    let light = match &staged {
        Some(files) if !files.is_empty() => files
            .iter()
            .map(|file| stage_module(snap, file))
            .collect::<Vec<ParsedModule>>(),
        // No staged files (empty workspace, or a pool that stages nothing —
        // the test fakes): the light pass falls back to the reader.
        _ => ports.reader.collect_modules(snap, &langs)?,
    };
    if let Some(stop) = run_l1_l2_stages(root, opts, hooks, snap, baseline, &light, health, all_diags) {
        return Ok((Vec::new(), DomainGraph { nodes: Vec::new(), edges: Vec::new() }, None, Some(stop)));
    }
    let baseline_digest: Option<[u8; 32]> = Some(*blake3::hash(
        &serde_json::to_vec(baseline).unwrap_or_default(),
    ).as_bytes());
    let (modules, hit_pct) = match (ports.cst_pool, staged) {
        (Some(pool), Some(files)) => {
            pool.parse_staged(
                snap,
                &files,
                &collect_grammars(hooks),
                &langs,
                cache,
                baseline_digest,
            )?
        }
        _ => (light, None),
    };
    let (l3_diags, graph) = run_l3_static(root, hooks, &modules, snap)?;
    health[3] = layer_status_from(&l3_diags);
    all_diags.extend(l3_diags);
    let stop = (opts.fail_fast && ratchet_has_errors(all_diags, baseline, snap, &module_hashes_of(&modules))).then_some(PipelineLayer::L3);
    Ok((modules, graph, hit_pct, stop))
}

#[allow(clippy::too_many_arguments)]
fn run_post_static_stages(
    root: &Path,
    opts: &CheckOptions,
    ports: &PipelinePorts<'_>,
    hooks: &HookBundle<'_>,
    snap: &WorkspaceSnapshot,
    modules: &[ParsedModule],
    graph: &DomainGraph,
    scoped_units: &BTreeSet<UnitId>,
    affected_units: Option<&BTreeSet<UnitId>>,
    scope_guard: Option<&dyn ScopeVerifyHook>,
    baseline: &BaselineFile,
    health: &mut [LayerStatus; 7],
    all_diags: &mut Vec<Diagnostic>,
) -> Result<Option<PipelineLayer>, PipelineError> {
    let hashes = module_hashes_of(modules);
    let l4_diags = run_l4_compiler(root, ports, hooks, snap, modules, graph, scoped_units, affected_units)?;
    health[4] = layer_status_from(&l4_diags);
    all_diags.extend(l4_diags);
    if opts.fail_fast && ratchet_has_errors(all_diags, baseline, snap, &hashes) {
        return Ok(Some(PipelineLayer::L4));
    }
    let l5_diags = run_l5_tests(ports, hooks, snap, scoped_units, affected_units)?;
    health[5] = layer_status_from(&l5_diags);
    all_diags.extend(l5_diags);
    if opts.fail_fast && ratchet_has_errors(all_diags, baseline, snap, &hashes) {
        return Ok(Some(PipelineLayer::L5));
    }
    let l6_diags = run_l6_containment(root, &opts.scope, snap, scope_guard)?;
    health[6] = layer_status_from(&l6_diags);
    all_diags.extend(l6_diags);
    Ok(None)
}

/// Frozen-snapshot gate (ARCH §4.1): under `--frozen` a snapshot whose
/// own invariants fail stops the check at L0 when fail-fast is on.
/// Returns `Some(report)` when the check ends here, else `None`.
#[allow(clippy::too_many_arguments)]
fn frozen_gate(
    started: Instant,
    opts: &CheckOptions,
    hooks: &HookBundle<'_>,
    snap: &WorkspaceSnapshot,
    scoped_units: &BTreeSet<UnitId>,
    baseline: &BaselineFile,
    health: &mut [LayerStatus; 7],
    all_diags: &mut Vec<Diagnostic>,
    git_ref: Option<String>,
    git_sha: Option<String>,
) -> Option<CheckReport> {
    if !opts.frozen {
        return None;
    }
    all_diags.extend(validate_frozen_snapshot(snap));
    health[0] = layer_status_from(all_diags);
    if opts.fail_fast && has_errors(all_diags) {
        let report = finish_report(started, opts, Some(snap), scoped_units, Some(baseline), &BTreeMap::new(), &Vec::new(), *health, all_diags.clone(), git_ref, git_sha, None, Some(PipelineLayer::L0));
        emit_check_span(hooks.telemetry, opts.trace_id, report.elapsed_ms);
        return Some(report);
    }
    None
}

/// L4/L5/L6 stages plus pass-artifact persistence, skipped wholesale
/// when an earlier stage already stopped the check.
#[allow(clippy::too_many_arguments)]
fn run_remaining_stages(
    root: &Path,
    opts: &CheckOptions,
    ports: &PipelinePorts<'_>,
    hooks: &HookBundle<'_>,
    snap: &WorkspaceSnapshot,
    modules: &[ParsedModule],
    graph: &DomainGraph,
    scoped_units: &BTreeSet<UnitId>,
    affected_units: Option<&BTreeSet<UnitId>>,
    scope_guard: Option<&dyn ScopeVerifyHook>,
    baseline: &BaselineFile,
    health: &mut [LayerStatus; 7],
    all_diags: &mut Vec<Diagnostic>,
    stop_layer: Option<PipelineLayer>,
    git_sha: Option<&str>,
) -> Result<Option<PipelineLayer>, PipelineError> {
    let mut stop_layer = stop_layer;
    if stop_layer.is_none() {
        stop_layer = run_post_static_stages(
            root, opts, ports, hooks, snap, modules, graph, scoped_units,
            affected_units, scope_guard, baseline, health, all_diags,
        )?;
    }
    if stop_layer.is_none() {
        // Units this run actually evaluated (P3 WO A1 task 4): the scoped
        // set, narrowed by the `--affected` dirty set when present —
        // prune-baseline may only touch these.
        let evaluated_units: BTreeSet<UnitId> = match affected_units {
            Some(affected) => scoped_units.intersection(affected).cloned().collect(),
            None => scoped_units.clone(),
        };
        persist_pass_artifacts(
            root, opts, snap, baseline, modules, all_diags, &evaluated_units, hooks, ports,
            scope_guard, git_sha,
        )?;
    }
    Ok(stop_layer)
}

pub fn execute_check_full(
    root: &Path,
    opts: &CheckOptions,
    ports: &PipelinePorts<'_>,
    hooks: &HookBundle<'_>,
    scope_guard: Option<&dyn ScopeVerifyHook>,
    cache: Option<&dyn ModuleCacheHook>,
) -> Result<CheckReport, PipelineError> {
    execute_check_full_with_modules(root, opts, ports, hooks, scope_guard, cache)
        .map(|(report, _)| report)
}

/// `execute_check_full`, also returning the parsed CST modules (WO Agent 3
/// task 5): target-phase verification (`verify_target_phase`) needs the
/// modules for its lifecycle gates and previously re-collected — re-parsing
/// the whole workspace — right after the check had just parsed it. Early
/// stops (L0 tamper, frozen gate) yield an empty module set and callers fall
/// back to collecting when they must.
pub fn execute_check_full_with_modules(
    root: &Path,
    opts: &CheckOptions,
    ports: &PipelinePorts<'_>,
    hooks: &HookBundle<'_>,
    scope_guard: Option<&dyn ScopeVerifyHook>,
    cache: Option<&dyn ModuleCacheHook>,
) -> Result<(CheckReport, Vec<ParsedModule>), PipelineError> {
    let started = Instant::now();
    let mut health = [LayerStatus::Skip; 7];
    // L0 runs once per invocation: callers that already verified it (CLI
    // `prepare`) set `with_l0_verified`; other composition roots (MCP)
    // rely on this run as their only L0.
    // L0 runs once per invocation: callers that already verified it (CLI
    // `prepare`) pass their findings via `with_l0_diags` — recorded here —
    // other composition roots (MCP) rely on this run as their only L0.
    // `with_l0_verified()` without diags keeps the legacy skip (their
    // findings stay the caller's own).
    let mut all_diags = match (&ports.l0_diags, ports.skip_l0) {
        (Some(recorded), _) => recorded.clone(),
        (None, true) => Vec::new(),
        (None, false) => {
            let mut diags = run_l0_integrity(scope_guard, root, &opts.hard_control_locks)?;
            diags.extend(ports.reader.verify_l0_lockfiles(root)?);
            diags
        }
    };
    let empty_scope = BTreeSet::new();
    health[0] = layer_status_from(&all_diags);
    // SCN-PIPE-PREC-TP-RS-001: a hard-lock tamper (Exit 6) skips L1-L6 even
    // under --no-fail-fast; only the precedence ladder decides the final code.
    let l0_tampered = all_diags
        .iter()
        .any(|d| d.severity == kernel_ir::idl::telemetry::Severity::Error && d.exit_code >= 6);
    if (opts.fail_fast && has_errors(&all_diags)) || l0_tampered {
        let report = finish_report(started, opts, None, &empty_scope, None, &BTreeMap::new(), &Vec::new(), health, all_diags, None, None, None, Some(PipelineLayer::L0));
        emit_check_span(hooks.telemetry, opts.trace_id, report.elapsed_ms);
        return Ok((report, Vec::new()));
    }

    let snap = resolve_lifecycle_schema(
        match ports.preset_snapshot.clone() {
            Some(snapshot) => snapshot,
            None => ports.reader.load_snapshot(root)?,
        },
        hooks.lifecycle,
    )?;
    let baseline = ports.reader.load_baseline(root)?;
    let (git_ref, git_sha) = read_head_meta(root, scope_guard)?;
    let scoped_units = scoped_unit_ids(&snap, &opts.scope);
    if let Some(report) = frozen_gate(started, opts, hooks, &snap, &scoped_units, &baseline, &mut health, &mut all_diags, git_ref.clone(), git_sha.clone()) {
        return Ok((report, Vec::new()));
    }
    let affected_units = resolve_affected(root, opts, &snap, scope_guard, ports.affected_dirty)?;
    let (modules, graph, cache_hit_pct, stop_layer) =
        run_static_stages(root, opts, ports, hooks, &snap, &baseline, cache, &mut health, &mut all_diags)?;
    let stop_layer = run_remaining_stages(
        root, opts, ports, hooks, &snap, &modules, &graph, &scoped_units,
        affected_units.as_ref(), scope_guard, &baseline, &mut health, &mut all_diags,
        stop_layer, git_sha.as_deref(),
    )?;
    let module_hashes = module_hashes_of(&modules);
    let report = finish_report(started, opts, Some(&snap), &scoped_units, Some(&baseline), &module_hashes, &modules, health, all_diags, git_ref, git_sha, cache_hit_pct, stop_layer);
    emit_check_span(hooks.telemetry, opts.trace_id, report.elapsed_ms);
    Ok((report, modules))
}
