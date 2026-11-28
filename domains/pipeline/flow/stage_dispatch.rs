use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use kernel_ir::idl::module_ir::{DomainGraph, ImportEdge, ModuleCacheHook, ParsedModule};
use kernel_ir::idl::telemetry::{Diagnostic, LayerStatus, PipelineLayer, Severity};
use kernel_ir::idl::workspace::{UnitId, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{
    CompilerSpec, HookBundle, LanguageGrammar, LanguagePlugin, LifecycleEvalInput,
    RuleEvalInput, ScopeVerifyHook, SemanticEvalInput,
};

use crate::core::stage_plan::{
    build_domain_graph, extract_published_contracts, resolve_max_workers, unit_of_path,
    unit_scope_specs, unit_stage_enabled, unit_test_globs,
};
use crate::flow::run_check::{PipelineError, PipelinePorts};

pub fn collect_grammars(hooks: &HookBundle<'_>) -> Vec<LanguageGrammar> {
    hooks.languages.iter().map(|l| l.grammar()).collect()
}
/// Flow re-export of the core unit-scope spec builder (apps may not reach
/// into `core/` directly; only `flow` and `adapters` are public).
pub fn unit_specs_of(snap: &WorkspaceSnapshot) -> Vec<kernel_ir::idl::telemetry::UnitScopeSpec> {
    unit_scope_specs(snap)
}

fn language_index<'a>(hooks: &'a HookBundle<'a>) -> BTreeMap<String, &'a dyn LanguagePlugin> {
    hooks.languages.iter().map(|l| (l.language_id().to_string(), *l)).collect()
}

use crate::adapters::manifest_walk::workspace_index_for;

fn resolve_all_imports(
    hooks: &HookBundle<'_>,
    root: &Path,
    modules: &[ParsedModule],
    snap: &WorkspaceSnapshot,
) -> Vec<ImportEdge> {
    let (index, manifests) = workspace_index_for(root, snap);
    hooks
        .languages
        .iter()
        .flat_map(|l| l.resolve_imports(&index, &manifests, modules))
        .collect()
}

fn eval_rules_for_layer(
    hooks: &HookBundle<'_>,
    modules: &[ParsedModule],
    graph: &DomainGraph,
    snap: &WorkspaceSnapshot,
    import_edges: &[ImportEdge],
    target_layer: PipelineLayer,
) -> Vec<Diagnostic> {
    // Typed rule input (codegendrop shared ABI): the snapshot, graph, and
    // import edges are passed directly — no JSON config serialization.
    let input = RuleEvalInput { snapshot: snap, graph, import_edges };
    hooks
        .rules
        .iter()
        .filter(|r| r.target_layer() == target_layer)
        .flat_map(|r| r.evaluate(modules, &input))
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
        .filter(|unit| unit_stage_enabled(snap, unit, 3))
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

/// Modules of units whose effective PhaseSpec enables `stage`, matching
/// `run_l3_static`'s per-stage gating (a P1 unit with ci_plan.stages
/// `[0]` must not be evaluated by the L2 token rule pass).
fn unit_modules_enabled_for_stage(
    snap: &WorkspaceSnapshot,
    modules: &[ParsedModule],
    stage: u8,
) -> Vec<ParsedModule> {
    modules
        .iter()
        .filter(|module| match unit_of_path(snap, &module.path) {
            Some((_, unit)) => unit_stage_enabled(snap, unit, stage),
            None => true,
        })
        .cloned()
        .collect()
}

pub fn run_l1_static(
    hooks: &HookBundle<'_>,
    modules: &[ParsedModule],
    snap: &WorkspaceSnapshot,
) -> Vec<Diagnostic> {
    let active = unit_modules_enabled_for_stage(snap, modules, 1);
    let empty_graph = DomainGraph { nodes: Vec::new(), edges: Vec::new() };
    eval_rules_for_layer(hooks, &active, &empty_graph, snap, &[], PipelineLayer::L1)
}

pub fn run_l2_static(
    hooks: &HookBundle<'_>,
    modules: &[ParsedModule],
    snap: &WorkspaceSnapshot,
) -> Vec<Diagnostic> {
    let active = unit_modules_enabled_for_stage(snap, modules, 2);
    let empty_graph = DomainGraph { nodes: Vec::new(), edges: Vec::new() };
    eval_rules_for_layer(hooks, &active, &empty_graph, snap, &[], PipelineLayer::L2)
}

fn unit_modules_enabled_for_l3(snap: &WorkspaceSnapshot, modules: &[ParsedModule]) -> Vec<ParsedModule> {
    modules
        .iter()
        .filter(|module| match unit_of_path(snap, &module.path) {
            Some((_, unit)) => unit_stage_enabled(snap, unit, 3),
            None => true,
        })
        .cloned()
        .collect()
}

pub fn run_l3_static(
    root: &Path,
    hooks: &HookBundle<'_>,
    modules: &[ParsedModule],
    snap: &WorkspaceSnapshot,
) -> Result<(Vec<Diagnostic>, DomainGraph), PipelineError> {
    let active = unit_modules_enabled_for_l3(snap, modules);
    let edges = resolve_all_imports(hooks, root, &active, snap);
    let graph = build_domain_graph(snap, &edges);
    let mut diags = eval_rules_for_layer(hooks, &active, &graph, snap, &edges, PipelineLayer::L3);
    diags.extend(eval_lifecycle(hooks, &active, &graph, snap));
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
    baseline_digest: Option<[u8; 32]>,
) -> Result<(Vec<ParsedModule>, Option<f64>), PipelineError> {
    let langs: Vec<&dyn LanguagePlugin> = hooks.languages.iter().copied().collect();
    match ports.cst_pool {
        Some(pool) => Ok(pool.parse_with_grammars(snap, &collect_grammars(hooks), &langs, cache, baseline_digest)?),
        None => {
            let langs: Vec<&dyn LanguagePlugin> = hooks.languages.iter().copied().collect();
            Ok((ports.reader.collect_modules(snap, &langs)?, None))
        }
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




fn read_package_manifests(
    root: &Path,
    lang: &dyn LanguagePlugin,
    unit: &kernel_ir::idl::workspace::UnitState,
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for name in lang.package_manifest_names() {
        let path = root.join(&unit.root_dir).join(name);
        if let Ok(text) = std::fs::read_to_string(&path) {
            out.push((name.to_string(), text));
        }
    }
    out
}

pub fn run_l4_compiler(
    root: &Path,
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
    let workers = resolve_max_workers(&snap.config.pipeline.l4_l5_max_workers)
        .map_err(PipelineError::SnapshotFault)?;
    let mut compiler_diags = if specs.is_empty() { Vec::new() } else { ports.runner.run_compilers_batch(&specs, workers)? };
    let published = extract_published_contracts(snap);
    let mut semantic_diags = Vec::new();
    for (uid, unit) in &snap.units {
        if !unit_active_for_stage(snap, uid, unit, scoped_units, affected_units, 4) {
            continue;
        }
        let Some(lang) = langs.get(&unit.manifest.language) else { continue };
        let package_manifests = read_package_manifests(root, *lang, unit);
        let input = SemanticEvalInput {
            unit, modules, graph, compiler_diagnostics: &compiler_diags,
            target_phase: unit.manifest.phase.clone(),
            lifecycle_schema: &snap.lifecycle_schema,
            published_contracts: &published,
            package_manifests: &package_manifests,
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
    let workers = resolve_max_workers(&snap.config.pipeline.l4_l5_max_workers)
        .map_err(PipelineError::SnapshotFault)?;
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
