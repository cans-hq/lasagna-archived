use std::collections::BTreeSet;
use std::path::Path;

use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::{DomainGraph, ModuleCacheHook, ParsedModule};
use kernel_ir::idl::telemetry::{Diagnostic, LayerStatus, Severity};
use kernel_ir::idl::workspace::{UnitId, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{CompilerSpec, HookBundle, ScopeVerifyHook};

use crate::core::stage_plan::{build_domain_graph, unit_phase, unit_scope_specs, unit_stage_enabled};
use crate::flow::run_check::{PipelineError, PipelinePorts};
use crate::ports::plugin_host::{
    collect_grammars, eval_lifecycle, eval_rules_batch, eval_semantics_all, resolve_all_imports,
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
    guard: Option<&dyn ScopeVerifyHook>,
    root: &Path,
    hard_locks: &[String],
) -> Result<Vec<Diagnostic>, PipelineError> {
    match guard {
        Some(g) => g.verify_l0_hard_locks(root, hard_locks).map_err(|e| PipelineError::LockTamper(e.message)),
        None => Ok(Vec::new()),
    }
}

pub fn run_l1_to_l3_static(
    root: &Path,
    hooks: &HookBundle<'_>,
    modules: &[ParsedModule],
    snap: &WorkspaceSnapshot,
) -> Result<(Vec<Diagnostic>, DomainGraph), PipelineError> {
    let edges = resolve_all_imports(hooks, root, modules);
    let graph = build_domain_graph(snap, &edges);
    let mut diags = Vec::new();
    for unit in snap.units.values() {
        let phase: &PhaseId = unit_phase(snap, unit);
        let unit_mods: Vec<ParsedModule> = modules
            .iter()
            .filter(|m| m.domain.as_ref() == Some(&unit.manifest.id))
            .cloned()
            .collect();
        diags.extend(eval_rules_batch(hooks, &unit_mods, &graph, snap, phase));
    }
    diags.extend(eval_lifecycle(hooks, modules, &graph, snap));
    Ok((diags, graph))
}

pub fn collect_cst_modules(
    ports: &PipelinePorts<'_>,
    hooks: &HookBundle<'_>,
    snap: &WorkspaceSnapshot,
    cache: Option<&dyn ModuleCacheHook>,
) -> Result<(Vec<ParsedModule>, Option<f64>), PipelineError> {
    match ports.cst_pool {
        Some(pool) => Ok(pool.parse_with_grammars(snap, &collect_grammars(hooks), cache)?),
        None => Ok((ports.reader.collect_modules(snap)?, None)),
    }
}

pub fn run_l4_compiler(
    ports: &PipelinePorts<'_>,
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
    let mut diags = if specs.is_empty() { Vec::new() } else { ports.runner.run_compilers_batch(&specs)? };
    diags.extend(eval_semantics_all(hooks, modules, graph, &diags, snap));
    Ok(diags)
}

pub fn run_l5_tests(
    ports: &PipelinePorts<'_>,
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
    if specs.is_empty() { Ok(Vec::new()) } else { Ok(ports.runner.run_tests_batch(&specs)?) }
}

pub fn run_l6_containment(
    root: &Path,
    scope: &kernel_ir::idl::telemetry::ExecutionScope,
    snap: &WorkspaceSnapshot,
    guard: Option<&dyn ScopeVerifyHook>,
) -> Result<Vec<Diagnostic>, PipelineError> {
    let Some(g) = guard else { return Ok(Vec::new()) };
    let units = unit_scope_specs(snap);
    g.verify_l6_scope_batch(root, scope, &units, &snap.legacy_paths)
        .map_err(|e| PipelineError::LockTamper(e.message))
}
