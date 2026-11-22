#[path = "mcp-server.wiring.rs"]
mod wiring;

use std::io::{self, BufRead, Write};
use std::path::Path;
use std::process::ExitCode;

use plugin_abi::idl::wire::{JsonRpcError, JsonRpcRequest, JsonRpcResponse};

fn main() -> ExitCode {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    let root = Path::new(".");
    for line in stdin.lock().lines() {
        let Ok(raw) = line else { return ExitCode::from(7) };
        if raw.trim().is_empty() { continue; }
        let resp = match serde_json::from_str::<JsonRpcRequest>(&raw) {
            Ok(req) if req.method == "tools/list" => JsonRpcResponse {
                jsonrpc: "2.0".into(),
                id: req.id,
                result: Some(serde_json::json!({ "tools": wiring::list_tool_names() })),
                error: None,
            },
            Ok(req) => match wiring::dispatch_tool_call(root, &req.method, &req.params) {
                Ok(val) => JsonRpcResponse { jsonrpc: "2.0".into(), id: req.id, result: Some(val), error: None },
                Err((code, message)) => JsonRpcResponse {
                    jsonrpc: "2.0".into(),
                    id: req.id,
                    result: None,
                    error: Some(JsonRpcError { code, message, data: None }),
                },
            },
            Err(e) => JsonRpcResponse {
                jsonrpc: "2.0".into(),
                id: serde_json::Value::Null,
                result: None,
                error: Some(JsonRpcError { code: -32700, message: e.to_string(), data: None }),
            },
        };
        if let Ok(out) = serde_json::to_string(&resp) {
            let _ = writeln!(stdout, "{out}");
        }
    }
    ExitCode::from(0)
}
