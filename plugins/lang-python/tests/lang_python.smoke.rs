use plugin_abi::idl::hooks::LanguagePlugin;
use plugin_lang_python::LangPythonPlugin;

#[test]
fn python_grammar_loads_embedded_scm() {
    let plugin = LangPythonPlugin;
    assert_eq!(plugin.grammar().language_id, "python");
}
