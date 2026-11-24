use plugin_abi::idl::wire::{
    BatchRuleEvalRequest, CommandExecResponse, JsonRpcRequest, JsonRpcResponse,
};

use super::capability_guard::SandboxError;

pub fn encode_rule_batch_rpc(id: u64, req: &BatchRuleEvalRequest) -> Result<JsonRpcRequest, SandboxError> {
    let params = serde_json::to_value(req).map_err(|e| SandboxError::ProtocolFault(e.to_string()))?;
    Ok(JsonRpcRequest {
        jsonrpc: "2.0".into(),
        id: serde_json::Value::from(id),
        method: "rule.evaluate_batch".into(),
        params,
    })
}

pub fn decode_command_response(_resp: &JsonRpcResponse) -> Result<CommandExecResponse, SandboxError> {
    todo!("parse JsonRpcResponse into CommandExecResponse") // stub-until: P3
}
