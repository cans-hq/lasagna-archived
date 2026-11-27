use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use serde_json::{json, Value};

use kernel_ir::idl::workspace::{LockfileManifest, LockedPlugin, LockedPreset, SourceUri};

fn decode_hex32(raw: &str) -> Result<[u8; 32], String> {
    let mut out = [0u8; 32];
    if raw.len() != 64 || !raw.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("malformed sha256 pin `{raw}`"));
    }
    for (idx, chunk) in raw.as_bytes().chunks(2).enumerate() {
        let hi = (chunk[0] as char).to_digit(16).unwrap_or(0) as u8;
        let lo = (chunk[1] as char).to_digit(16).unwrap_or(0) as u8;
        out[idx] = hi * 16 + lo;
    }
    Ok(out)
}
/// Immutable `SourceUri` grammar for lockfile pins, mirrored at the app
/// root (codegendrop: the plugin-registry crate is unwired; the grammar
/// is `github:org/repo[//subpath]#<40-hex>`, `git+https://host/path#<40-hex>`,
/// `https://url#sha256:<64-hex>`, `local:relative/path`). Floating sources
/// are rejected — pins are immutable revisions.
fn parse_locked_source_uri(raw: &str) -> Result<SourceUri, String> {
    let floating = || format!("lockfile source `{raw}` is floating/unparsable");
    if let Some(rest) = raw.strip_prefix("github:") {
        parse_github_uri(rest).ok_or_else(floating)
    } else if let Some(rest) = raw.strip_prefix("git+https://") {
        parse_git_https_uri(rest).ok_or_else(floating)
    } else if let Some(rest) = raw.strip_prefix("https://") {
        parse_https_uri(rest).ok_or_else(floating)
    } else if let Some(rest) = raw.strip_prefix("local:") {
        parse_local_uri(rest).ok_or_else(floating)
    } else {
        Err(floating())
    }
}

fn split_git_pin(spec: &str) -> Option<(&str, &str)> {
    let idx = spec.find('#')?;
    Some((&spec[..idx], &spec[idx + 1..]))
}

fn split_subpath(spec: &str) -> Option<(&str, Option<&str>)> {
    match spec.find("//") {
        Some(idx) => {
            let subpath = &spec[idx + 2..];
            if subpath.is_empty() { None } else { Some((&spec[..idx], Some(subpath))) }
        }
        None => Some((spec, None)),
    }
}

fn decode_hex_bytes<const N: usize>(text: &str) -> Option<[u8; N]> {
    fn nibble(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    }
    let bytes = text.as_bytes();
    if bytes.len() != N * 2 {
        return None;
    }
    let mut out = [0u8; N];
    for (idx, chunk) in bytes.chunks(2).enumerate() {
        out[idx] = nibble(chunk[0])? << 4 | nibble(chunk[1])?;
    }
    Some(out)
}

fn parse_github_uri(rest: &str) -> Option<SourceUri> {
    let (spec, pin) = split_git_pin(rest)?;
    let commit_sha = decode_hex_bytes::<20>(pin)?;
    let (org_repo, subpath) = split_subpath(spec)?;
    let (org, repo) = org_repo.split_once('/')?;
    if org.is_empty() || repo.is_empty() || repo.contains('/') {
        return None;
    }
    Some(SourceUri::GitHub {
        org: org.to_string(),
        repo: repo.to_string(),
        subpath: subpath.map(PathBuf::from),
        commit_sha,
    })
}

fn parse_git_https_uri(rest: &str) -> Option<SourceUri> {
    let (spec, pin) = split_git_pin(rest)?;
    let commit_sha = decode_hex_bytes::<20>(pin)?;
    let (url_part, subpath) = split_subpath(spec)?;
    if url_part.is_empty() {
        return None;
    }
    Some(SourceUri::GitHttps {
        url: format!("https://{url_part}"),
        subpath: subpath.map(PathBuf::from),
        commit_sha,
    })
}

fn parse_https_uri(rest: &str) -> Option<SourceUri> {
    let idx = rest.find('#')?;
    let url_part = &rest[..idx];
    let hex = rest[idx + 1..].strip_prefix("sha256:")?;
    let sha256 = decode_hex_bytes::<32>(hex)?;
    if url_part.is_empty() {
        return None;
    }
    Some(SourceUri::Https {
        url: format!("https://{url_part}"),
        sha256,
    })
}

