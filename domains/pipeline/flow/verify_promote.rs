// lasagna-ignore: ctx-bpe/token-budget (reason: shared target-phase verification flow (CLI + MCP single copy); split blocked until the P4 flow rework, until: P4, approved_by: p3-remediation)
//! Shared target-phase promotion verification, run identically by the CLI
//! `promote` command and the MCP `lasagna_promote` tool (not two copies):
//! the full L1–L5 verification runs against a snapshot where the unit
//! already carries the target phase, then the lifecycle target-phase entry
//! gates and the TransitionPlan gates (including its ci_plan test_globs)
//! are evaluated. Returns the blocking diagnostics; an empty list means
//! promotable. Infrastructure faults (check fault, module staging fault,
//! unit missing from the snapshot) are `Err`.

use std::path::Path;

use kernel_ir::idl::config::ResolvedGlobalConfig;
use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::{DomainGraph, ModuleCacheHook};
use kernel_ir::idl::reports::CheckReport;
use kernel_ir::idl::telemetry::{
    CheckOptions, Diagnostic, ExecutionScope, PipelineLayer, Severity,
};
use kernel_ir::idl::workspace::{UnitId, UnitState, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{
    glob_match, HookBundle, LifecycleEvalInput, LifecyclePlugin, PromoteOpts, ScopeVerifyHook,
    TransitionPlan,
};

use crate::adapters::fs_workspace::{FsWorkspaceReader, OsDelegateRunner, RayonTreeSitterPool};
use crate::flow::run_check::{execute_check_full_with_modules, PipelinePorts};
use crate::flow::stage_dispatch::collect_cst_modules;

/// Lifecycle-phase failure exit code (the CLI's `EXIT_LIFECYCLE`): the exit
/// code carried by lifecycle-gate diagnostics.
pub(crate) const EXIT_LIFECYCLE: u8 = 2;

/// Outcome of a target-phase verification (P3 WO A1 task 4): the exit
/// code the promotion should fail with (0 when `blockers` is empty), the
/// union of blocking diagnostics, and their clean separation —
/// `current_phase_blockers` are failures of the unit's CURRENT phase
/// (checked against the unmutated snapshot), `target_phase_blockers` are
/// the target-phase entry gates (the full L1-L5 check against the
/// simulated target snapshot plus the lifecycle entry/plan gates).
/// Callers no longer need to guess which phase failed: labeling every
/// blocker `PROMOTE_REQUIRES_CURRENT_COMPLETE` (the old single-vector
/// contract) misattributed target-gate failures to the current phase.
pub struct TargetPhaseReport {
    pub exit_code: u8,
    pub blockers: Vec<Diagnostic>,
    pub current_phase_blockers: Vec<Diagnostic>,
    pub target_phase_blockers: Vec<Diagnostic>,
}

#[allow(clippy::too_many_arguments)]
/// Error diagnostics of a target-phase check report, plus the exit code
/// they carry. A passing report contributes nothing.
fn collect_check_blockers(report: &CheckReport) -> (Vec<Diagnostic>, Option<u8>) {
    let mut blockers: Vec<Diagnostic> = Vec::new();
    if report.exit_code != 0 {
        for diag in &report.diagnostics_page.items {
            if diag.severity == Severity::Error {
                blockers.push(diag.clone());
            }
        }
    }
    let exit_code = (!blockers.is_empty()).then_some(report.exit_code);
    (blockers, exit_code)
}

/// Full L1–L5 target-phase check; infrastructure faults are `Err`. Returns
/// the blocking diagnostics, their exit code, and the parsed CST modules —
/// the check already staged and parsed the target snapshot once (WO Agent 3
/// task 5), so the lifecycle gates below reuse them instead of re-collecting
/// the whole workspace through a second CST pass.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_target_check(
    root: &Path,
    opts: &CheckOptions,
    ports: &PipelinePorts<'_>,
    hooks: &HookBundle<'_>,
    scope_guard: Option<&dyn ScopeVerifyHook>,
    cache: Option<&dyn ModuleCacheHook>,
) -> Result<(Vec<Diagnostic>, Option<u8>, Vec<kernel_ir::idl::module_ir::ParsedModule>), String> {
    match execute_check_full_with_modules(root, opts, ports, hooks, scope_guard, cache) {
        Ok((report, modules)) => {
            let (blockers, exit_code) = collect_check_blockers(&report);
            Ok((blockers, exit_code, modules))
        }
        Err(err) => Err(format!("promote verification fault: {err:?}")),
    }
}

/// Lifecycle target-phase entry errors for the simulated unit.
pub(crate) fn collect_entry_blockers(
    lifecycle: &dyn LifecyclePlugin,
    input: &LifecycleEvalInput<'_>,
    target: &PhaseId,
) -> (Vec<Diagnostic>, Option<u8>) {
    let mut blockers: Vec<Diagnostic> = Vec::new();
    let mut exit_code: Option<u8> = None;
    for diag in lifecycle.evaluate_target_phase_entry(input, target) {
        if diag.severity == Severity::Error {
            exit_code = exit_code.or(Some(diag.exit_code));
            blockers.push(diag);
        }
    }
    (blockers, exit_code)
}

