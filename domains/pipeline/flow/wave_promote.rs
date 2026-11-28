//! Wave-promotion verification (split out of `verify_promote` for the
//! per-file token budget): one global pass over the simulated target-phase
//! snapshot, then the per-unit lifecycle gates — the same simulation the
//! CLI used to duplicate inline.

use std::path::Path;

use kernel_ir::idl::config::ResolvedGlobalConfig;
use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::ModuleCacheHook;
use kernel_ir::idl::telemetry::{CheckOptions, Diagnostic, ExecutionScope, Severity};
use kernel_ir::idl::workspace::{UnitId, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{HookBundle, LifecycleEvalInput, LifecyclePlugin, ScopeVerifyHook};

use crate::adapters::fs_workspace::{FsWorkspaceReader, OsDelegateRunner, RayonTreeSitterPool};
use crate::flow::run_check::PipelinePorts;
use crate::flow::stage_dispatch::collect_cst_modules;
use crate::flow::verify_promote::{
    collect_entry_blockers, collect_plan_blockers, run_target_check, TargetPhaseReport,
    EXIT_LIFECYCLE,
};

/// Simulate the wave: every unit below the target rank carries the target
/// phase in the returned snapshot; the ids of those units are returned too.
fn simulate_wave(
    snap: &WorkspaceSnapshot,
    target: &PhaseId,
    target_rank: u32,
) -> (WorkspaceSnapshot, Vec<UnitId>) {
    let mut wave_snap = snap.clone();
    let mut wave_units: Vec<UnitId> = Vec::new();
    for (uid, state) in wave_snap.units.iter_mut() {
        let rank = snap.lifecycle_schema.phase_rank(&state.manifest.phase);
        if rank.is_some_and(|rank| rank < target_rank) {
            state.manifest.phase = target.clone();
            wave_units.push(uid.clone());
        }
    }
    (wave_snap, wave_units)
}

/// Whether an error diagnostic belongs to one of the wave units (by unit id
/// or by file path under a wave unit's root).
fn diag_belongs_to_wave(
    snap: &WorkspaceSnapshot,
    wave_units: &[UnitId],
    diag: &Diagnostic,
) -> bool {
    let named = diag.unit.as_deref().is_some_and(|unit| {
        wave_units.iter().any(|uid| uid.0 == unit)
    });
    named
        || wave_units.iter().any(|uid| {
            snap.units
                .get(uid)
                .is_some_and(|state| diag.file.starts_with(&state.root_dir))
        })
}

/// Wave-promotion verification (the CLI's former inline
/// `verify_wave_before_promote`, deduplicated here): one global L1-L5 pass
/// over a snapshot where every below-target unit already carries the target
/// phase, then the per-unit lifecycle gates (target-phase entry +
/// TransitionPlan, including its ci_plan test_globs) for each wave unit.
/// Infrastructure faults are `Err`; an empty blocker list means the wave is
/// promotable.
#[allow(clippy::too_many_arguments)]
pub fn verify_wave_target_phase(
    root: &Path,
    cfg: &ResolvedGlobalConfig,
    snap: &WorkspaceSnapshot,
    target: &PhaseId,
    hooks: &HookBundle<'_>,
    scope_guard: Option<&dyn ScopeVerifyHook>,
    cache: Option<&dyn ModuleCacheHook>,
    lifecycle: &dyn LifecyclePlugin,
    trace_id: [u8; 16],
) -> Result<TargetPhaseReport, String> {
    let target_rank = snap.lifecycle_schema.phase_rank(target).unwrap_or(u32::MAX);
    let (wave_snap, wave_units) = simulate_wave(snap, target, target_rank);
    if wave_units.is_empty() {
        return Ok(TargetPhaseReport {
            exit_code: 0,
            blockers: Vec::new(),
            current_phase_blockers: Vec::new(),
            target_phase_blockers: Vec::new(),
        });
    }
    let reader = FsWorkspaceReader;
    let runner =
        OsDelegateRunner::new().with_env_scrub(cfg.containment.isolation.env_scrub.clone());
    let cst_pool = RayonTreeSitterPool;
    let ports = PipelinePorts::new(
        &reader,
        &runner,
        Some(&cst_pool),
        None,
        Some(wave_snap.clone()),
    )
    .with_l0_verified();
    // No fail-fast: a fail-fast stop on an out-of-wave unit must not
    // masquerade as wave verification; blockers are filtered to wave units.
    let opts = CheckOptions {
        scope: ExecutionScope::Global,
        fail_fast: false,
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
    let (mut blockers, mut exit_code, parsed_modules) =
        run_target_check(root, &opts, &ports, hooks, scope_guard, cache)?;
    blockers.retain(|diag| {
        diag.severity == Severity::Error && diag_belongs_to_wave(&wave_snap, &wave_units, diag)
    });
    // Zero-exit bug (P3 WO A1 task 4): blockers with no prior exit code
    // must never evaluate to `0` — `.or(Some(0))` let a blocked wave exit
    // cleanly. The exit stays `None` only when nothing is blocked.
    if !blockers.is_empty() {
        exit_code = exit_code.or(Some(EXIT_LIFECYCLE));
    } else {
        exit_code = None;
    }
    let modules = if parsed_modules.is_empty() {
        collect_cst_modules(&ports, hooks, &wave_snap, cache, None)
            .map_err(|err| format!("wave module staging fault: {err:?}"))?
            .0
    } else {
        parsed_modules
    };
    let graph = crate::core::stage_plan::pinned_contract_graph(&wave_snap);
    for uid in &wave_units {
        let Some(unit) = snap.units.get(uid) else { continue };
        let Some(target_unit) = wave_snap.units.get(uid) else { continue };
        let input = LifecycleEvalInput {
            unit: target_unit,
            modules: &modules,
            graph: &graph,
            snapshot: &wave_snap,
        };
        let (entry_blockers, entry_exit) = collect_entry_blockers(lifecycle, &input, target);
        blockers.extend(entry_blockers);
        exit_code = exit_code.or(entry_exit);
        let (plan_blockers, plan_exit) =
            collect_plan_blockers(lifecycle, unit, target, &graph, snap, &wave_snap);
        blockers.extend(plan_blockers);
        exit_code = exit_code.or(plan_exit);
    }
    let exit_code = if blockers.is_empty() {
        0
    } else {
        exit_code.unwrap_or(EXIT_LIFECYCLE)
    };
    // Wave verification has no current-phase side: every blocker is a
    // target-phase entry failure of a wave unit.
    Ok(TargetPhaseReport {
        exit_code,
        current_phase_blockers: Vec::new(),
        target_phase_blockers: blockers.clone(),
        blockers,
    })
}
