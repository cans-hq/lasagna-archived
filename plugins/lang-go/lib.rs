mod core;

use std::collections::BTreeMap;
use std::path::Path;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{
    CompilerSpec, GrammarSource, LanguageGrammar, LanguagePlugin, SemanticEvalInput,
};

pub struct LangGoPlugin;

impl LanguagePlugin for LangGoPlugin {
    fn grammar(&self) -> LanguageGrammar {
        let mut queries_scm = BTreeMap::new();
        queries_scm.insert("go".into(), include_str!("assets/go.scm").into());
        LanguageGrammar {
            language_id: "go".into(),
            grammar_source: GrammarSource::BuiltIn,
            queries_scm,
        }
    }

    fn resolve_imports(&self, _root: &Path, _modules: &[ParsedModule]) -> Vec<ImportEdge> {
        todo!("resolve go.mod ImportEdges")
    }

    fn compiler_cmd(&self, _unit: &UnitState) -> Option<CompilerSpec> {
        todo!("build go compiler spec")
    }

    fn semantic_analyzer_cmd(&self, _unit: &UnitState) -> Option<CompilerSpec> {
        todo!("build go analyzer spec")
    }

    fn evaluate_semantics(&self, _input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
        todo!("evaluate Go semantic diagnostics")
    }

    fn behavioral_test_cmd(&self, _contract: &ContractState) -> Option<CompilerSpec> {
        todo!("build go contract test spec")
    }

    fn unit_test_cmd(&self, unit: &UnitState, globs: &[String]) -> Option<CompilerSpec> {
        core::delegate::go_unit_test_spec(unit, globs)
    }
}
