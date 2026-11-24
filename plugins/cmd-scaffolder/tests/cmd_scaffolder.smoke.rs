use plugin_abi::idl::hooks::CommandPlugin;
use plugin_cmd_scaffolder::CmdScaffolderPlugin;

#[test]
fn command_spec_identifies_scaffolder() {
    let plugin = CmdScaffolderPlugin;
    let spec = plugin.spec();
    assert_eq!(spec.plugin_id, "cmd-scaffolder");
    assert!(spec.supports_report);
}
