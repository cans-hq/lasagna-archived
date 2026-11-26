use std::collections::BTreeMap;
use std::path::Path;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{CompilerSpec, GrammarSource, LanguageGrammar, SemanticEvalInput};

use crate::core::{delegate, resolver};
use crate::ports::TsWorkspacePort;

const CANONICAL_QUERY_KEYS: &[&str] = &[
    "exports", "imports", "stubs", "sql_tables", "tests", "purity",
    "flow_math", "loop_io", "primitives", "slop", "stems",
];

pub fn grammar() -> LanguageGrammar {
    let scm = include_str!("assets/typescript.scm");
    let mut queries_scm = BTreeMap::new();
    for key in CANONICAL_QUERY_KEYS {
        queries_scm.insert((*key).into(), scm.into());
    }
    LanguageGrammar { language_id: "typescript".into(), grammar_source: GrammarSource::BuiltIn, queries_scm }
}

pub fn resolve_imports(root: &Path, modules: &[ParsedModule], port: &dyn TsWorkspacePort) -> Vec<ImportEdge> {
    let Ok(cfgs) = port.read_tsconfigs(root) else {
        return Vec::new();
    };
    resolver::resolve_tsconfig_imports(&cfgs, modules)
}

pub fn compiler_cmd(unit: &UnitState, port: &dyn TsWorkspacePort) -> Option<CompilerSpec> {
    port.has_tsconfig(&unit.root_dir).then(|| delegate::tsc_spec(unit)).flatten()
}

pub fn semantic_analyzer_cmd(unit: &UnitState, port: &dyn TsWorkspacePort) -> Option<CompilerSpec> {
    port.has_tsconfig(&unit.root_dir).then(|| delegate::eslint_spec(unit)).flatten()
}

pub fn evaluate_semantics(input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
    delegate::eval_ts_semantics(input)
}

pub fn behavioral_test_cmd(contract: &ContractState) -> Option<CompilerSpec> {
    delegate::vitest_contract_spec(contract)
}

pub fn unit_test_cmd(unit: &UnitState, globs: &[String]) -> Option<CompilerSpec> {
    delegate::vitest_unit_test_spec(unit, globs)
}