/// Each target-phase test glob must match at least one workspace file,
/// or the phase's test gate is vacuous.
fn check_test_globs(
    lifecycle_schema: &kernel_ir::idl::lifecycle::LifecycleSchema,
    plan: &TransitionPlan,
    unit: &UnitState,
    target: &PhaseId,
    target_snap: &WorkspaceSnapshot,
    blockers: &mut Vec<Diagnostic>,
    exit_code: &mut Option<u8>,
) {
    for glob in &plan.test_globs {
        if !test_glob_covered(target_snap, glob) {
            *exit_code = exit_code.or(Some(EXIT_LIFECYCLE));
            blockers.push(uncovered_test_glob_blocker(lifecycle_schema, unit, target, glob));
        }
    }
}

/// TransitionPlan gates (the same plan execute_promote will demand,
/// surfaced here before anything commits): anchor/sequence/pin/stub
/// gates, plus the target phase's ci_plan test_globs — each glob must
/// match at least one workspace file or the phase's test gate is vacuous.
#[allow(clippy::too_many_arguments)]
pub(crate) fn collect_plan_blockers(
    lifecycle: &dyn LifecyclePlugin,
    unit: &UnitState,
    target: &PhaseId,
    graph: &DomainGraph,
    snap: &WorkspaceSnapshot,
    target_snap: &WorkspaceSnapshot,
) -> (Vec<Diagnostic>, Option<u8>) {
    let mut blockers: Vec<Diagnostic> = Vec::new();
    let mut exit_code: Option<u8> = None;
    match lifecycle.plan_promote(
        unit,
        target,
        &PromoteOpts { wave: None, dry_run: true },
        graph,
        snap,
    ) {
        Ok(plan) => {
            check_test_globs(
                &snap.lifecycle_schema,
                &plan,
                unit,
                target,
                target_snap,
                &mut blockers,
                &mut exit_code,
            );
        }
        Err(blocked) => {
            exit_code = exit_code.or(Some(blocked.exit_code));
            blockers.extend(blocked.blockers);
        }
    }
    (blockers, exit_code)
}

pub fn verify_target_phase(
    root: &Path,
    cfg: &ResolvedGlobalConfig,
    snap: &WorkspaceSnapshot,
    unit: &UnitState,
    target: &PhaseId,
    hooks: &HookBundle<'_>,
    scope_guard: Option<&dyn ScopeVerifyHook>,
    cache: Option<&dyn ModuleCacheHook>,
    lifecycle: &dyn LifecyclePlugin,
    l0_verified: bool,
    trace_id: [u8; 16],
) -> Result<TargetPhaseReport, String> {
    let reader = FsWorkspaceReader;
    let runner =
        OsDelegateRunner::new().with_env_scrub(cfg.containment.isolation.env_scrub.clone());
    let cst_pool = RayonTreeSitterPool;
    // The writer stays None so verification never persists REPO_MAP/baseline
    // artifacts. Callers that already verified L0 once (CLI prepare) pass
    // l0_verified so the pipeline does not re-run it.
    let verify_opts = |scope: ExecutionScope| CheckOptions {
        scope,
        fail_fast: true,
        strict: false,
        base_ref: None,
        page: 1,
        limit: cfg.reporting.pagination.default_page_size,
        tokens: false,
        all: true,
        units_page: 1,
        bypass_pagination: false,
        no_sync: true,
        frozen: false,
        trace_id,
        prune_baseline: false,
        prune_reason: None,
        hard_control_locks: cfg.containment.hard_control_locks.clone(),
    };

    // Current-phase validation (P3 WO A1 task 4): promotion requires the
    // unit's CURRENT phase to be complete — checked against the
    // UNMUTATED snapshot, before any target-phase simulation mutates
    // `manifest.phase`. The old flow jumped straight to the target-sim
    // check and left callers guessing, so every blocker — including pure
    // target-gate failures — was labeled
    // `PROMOTE_REQUIRES_CURRENT_COMPLETE`.
    let unit_id = UnitId(unit.manifest.id.0.clone());
    let current_ports = PipelinePorts::new(
        &reader,
        &runner,
        Some(&cst_pool),
        None,
        Some(snap.clone()),
    );
    let current_ports = if l0_verified {
        current_ports.with_l0_verified()
    } else {
        current_ports
    };
    let current_opts = verify_opts(ExecutionScope::Domain {
        target: unit.manifest.id.0.clone(),
    });
    let (current_phase_blockers, current_exit, _) =
        run_target_check(root, &current_opts, &current_ports, hooks, scope_guard, cache)?;

    // Target-phase simulation: the full L1–L5 verification runs against a
    // snapshot where this unit already carries the target phase, so the
    // target phase's AST/topology/DAG/test rules gate the promotion — not
    // the current phase's. A unit broken under P4 rules must not promote to
    // P4 on the strength of passing P3.
    let mut target_snap = snap.clone();
    let Some(target_state) = target_snap.units.get_mut(&unit_id) else {
        return Err(format!(
            "unit `{}` vanished from the workspace snapshot",
            unit.manifest.id.0
        ));
    };
    target_state.manifest.phase = target.clone();
    let target_unit = target_state.clone();
    let mut ports = PipelinePorts::new(
        &reader,
        &runner,
        Some(&cst_pool),
        None,
        Some(target_snap.clone()),
    );
    if l0_verified {
        ports = ports.with_l0_verified();
    }
    let opts = verify_opts(ExecutionScope::Domain {
        target: unit.manifest.id.0.clone(),
    });
    let (mut blockers, mut exit_code, parsed_modules) =
        run_target_check(root, &opts, &ports, hooks, scope_guard, cache)?;
    // Reuse the modules the check just parsed (single CST pass, WO Agent 3
    // task 5). An early fail-fast stop yields an empty set — fall back to one
    // explicit collection so the lifecycle gates still see the workspace.
    let modules = if parsed_modules.is_empty() {
        collect_cst_modules(&ports, hooks, &target_snap, cache, None)
            .map_err(|err| format!("target-phase module staging fault: {err:?}"))?
            .0
    } else {
        parsed_modules
    };
    let graph = crate::core::stage_plan::pinned_contract_graph(&target_snap);
    let input = LifecycleEvalInput {
        unit: &target_unit,
        modules: &modules,
        graph: &graph,
        snapshot: &target_snap,
    };
    let (entry_blockers, entry_exit) = collect_entry_blockers(lifecycle, &input, target);
    blockers.extend(entry_blockers);
    exit_code = exit_code.or(entry_exit);
    let (plan_blockers, plan_exit) =
        collect_plan_blockers(lifecycle, unit, target, &graph, snap, &target_snap);
    blockers.extend(plan_blockers);
    exit_code = exit_code.or(plan_exit);
    let target_phase_blockers = blockers;
    let blockers: Vec<Diagnostic> = current_phase_blockers
        .iter()
        .chain(target_phase_blockers.iter())
        .cloned()
        .collect();
    let exit_code = if blockers.is_empty() {
        0
    } else {
        current_exit
            .or(exit_code)
            .unwrap_or(EXIT_LIFECYCLE)
    };
    Ok(TargetPhaseReport {
        exit_code,
        blockers,
        current_phase_blockers,
        target_phase_blockers,
    })
}

