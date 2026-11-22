use std::collections::BTreeSet;
use std::path::Path;

use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::{DomainGraph, ParsedModule};
use kernel_ir::idl::telemetry::{Diagnostic, LayerStatus, Severity};
use kernel_ir::idl::workspace::{UnitId, WorkspaceSnapshot};
use plugin_abi::idl::hooks::CompilerSpec;

use crate::core::precedence::PipelineError;
use crate::core::stage_plan::{build_domain_graph, unit_phase, unit_scope_specs, unit_stage_enabled};
use crate::ports::plugin_host::HookBundle;
use crate::ports::workspace_io::{
    CacheBridgePort, CstPoolPort, DelegateRunnerPort, ScopeVerifyPort, WorkspaceReaderPort,
};

pub fn has_errors(diags: &[Diagnostic]) -> bool {
    diags.iter().any(|d| d.severity == Severity::Error)
}

pub fn layer_status_from(diags: &[Diagnostic]) -> LayerStatus {
    if has_errors(diags) {
        LayerStatus::Fail
    } else if diags.is_empty() {
        LayerStatus::Pass
    } else {
        LayerStatus::Warn
    }
}

pub fn run_l0_integrity(
    reader: &dyn WorkspaceReaderPort,
    guard: Option<&dyn ScopeVerifyPort>,
    root: &Path,
    default_hard_locks: &[String],
) -> Result<Vec<Diagnostic>, PipelineError> {
    match guard {
        Some(g) => g.verify_l0_hard_locks(root, default_hard_locks),
        None => reader.verify_head_locks(root),
    }
}

pub fn run_l1_to_l3_static(
    root: &Path,
    hooks: &HookBundle<'_>,
    modules: &[ParsedModule],
    snap: &WorkspaceSnapshot,
) -> Result<(Vec<Diagnostic>, DomainGraph), PipelineError> {
    let edges = hooks.resolve_all_imports(root, modules);
    let graph = build_domain_graph(snap, &edges);
    let mut diags = Vec::new();
    for unit in snap.units.values() {
        let phase: &PhaseId = unit_phase(snap, unit);
        let unit_mods: Vec<ParsedModule> = modules
            .iter()
            .filter(|m| m.domain.as_ref() == Some(&unit.manifest.id))
            .cloned()
            .collect();
        diags.extend(hooks.eval_rules_batch(&unit_mods, &graph, snap, phase));
    }
    diags.extend(hooks.eval_lifecycle(modules, &graph, snap));
    Ok((diags, graph))
}

pub fn collect_cst_modules(
    reader: &dyn WorkspaceReaderPort,
    cst_pool: Option<&dyn CstPoolPort>,
    hooks: &HookBundle<'_>,
    snap: &WorkspaceSnapshot,
    cache: Option<&dyn CacheBridgePort>,
) -> Result<(Vec<ParsedModule>, Option<f64>), PipelineError> {
    match cst_pool {
        Some(pool) => pool.parse_with_grammars(snap, &hooks.grammars(), cache),
        None => Ok((reader.collect_modules(snap)?, None)),
    }
}

pub fn run_l4_compiler(
    runner: &dyn DelegateRunnerPort,
    hooks: &HookBundle<'_>,
    snap: &WorkspaceSnapshot,
    modules: &[ParsedModule],
    graph: &DomainGraph,
    affected_units: Option<&BTreeSet<UnitId>>,
) -> Result<Vec<Diagnostic>, PipelineError> {
    let mut specs: Vec<CompilerSpec> = Vec::new();
    for (uid, unit) in &snap.units {
        if affected_units.is_some_and(|a| !a.contains(uid)) || !unit_stage_enabled(snap, unit, 4) {
            continue;
        }
        for lang in hooks.languages {
            if let Some(spec) = lang.compiler_cmd(unit) {
                specs.push(spec);
            }
            if let Some(spec) = lang.semantic_analyzer_cmd(unit) {
                specs.push(spec);
            }
        }
    }
    let mut diags = if specs.is_empty() { Vec::new() } else { runner.run_compilers_batch(&specs)? };
    diags.extend(hooks.eval_semantics_all(modules, graph, &diags, snap));
    Ok(diags)
}

pub fn run_l5_tests(
    runner: &dyn DelegateRunnerPort,
    hooks: &HookBundle<'_>,
    snap: &WorkspaceSnapshot,
    affected_units: Option<&BTreeSet<UnitId>>,
) -> Result<Vec<Diagnostic>, PipelineError> {
    let mut specs: Vec<CompilerSpec> = Vec::new();
    let active_owners: BTreeSet<&kernel_ir::idl::workspace::DomainId> = snap
        .units
        .iter()
        .filter(|(uid, u)| affected_units.is_none_or(|a| a.contains(*uid)) && unit_stage_enabled(snap, u, 5))
        .map(|(_, u)| &u.manifest.id)
        .collect();
    for contract in snap.contracts.values() {
        if !active_owners.contains(&contract.owner_domain) {
            continue;
        }
        for lang in hooks.languages {
            if let Some(spec) = lang.behavioral_test_cmd(contract) {
                specs.push(spec);
            }
        }
    }
    if specs.is_empty() { Ok(Vec::new()) } else { runner.run_tests_batch(&specs) }
}

pub fn run_l6_containment(
    root: &Path,
    scope: &kernel_ir::idl::telemetry::ExecutionScope,
    snap: &WorkspaceSnapshot,
    guard: Option<&dyn ScopeVerifyPort>,
) -> Result<Vec<Diagnostic>, PipelineError> {
    let Some(g) = guard else { return Ok(Vec::new()) };
    let units = unit_scope_specs(snap);
    g.verify_l6_scope_batch(root, scope, &units, &snap.legacy_paths)
}
