#[path = "lang-typescript.flow.rs"]
mod flow;
#[path = "lang-typescript.ports.rs"]
mod ports;
mod core;
mod adapters;

use std::path::PathBuf;

use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::{ImportEdge, InlinePragma, ParsedModule, SymbolKind};
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar, LanguagePlugin, SemanticEvalInput};
use plugin_abi::idl::workspace_index::WorkspaceIndex;

pub struct LangTypeScriptPlugin;


/// Canonical language identity exposed through the plugin ABI.
const LANG_ID_TYPESCRIPT: &str = "typescript";
/// File extensions owned by this language plugin.
const FILE_EXTS_TYPESCRIPT: [&str; 2] = ["ts", "tsx"];
impl LanguagePlugin for LangTypeScriptPlugin {
    fn language_id(&self) -> &'static str { LANG_ID_TYPESCRIPT }
    fn file_extensions(&self) -> &'static [&'static str] { &FILE_EXTS_TYPESCRIPT }
    fn builtin_grammar(&self) -> Option<tree_sitter::Language> {
        Some(tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into())
    }
    // Language-specific text hooks (codegendrop: migrated out of
    // plugin-abi's generic lang_text defaults — each lang-* plugin owns
    // its own decl/import grammar locally).
    fn symbol_kind_of_decl(&self, decl: &str) -> SymbolKind {
        core::source_text::symbol_kind_of_decl(decl)
    }
    fn import_specifier_of(&self, statement: &str) -> String {
        core::source_text::import_specifier_of(statement)
    }
    fn imported_symbols_of(&self, specifier: &str) -> Vec<String> {
        core::source_text::imported_symbols_of(specifier)
    }
    /// Inline pragma extraction (codegendrop shared ABI): this plugin owns
    /// its language's comment syntax; malformed pragmas surface as
    /// `pipeline/invalid-pragma` entries under the fallback horizon.
    fn extract_inline_pragmas(
        &self,
        source: &str,
        fallback_until: &PhaseId,
    ) -> Vec<InlinePragma> {
        core::source_text::extract_inline_pragmas(source, fallback_until)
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
        flow::compiler_cmd(unit, &adapters::fs_tsconfig::FsTsconfigAdapter)
    }
    fn semantic_analyzer_cmd(&self, unit: &UnitState) -> Option<CompilerSpec> {
        flow::semantic_analyzer_cmd(unit, &adapters::fs_tsconfig::FsTsconfigAdapter)
    }
    fn evaluate_semantics(&self, input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
        flow::evaluate_semantics(input)
    }
    fn package_manifest_names(&self) -> &'static [&'static str] {
        &["package.json"]
    }
    fn behavioral_test_cmd(&self, contract: &ContractState) -> Option<CompilerSpec> {
        flow::behavioral_test_cmd(contract)
    }
    fn unit_test_cmd(&self, unit: &UnitState, globs: &[String]) -> Option<CompilerSpec> {
        flow::unit_test_cmd(unit, globs)
    }
}


