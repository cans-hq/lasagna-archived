use plugin_abi::idl::hooks::RulePlugin;
use plugin_rule_topology::RuleTopologyPlugin;
use serde_json::Value;

#[test]
fn empty_batch_returns_no_diagnostics() {
    let plugin = RuleTopologyPlugin;
    assert!(plugin.evaluate(&[], &Value::Null).is_empty());
}
