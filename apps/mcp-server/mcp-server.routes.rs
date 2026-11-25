#[path = "mcp-server.wiring.rs"]
mod wiring;

use std::io::{self, BufRead, Write};
use std::path::Path;
use std::process::ExitCode;

use plugin_abi::idl::wire::{JsonRpcError, JsonRpcRequest, JsonRpcResponse};
use serde_json::{json, Value};

fn parse_cli_flags() -> (bool, Option<String>) {
    let mut args = std::env::args().skip(1);
    let mut stdio = false;
    let mut sse = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--stdio" => stdio = true,
            "--sse" => sse = args.next(),
            _ => {}
        }
    }
    (stdio, sse)
}

fn handle_request(root: &Path, req: JsonRpcRequest) -> Option<JsonRpcResponse> {
    if req.method.starts_with("notifications/") && req.id.is_null() {
        return None;
    }
    let (result, error) = match req.method.as_str() {
        "initialize" => (
            Some(json!({
                "protocolVersion": "2024-11-05",
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "lasagna-mcp", "version": env!("CARGO_PKG_VERSION") }
            })),
            None,
        ),
        "tools/list" => (Some(json!({ "tools": wiring::list_tool_definitions(root) })), None),
        "tools/call" => {
            let Some(name) = req.params.get("name").and_then(Value::as_str) else {
                return Some(err_resp(req.id, -32602, "missing params.name".into()));
            };
            let arguments = req.params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            match wiring::dispatch_tool_call(root, name, &arguments) {
                Ok(val) => {
                    let text = serde_json::to_string(&val).unwrap_or_default();
                    (Some(json!({ "content": [{ "type": "text", "text": text }], "structuredContent": val, "isError": false })), None)
                }
                Err((code, msg)) => (None, Some(JsonRpcError { code, message: msg, data: None })),
            }
        }
        _ => match wiring::dispatch_tool_call(root, &req.method, &req.params) {
            Ok(val) => (Some(val), None),
            Err((code, msg)) => (None, Some(JsonRpcError { code, message: msg, data: None })),
        },
    };
    Some(JsonRpcResponse { jsonrpc: "2.0".into(), id: req.id, result, error })
}

fn err_resp(id: Value, code: i64, message: String) -> JsonRpcResponse {
    JsonRpcResponse { jsonrpc: "2.0".into(), id, result: None, error: Some(JsonRpcError { code, message, data: None }) }
}

fn main() -> ExitCode {
    let root = Path::new(".");
    let (stdio, sse) = parse_cli_flags();
    if let wiring::McpTransport::Sse(addr) = wiring::resolve_transport(root, stdio, sse.as_deref()) {
        eprintln!("sse transport unimplemented at P2: {addr}");
        return ExitCode::from(7);
    }
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines() {
        let Ok(raw) = line else { return ExitCode::from(7) };
        if raw.trim().is_empty() { continue; }
        let resp = match serde_json::from_str::<Value>(&raw) {
            Ok(mut v) => {
                if v.get("id").is_none() { v["id"] = Value::Null; }
                if v.get("params").is_none() { v["params"] = json!({}); }
                match serde_json::from_value::<JsonRpcRequest>(v) {
                    Ok(req) => handle_request(root, req),
                    Err(e) => Some(err_resp(Value::Null, -32600, e.to_string())),
                }
            }
            Err(e) => Some(err_resp(Value::Null, -32700, e.to_string())),
        };
        if let Some(r) = resp {
            if let Ok(out) = serde_json::to_string(&r) {
                let _ = writeln!(stdout, "{out}");
                let _ = stdout.flush();
            }
        }
    }
    ExitCode::from(0)
}
