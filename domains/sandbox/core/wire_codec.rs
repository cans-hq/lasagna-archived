use plugin_abi::idl::wire::{
    BatchRuleEvalRequest, CommandExecResponse, JsonRpcRequest, JsonRpcResponse,
};
use serde_json::Value;

use super::capability_guard::SandboxFault;

const JSONRPC_VERSION: &str = "2.0";

pub(crate) fn encode_rule_batch_rpc(id: u64, req: &BatchRuleEvalRequest) -> Result<JsonRpcRequest, SandboxFault> {
    Ok(JsonRpcRequest {
        jsonrpc: JSONRPC_VERSION.into(),
        id: Value::from(id),
        method: "rule_batch".into(),
        params: serde_json::to_value(req)
            .map_err(|err| SandboxFault::ProtocolFault(format!("rule_batch encode: {err}")))?,
    })
}

pub(crate) fn decode_command_response(resp: &JsonRpcResponse) -> Result<CommandExecResponse, SandboxFault> {
    if let Some(err) = &resp.error {
        return Err(SandboxFault::ProtocolFault(format!(
            "command exec error {}: {}",
            err.code, err.message
        )));
    }
    let result = resp
        .result
        .as_ref()
        .ok_or_else(|| SandboxFault::ProtocolFault("command exec response missing result".into()))?;
    serde_json::from_value(result.clone())
        .map_err(|err| SandboxFault::ProtocolFault(format!("CommandExecResponse decode: {err}")))
}

pub(crate) fn encode_hook_rpc(id: u64, method: &str, params: &Value) -> Result<JsonRpcRequest, SandboxFault> {
    Ok(JsonRpcRequest {
        jsonrpc: JSONRPC_VERSION.into(),
        id: Value::from(id),
        method: method.to_string(),
        params: params.clone(),
    })
}

pub(crate) fn decode_hook_result(resp: &JsonRpcResponse) -> Result<Value, SandboxFault> {
    if let Some(err) = &resp.error {
        return Err(SandboxFault::ProtocolFault(format!(
            "hook {method} error {code}: {message}",
            method = resp.id, code = err.code, message = err.message
        )));
    }
    resp.result
        .clone()
        .ok_or_else(|| SandboxFault::ProtocolFault("hook response missing result".into()))
}
