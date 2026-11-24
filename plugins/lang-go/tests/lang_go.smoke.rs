use plugin_abi::idl::hooks::LanguagePlugin;
use plugin_lang_go::LangGoPlugin;

#[test]
fn go_grammar_loads_embedded_scm() {
    let plugin = LangGoPlugin;
    assert_eq!(plugin.grammar().language_id, "go");
}
