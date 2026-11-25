use std::collections::BTreeSet;
use std::path::Path;

use kernel_ir::idl::module_ir::{DomainGraph, ImportEdge, ParsedModule};
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer};
use kernel_ir::idl::workspace::{UnitId, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{HookBundle, LanguageGrammar, LifecycleEvalInput, SemanticEvalInput};
use crate::core::stage_plan::{extract_published_contracts, global_rule_config, unit_stage_enabled};

pub fn collect_grammars(hooks: &HookBundle<'_>) -> Vec<LanguageGrammar> {
    hooks.languages.iter().map(|l| l.grammar()).collect()
}

pub fn resolve_all_imports(
    hooks: &HookBundle<'_>,
    root: &Path,
    modules: &[ParsedModule],
) -> Vec<ImportEdge> {
    hooks
        .languages
        .iter()
        .flat_map(|l| l.resolve_imports(root, modules))
        .collect()
}

fn is_l1_l2(layer: PipelineLayer) -> bool {
    matches!(layer, PipelineLayer::L1 | PipelineLayer::L2)
}

pub fn eval_rules_batch(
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
        .filter(|r| is_l1_l2(r.target_layer()) == l1_l2_only)
        .flat_map(|r| r.evaluate(modules, &cfg))
        .collect()
}

pub fn eval_lifecycle(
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

pub fn eval_semantics_all(
    hooks: &HookBundle<'_>,
    modules: &[ParsedModule],
    graph: &DomainGraph,
    compiler_diags: &[Diagnostic],
    snap: &WorkspaceSnapshot,
    affected_units: Option<&BTreeSet<UnitId>>,
) -> Vec<Diagnostic> {
    let published = extract_published_contracts(snap);
    let mut diags = Vec::new();
    for (uid, unit) in &snap.units {
        if affected_units.is_some_and(|a| !a.contains(uid)) || !unit_stage_enabled(snap, unit, 4) {
            continue;
        }
        let input = SemanticEvalInput {
            unit,
            modules,
            graph,
            compiler_diagnostics: compiler_diags,
            target_phase: unit.manifest.phase.clone(),
            published_contracts: &published,
        };
        for lang in hooks.languages {
            diags.extend(lang.evaluate_semantics(&input));
        }
    }
    diags
}
