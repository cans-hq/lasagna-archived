use plugin_abi::idl::hooks::LanguagePlugin;
use plugin_lang_typescript::LangTypeScriptPlugin;

#[test]
fn ts_grammar_loads_embedded_scm() {
    let plugin = LangTypeScriptPlugin;
    assert_eq!(plugin.grammar().language_id, "typescript");
}
