#[path = "mcp-server.wiring.rs"]
mod wiring;
#[path = "mcp-server.workers.rs"]
mod workers;

use std::io::{BufRead, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::ExitCode;

use serde_json::{json, Value};

const PARSE_ERROR: i64 = -32700;
const METHOD_NOT_FOUND: i64 = -32601;

fn jsonrpc_ok(id: Value, result: Value) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string()
}

fn jsonrpc_err(id: Value, code: i64, message: &str) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }).to_string()
}

fn handle_request(root: &PathBuf, raw: &str, respond: &mut dyn FnMut(String)) -> bool {
    let value: Value = match serde_json::from_str(raw) {
        Ok(value) => value,
        Err(_) => {
            respond(jsonrpc_err(Value::Null, PARSE_ERROR, "parse error"));
            return true;
        }
    };
    let method = value.get("method").and_then(Value::as_str).unwrap_or_default().to_string();
    let id = value.get("id").cloned().unwrap_or(Value::Null);
    let params = value.get("params").cloned().unwrap_or(Value::Null);
    match method.as_str() {
        "initialize" => respond(jsonrpc_ok(id, json!({
            "protocolVersion": "2024-11-05",
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "lasagna-mcp", "version": env!("CARGO_PKG_VERSION") }
        }))),
        "ping" => respond(jsonrpc_ok(id, json!({}))),
        "tools/list" => respond(jsonrpc_ok(id, json!({ "tools": wiring::list_tool_definitions(root) }))),
        "tools/call" => {
            let tool = params.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            match wiring::dispatch_tool_call(root, &tool, &args) {
                Ok(result) => respond(jsonrpc_ok(id, json!({
                    "content": [{ "type": "text", "text": result.to_string() }],
                    "isError": false
                }))),
                Err((code, message)) => respond(jsonrpc_ok(id, json!({
                    "content": [{ "type": "text", "text": message }],
                    "isError": true,
                    "mcpErrorCode": code
                }))),
            }
        }
        "" | "notifications/initialized" | "notifications/cancelled" => {}
        "exit" => return false,
        other => respond(jsonrpc_err(id, METHOD_NOT_FOUND, &format!("method not found: {other}"))),
    }
    true
}

fn run_stdio(root: &PathBuf) -> i32 {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let mut respond = |body: String| {
        let _ = writeln!(out, "{body}");
        let _ = out.flush();
    };
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        if !handle_request(root, line.trim(), &mut respond) {
            break;
        }
    }
    0
}

fn run_sse(root: &PathBuf, addr: &str) -> i32 {
    let listener = match TcpListener::bind(addr) {
        Ok(listener) => listener,
        Err(err) => {
            eprintln!("lasagna-mcp: cannot bind {addr}: {err}");
            return 7;
        }
    };
    eprintln!("lasagna-mcp: JSON-RPC listening on http://{addr}/ (single-connection, newline-delimited)");
    for stream in listener.incoming().flatten() {
        let mut reader = std::io::BufReader::new(match stream.try_clone() {
            Ok(stream) => stream,
            Err(_) => continue,
        });
        let mut writer = stream;
        let mut respond = |body: String| {
            let _ = writeln!(writer, "{body}");
            let _ = writer.flush();
        };
        loop {
            let mut line = String::new();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            if line.trim().is_empty() {
                continue;
            }
            if !handle_request(root, line.trim(), &mut respond) {
                return 0;
            }
        }
    }
    0
}

fn main() -> ExitCode {
    let root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut stdio = false;
    let mut sse: Option<String> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--stdio" => stdio = true,
            "--sse" => match args.next() {
                Some(addr) => sse = Some(addr),
                None => {
                    eprintln!("lasagna-mcp: --sse requires <addr>");
                    return ExitCode::from(1);
                }
            },
            other => {
                eprintln!("lasagna-mcp: unknown flag `{other}` (--stdio | --sse <addr>)");
                return ExitCode::from(1);
            }
        }
    }
    let code = match wiring::resolve_transport(&root, stdio, sse.as_deref()) {
        wiring::McpTransport::Stdio => run_stdio(&root),
        wiring::McpTransport::Sse(addr) => run_sse(&root, &addr),
    };
    ExitCode::from(u8::try_from(code).unwrap_or(0))
}
