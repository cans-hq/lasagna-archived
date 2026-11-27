use std::collections::BTreeMap;
use std::path::Path;
use serde_json::{json, Value};

use kernel_ir::idl::workspace::{LockfileManifest, LockedPlugin, LockedPreset};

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
pub(crate) fn locked_state_of(
    root: &Path,
    cfg: &kernel_ir::idl::config::ResolvedGlobalConfig,
) -> Result<(BTreeMap<String, LockedPreset>, BTreeMap<String, LockedPlugin>), String> {
    let mut presets = BTreeMap::new();
    let mut plugins = BTreeMap::new();
    let Ok(raw) = std::fs::read_to_string(root.join(&cfg.plugins.lockfile)) else {
        return Ok((presets, plugins));
    };
    let Ok(lock) = serde_yml::from_str::<LockfileManifest>(&raw) else {
        return Ok((presets, plugins));
    };
    for (id, entry) in lock.presets {
        presets.insert(id.clone(), LockedPreset {
            id,
            source: domain_plugin_registry::flow::discover::parse_locked_source_uri(&entry.source)?,
            sha256: decode_hex32(&entry.sha256)?,
        });
    }
    for (id, entry) in lock.plugins {
        plugins.insert(id.clone(), LockedPlugin {
            id,
            source: domain_plugin_registry::flow::discover::parse_locked_source_uri(&entry.source)?,
            sha256: decode_hex32(&entry.sha256)?,
            commit_sha: entry.commit_sha,
            hooks: entry.hooks,
        });
    }
    Ok((presets, plugins))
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

/// Core tool definitions (ARCH §4.3) plus dynamic `cmd-*` tools registered
/// in `.lasagna/plugins.idx`.
pub fn list_tool_definitions(root: &Path) -> Vec<Value> {
    let mut tools = vec![
        tool_def("lasagna_check", "Run the L0-L6 gate and return structured diagnostics with the state footer", &[("scope", "string"), ("strict", "boolean"), ("base", "string"), ("affected", "boolean")]),
        tool_def("lasagna_ctx", "Pack workspace context with write locks and token budget counts", &[("domain", "string"), ("layer", "string"), ("tier", "string"), ("budget", "boolean")]),
        tool_def("lasagna_promote", "Execute the target-phase gate check and update the unit manifest to the target phase", &[("unit", "string"), ("phase", "string"), ("dry_run", "boolean"), ("sign", "boolean"), ("sig", "string")]),
        tool_def("lasagna_sweep", "Clean out-of-scope debris within the active worktree (quarantine, non-destructive)", &[("restore", "string"), ("force", "boolean"), ("reason", "string")]),
        tool_def("lasagna_contract_diff", "Return semantic AST drift between refs with the consumer blast radius", &[("base", "string"), ("target", "string"), ("allow_contract_change", "boolean")]),
        tool_def("lasagna_contract_pin", "Update consumer pinned_abi_hash to the current contract ABI and check diamond parity", &[("contract", "string"), ("scope", "string"), ("all", "boolean"), ("reason", "string")]),
    ];
    // Dynamic `cmd-*` tools come from the verified plugin index, read
    // through domain-plugin-registry (schema + reserved-verb validated)
    // instead of a raw read of `.lasagna/plugins.idx`.
    let store = domain_plugin_registry::adapters::fs_registry::FsRegistryStore;
    let registry_ports =
        domain_plugin_registry::flow::discover::RegistryPorts::new(&store, None);
    if let Ok(index) = domain_plugin_registry::flow::discover::load_verified_index(
        &registry_ports,
        &root.join(".lasagna/plugins.idx"),
    ) {
        for command in index.commands {
            tools.push(json!({
                "name": command.name,
                "description": command.about,
                "inputSchema": { "type": "object", "properties": {}, "required": [] },
            }));
        }
    }
    tools
}

/// Dispatch a tool call; the JSON-RPC error tuple carries the MCP error code.
pub fn dispatch_tool_call(root: &Path, tool: &str, args: &Value) -> Result<Value, (i64, String)> {
    match tool {
        "lasagna_check" => super::workers::tool_check(root, args),
        "lasagna_ctx" => super::workers::tool_ctx(root, args),
        "lasagna_promote" => super::promote::tool_promote(root, args),
        "lasagna_sweep" => super::workers::tool_sweep(root, args),
        "lasagna_contract_diff" => super::workers::tool_contract_diff(root, args),
        "lasagna_contract_pin" => super::workers::tool_contract_pin(root, args),
        other => Err((-32601, format!("unknown tool `{other}`"))),
    }
}
