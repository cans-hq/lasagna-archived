mod core;

use std::collections::BTreeMap;
use std::path::Path;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{
    CompilerSpec, GrammarSource, LanguageGrammar, LanguagePlugin, SemanticEvalInput,
};

pub struct LangRustPlugin;

impl LanguagePlugin for LangRustPlugin {
    fn grammar(&self) -> LanguageGrammar {
        let mut queries_scm = BTreeMap::new();
        queries_scm.insert("rust".into(), include_str!("assets/rust.scm").into());
        LanguageGrammar {
            language_id: "rust".into(),
            grammar_source: GrammarSource::BuiltIn,
            queries_scm,
        }
    }

    fn resolve_imports(&self, _root: &Path, _modules: &[ParsedModule]) -> Vec<ImportEdge> {
        todo!("resolve Cargo.toml ImportEdges")
    }

    fn compiler_cmd(&self, _unit: &UnitState) -> Option<CompilerSpec> {
        todo!("build cargo check spec")
    }

    fn semantic_analyzer_cmd(&self, _unit: &UnitState) -> Option<CompilerSpec> {
        todo!("build cargo clippy spec")
    }

    fn evaluate_semantics(&self, _input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
        todo!("evaluate Rust semantic diagnostics")
    }

    fn behavioral_test_cmd(&self, _contract: &ContractState) -> Option<CompilerSpec> {
        todo!("build cargo contract test spec")
    }

    fn unit_test_cmd(&self, unit: &UnitState, globs: &[String]) -> Option<CompilerSpec> {
        core::delegate::cargo_unit_test_spec(unit, globs)
    }
}
