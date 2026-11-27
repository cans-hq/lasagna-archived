#[path = "lang-python.flow.rs"]
mod flow;
#[path = "lang-python.ports.rs"]
mod ports;
mod core;
mod adapters;

use std::path::PathBuf;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar, LanguagePlugin, SemanticEvalInput};
use plugin_abi::idl::workspace_index::WorkspaceIndex;

pub struct LangPythonPlugin;


/// Canonical language identity exposed through the plugin ABI.
const LANG_ID_PYTHON: &str = "python";
/// File extensions owned by this language plugin.
const FILE_EXTS_PYTHON: [&str; 1] = ["py"];
impl LanguagePlugin for LangPythonPlugin {
    fn language_id(&self) -> &'static str { LANG_ID_PYTHON }
    fn file_extensions(&self) -> &'static [&'static str] { &FILE_EXTS_PYTHON }
    fn builtin_grammar(&self) -> Option<tree_sitter::Language> {
        Some(tree_sitter_python::LANGUAGE.into())
    }
    fn grammar(&self) -> LanguageGrammar { flow::grammar() }
    fn resolve_imports(
        &self,
        index: &WorkspaceIndex,
        manifests: &[(PathBuf, String)],
        modules: &[ParsedModule],
    ) -> Vec<ImportEdge> {
        flow::resolve_imports(index, manifests, modules)
    }
    fn compiler_cmd(&self, unit: &UnitState) -> Option<CompilerSpec> {
        flow::compiler_cmd(unit, &adapters::fs_pyproject::FsPyprojectAdapter)
    }
    fn semantic_analyzer_cmd(&self, unit: &UnitState) -> Option<CompilerSpec> {
        flow::semantic_analyzer_cmd(unit, &adapters::fs_pyproject::FsPyprojectAdapter)
    }
    fn evaluate_semantics(&self, input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
        flow::evaluate_semantics(input)
    }
    fn package_manifest_names(&self) -> &'static [&'static str] {
        &["pyproject.toml"]
    }
    fn behavioral_test_cmd(&self, contract: &ContractState) -> Option<CompilerSpec> {
        flow::behavioral_test_cmd(contract)
    }
    fn unit_test_cmd(&self, unit: &UnitState, globs: &[String]) -> Option<CompilerSpec> {
        flow::unit_test_cmd(unit, globs)
    }
}
