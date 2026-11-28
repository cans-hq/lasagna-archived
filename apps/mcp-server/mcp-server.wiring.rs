use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use serde::Deserialize;
use serde_json::{json, Value};

use kernel_ir::idl::workspace::{LockfilePresetEntry, LockedPlugin, LockedPreset, PluginHookKind, SourceUri};
use platform_cache::adapters::memory_store::MemoryCacheStore;
use platform_cache::adapters::{DiskCacheStore, ModuleCacheStore};
use plugin_abi::idl::hooks::LifecyclePlugin;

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
    // Fail closed on an unreadable lockfile (p3 Agent 4 D2, parity with
    // apps/cli): a configured `lasagna.lock` that cannot be read is a
    // control-plane fault, never silent degradation to empty pins (the CLI
    // keeps a bootstrap-init-only exception; the MCP surface has no
    // bootstrap path, so it fails closed unconditionally).
    let raw = std::fs::read_to_string(root.join(&cfg.plugins.lockfile)).map_err(|err| {
        format!(
            "cannot read configured lockfile {} ({}): failing closed — empty pins would silently unpin every preset/plugin",
            root.join(&cfg.plugins.lockfile).display(),
            err
        )
    })?;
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

/// Dispatch a tool call; the JSON-RPC error tuple carries the MCP error code.
pub fn dispatch_tool_call(root: &Path, tool: &str, args: &Value) -> Result<Value, (i64, String)> {
    match tool {
        "lasagna_check" => super::workers::tool_check(root, args),
        "lasagna_ctx" => super::workers::tool_ctx(root, args),
        "lasagna_promote" => super::promote::tool_promote(root, args),
        "lasagna_demote" => super::contracts::tool_demote(root, args),
        "lasagna_sweep" => super::contracts::tool_sweep(root, args),
        "lasagna_domain_add" => super::workers::tool_domain_add(root, args),
        "lasagna_preset" => super::workers::tool_preset(root, args),
        "lasagna_plugin" => super::workers::tool_plugin(root, args),
        "lasagna_contract_diff" => super::contracts::tool_contract_diff(root, args),
        "lasagna_contract_pin" => super::contracts::tool_contract_pin(root, args),
        other => Err((-32601, format!("unknown tool `{other}`"))),
    }
}

/// Persistent module cache (p3 Agent 4 D1, parity with apps/cli):
/// `DiskCacheStore::open(root/<platform.cache_dir>)` layers
/// `.lasagna/cache/modules/**` on the in-process map; a read-only or
/// unwritable cache dir degrades to the ephemeral `MemoryCacheStore`
/// instead of failing the tool call.
pub(crate) enum ModuleCache {
    Disk(DiskCacheStore),
    Memory(MemoryCacheStore),
}

impl ModuleCache {
    pub(crate) fn open(root: &Path, cfg: &kernel_ir::idl::config::ResolvedGlobalConfig) -> Self {
        match DiskCacheStore::open(root.join(&cfg.platform.cache_dir)) {
            Ok(store) => ModuleCache::Disk(store),
            Err(err) => {
                eprintln!(
                    "lasagna-mcp: WARN disk cache at {} unavailable ({:?}); using the in-memory cache for this call",
                    root.join(&cfg.platform.cache_dir).display(),
                    err
                );
                ModuleCache::Memory(MemoryCacheStore::default())
            }
        }
    }

    /// The pipeline-side view (`execute_check_full` / `collect_cst_modules`
    /// / `verify_*_before_promote` take `Option<&dyn ModuleCacheHook>`).
    pub(crate) fn hook(&self) -> &dyn kernel_ir::idl::module_ir::ModuleCacheHook {
        match self {
            ModuleCache::Disk(store) => store,
            ModuleCache::Memory(store) => store,
        }
    }

    pub(crate) fn get_lifecycle(
        &self,
        key: &[u8; 32],
    ) -> Result<Option<kernel_ir::idl::lifecycle::LifecycleSchema>, kernel_ir::idl::module_ir::CacheError> {
        match self {
            ModuleCache::Disk(store) => ModuleCacheStore::get_lifecycle(store, key),
            ModuleCache::Memory(store) => ModuleCacheStore::get_lifecycle(store, key),
        }
    }

    pub(crate) fn put_lifecycle(
        &self,
        key: &[u8; 32],
        schema: &kernel_ir::idl::lifecycle::LifecycleSchema,
    ) -> Result<(), kernel_ir::idl::module_ir::CacheError> {
        match self {
            ModuleCache::Disk(store) => ModuleCacheStore::put_lifecycle(store, key, schema),
            ModuleCache::Memory(store) => ModuleCacheStore::put_lifecycle(store, key, schema),
        }
    }
}

/// Resolve the lifecycle schema through the persistent cache (p3 Agent 4
/// D1, parity with cli.wiring.rs::resolve_lifecycle_schema): keyed by the
/// lifecycle config bytes, `describe` runs once per config — not once per
/// tool call.
pub(crate) fn resolve_lifecycle(
    root: &Path,
    cfg: &kernel_ir::idl::config::ResolvedGlobalConfig,
) -> Result<kernel_ir::idl::lifecycle::LifecycleSchema, String> {
    let cfg_value = serde_json::to_value(cfg).map_err(|err| format!("config serialize: {err}"))?;
    let cache = ModuleCache::open(root, cfg);
    let mut key_parts: Vec<u8> = Vec::new();
    key_parts.extend_from_slice(cfg.lifecycle.plugin.as_bytes());
    key_parts.extend_from_slice(cfg.lifecycle.preset.as_bytes());
    if let Ok(section) = serde_json::to_vec(&cfg.lifecycle) {
        key_parts.extend_from_slice(&section);
    }
    let key = blake3::hash(&key_parts);
    if let Ok(Some(schema)) = cache.get_lifecycle(key.as_bytes()) {
        return Ok(schema);
    }
    let schema = plugin_lifecycle_sdd::LifecycleSddPlugin
        .describe(&cfg_value)
        .map_err(|err| err.message)?;
    let _ = cache.put_lifecycle(key.as_bytes(), &schema);
    Ok(schema)
}
