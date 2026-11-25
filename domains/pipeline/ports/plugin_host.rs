use std::path::Path;

use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::{DomainGraph, ImportEdge, ParsedModule};
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use plugin_abi::idl::hooks::{HookBundle, LanguageGrammar, LifecycleEvalInput, SemanticEvalInput};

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

pub fn eval_rules_batch(
    hooks: &HookBundle<'_>,
    modules: &[ParsedModule],
    graph: &DomainGraph,
    snap: &WorkspaceSnapshot,
    phase: &PhaseId,
) -> Vec<Diagnostic> {
    let cfg = crate::core::stage_plan::phase_rule_config(snap, graph, phase);
    hooks.rules.iter().flat_map(|r| r.evaluate(modules, &cfg)).collect()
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
) -> Vec<Diagnostic> {
    let published = Default::default();
    let mut diags = Vec::new();
    for unit in snap.units.values() {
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
