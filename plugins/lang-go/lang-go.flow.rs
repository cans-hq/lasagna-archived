use std::path::Path;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{CompilerSpec, GrammarSource, LanguageGrammar, SemanticEvalInput};

use crate::core::{delegate, resolver};
use crate::ports::GoWorkspacePort;

pub fn grammar() -> LanguageGrammar {
    let scm = include_str!("assets/go.scm");
    let queries_scm = plugin_abi::idl::hooks::split_scm_sections(scm);
    LanguageGrammar { language_id: "go".into(), grammar_source: GrammarSource::BuiltIn, queries_scm }
}

pub fn resolve_imports(root: &Path, modules: &[ParsedModule], port: &dyn GoWorkspacePort) -> Vec<ImportEdge> {
    let index = port.read_workspace_index(root);
    let Ok(mods) = port.read_gomods(root) else {
        return Vec::new();
    };
    resolver::resolve_gomod_imports(&mods, modules, &index)
}

pub fn compiler_cmd(unit: &UnitState, port: &dyn GoWorkspacePort) -> Option<CompilerSpec> {
    port.has_gomod(&unit.root_dir).then(|| delegate::go_vet_spec(unit)).flatten()
}

pub fn semantic_analyzer_cmd(unit: &UnitState, port: &dyn GoWorkspacePort) -> Option<CompilerSpec> {
    port.has_gomod(&unit.root_dir).then(|| delegate::golangci_lint_spec(unit)).flatten()
}

pub fn evaluate_semantics(input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
    delegate::eval_go_semantics(input)
}

pub fn behavioral_test_cmd(contract: &ContractState) -> Option<CompilerSpec> {
    delegate::go_test_contract_spec(contract)
}

pub fn unit_test_cmd(unit: &UnitState, globs: &[String]) -> Option<CompilerSpec> {
    delegate::go_unit_test_spec(unit, globs)
}
