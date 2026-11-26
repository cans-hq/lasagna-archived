use std::path::Path;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{
    CompilerSpec, GrammarSource, LanguageGrammar, SemanticEvalInput,
};

use crate::core::{delegate, resolver};
use crate::ports::RustWorkspacePort;

pub fn grammar() -> LanguageGrammar {
    let scm = include_str!("assets/rust.scm");
    let queries_scm = plugin_abi::idl::hooks::split_scm_sections(scm);
    LanguageGrammar { language_id: "rust".into(), grammar_source: GrammarSource::BuiltIn, queries_scm }
}

pub fn resolve_imports(root: &Path, modules: &[ParsedModule], port: &dyn RustWorkspacePort) -> Vec<ImportEdge> {
    let index = port.read_workspace_index(root);
    let Ok(manifests) = port.read_manifests(root) else {
        return Vec::new();
    };
    resolver::resolve_cargo_imports(&manifests, modules, &index)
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
