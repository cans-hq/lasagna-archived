use plugin_abi::idl::wire::{
    BatchRuleEvalRequest, CommandExecResponse, JsonRpcRequest, JsonRpcResponse,
};
use serde_json::Value;

use super::capability_guard::SandboxFault;

pub(crate) fn encode_rule_batch_rpc(_id: u64, _req: &BatchRuleEvalRequest) -> Result<JsonRpcRequest, SandboxFault> {
    todo!("encode BatchRuleEvalRequest as JSON-RPC 2.0 request")
}

pub(crate) fn decode_command_response(_resp: &JsonRpcResponse) -> Result<CommandExecResponse, SandboxFault> {
    todo!("parse JsonRpcResponse into CommandExecResponse") // stub-until: P3
}

pub(crate) fn encode_hook_rpc(_id: u64, _method: &str, _params: &Value) -> Result<JsonRpcRequest, SandboxFault> {
    todo!("encode generic JSON-RPC 2.0 hook request")
}

pub(crate) fn decode_hook_result(_resp: &JsonRpcResponse) -> Result<Value, SandboxFault> {
    todo!("extract result Value or JsonRpcError from JsonRpcResponse")
}
