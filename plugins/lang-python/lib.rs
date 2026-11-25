mod core;

use std::collections::BTreeMap;
use std::path::Path;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{
    CompilerSpec, GrammarSource, LanguageGrammar, LanguagePlugin, SemanticEvalInput,
};

pub struct LangPythonPlugin;

impl LanguagePlugin for LangPythonPlugin {
    fn grammar(&self) -> LanguageGrammar {
        let mut queries_scm = BTreeMap::new();
        queries_scm.insert("python".into(), include_str!("assets/python.scm").into());
        LanguageGrammar {
            language_id: "python".into(),
            grammar_source: GrammarSource::BuiltIn,
            queries_scm,
        }
    }

    fn resolve_imports(&self, _root: &Path, _modules: &[ParsedModule]) -> Vec<ImportEdge> {
        todo!("resolve pyproject ImportEdges")
    }

    fn compiler_cmd(&self, _unit: &UnitState) -> Option<CompilerSpec> {
        todo!("build python compiler spec")
    }

    fn semantic_analyzer_cmd(&self, _unit: &UnitState) -> Option<CompilerSpec> {
        todo!("build python analyzer spec")
    }

    fn evaluate_semantics(&self, _input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
        todo!("evaluate Python semantic diagnostics")
    }

    fn behavioral_test_cmd(&self, _contract: &ContractState) -> Option<CompilerSpec> {
        todo!("build pytest contract test spec")
    }

    fn unit_test_cmd(&self, unit: &UnitState, globs: &[String]) -> Option<CompilerSpec> {
        core::delegate::pytest_unit_test_spec(unit, globs)
    }
}
