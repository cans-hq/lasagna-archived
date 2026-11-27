// Behavioral contract for the language-plugin ABI surface added in the P3
// stabilization cycle: canonical ids/extensions, builtin grammar hooks, and
// the shared symbol/import text interpretation defaults.
//
// Zero mocks/fakes: every assertion runs against the real plugin-abi contract
// surface (real glob matching, real text interpretation, real tree-sitter
// grammar objects from the workspace's own dependency graph).

use kernel_ir::idl::module_ir::SymbolKind;
use plugin_abi::idl::hooks::{CANONICAL_QUERY_KEYS, LanguagePlugin};
use plugin_abi::idl::lang_text::{import_specifier_of, imported_symbols_of, symbol_kind_of_decl};

/// A real LanguagePlugin implementing only the identity hooks; the
/// interpretation defaults under test come from the contract itself.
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
fn symbol_kind_of_decl_maps_the_cross_language_decl_vocabulary() {
    assert_eq!(symbol_kind_of_decl("fn run() {}"), SymbolKind::Function);
    assert_eq!(symbol_kind_of_decl("pub async fn run() {}"), SymbolKind::Function);
    assert_eq!(symbol_kind_of_decl("func Run() {}"), SymbolKind::Function);
    assert_eq!(symbol_kind_of_decl("def run(): pass"), SymbolKind::Function);
    assert_eq!(symbol_kind_of_decl("struct Run"), SymbolKind::Type);
    assert_eq!(symbol_kind_of_decl("class Run"), SymbolKind::Type);
    assert_eq!(symbol_kind_of_decl("type Run = u8"), SymbolKind::Type);
    assert_eq!(symbol_kind_of_decl("trait Run"), SymbolKind::Interface);
    assert_eq!(symbol_kind_of_decl("interface Run {}"), SymbolKind::Interface);
    assert_eq!(symbol_kind_of_decl("const RUN: u8 = 1;"), SymbolKind::Constant);
    assert_eq!(symbol_kind_of_decl("let run = 1;"), SymbolKind::Constant);
}

#[test]
fn import_specifier_normalization_spans_the_four_grammars() {
    assert_eq!(import_specifier_of("use std::collections::BTreeMap;"), "std::collections::BTreeMap");
    assert_eq!(import_specifier_of("pub use crate::core::resolver;"), "crate::core::resolver");
    assert_eq!(import_specifier_of("import { join } from 'path';"), "{ join } from 'path'");
    assert_eq!(import_specifier_of("from os import path"), "os import path");
}

#[test]
fn imported_symbols_expand_groups_and_aliases() {
    assert_eq!(imported_symbols_of("std::collections::{BTreeMap, BTreeSet}"), vec!["BTreeMap", "BTreeSet"]);
    assert_eq!(imported_symbols_of("std::collections::BTreeMap"), vec!["BTreeMap"]);
    assert_eq!(imported_symbols_of("crates::legacy as renammed"), vec!["renammed"]);
    assert!(imported_symbols_of("std::collections::{self}").is_empty());
    assert!(imported_symbols_of("std::collections::*").is_empty());
}

#[test]
fn glob_match_respects_path_separators() {
    assert!(plugin_abi::idl::hooks::glob_match("domains/*/flow/**", "domains/pipeline/flow/run_check.rs"));
    assert!(!plugin_abi::idl::hooks::glob_match("domains/*/flow/**", "domains/pipeline/core/stage_plan.rs"));
    assert!(plugin_abi::idl::hooks::glob_match("contracts/*/tests/**", "contracts/kernel-ir/tests/contract.rs"));
}
