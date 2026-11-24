use plugin_abi::idl::hooks::LanguagePlugin;
use plugin_lang_rust::LangRustPlugin;

#[test]
fn rust_grammar_loads_embedded_scm() {
    let plugin = LangRustPlugin;
    let grammar = plugin.grammar();
    assert_eq!(grammar.language_id, "rust");
    assert!(grammar.queries_scm.contains_key("rust"));
}
