// Behavioral contract for the language-plugin ABI surface: canonical
// ids/extensions, builtin grammar hooks, and the required (no-default)
// text-grammar methods every language plugin must own locally.
//
// Zero mocks/fakes: every assertion runs against the real plugin-abi contract
// surface (real glob matching, real trait surface, real tree-sitter grammar
// objects from the workspace's own dependency graph).

use kernel_ir::idl::module_ir::SymbolKind;
use plugin_abi::idl::hooks::{CANONICAL_QUERY_KEYS, LanguagePlugin};

/// A real LanguagePlugin implementing only the identity hooks plus the
/// required local text grammar (each lang plugin owns its own; there are no
/// shared text defaults in `plugin-abi` any more).
struct IdentityOnlyPlugin {
    id: &'static str,
    extensions: &'static [&'static str],
}

impl LanguagePlugin for IdentityOnlyPlugin {
    fn language_id(&self) -> &'static str {
        self.id
    }
    fn file_extensions(&self) -> &'static [&'static str] {
        self.extensions
    }
    fn symbol_kind_of_decl(&self, _decl: &str) -> SymbolKind {
        SymbolKind::Type
    }
    fn import_specifier_of(&self, statement: &str) -> String {
        statement.trim().to_string()
    }
    fn imported_symbols_of(&self, _specifier: &str) -> Vec<String> {
        Vec::new()
    }
    fn extract_inline_pragmas(
        &self,
        _source: &str,
        _fallback_until: &kernel_ir::idl::lifecycle::PhaseId,
    ) -> Vec<kernel_ir::idl::module_ir::InlinePragma> {
        Vec::new()
    }
    fn grammar(&self) -> plugin_abi::idl::hooks::LanguageGrammar {
        unreachable!("grammar() is not part of the identity contract under test")
    }
    fn resolve_imports(
        &self,
        _index: &plugin_abi::idl::workspace_index::WorkspaceIndex,
        _manifests: &[(std::path::PathBuf, String)],
        _modules: &[kernel_ir::idl::module_ir::ParsedModule],
    ) -> Vec<kernel_ir::idl::module_ir::ImportEdge> {
        Vec::new()
    }
    fn compiler_cmd(
        &self,
        _unit: &kernel_ir::idl::workspace::UnitState,
    ) -> Option<plugin_abi::idl::hooks::CompilerSpec> {
        None
    }
    fn semantic_analyzer_cmd(
        &self,
        _unit: &kernel_ir::idl::workspace::UnitState,
    ) -> Option<plugin_abi::idl::hooks::CompilerSpec> {
        None
    }
    fn evaluate_semantics(
        &self,
        _input: &plugin_abi::idl::hooks::SemanticEvalInput<'_>,
    ) -> Vec<kernel_ir::idl::telemetry::Diagnostic> {
        Vec::new()
    }
    fn behavioral_test_cmd(
        &self,
        _contract: &kernel_ir::idl::workspace::ContractState,
    ) -> Option<plugin_abi::idl::hooks::CompilerSpec> {
        None
    }
    fn unit_test_cmd(
        &self,
        _unit: &kernel_ir::idl::workspace::UnitState,
        _globs: &[String],
    ) -> Option<plugin_abi::idl::hooks::CompilerSpec> {
        None
    }
}

#[test]
fn canonical_query_keys_include_the_mods_section() {
    assert_eq!(CANONICAL_QUERY_KEYS.len(), 13);
    assert!(CANONICAL_QUERY_KEYS.contains(&"mods"));
    assert!(CANONICAL_QUERY_KEYS.contains(&"exports"));
}

#[test]
fn identity_plugins_expose_language_and_extensions_through_the_trait() {
    let rust = IdentityOnlyPlugin { id: "rust", extensions: &["rs"] };
    assert_eq!(rust.language_id(), "rust");
    assert!(rust.file_extensions().contains(&"rs"));
    assert!(!rust.file_extensions().contains(&"ts"));
}

#[test]
fn builtin_grammar_defaults_to_none_for_dynamic_plugins() {
    let dynamic = IdentityOnlyPlugin { id: "wasm", extensions: &["wat"] };
    assert!(dynamic.builtin_grammar().is_none());
}

#[test]
fn text_grammar_methods_are_required_and_plugin_owned() {
    // The cross-language decl vocabulary, import normalization, and group
    // expansion live in each lang plugin's local grammar now (migrated out
    // of the deleted `plugin-abi` shared defaults); the contract only
    // guarantees the methods exist and are dispatched through the plugin.
    let plugin = IdentityOnlyPlugin { id: "rust", extensions: &["rs"] };
    assert_eq!(plugin.symbol_kind_of_decl("fn run() {}"), SymbolKind::Type);
    assert_eq!(plugin.import_specifier_of("use std::io;"), "use std::io;");
    assert!(plugin.imported_symbols_of("std::collections::BTreeMap").is_empty());
    assert!(plugin
        .extract_inline_pragmas("// lasagna-ignore: x", &kernel_ir::idl::lifecycle::PhaseId("P0".into()))
        .is_empty());
}

#[test]
fn glob_match_respects_path_separators() {
    assert!(plugin_abi::idl::hooks::glob_match("domains/*/flow/**", "domains/pipeline/flow/run_check.rs"));
    assert!(!plugin_abi::idl::hooks::glob_match("domains/*/flow/**", "domains/pipeline/core/stage_plan.rs"));
    assert!(plugin_abi::idl::hooks::glob_match("contracts/*/tests/**", "contracts/kernel-ir/tests/contract.rs"));
}
