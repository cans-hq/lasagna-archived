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
    build_domain_graph, extract_published_contracts, filter_unit_diagnostics, global_rule_config,
    resolve_max_workers, unit_scope_specs, unit_stage_enabled, unit_test_globs,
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

fn eval_rules_for_layer(
    hooks: &HookBundle<'_>,
    modules: &[ParsedModule],
    graph: &DomainGraph,
    snap: &WorkspaceSnapshot,
    import_edges: &[ImportEdge],
    target_layer: PipelineLayer,
) -> Vec<Diagnostic> {
    let cfg = global_rule_config(snap, graph, import_edges);
    hooks
        .rules
        .iter()
        .filter(|r| r.target_layer() == target_layer)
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

pub fn run_l1_static(
    hooks: &HookBundle<'_>,
    modules: &[ParsedModule],
    snap: &WorkspaceSnapshot,
) -> Vec<Diagnostic> {
    let empty_graph = DomainGraph { nodes: Vec::new(), edges: Vec::new() };
    eval_rules_for_layer(hooks, modules, &empty_graph, snap, &[], PipelineLayer::L1)
}

pub fn run_l2_static(
    hooks: &HookBundle<'_>,
    modules: &[ParsedModule],
    snap: &WorkspaceSnapshot,
) -> Vec<Diagnostic> {
    let empty_graph = DomainGraph { nodes: Vec::new(), edges: Vec::new() };
    eval_rules_for_layer(hooks, modules, &empty_graph, snap, &[], PipelineLayer::L2)
}

pub fn run_l3_static(
    root: &Path,
    hooks: &HookBundle<'_>,
    modules: &[ParsedModule],
    snap: &WorkspaceSnapshot,
) -> Result<(Vec<Diagnostic>, DomainGraph), PipelineError> {
    let edges = resolve_all_imports(hooks, root, modules);
    let graph = build_domain_graph(snap, &edges);
    let mut diags = eval_rules_for_layer(hooks, modules, &graph, snap, &edges, PipelineLayer::L3);
    diags.extend(eval_lifecycle(hooks, modules, &graph, snap));
    Ok((diags, graph))
}

pub fn run_l1_to_l3_static(
    root: &Path,
    hooks: &HookBundle<'_>,
    modules: &[ParsedModule],
    snap: &WorkspaceSnapshot,
) -> Result<(Vec<Diagnostic>, DomainGraph), PipelineError> {
    let mut diags = run_l1_static(hooks, modules, snap);
    diags.extend(run_l2_static(hooks, modules, snap));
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

fn unit_active_for_stage(
    snap: &WorkspaceSnapshot,
    uid: &UnitId,
    unit: &kernel_ir::idl::workspace::UnitState,
    scoped_units: &BTreeSet<UnitId>,
    affected_units: Option<&BTreeSet<UnitId>>,
    stage: u8,
) -> bool {
    scoped_units.contains(uid)
        && affected_units.is_none_or(|a| a.contains(uid))
        && unit_stage_enabled(snap, unit, stage)
}

fn collect_l4_specs(
    langs: &BTreeMap<String, &dyn LanguagePlugin>,
    snap: &WorkspaceSnapshot,
    scoped_units: &BTreeSet<UnitId>,
    affected_units: Option<&BTreeSet<UnitId>>,
) -> Vec<CompilerSpec> {
    let mut specs = Vec::new();
    for (uid, unit) in &snap.units {
        if !unit_active_for_stage(snap, uid, unit, scoped_units, affected_units, 4) {
            continue;
        }
        let Some(lang) = langs.get(&unit.manifest.language) else { continue };
        specs.extend(lang.compiler_cmd(unit));
        specs.extend(lang.semantic_analyzer_cmd(unit));
    }
    specs
}

fn unit_in_scope(
    uid: &UnitId,
    unit: &kernel_ir::idl::workspace::UnitState,
    snap: &WorkspaceSnapshot,
    scoped: &BTreeSet<UnitId>,
    affected: Option<&BTreeSet<UnitId>>,
    stage: u8,
) -> bool {
    scoped.contains(uid)
        && !affected.is_some_and(|a| !a.contains(uid))
        && unit_stage_enabled(snap, unit, stage)
}

fn collect_compiler_specs(
    langs: &BTreeMap<String, &dyn LanguagePlugin>,
    snap: &WorkspaceSnapshot,
    scoped: &BTreeSet<UnitId>,
    affected: Option<&BTreeSet<UnitId>>,
) -> Vec<CompilerSpec> {
    snap.units
        .iter()
        .filter(|(uid, u)| unit_in_scope(uid, u, snap, scoped, affected, 4))
        .filter_map(|(_, u)| langs.get(&u.manifest.language).map(|l| (u, *l)))
        .flat_map(|(u, l)| l.compiler_cmd(u).into_iter().chain(l.semantic_analyzer_cmd(u)))
        .collect()
}

fn eval_unit_semantics(
    langs: &BTreeMap<String, &dyn LanguagePlugin>,
    snap: &WorkspaceSnapshot,
    modules: &[ParsedModule],
    graph: &DomainGraph,
    compiler_diags: &[Diagnostic],
    scoped: &BTreeSet<UnitId>,
    affected: Option<&BTreeSet<UnitId>>,
) -> Vec<Diagnostic> {
    let published = extract_published_contracts(snap);
    snap.units
        .iter()
        .filter(|(uid, u)| unit_in_scope(uid, u, snap, scoped, affected, 4))
        .filter_map(|(_, u)| langs.get(&u.manifest.language).map(|l| (u, *l)))
        .flat_map(|(unit, lang)| {
            let unit_compiler_diags = filter_unit_diagnostics(compiler_diags, unit);
            let input = SemanticEvalInput {
                unit,
                modules,
                graph,
                compiler_diagnostics: &unit_compiler_diags,
                target_phase: unit.manifest.phase.clone(),
                published_contracts: &published,
            };
            lang.evaluate_semantics(&input)
        })
        .collect()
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
    let specs = collect_l4_specs(&langs, snap, scoped_units, affected_units);
    let workers = resolve_max_workers(&snap.config.pipeline.l4_l5_max_workers);
    let mut compiler_diags = if specs.is_empty() { Vec::new() } else { ports.runner.run_compilers_batch(&specs, workers)? };
    let published = extract_published_contracts(snap);
    let mut semantic_diags = Vec::new();
    for (uid, unit) in &snap.units {
        if !unit_active_for_stage(snap, uid, unit, scoped_units, affected_units, 4) {
            continue;
        }
        let Some(lang) = langs.get(&unit.manifest.language) else { continue };
        let input = SemanticEvalInput {
            unit, modules, graph, compiler_diagnostics: &compiler_diags,
            target_phase: unit.manifest.phase.clone(), published_contracts: &published,
        };
        semantic_diags.extend(lang.evaluate_semantics(&input));
    }
    compiler_diags.extend(semantic_diags);
    Ok(compiler_diags)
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
        if !unit_active_for_stage(snap, uid, unit, scoped, affected, 5) {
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

fn push_contract_tests(
    langs: &BTreeMap<String, &dyn LanguagePlugin>,
    snap: &WorkspaceSnapshot,
    active_owners: &BTreeSet<kernel_ir::idl::workspace::DomainId>,
    specs: &mut Vec<CompilerSpec>,
) {
    let owner_langs: BTreeMap<_, _> = snap.units.values().map(|u| (&u.manifest.id, u.manifest.language.as_str())).collect();
    for contract in snap.contracts.values().filter(|c| active_owners.contains(&c.owner_domain)) {
        let Some(lang) = owner_langs.get(&contract.owner_domain).and_then(|id| langs.get(*id)) else { continue };
        specs.extend(lang.behavioral_test_cmd(contract));
    }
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
    push_contract_tests(&langs, snap, &active_owners, &mut specs);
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
