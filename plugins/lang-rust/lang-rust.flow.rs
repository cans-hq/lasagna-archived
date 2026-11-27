use std::path::PathBuf;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{
    CompilerSpec, GrammarSource, LanguageGrammar, SemanticEvalInput,
};
use plugin_abi::idl::workspace_index::WorkspaceIndex;

use crate::core::{delegate, resolver};
use crate::ports::RustWorkspacePort;

pub fn grammar() -> LanguageGrammar {
    let scm = include_str!("assets/rust.scm");
    let queries_scm = plugin_abi::idl::hooks::split_scm_sections(scm);
    LanguageGrammar { language_id: "rust".into(), grammar_source: GrammarSource::BuiltIn, queries_scm }
}

pub fn resolve_imports(
    index: &WorkspaceIndex,
    manifests: &[(PathBuf, String)],
    modules: &[ParsedModule],
) -> Vec<ImportEdge> {
    // The pipeline already walked the workspace once and handed us the
    // pre-indexed metadata; this plugin only filters the manifest list
    // by the names it owns and never touches the filesystem here.
    let names: [&str; 1] = ["Cargo.toml"];
    let manifests: Vec<(PathBuf, String)> = manifests
        .iter()
        .filter(|(path, _)| {
            path.file_name().and_then(|n| n.to_str()).is_some_and(|n| names.contains(&n))
        })
        .cloned()
        .collect();
    resolver::resolve_cargo_imports(&manifests, modules, index)
}

pub fn compiler_cmd(unit: &UnitState, port: &dyn RustWorkspacePort) -> Option<CompilerSpec> {
    let pkg = port.resolve_package_name(&unit.root_dir)?;
    delegate::cargo_check_spec(unit, &pkg)
}

pub fn semantic_analyzer_cmd(unit: &UnitState, port: &dyn RustWorkspacePort) -> Option<CompilerSpec> {
    let pkg = port.resolve_package_name(&unit.root_dir)?;
    delegate::cargo_clippy_spec(unit, &pkg)
}

pub fn evaluate_semantics(input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
    delegate::eval_rust_semantics(input)
}

pub fn behavioral_test_cmd(contract: &ContractState) -> Option<CompilerSpec> {
    delegate::cargo_contract_test_spec(contract)
}

pub fn unit_test_cmd(unit: &UnitState, globs: &[String]) -> Option<CompilerSpec> {
    delegate::cargo_unit_test_spec(unit, globs)
}
