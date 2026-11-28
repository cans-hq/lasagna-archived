#[path = "mcp-server.wiring.rs"]
mod wiring;
#[path = "mcp-server.workers.rs"]
mod workers;
#[path = "mcp-server.promote.rs"]
mod promote;
#[path = "mcp-server.contracts.rs"]
mod contracts;

use std::collections::HashMap;
use std::io::{BufRead, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    mpsc, Arc, Mutex,
};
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
        "tools/list" => respond(jsonrpc_ok(id, json!({ "tools": contracts::list_tool_definitions(root) }))),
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

/// Live SSE sessions: session id -> channel feeding that connection's
/// `text/event-stream` frames. A `POST /message` hands its JSON-RPC result
/// to the matching session; dropping the sender ends the stream.
type SessionRegistry = Arc<Mutex<HashMap<String, mpsc::Sender<String>>>>;

static SESSION_COUNTER: AtomicU64 = AtomicU64::new(1);

fn next_session_id() -> String {
    let n = SESSION_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{n:x}-{nanos:x}")
}

/// Maximum accepted HTTP body (`Content-Length`) per request — a bigger
/// declared length is refused before any allocation (p3stab A4-T3 DoS
/// fix: HTTP 413 Payload Too Large, never a `vec![0u8; N]` of
/// attacker-controlled N).
const MAX_BODY_BYTES: usize = 10 * 1024 * 1024;

/// Minimal HTTP/1.1 request read: request line + headers + `Content-Length`
/// body. Returns `(method, target, body)`.
fn read_http_request(stream: &mut TcpStream) -> Option<(String, String, Vec<u8>)> {
    let mut reader = std::io::BufReader::new(stream.try_clone().ok()?);
    let mut head: Vec<u8> = Vec::new();
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line).ok()?;
        if n == 0 {
            return None;
        }
        head.extend_from_slice(line.as_bytes());
        if line == "\r\n" {
            break;
        }
        if head.len() > 65_536 {
            return None;
        }
    }
    let head_text = String::from_utf8_lossy(&head);
    let mut lines = head_text.lines();
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("").to_string();
    let mut content_length = 0usize;
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                content_length = value.trim().parse().unwrap_or(0);
            }
        }
    }
    // Bound the allocation BEFORE `vec![0u8; content_length]` (p3stab
    // A4-T3): an oversized declared length is answered with HTTP 413 on
    // the same connection and the request read aborts.
    if content_length > MAX_BODY_BYTES {
        let body = b"{\"error\":\"payload too large\"}";
        let head = format!(
            "HTTP/1.1 413 Payload Too Large\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(body);
        let _ = stream.flush();
        return None;
    }
    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader.read_exact(&mut body).ok()?;
    }
    Some((method, target, body))
}

/// `GET /sse`: real HTTP `text/event-stream` framing. The first frame is
/// the MCP `endpoint` event naming this session's `POST /message` URL;
/// every later JSON-RPC result arrives as a `data:` frame on this stream.
fn handle_sse_stream(mut stream: TcpStream, registry: &SessionRegistry) {
    let session = next_session_id();
    let (tx, rx) = mpsc::channel::<String>();
    if registry.lock().map(|mut reg| reg.insert(session.clone(), tx)).is_err() {
        return;
    }
    let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: keep-alive\r\nX-Accel-Buffering: no\r\n\r\n";
    let endpoint = format!("event: endpoint\ndata: /message?session_id={session}\n\n");
    if stream.write_all(head.as_bytes()).is_err()
        || stream.write_all(endpoint.as_bytes()).is_err()
        || stream.flush().is_err()
    {
        if let Ok(mut reg) = registry.lock() {
            reg.remove(&session);
        }
        return;
    }
    while let Ok(payload) = rx.recv() {
        let frame = format!("data: {payload}\n\n");
        if stream.write_all(frame.as_bytes()).is_err() || stream.flush().is_err() {
            break;
        }
    }
    if let Ok(mut reg) = registry.lock() {
        reg.remove(&session);
    }
}

/// `POST /message?session_id=…`: run the JSON-RPC request and deliver the
/// result as an SSE `data:` frame on the matching `GET /sse` stream. The
/// HTTP response itself is `202 Accepted` (the result travels on the
/// stream, per the MCP SSE transport).
fn handle_message(
    root: &PathBuf,
    mut stream: TcpStream,
    target: &str,
    body: &[u8],
    registry: &SessionRegistry,
) {
    let session = target
        .split("session_id=")
        .nth(1)
        .unwrap_or("")
        .split('&')
        .next()
        .unwrap_or("")
        .to_string();
    let Some(tx) = registry
        .lock()
        .ok()
        .and_then(|reg| reg.get(&session).cloned())
    else {
        let _ = stream.write_all(
            b"HTTP/1.1 404 Not Found\r\nContent-Type: application/json\r\nContent-Length: 27\r\n\r\n{\"error\":\"unknown session\"}",
        );
        let _ = stream.flush();
        return;
    };
    let raw = String::from_utf8_lossy(body).into_owned();
    let sender = tx.clone();
    let mut respond = move |payload: String| {
        let _ = sender.send(payload);
    };
    let keep_open = handle_request(root, raw.trim(), &mut respond);
    drop(respond);
    drop(tx);
    let _ = stream.write_all(
        b"HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\nConnection: keep-alive\r\n\r\n",
    );
    let _ = stream.flush();
    if !keep_open {
        // `exit`: drop the session sender so the SSE stream ends.
        if let Ok(mut reg) = registry.lock() {
            reg.remove(&session);
        }
    }
}

fn run_sse(root: &PathBuf, addr: &str) -> i32 {
    let listener = match TcpListener::bind(addr) {
        Ok(listener) => listener,
        Err(err) => {
            eprintln!("lasagna-mcp: cannot bind {addr}: {err}");
            return 7;
        }
    };
    eprintln!("lasagna-mcp: MCP JSON-RPC over HTTP/SSE on http://{addr}/sse (GET /sse for events, POST /message for requests)");
    let registry: SessionRegistry = Arc::new(Mutex::new(HashMap::new()));
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        let root = root.clone();
        let registry = Arc::clone(&registry);
        std::thread::spawn(move || {
            let Some((method, target, body)) = read_http_request(&mut stream) else {
                return;
            };
            if method == "GET" && target == "/sse" {
                handle_sse_stream(stream, &registry);
            } else if method == "POST" && target.starts_with("/message") {
                handle_message(&root, stream, &target, &body, &registry);
            } else {
                let _ = stream.write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Type: application/json\r\nContent-Length: 27\r\n\r\n{\"error\":\"unknown endpoint\"}",
                );
                let _ = stream.flush();
            }
        });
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