fn parse_local_uri(rest: &str) -> Option<SourceUri> {
    if rest.is_empty() {
        return None;
    }
    let path = PathBuf::from(rest);
    let escapes = path.has_root()
        || path
            .components()
            .any(|component| matches!(component, std::path::Component::ParentDir | std::path::Component::Prefix(_)));
    if escapes {
        return None;
    }
    Some(SourceUri::Local { path })
}

pub(crate) fn locked_state_of(
    root: &Path,
    cfg: &kernel_ir::idl::config::ResolvedGlobalConfig,
) -> Result<(BTreeMap<String, LockedPreset>, BTreeMap<String, LockedPlugin>), String> {
    let mut presets = BTreeMap::new();
    let Ok(raw) = std::fs::read_to_string(root.join(&cfg.plugins.lockfile)) else {
        return Ok((presets, BTreeMap::new()));
    };
    // A present-but-malformed lockfile is a control-plane fault (strict
    // schema: unknown fields like the removed `plugins` ledger fail loudly),
    // never silently degraded to empty pins.
    let lock: LockfileManifest = serde_yml::from_str(&raw)
        .map_err(|err| format!("lasagna.lock failed strict schema validation: {err}"))?;
    for (id, entry) in lock.presets {
        presets.insert(id.clone(), LockedPreset {
            id,
            source: parse_locked_source_uri(&entry.source)?,
            sha256: decode_hex32(&entry.sha256)?,
        });
    }
    // The lockfile's plugin fetch ledger was removed with the plugin
    // registry; locked plugin state is always empty now.
    Ok((presets, BTreeMap::new()))
}


pub(crate) enum McpTransport {
    Stdio,
    Sse(String),
}

/// Resolve the transport: `--sse <addr>` upgrades to the HTTP/SSE listener,
/// otherwise JSON-RPC runs over stdio (the default; ARCH §4.3).
pub fn resolve_transport(_root: &Path, _stdio: bool, sse: Option<&str>) -> McpTransport {
    match sse {
        Some(addr) => McpTransport::Sse(addr.to_string()),
        None => McpTransport::Stdio,
    }
}

fn tool_def(name: &str, description: &str, properties: &[(&str, &str)]) -> Value {
    let props = properties
        .iter()
        .map(|(key, kind)| (key.to_string(), json!({ "type": kind })))
        .collect::<serde_json::Map<String, Value>>();
    json!({
        "name": name,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": props,
            "required": [],
        }
    })
}

/// Core tool definitions (ARCH §4.3). The dynamic `cmd-*` index lookup is
/// retired with the plugin-registry unwiring (codegendrop): only the
/// statically linked tools answer.
pub fn list_tool_definitions(_root: &Path) -> Vec<Value> {
    let tools = vec![
        tool_def("lasagna_check", "Run the L0-L6 gate and return structured diagnostics with the state footer", &[("scope", "string"), ("strict", "boolean"), ("base", "string"), ("affected", "boolean")]),
        tool_def("lasagna_ctx", "Pack workspace context with write locks and token budget counts", &[("domain", "string"), ("layer", "string"), ("tier", "string"), ("budget", "boolean")]),
        tool_def("lasagna_promote", "Execute the target-phase gate check and update the unit manifest to the target phase", &[("unit", "string"), ("phase", "string"), ("dry_run", "boolean"), ("sign", "boolean"), ("sig", "string")]),
        tool_def("lasagna_sweep", "Clean out-of-scope debris within the active worktree (quarantine, non-destructive)", &[("restore", "string"), ("force", "boolean"), ("reason", "string")]),
        tool_def("lasagna_contract_diff", "Return semantic AST drift between refs with the consumer blast radius", &[("base", "string"), ("target", "string"), ("allow_contract_change", "boolean")]),
        tool_def("lasagna_contract_pin", "Update consumer pinned_abi_hash to the current contract ABI and check diamond parity", &[("contract", "string"), ("scope", "string"), ("all", "boolean"), ("reason", "string")]),
    ];
    tools
}

/// Dispatch a tool call; the JSON-RPC error tuple carries the MCP error code.
pub fn dispatch_tool_call(root: &Path, tool: &str, args: &Value) -> Result<Value, (i64, String)> {
    match tool {
        "lasagna_check" => super::workers::tool_check(root, args),
        "lasagna_ctx" => super::workers::tool_ctx(root, args),
        "lasagna_promote" => super::promote::tool_promote(root, args),
        "lasagna_sweep" => super::workers::tool_sweep(root, args),
        "lasagna_contract_diff" => super::contracts::tool_contract_diff(root, args),
        "lasagna_contract_pin" => super::contracts::tool_contract_pin(root, args),
        other => Err((-32601, format!("unknown tool `{other}`"))),
    }
}
