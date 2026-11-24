use plugin_abi::idl::hooks::CodegenPlugin;
use plugin_codegen_idl::CodegenIdlPlugin;

#[test]
fn codegen_declares_supported_idls() {
    let plugin = CodegenIdlPlugin;
    assert_eq!(plugin.supported_idls(), vec!["proto", "openapi", "jsonschema"]);
}
