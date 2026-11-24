use std::path::PathBuf;

use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::telemetry::TelemetrySink;
use kernel_ir::idl::workspace::PluginHookKind;
use plugin_abi::idl::hooks::{
    CodegenPlugin, CommandPlugin, CommandSpec, ContextPlugin, LanguagePlugin, LifecyclePlugin,
    ReportSink, RulePlugin, SyncPlugin,
};
use plugin_abi::idl::wire::{JsonRpcRequest, JsonRpcResponse, PluginManifest};
use serde_json::json;

fn assert_send_sync<T: ?Sized + Send + Sync>() {}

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

#[test]
fn plugin_traits_are_object_safe_and_send_sync() {
    assert_send_sync::<dyn LanguagePlugin>();
    assert_send_sync::<dyn RulePlugin>();
    assert_send_sync::<dyn LifecyclePlugin>();
    assert_send_sync::<dyn ContextPlugin>();
    assert_send_sync::<dyn SyncPlugin>();
    assert_send_sync::<dyn CodegenPlugin>();
    assert_send_sync::<dyn CommandPlugin>();
    assert_send_sync::<dyn ReportSink>();
    assert_send_sync::<dyn TelemetrySink>();
}

#[test]
fn handshake_covers_all_seven_hook_kinds() {
    let all_hooks = vec![
        PluginHookKind::LanguagePlugin,
        PluginHookKind::RulePlugin,
        PluginHookKind::LifecyclePlugin,
        PluginHookKind::ContextPlugin,
        PluginHookKind::SyncPlugin,
        PluginHookKind::CodegenPlugin,
        PluginHookKind::CommandPlugin,
    ];
    let manifest = PluginManifest {
        id: "plugin-everything".to_string(),
        abi_version: "1.0.0".to_string(),
        hooks: all_hooks.clone(),
        commands: vec![],
        requested_caps: CapabilitySpec {
            fs_read: vec![],
            fs_write: vec![],
            exec: vec![],
            net: true,
        },
    };
    let encoded = serde_json::to_string(&manifest).unwrap();
    let decoded: PluginManifest = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded.hooks, all_hooks);
}

#[test]
fn jsonrpc_request_response_roundtrips() {
    let req = JsonRpcRequest {
        jsonrpc: "2.0".to_string(),
        id: json!("req-42"),
        method: "cmd/exec".to_string(),
        params: json!({ "command": "sql-lint", "args": ["--strict"] }),
    };
    let req_rt: JsonRpcRequest =
        serde_json::from_str(&serde_json::to_string(&req).unwrap()).unwrap();
    assert_eq!(req_rt.id, json!("req-42"));
    assert_eq!(req_rt.method, "cmd/exec");

    let resp = JsonRpcResponse {
        jsonrpc: "2.0".to_string(),
        id: json!(7),
        result: Some(json!({ "exit_code": 0 })),
        error: None,
    };
    let resp_rt: JsonRpcResponse =
        serde_json::from_str(&serde_json::to_string(&resp).unwrap()).unwrap();
    assert_eq!(resp_rt.result, Some(json!({ "exit_code": 0 })));
    assert!(resp_rt.error.is_none());

    let err_resp = JsonRpcResponse {
        jsonrpc: "2.0".to_string(),
        id: json!(8),
        result: None,
        error: Some(plugin_abi::idl::wire::JsonRpcError {
            code: -32601,
            message: "method not found".to_string(),
            data: None,
        }),
    };
    let err_rt: JsonRpcResponse =
        serde_json::from_str(&serde_json::to_string(&err_resp).unwrap()).unwrap();
    assert_eq!(err_rt.error.as_ref().unwrap().code, -32601);
    assert!(err_rt.result.is_none());
}

#[test]
fn wire_stdio_scope_is_frozen_to_rule_and_command() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let wire_src = std::fs::read_to_string(root.join("contracts/plugin-abi/idl/wire.rs"))
        .expect("read wire.rs");
    assert!(
        wire_src.contains("P1 stdio freeze"),
        "wire.rs must document the P1 stdio freeze"
    );
    // The frozen families have typed payloads...
    assert!(wire_src.contains("pub struct BatchRuleEvalRequest"));
    assert!(wire_src.contains("pub struct BatchRuleEvalResponse"));
    assert!(wire_src.contains("pub struct CommandExecRequest"));
    assert!(wire_src.contains("pub struct CommandExecResponse"));
    // ...and no stdio payload family is declared for the five in-process hooks.
    for absent in [
        "LanguageEvalRequest",
        "LanguageEvalResponse",
        "LifecycleEvalRequest",
        "LifecycleEvalResponse",
        "ContextPackRequest",
        "ContextPackResponse",
        "SyncRenderRequest",
        "SyncRenderResponse",
        "CodegenCompileRequest",
        "CodegenCompileResponse",
    ] {
        assert!(
            !wire_src.contains(absent),
            "unexpected stdio payload `{absent}` for an in-process hook"
        );
    }
}
