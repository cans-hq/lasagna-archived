use plugin_abi::idl::hooks::LifecyclePlugin;
use plugin_lifecycle_sdd::LifecycleSddPlugin;
use serde_json::Value;

#[test]
fn sdd_5_schema_exposes_five_phases() {
    let plugin = LifecycleSddPlugin;
    let schema = plugin.describe(&Value::Null).expect("schema ok");
    assert_eq!(schema.phases.len(), 5);
    assert_eq!(schema.initial_phase.0, "P0");
}
