#[path = "lang-python.flow.rs"]
mod flow;
#[path = "lang-python.ports.rs"]
mod ports;
mod core;
pub mod adapters;

use std::path::Path;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar, LanguagePlugin, SemanticEvalInput};

pub struct LangPythonPlugin;

impl LanguagePlugin for LangPythonPlugin {
    fn grammar(&self) -> LanguageGrammar { flow::grammar() }
    fn resolve_imports(&self, root: &Path, modules: &[ParsedModule]) -> Vec<ImportEdge> {
        flow::resolve_imports(root, modules, &adapters::fs_pyproject::FsPyprojectAdapter)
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
