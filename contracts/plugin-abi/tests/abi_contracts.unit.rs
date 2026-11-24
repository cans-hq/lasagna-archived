use std::path::PathBuf;

use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::workspace::PluginHookKind;
use plugin_abi::idl::hooks::CommandSpec;
use plugin_abi::idl::wire::{JsonRpcRequest, PluginManifest};
use serde_json::json;

#[test]
fn wire_manifest_and_jsonrpc_roundtrip() {
    let manifest = PluginManifest {
        id: "rule-sql-lint".to_string(),
        abi_version: "1.0.0".to_string(),
        hooks: vec![PluginHookKind::RulePlugin],
        commands: vec![CommandSpec {
            name: "sql-lint".to_string(),
            about: "Lint SQL sinks".to_string(),
            plugin_id: "rule-sql-lint".to_string(),
            supports_report: false,
            supports_scope: false,
        }],
        requested_caps: CapabilitySpec {
            fs_read: vec!["domains/**/adapters/**".to_string()],
            fs_write: vec![],
            exec: vec![],
            net: false,
        },
    };

    let encoded = serde_json::to_string(&manifest).unwrap();
    let decoded: PluginManifest = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded.id, "rule-sql-lint");
    assert_eq!(decoded.hooks, vec![PluginHookKind::RulePlugin]);

    let req = JsonRpcRequest {
        jsonrpc: "2.0".to_string(),
        id: json!(1),
        method: "rule/evaluate".to_string(),
        params: json!({ "root": PathBuf::from(".") }),
    };
    let roundtrip: JsonRpcRequest =
        serde_json::from_str(&serde_json::to_string(&req).unwrap()).unwrap();
    assert_eq!(roundtrip.method, "rule/evaluate");
}
