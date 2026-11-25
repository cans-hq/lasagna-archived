use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use kernel_ir::idl::module_ir::{DomainGraph, ImportEdge, ModuleCacheHook, ParsedModule};
use kernel_ir::idl::telemetry::{Diagnostic, LayerStatus, PipelineLayer, Severity};
use kernel_ir::idl::workspace::{UnitId, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{
    CompilerSpec, HookBundle, LanguageGrammar, LanguagePlugin, LifecycleEvalInput,
    ScopeVerifyHook, SemanticEvalInput,
};

use crate::core::stage_plan::{
    build_domain_graph, extract_published_contracts, global_rule_config, resolve_max_workers,
    unit_scope_specs, unit_stage_enabled, unit_test_globs,
};
use crate::flow::run_check::{PipelineError, PipelinePorts};

pub fn collect_grammars(hooks: &HookBundle<'_>) -> Vec<LanguageGrammar> {
    hooks.languages.iter().map(|l| l.grammar()).collect()
}

fn language_index<'a>(hooks: &'a HookBundle<'a>) -> BTreeMap<String, &'a dyn LanguagePlugin> {
    hooks.languages.iter().map(|l| (l.grammar().language_id, *l)).collect()
}

fn resolve_all_imports(hooks: &HookBundle<'_>, root: &Path, modules: &[ParsedModule]) -> Vec<ImportEdge> {
    hooks.languages.iter().flat_map(|l| l.resolve_imports(root, modules)).collect()
}

fn eval_rules_batch(
    hooks: &HookBundle<'_>,
    modules: &[ParsedModule],
    graph: &DomainGraph,
    snap: &WorkspaceSnapshot,
    l1_l2_only: bool,
) -> Vec<Diagnostic> {
    let cfg = global_rule_config(snap, graph);
    hooks
        .rules
        .iter()
        .filter(|r| matches!(r.target_layer(), PipelineLayer::L1 | PipelineLayer::L2) == l1_l2_only)
        .flat_map(|r| r.evaluate(modules, &cfg))
        .collect()
}

fn eval_lifecycle(
    hooks: &HookBundle<'_>,
    modules: &[ParsedModule],
    graph: &DomainGraph,
    snap: &WorkspaceSnapshot,
) -> Vec<Diagnostic> {
    let Some(lc) = hooks.lifecycle else { return Vec::new() };
    snap.units
        .values()
        .flat_map(|unit| lc.evaluate_domain(&LifecycleEvalInput { unit, modules, graph, snapshot: snap }))
        .collect()
}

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

pub fn run_l1_l2_static(
    hooks: &HookBundle<'_>,
    modules: &[ParsedModule],
    snap: &WorkspaceSnapshot,
) -> Vec<Diagnostic> {
    let empty_graph = DomainGraph { nodes: Vec::new(), edges: Vec::new() };
    eval_rules_batch(hooks, modules, &empty_graph, snap, true)
}

pub fn run_l3_static(
    root: &Path,
    hooks: &HookBundle<'_>,
    modules: &[ParsedModule],
    snap: &WorkspaceSnapshot,
) -> Result<(Vec<Diagnostic>, DomainGraph), PipelineError> {
    let edges = resolve_all_imports(hooks, root, modules);
    let graph = build_domain_graph(snap, &edges);
    let mut diags = eval_rules_batch(hooks, modules, &graph, snap, false);
    diags.extend(eval_lifecycle(hooks, modules, &graph, snap));
    Ok((diags, graph))
}

pub fn run_l1_to_l3_static(
    root: &Path,
    hooks: &HookBundle<'_>,
    modules: &[ParsedModule],
    snap: &WorkspaceSnapshot,
) -> Result<(Vec<Diagnostic>, DomainGraph), PipelineError> {
    let mut diags = run_l1_l2_static(hooks, modules, snap);
    let (l3_diags, graph) = run_l3_static(root, hooks, modules, snap)?;
    diags.extend(l3_diags);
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
    scoped_units: &BTreeSet<UnitId>,
    affected_units: Option<&BTreeSet<UnitId>>,
) -> Result<Vec<Diagnostic>, PipelineError> {
    let langs = language_index(hooks);
    let mut specs: Vec<CompilerSpec> = Vec::new();
    for (uid, unit) in &snap.units {
        if !scoped_units.contains(uid)
            || affected_units.is_some_and(|a| !a.contains(uid))
            || !unit_stage_enabled(snap, unit, 4)
        {
            continue;
        }
        if let Some(lang) = langs.get(&unit.manifest.language) {
            if let Some(spec) = lang.compiler_cmd(unit) {
                specs.push(spec);
            }
            if let Some(spec) = lang.semantic_analyzer_cmd(unit) {
                specs.push(spec);
            }
        }
    }
    let workers = resolve_max_workers(&snap.config.pipeline.l4_l5_max_workers);
    let mut diags = if specs.is_empty() { Vec::new() } else { ports.runner.run_compilers_batch(&specs, workers)? };
    let published = extract_published_contracts(snap);
    for (uid, unit) in &snap.units {
        if !scoped_units.contains(uid)
            || affected_units.is_some_and(|a| !a.contains(uid))
            || !unit_stage_enabled(snap, unit, 4)
        {
            continue;
        }
        if let Some(lang) = langs.get(&unit.manifest.language) {
            let input = SemanticEvalInput {
                unit,
                modules,
                graph,
                compiler_diagnostics: &diags,
                target_phase: unit.manifest.phase.clone(),
                published_contracts: &published,
            };
            diags.extend(lang.evaluate_semantics(&input));
        }
    }
    Ok(diags)
}

fn push_unit_tests(
    langs: &BTreeMap<String, &dyn LanguagePlugin>,
    snap: &WorkspaceSnapshot,
    scoped: &BTreeSet<UnitId>,
    affected: Option<&BTreeSet<UnitId>>,
    specs: &mut Vec<CompilerSpec>,
) -> BTreeSet<kernel_ir::idl::workspace::DomainId> {
    let mut owners = BTreeSet::new();
    for (uid, unit) in &snap.units {
        if !scoped.contains(uid)
            || affected.is_some_and(|a| !a.contains(uid))
            || !unit_stage_enabled(snap, unit, 5)
        {
            continue;
        }
        owners.insert(unit.manifest.id.clone());
        let globs = unit_test_globs(snap, unit);
        if let Some(lang) = langs.get(&unit.manifest.language) {
            specs.extend(lang.unit_test_cmd(unit, &globs));
        }
    }
    owners
}

pub fn run_l5_tests(
    ports: &PipelinePorts<'_>,
    hooks: &HookBundle<'_>,
    snap: &WorkspaceSnapshot,
    scoped_units: &BTreeSet<UnitId>,
    affected_units: Option<&BTreeSet<UnitId>>,
) -> Result<Vec<Diagnostic>, PipelineError> {
    let langs = language_index(hooks);
    let mut specs: Vec<CompilerSpec> = Vec::new();
    let active_owners = push_unit_tests(&langs, snap, scoped_units, affected_units, &mut specs);
    let owner_langs: BTreeMap<_, _> = snap.units.values()
        .map(|u| (&u.manifest.id, u.manifest.language.as_str()))
        .collect();
    for contract in snap.contracts.values() {
        if active_owners.contains(&contract.owner_domain) {
            if let Some(lang_id) = owner_langs.get(&contract.owner_domain) {
                if let Some(lang) = langs.get(*lang_id) {
                    specs.extend(lang.behavioral_test_cmd(contract));
                }
            }
        }
    }
    let workers = resolve_max_workers(&snap.config.pipeline.l4_l5_max_workers);
    if specs.is_empty() { Ok(Vec::new()) } else { Ok(ports.runner.run_tests_batch(&specs, workers)?) }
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
