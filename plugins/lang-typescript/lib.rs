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

    fn resolve_imports(&self, root: &Path, modules: &[ParsedModule]) -> Vec<ImportEdge> {
        if modules.is_empty() {
            return Vec::new();
        }
        core::resolver::resolve_tsconfig_imports(root, modules)
    }

    fn compiler_cmd(&self, unit: &UnitState) -> Option<CompilerSpec> {
        core::delegate::tsc_spec(unit)
    }

    fn semantic_analyzer_cmd(&self, unit: &UnitState) -> Option<CompilerSpec> {
        core::delegate::tsc_spec(unit)
    }

    fn evaluate_semantics(&self, input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
        if input.modules.is_empty() && input.compiler_diagnostics.is_empty() {
            return Vec::new();
        }
        core::delegate::eval_ts_semantics(input)
    }

    fn behavioral_test_cmd(&self, contract: &ContractState) -> Option<CompilerSpec> {
        core::delegate::vitest_contract_spec(contract)
    }
}
