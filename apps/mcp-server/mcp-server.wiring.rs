use std::path::Path;
use serde_json::Value;

pub enum McpTransport {
    Stdio,
    Sse(String),
}

pub fn resolve_transport(_root: &Path, _stdio: bool, _sse: Option<&str>) -> McpTransport {
    todo!("resolve MCP transport mode")
}

pub fn list_tool_definitions(_root: &Path) -> Vec<Value> {
    todo!("list core + dynamic cmd-* MCP tool definitions")
}

pub fn dispatch_tool_call(_root: &Path, _tool: &str, _args: &Value) -> Result<Value, (i64, String)> {
    todo!("dispatch MCP tool call")
}
