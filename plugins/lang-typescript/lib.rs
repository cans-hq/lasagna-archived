mod core;

use std::collections::BTreeMap;
use std::path::Path;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{
    CompilerSpec, GrammarSource, LanguageGrammar, LanguagePlugin, SemanticEvalInput,
};

pub struct LangTypeScriptPlugin;

impl LanguagePlugin for LangTypeScriptPlugin {
    fn grammar(&self) -> LanguageGrammar {
        let mut queries_scm = BTreeMap::new();
        queries_scm.insert("typescript".into(), include_str!("assets/typescript.scm").into());
        LanguageGrammar {
            language_id: "typescript".into(),
            grammar_source: GrammarSource::BuiltIn,
            queries_scm,
        }
    }

    fn resolve_imports(&self, _root: &Path, _modules: &[ParsedModule]) -> Vec<ImportEdge> {
        todo!("resolve tsconfig ImportEdges")
    }

    fn compiler_cmd(&self, _unit: &UnitState) -> Option<CompilerSpec> {
        todo!("build tsc compiler spec")
    }

    fn semantic_analyzer_cmd(&self, _unit: &UnitState) -> Option<CompilerSpec> {
        todo!("build tsc analyzer spec")
    }

    fn evaluate_semantics(&self, _input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
        todo!("evaluate TypeScript semantic diagnostics")
    }

    fn behavioral_test_cmd(&self, _contract: &ContractState) -> Option<CompilerSpec> {
        todo!("build vitest contract test spec")
    }

    fn unit_test_cmd(&self, unit: &UnitState, globs: &[String]) -> Option<CompilerSpec> {
        core::delegate::vitest_unit_test_spec(unit, globs)
    }
}
