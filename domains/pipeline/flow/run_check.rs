use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Instant;

use kernel_ir::idl::telemetry::{CheckReport, LayerStatus, TraceSpan};
use kernel_ir::idl::workspace::{BaselineFile, UnitId};

use crate::core::precedence::PipelineError;
use crate::core::stage_plan::{
    apply_baseline_ratchet, build_check_report, compute_affected_units, filter_modules_by_units,
    scoped_unit_ids, split_l1_l2_l3_health, CheckOptions,
};
use crate::flow::stage_dispatch::{
    collect_cst_modules, has_errors, layer_status_from, run_l0_integrity, run_l1_to_l3_static,
    run_l4_compiler, run_l5_tests, run_l6_containment,
};
use crate::ports::plugin_host::HookBundle;
use crate::ports::workspace_io::{
    CacheBridgePort, CstPoolPort, DelegateRunnerPort, ScopeVerifyPort, WorkspaceReaderPort,
};

pub fn execute_check(
    root: &Path,
    opts: &CheckOptions,
    reader: &dyn WorkspaceReaderPort,
    runner: &dyn DelegateRunnerPort,
    hooks: &HookBundle<'_>,
) -> Result<CheckReport, PipelineError> {
    execute_check_full(root, opts, reader, runner, hooks, None, None, None)
}

pub fn execute_check_full(
    root: &Path,
    opts: &CheckOptions,
    reader: &dyn WorkspaceReaderPort,
    runner: &dyn DelegateRunnerPort,
    hooks: &HookBundle<'_>,
    cst_pool: Option<&dyn CstPoolPort>,
    scope_guard: Option<&dyn ScopeVerifyPort>,
    cache: Option<&dyn CacheBridgePort>,
) -> Result<CheckReport, PipelineError> {
    let started = Instant::now();
    let trace_id = opts.trace_id;
    let mut health = [LayerStatus::Skip; 7];
    let bootstrap_locks: Vec<String> = [".git/**", ".lasagna/**", "lasagna.yaml", "lasagna.lock", "AGENTS.md"]
        .into_iter()
        .map(String::from)
        .collect();
    let mut all_diags = run_l0_integrity(reader, scope_guard, root, &bootstrap_locks)?;
    health[0] = layer_status_from(&all_diags);
    if opts.fail_fast && has_errors(&all_diags) {
        let ms = started.elapsed().as_millis() as u64;
        return Ok(build_check_report(trace_id, opts, None, health, &all_diags, None, None, ms, None, 0, false));
    }

    let snap = reader.load_snapshot(root)?;
    let baseline = reader.load_baseline(root).unwrap_or(BaselineFile { schema_version: 1, entries: Vec::new() });
    let (git_ref, git_sha) = reader
        .head_metadata(root)
        .map(|(r, s)| (Some(r), Some(s)))
        .unwrap_or((None, None));
    let affected_units: Option<BTreeSet<UnitId>> = if let Some(base) = &opts.base_ref {
        let dirty = reader.dirty_paths(root, Some(base))?;
        Some(compute_affected_units(&snap, &dirty).into_iter().map(UnitId).collect())
    } else {
        None
    };
    let (all_modules, cache_hit_pct) = collect_cst_modules(reader, cst_pool, hooks, &snap, cache)?;
    let unit_ids = scoped_unit_ids(&snap, &opts.scope);
    let modules = filter_modules_by_units(&all_modules, &unit_ids);
    let (static_diags, graph) = run_l1_to_l3_static(root, hooks, &modules, &snap)?;
    let [l1, l2, l3] = split_l1_l2_l3_health(&static_diags);
    health[1] = l1;
    health[2] = l2;
    health[3] = l3;
    all_diags.extend(static_diags);
    if opts.fail_fast && has_errors(&all_diags) {
        let (ratcheted, debt, frozen) = apply_baseline_ratchet(all_diags, &baseline, &snap);
        let ms = started.elapsed().as_millis() as u64;
        return Ok(build_check_report(trace_id, opts, Some(&snap), health, &ratcheted, git_ref, git_sha, ms, cache_hit_pct, debt, frozen));
    }

    let l4_diags = run_l4_compiler(runner, hooks, &snap, &modules, &graph, affected_units.as_ref())?;
    health[4] = layer_status_from(&l4_diags);
    all_diags.extend(l4_diags);
    if opts.fail_fast && has_errors(&all_diags) {
        let (ratcheted, debt, frozen) = apply_baseline_ratchet(all_diags, &baseline, &snap);
        let ms = started.elapsed().as_millis() as u64;
        return Ok(build_check_report(trace_id, opts, Some(&snap), health, &ratcheted, git_ref, git_sha, ms, cache_hit_pct, debt, frozen));
    }

    let l5_diags = run_l5_tests(runner, hooks, &snap, affected_units.as_ref())?;
    health[5] = layer_status_from(&l5_diags);
    all_diags.extend(l5_diags);

    let l6_diags = run_l6_containment(root, &opts.scope, &snap, scope_guard)?;
    health[6] = layer_status_from(&l6_diags);
    all_diags.extend(l6_diags);
    let (ratcheted, debt, frozen) = apply_baseline_ratchet(all_diags, &baseline, &snap);
    let ms = started.elapsed().as_millis() as u64;

    if let Some(sink) = hooks.telemetry {
        sink.record_span(TraceSpan {
            trace_id,
            span_id: [0u8; 8],
            parent_span_id: None,
            operation: "pipeline.check".into(),
            start_ns: 0,
            duration_ns: ms.saturating_mul(1_000_000),
            attributes: BTreeMap::new(),
        });
    }

    Ok(build_check_report(trace_id, opts, Some(&snap), health, &ratcheted, git_ref, git_sha, ms, cache_hit_pct, debt, frozen))
}
