use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use serde::Deserialize;
use serde_json::{json, Value};

use kernel_ir::idl::workspace::{LockfilePresetEntry, LockedPlugin, LockedPreset, PluginHookKind, SourceUri};

fn decode_hex_n<const N: usize>(raw: &str) -> Option<[u8; N]> {
    if raw.len() != N * 2 || !raw.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0u8; N];
    hex::decode_to_slice(raw, &mut out).ok()?;
    Some(out)
}

fn decode_hex32(raw: &str) -> Result<[u8; 32], String> {
    let mut out = [0u8; 32];
    hex::decode_to_slice(raw, &mut out)
        .map_err(|err| format!("malformed sha256 pin `{raw}`: {err}"))?;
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

fn parse_github_uri(rest: &str) -> Option<SourceUri> {
    let (spec, pin) = split_git_pin(rest)?;
    let commit_sha = decode_hex_n::<20>(pin)?;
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
    let commit_sha = decode_hex_n::<20>(pin)?;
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
    let sha256 = decode_hex_n::<32>(hex)?;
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

/// The `lasagna.lock` ledger (p3stab A4-T4): the app-local strict schema
/// accepting the plugins ledger alongside presets. The frozen
/// `LockfileManifest` contract is presets-only, so the app parses the
/// lockfile through this local superset (unknown fields still fail loudly).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LockfileLedger {
    schema_version: u32,
    presets: BTreeMap<String, LockfilePresetEntry>,
    #[serde(default)]
    plugins: BTreeMap<String, LockfilePluginEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LockfilePluginEntry {
    source: String,
    sha256: String,
    #[serde(default)]
    commit_sha: Option<String>,
    #[serde(default)]
    hooks: Vec<String>,
}

/// `hooks:` strings on a lockfile plugin entry map onto the frozen
/// `PluginHookKind` names exactly (the enum's serde spelling).
fn parse_hook_kind(raw: &str) -> Option<PluginHookKind> {
    Some(match raw {
        "LanguagePlugin" => PluginHookKind::LanguagePlugin,
        "RulePlugin" => PluginHookKind::RulePlugin,
        "LifecyclePlugin" => PluginHookKind::LifecyclePlugin,
        "ContextPlugin" => PluginHookKind::ContextPlugin,
        "SyncPlugin" => PluginHookKind::SyncPlugin,
        "CodegenPlugin" => PluginHookKind::CodegenPlugin,
        "CommandPlugin" => PluginHookKind::CommandPlugin,
        _ => return None,
    })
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
    // local schema: unknown fields fail loudly), never silently degraded
    // to empty pins.
    let lock: LockfileLedger = serde_yml::from_str(&raw)
        .map_err(|err| format!("lasagna.lock failed strict schema validation: {err}"))?;
    for (id, entry) in lock.presets {
        presets.insert(id.clone(), LockedPreset {
            id,
            source: parse_locked_source_uri(&entry.source)?,
            sha256: decode_hex32(&entry.sha256)?,
        });
    }
    // p3stab A4-T4: the `plugins:` ledger is parsed into typed locked
    // state instead of being returned empty — the `lasagna_plugin` tool
    // and the snapshot's `locked_plugins` ride on it.
    let mut plugins = BTreeMap::new();
    for (id, entry) in lock.plugins {
        let hooks = entry
            .hooks
            .iter()
            .map(|raw| {
                parse_hook_kind(raw)
                    .ok_or_else(|| format!("lockfile plugin `{id}` carries unknown hook kind `{raw}`"))
            })
            .collect::<Result<Vec<PluginHookKind>, String>>()?;
        plugins.insert(id.clone(), LockedPlugin {
            id,
            source: parse_locked_source_uri(&entry.source)?,
            sha256: decode_hex32(&entry.sha256)?,
            commit_sha: entry.commit_sha,
            hooks,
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

/// Core tool definitions (ARCH §4.3). The dynamic `cmd-*` index lookup is
/// retired with the plugin-registry unwiring (codegendrop): only the
/// statically linked tools answer. p3stab A4-T3 MCP tool parity: the
/// demote / domain-add / preset / plugin surfaces join the tool set.
pub fn list_tool_definitions(_root: &Path) -> Vec<Value> {
    let tools = vec![
        tool_def("lasagna_check", "Run the L0-L6 gate and return structured diagnostics with the state footer", &[("scope", "string"), ("strict", "boolean"), ("base", "string"), ("affected", "boolean")]),
        tool_def("lasagna_ctx", "Pack workspace context with write locks and token budget counts", &[("domain", "string"), ("layer", "string"), ("tier", "string"), ("budget", "boolean")]),
        tool_def("lasagna_promote", "Execute the target-phase gate check and update the unit manifest to the target phase", &[("unit", "string"), ("phase", "string"), ("dry_run", "boolean"), ("sign", "boolean"), ("sig", "string")]),
        tool_def("lasagna_demote", "Soft-demote a unit to a lower phase; restore: true rewinds to the target phase anchor (ANCHOR_MISSING when unanchored)", &[("unit", "string"), ("phase", "string"), ("reason", "string"), ("cascade", "boolean"), ("restore", "boolean"), ("sign", "boolean"), ("sig", "string")]),
        tool_def("lasagna_sweep", "Clean out-of-scope debris within the active worktree (quarantine, non-destructive)", &[("restore", "string"), ("force", "boolean"), ("reason", "string")]),
        tool_def("lasagna_domain_add", "Scaffold a new P0 domain skeleton (manifest.yaml + AGENT.md + REPO_MAP.md regen) through cmd-scaffolder", &[("id", "string"), ("lang", "string"), ("layout", "string")]),
        tool_def("lasagna_preset", "Preset control surface (list / validate / pin) through cmd-scaffolder", &[("verb", "string"), ("preset", "string")]),
        tool_def("lasagna_plugin", "Plugin control surface: list built-ins and locked plugins, or run the offline/immutable pin doctor", &[("verb", "string"), ("id", "string")]),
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
        "lasagna_demote" => super::promote::tool_demote(root, args),
        "lasagna_sweep" => super::workers::tool_sweep(root, args),
        "lasagna_domain_add" => super::workers::tool_domain_add(root, args),
        "lasagna_preset" => super::workers::tool_preset(root, args),
        "lasagna_plugin" => super::workers::tool_plugin(root, args),
        "lasagna_contract_diff" => super::contracts::tool_contract_diff(root, args),
        "lasagna_contract_pin" => super::contracts::tool_contract_pin(root, args),
        other => Err((-32601, format!("unknown tool `{other}`"))),
    }
}