/// Canonical pinned-contract graph for lifecycle gates (consumer unit ->
/// contract its manifest pins), shared by the CLI and MCP promote paths.
/// Lives in `core/stage_plan` next to the import-edge `build_domain_graph`
/// so graph construction stops being duplicated per composition root; this
/// flow-level alias keeps existing call sites stable.

fn uncovered_test_glob_blocker(
    lifecycle_schema: &kernel_ir::idl::lifecycle::LifecycleSchema,
    unit: &UnitState,
    target: &PhaseId,
    glob: &str,
) -> Diagnostic {
    // Rule identity is derived from the snapshot's own lifecycle plugin id
    // (schema metadata), not a hardcoded plugin rule leaf: the gate is
    // emitted by the pipeline, namespaced under the lifecycle plugin that
    // declared the phase's ci_plan test_globs.
    let rule_id = format!(
        "{}/promote-test-glob-uncovered",
        lifecycle_schema.plugin_id
    );
    Diagnostic {
        rule_id,
        severity: Severity::Error,
        domain: Some(unit.manifest.id.clone()),
        file: unit.root_dir.join("manifest.yaml"),
        span: None,
        message: format!(
            "target phase {} test glob `{glob}` matches no workspace file; the phase's test gate is vacuous",
            target.0
        ),
        agent_fix_hint: "add the tests the target phase's ci_plan test_globs name, or narrow the globs"
            .to_string(),
        exit_code: EXIT_LIFECYCLE,
        pipeline_layer: PipelineLayer::L5,
        unit: Some(unit.manifest.id.0.clone()),
        phase: Some(target.clone()),
        symbol: None,
        snippet: None,
        actions: Vec::new(),
    }
}

/// A ci_plan test glob covers the workspace when it matches a snapshot
/// file's full relative path or its file name (`*.smoke.*` is a basename
/// pattern; `contracts/*/tests/**` is a path pattern).
fn test_glob_covered(snap: &WorkspaceSnapshot, glob: &str) -> bool {
    snap.units
        .values()
        .flat_map(|unit| unit.layers.values().flatten().chain(unit.root_files.iter()))
        .any(|path| {
            let rel = path.to_string_lossy();
            glob_match(glob, &rel)
                || path
                    .file_name()
                    .is_some_and(|name| glob_match(glob, &name.to_string_lossy()))
        })
}

/// Wave-promotion verification lives in `wave_promote` (same flow layer,
/// split for the per-file token budget); re-exported here because the
/// CLI and the workorder contract address it through `verify_promote`.
pub use super::wave_promote::verify_wave_target_phase;
