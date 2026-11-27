use std::path::PathBuf;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{CompilerSpec, GrammarSource, LanguageGrammar, SemanticEvalInput};
use plugin_abi::idl::workspace_index::WorkspaceIndex;

use crate::core::{delegate, resolver};
use crate::ports::TsWorkspacePort;

pub fn grammar() -> LanguageGrammar {
    let scm = include_str!("assets/typescript.scm");
    let queries_scm = plugin_abi::idl::hooks::split_scm_sections(scm);
    LanguageGrammar { language_id: "typescript".into(), grammar_source: GrammarSource::BuiltIn, queries_scm }
}

pub fn resolve_imports(
    index: &WorkspaceIndex,
    manifests: &[(PathBuf, String)],
    modules: &[ParsedModule],
) -> Vec<ImportEdge> {
    // The pipeline already walked the workspace once and handed us the
    // pre-indexed metadata; this plugin only filters the manifest list
    // by the names it owns and never touches the filesystem here.
    let names: [&str; 2] = ["tsconfig.json", "package.json"];
    let manifests: Vec<(PathBuf, String)> = manifests
        .iter()
        .filter(|(path, _)| {
            path.file_name().and_then(|n| n.to_str()).is_some_and(|n| names.contains(&n))
        })
        .cloned()
        .collect();
    resolver::resolve_tsconfig_imports(&manifests, modules, index)
}

pub fn compiler_cmd(unit: &UnitState, port: &dyn TsWorkspacePort) -> Option<CompilerSpec> {
    port.has_tsconfig(&unit.root_dir).then(|| delegate::tsc_spec(unit)).flatten()
}

pub fn semantic_analyzer_cmd(unit: &UnitState, port: &dyn TsWorkspacePort) -> Option<CompilerSpec> {
    port.has_tsconfig(&unit.root_dir).then(|| delegate::eslint_spec(unit)).flatten()
}

pub fn evaluate_semantics(input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
    delegate::eval_typescript_semantics(input)
}

pub fn behavioral_test_cmd(contract: &ContractState) -> Option<CompilerSpec> {
    delegate::vitest_contract_spec(contract)
}

pub fn unit_test_cmd(unit: &UnitState, globs: &[String]) -> Option<CompilerSpec> {
    delegate::vitest_unit_test_spec(unit, globs)
}
