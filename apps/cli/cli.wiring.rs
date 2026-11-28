
// lasagna-ignore: ctx-bpe/token-budget (reason: flat app layout: one wiring file per unit; command workers split into cli.workers.rs (p3stab A4-T4); further split blocked until app layer hybrid at P4, until: P4, approved_by: p3-boot-slice)
//! CLI composition root: config/plugin bootstrap (L0 prepare, lasagna.yaml
//! + lasagna.lock parsing, snapshot assembly) and the report-sink plumbing
//! shared by every command worker (`cli.workers.rs` holds the workers).
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use kernel_ir::idl::config::{ReportFormat, ResolvedGlobalConfig};
use kernel_ir::idl::module_ir::DomainGraph;
use kernel_ir::idl::telemetry::{CheckStateFooter, PaginationResolution};
use kernel_ir::idl::workspace::{
    DomainId, LockfilePresetEntry, LockedPlugin, LockedPreset, PluginHookKind, SourceUri,
    WorkspaceSnapshot,
};
use plugin_abi::idl::hooks::{CommandPlugin, CommandSpec, LifecyclePlugin, ReportSink, ScopeVerifyHook};
use serde::Deserialize;

use domain_containment::flow::guard_scope::check_out_of_scope_output;
use domain_containment::ContainmentScopeHook;
use domain_pipeline::adapters::fs_workspace::{FsWorkspaceReader, OsDelegateRunner};
use domain_pipeline::adapters::{SnapshotAssemblerPort, WorkspaceReaderPort};
use plugin_cmd_scaffolder::CmdScaffolderPlugin;
use plugin_lifecycle_sdd::LifecycleSddPlugin;
use platform_cache::adapters::{DiskCacheStore, ModuleCacheStore};
use platform_telemetry::adapters::audit_jsonl::JsonlTelemetrySink;
use platform_telemetry::core::sarif::RuleTaxonomy;

const RESOLVER_CONFIG_FILES: [&str; 5] = ["Cargo.toml", "Cargo.lock", "tsconfig.json", "go.mod", "pyproject.toml"];
pub(crate) const EXIT_USAGE: u8 = 1;
pub(crate) const EXIT_LIFECYCLE: u8 = 2;
pub(crate) const EXIT_TOPOLOGY: u8 = 1;
pub(crate) const EXIT_FAULT: u8 = 7;

/// Embedded built-in rule registries (WO Agent 4 task 1): the `taxonomies`
/// fields of `plugins/*/assets/rules.json` feed the SARIF `tool.driver.taxa`
/// and per-finding `results[].taxa` descriptors for `--format sarif`.
const RULES_REGISTRY_JSONS: [&str; 4] = [
    include_str!("../../plugins/rule-dag-purity/assets/rules.json"),
    // p3 finish: rule-dag-purity's taxonomy descriptors live in their own
    // asset (the plugin registry reads only the enforcement fields; the
    // SARIF taxa feed the CLI report sink) so each asset stays under the
    // per-file BPE warn line.
    include_str!("../../plugins/rule-dag-purity/assets/taxonomies.json"),
    include_str!("../../plugins/rule-topology/assets/rules.json"),
    include_str!("../../plugins/lifecycle-sdd/assets/rules.json"),
];

fn classify_taxonomy_id(taxonomy: &mut RuleTaxonomy, id: &str) {
    let id = id.trim();
    if id.is_empty() {
        return;
    }
    if id.starts_with("CWE-") {
        taxonomy.cwe.push(id.to_string());
    } else if id.starts_with("CC") {
        taxonomy.soc2.push(id.to_string());
    } else if id.starts_with("A.") {
        taxonomy.iso27001.push(id.to_string());
    }
}

/// `rule_id` → CWE/SOC2/ISO27001 ids from the built-in rules.json
/// registries. Both registry shapes are honored: the flat list
/// (`["CWE-284", "CC6.1", "A.8.3"]`) and the structured map
/// (`{"CWE": [...], "SOC2": [...], "ISO27001": [...]}`).
pub(crate) fn builtin_rule_taxa() -> &'static BTreeMap<String, RuleTaxonomy> {
    static TABLE: std::sync::OnceLock<BTreeMap<String, RuleTaxonomy>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let mut out: BTreeMap<String, RuleTaxonomy> = BTreeMap::new();
        for raw in RULES_REGISTRY_JSONS {
            let Ok(doc) = serde_json::from_str::<serde_json::Value>(raw) else { continue };
            let Some(rules) = doc.get("rules").and_then(|value| value.as_array()) else { continue };
            for rule in rules {
                let Some(id) = rule.get("id").and_then(|value| value.as_str()) else { continue };
                let entry = out.entry(id.to_string()).or_default();
                match rule.get("taxonomies") {
                    Some(serde_json::Value::Array(ids)) => {
                        for id in ids.iter().filter_map(|value| value.as_str()) {
                            classify_taxonomy_id(entry, id);
                        }
                    }
                    Some(serde_json::Value::Object(groups)) => {
                        for (name, ids) in groups {
                            let Some(ids) = ids.as_array() else { continue };
                            let ids = ids.iter().filter_map(|value| value.as_str());
                            match name.as_str() {
                                "CWE" => entry.cwe.extend(ids.map(str::to_string)),
                                "SOC2" => entry.soc2.extend(ids.map(str::to_string)),
                                "ISO27001" => entry.iso27001.extend(ids.map(str::to_string)),
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        out
    })
}

/// Resolved page window over a report's item stream (WO Agent 4 task 2,
/// ARCH §4.0.2): honors `cfg.reporting.pagination`, the file-sink and
/// `--format sarif` bypasses, and emits the mandatory stderr WARNs
/// (`--limit > max_page_size` clamping, bypass notices, beyond-total pages).
pub(crate) struct PageWindow {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) resolution: PaginationResolution,
}

pub(crate) fn report_page_window(
    cfg: &ResolvedGlobalConfig,
    format: &str,
    is_file_sink: bool,
    page: u32,
    limit: Option<u32>,
    total_items: usize,
) -> PageWindow {
    let pagination = &cfg.reporting.pagination;
    // The page count must use the same clamped effective limit the policy
    // will apply, or the final page would be off by one.
    let max_size = pagination.max_page_size.max(1);
    let default_size = pagination.default_page_size.max(1);
    let mut effective = limit.unwrap_or(default_size);
    if effective == 0 {
        effective = default_size;
    }
    let effective = effective.min(max_size);
    let total = u32::try_from(total_items).unwrap_or(u32::MAX);
    let total_pages = total.div_ceil(effective).max(1);
    let resolution = JsonlTelemetrySink::resolve_pagination(
        page, limit, total_pages, total, format, is_file_sink, pagination,
    );
    for warning in &resolution.warnings {
        eprintln!("lasagna: WARN {warning}");
    }
    if resolution.bypassed {
        return PageWindow { start: 0, end: total_items, resolution };
    }
    let start = (resolution.page as usize)
        .saturating_sub(1)
        .saturating_mul(resolution.effective_limit as usize);
    let end = start.saturating_add(resolution.effective_limit as usize).min(total_items.max(start));
    PageWindow { start, end, resolution }
}

/// [start,end) ∩ [offset, offset+len) in component-local indices: a screen
/// whose item stream concatenates component A (at offset 0) then component
/// B pages over the combined stream, so each component keeps its slice.
pub(crate) fn combined_window(len: usize, offset: usize, start: usize, end: usize) -> std::ops::Range<usize> {
    let lo = start.max(offset);
    let hi = end.min(offset.saturating_add(len)).max(lo);
    lo.saturating_sub(offset)..hi.saturating_sub(offset)
}

pub(crate) fn die(code: u8, message: &str) -> ExitCode {
    eprintln!("lasagna: {message}");
    eprintln!("{}", state_footer_line(code));
    ExitCode::from(code)
}
fn state_footer_line(exit_code: u8) -> String {
    let footer = CheckStateFooter {
        exit_code,
        status: JsonlTelemetrySink::footer_status_for_exit_code(exit_code),
        token_count: 0,
        next_actions: Vec::new(),
        status_label: None,
    };
    JsonlTelemetrySink::render_footer(&footer)
}
fn load_config(root: &Path) -> Result<ResolvedGlobalConfig, String> {
    let raw = fs::read_to_string(root.join("lasagna.yaml"))
        .map_err(|err| format!("cannot read lasagna.yaml ({}): {err}", root.display()))?;
    domain_pipeline::adapters::fs_snapshot::enforce_yaml_strict(&raw, "lasagna.yaml")?;
    serde_yml::from_str(&raw).map_err(|err| format!("lasagna.yaml failed schema validation: {err}"))
}

/// L4/L5 delegate runner bound to repo policy: every spawned compiler /
/// test delegate is scrubbed of `containment.isolation.env_scrub` globs
/// and killed past its timeout ceiling (pipeline `OsDelegateRunner`).
pub(crate) fn delegate_runner(cfg: &ResolvedGlobalConfig) -> OsDelegateRunner {
    OsDelegateRunner::new().with_env_scrub(cfg.containment.isolation.env_scrub.clone())
}

/// Persistent module cache for every CLI worker (p3 Agent 4 D1):
/// `DiskCacheStore::open(root/<platform.cache_dir>)` layers
/// `.lasagna/cache/modules/**` on the in-process map so cold runs populate
/// the disk tier and warm runs hit it. A read-only or unwritable cache
/// dir must not fail the check: opening falls back to the ephemeral
/// `MemoryCacheStore` with a stderr WARN (pipeline cache-write errors are
/// already non-fatal; corrupt entries are dropped as misses).
pub(crate) enum ModuleCache {
    Disk(DiskCacheStore),
    Memory(platform_cache::adapters::MemoryCacheStore),
}

impl ModuleCache {
    pub(crate) fn open(root: &Path, cfg: &ResolvedGlobalConfig) -> Self {
        match DiskCacheStore::open(root.join(&cfg.platform.cache_dir)) {
            Ok(store) => ModuleCache::Disk(store),
            Err(err) => {
                eprintln!(
                    "lasagna: WARN disk cache at {} unavailable ({:?}); using the in-memory cache for this run",
                    root.join(&cfg.platform.cache_dir).display(),
                    err
                );
                ModuleCache::Memory(platform_cache::adapters::MemoryCacheStore::default())
            }
        }
    }

    /// The pipeline-side view (`execute_check_full` / `collect_cst_modules`
    /// take `Option<&dyn ModuleCacheHook>`).
    pub(crate) fn hook(&self) -> &dyn kernel_ir::idl::module_ir::ModuleCacheHook {
        match self {
            ModuleCache::Disk(store) => store,
            ModuleCache::Memory(store) => store,
        }
    }

    fn get_lifecycle(&self, key: &[u8; 32]) -> Result<Option<kernel_ir::idl::lifecycle::LifecycleSchema>, kernel_ir::idl::module_ir::CacheError> {
        match self {
            ModuleCache::Disk(store) => ModuleCacheStore::get_lifecycle(store, key),
            ModuleCache::Memory(store) => ModuleCacheStore::get_lifecycle(store, key),
        }
    }

    fn put_lifecycle(&self, key: &[u8; 32], schema: &kernel_ir::idl::lifecycle::LifecycleSchema) -> Result<(), kernel_ir::idl::module_ir::CacheError> {
        match self {
            ModuleCache::Disk(store) => ModuleCacheStore::put_lifecycle(store, key, schema),
            ModuleCache::Memory(store) => ModuleCacheStore::put_lifecycle(store, key, schema),
        }
    }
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

fn locked_state_of(
    root: &Path,
    cfg: &ResolvedGlobalConfig,
    bootstrap_init: bool,
) -> Result<(BTreeMap<String, LockedPreset>, BTreeMap<String, LockedPlugin>), String> {
    let mut presets = BTreeMap::new();
    // Fail closed on an unreadable lockfile (p3 Agent 4 D2): the CLI and
    // MCP readers must behave identically — a configured `lasagna.lock`
    // that cannot be read is a control-plane fault, never silent
    // degradation to empty pins. The single exception is the initial
    // `bootstrap_init` (a fresh repo has no lockfile yet; the scaffolder
    // writes it in the same 2PC batch). A merely missing lockfile on a
    // bootstrapped repo is already faulted by the L0 lockfile-presence
    // gate before this reader runs.
    let raw = match fs::read_to_string(root.join(&cfg.plugins.lockfile)) {
        Ok(raw) => raw,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound && bootstrap_init => {
            return Ok((presets, BTreeMap::new()));
        }
        Err(err) => {
            return Err(format!(
                "cannot read configured lockfile {} ({}): failing closed — empty pins would silently unpin every preset/plugin",
                root.join(&cfg.plugins.lockfile).display(),
                err
            ));
        }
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
    // state instead of being returned empty — `lasagna plugin list|doctor`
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

fn decode_hex_n<const N: usize>(raw: &str) -> Option<[u8; N]> {
    if raw.len() != N * 2 || !raw.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0u8; N];
    hex::decode_to_slice(raw, &mut out).ok()?;
    Some(out)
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

/// Immutable lockfile source URI (`github:`/`git+https:`/`https:`/`local:`),
/// parsed locally since the plugin registry (its former home) was removed.
pub(crate) fn parse_locked_source_uri(raw: &str) -> Result<SourceUri, String> {
    parse_source_uri(raw)
        .ok_or_else(|| format!("lockfile source `{raw}` is floating/unparsable"))
}

fn parse_source_uri(raw: &str) -> Option<SourceUri> {
    if let Some(rest) = raw.strip_prefix("github:") {
        parse_github_uri(rest)
    } else if let Some(rest) = raw.strip_prefix("git+https://") {
        parse_git_https_uri(rest)
    } else if let Some(rest) = raw.strip_prefix("https://") {
        parse_https_uri(rest)
    } else {
        raw.strip_prefix("local:").and_then(parse_local_uri)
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
    Some(SourceUri::GitHub { org: org.to_string(), repo: repo.to_string(), subpath: subpath.map(PathBuf::from), commit_sha })
}

fn parse_git_https_uri(rest: &str) -> Option<SourceUri> {
    let (spec, pin) = split_git_pin(rest)?;
    let commit_sha = decode_hex_n::<20>(pin)?;
    let (url_part, subpath) = split_subpath(spec)?;
    if url_part.is_empty() {
        return None;
    }
    Some(SourceUri::GitHttps { url: format!("https://{url_part}"), subpath: subpath.map(PathBuf::from), commit_sha })
}

fn parse_https_uri(rest: &str) -> Option<SourceUri> {
    let idx = rest.find('#')?;
    let url_part = &rest[..idx];
    let sha256 = decode_hex_n::<32>(rest[idx + 1..].strip_prefix("sha256:")?)?;
    if url_part.is_empty() {
        return None;
    }
    Some(SourceUri::Https { url: format!("https://{url_part}"), sha256 })
}

fn parse_local_uri(rest: &str) -> Option<SourceUri> {
    // Strict local pins (p3 Agent 4 D2, parity with mcp-server.wiring.rs):
    // empty, rooted, and parent-escaping paths are floating/unparsable —
    // the CLI and MCP validators must reject the identical grammar.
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

pub(crate) fn decode_hex32(raw: &str) -> Result<[u8; 32], String> {
    let mut out = [0u8; 32];
    hex::decode_to_slice(raw, &mut out)
        .map_err(|err| format!("malformed sha256 pin `{raw}`: {err}"))?;
    Ok(out)
}
fn assemble_workspace_snapshot(root: &Path, cfg: &ResolvedGlobalConfig) -> Result<WorkspaceSnapshot, String> {
    // Snapshot assembly lives in the pipeline adapter behind
    // SnapshotAssemblerPort (WO-3.3.1); the app binds the lockfile's
    // preset pins into typed locked state.
    let (locked_presets, locked_plugins) = locked_state_of(root, cfg, false)?;
    domain_pipeline::adapters::fs_snapshot::FsSnapshotAssembler
        .assemble_snapshot(root, cfg, &locked_presets, &locked_plugins)
        .map_err(|err| format!("{err:?}"))
}
fn persist_workspace_snapshot(root: &Path, snap: &WorkspaceSnapshot) -> Result<(), String> {
    domain_pipeline::adapters::fs_snapshot::FsSnapshotAssembler
        .persist_snapshot(root, snap)
        .map_err(|err| format!("{err:?}"))
}

pub(crate) struct PrepFault(pub u8, pub String);

pub(crate) fn prepare(root: &Path) -> Result<(ResolvedGlobalConfig, WorkspaceSnapshot), PrepFault> {
    let (cfg, snap, l0_fault) = prepare_inner(root)?;
    match l0_fault {
        Some(fault) => Err(fault),
        None => Ok((cfg, snap)),
    }
}
/// Like `prepare`, but reports whether L0 was clean: a faulted L0 under
/// `--no-fail-fast` warns and continues, and the pipeline must then re-run
/// L0 itself so the fault diagnostics still land in the report; a clean L0
/// is verified once per invocation and skipped downstream.
pub(crate) fn prepare_for_check(
    root: &Path,
    fail_fast: bool,
) -> Result<(ResolvedGlobalConfig, WorkspaceSnapshot, bool), PrepFault> {
    let (cfg, snap, l0_fault) = prepare_inner(root)?;
    match l0_fault {
        Some(fault) if !fail_fast => {
            eprintln!("lasagna: WARN {} (L0; --no-fail-fast continues through L1-L6 per ARCH \u{00a7}9.3)", fault.1);
            Ok((cfg, snap, false))
        }
        Some(fault) => Err(fault),
        None => Ok((cfg, snap, true)),
    }
}
fn prepare_inner(root: &Path) -> Result<(ResolvedGlobalConfig, WorkspaceSnapshot, Option<PrepFault>), PrepFault> {
    // L0 tamper check runs BEFORE parsing lasagna.yaml: a tampered control
    // plane must surface Exit 6 (HARD_LOCK_TAMPER) rather than a parse-driven
    // Exit 1, and nothing may be cached under .lasagna/ until L0 is clean.
    let scope_hook = ContainmentScopeHook;
    let default_locks = [
        ".git/**".to_string(),
        ".lasagna/**".to_string(),
        "lasagna.yaml".to_string(),
        "lasagna.lock".to_string(),
        "AGENTS.md".to_string(),
    ];
    let l0_probe = scope_hook
        .verify_l0_hard_locks(root, &default_locks)
        .map_err(|err| PrepFault(EXIT_FAULT, format!("L0 scope fault: {}", err.message)))?;
    let cfg = match load_config(root) {
        Ok(cfg) => cfg,
        Err(err) => {
            // Tamper precedence (WO Agent 4 task 3): when L0 already flagged a
            // HARD_LOCK_TAMPER (Exit 6), the tampered `lasagna.yaml` may no
            // longer parse, but the tamper is the primary fault — surfacing
            // the parse error would downgrade Exit 6 to Exit 1.
            if let Some(tamper) = l0_probe.iter().find(|diag| {
                diag.severity == kernel_ir::idl::telemetry::Severity::Error && diag.exit_code == 6
            }) {
                return Err(PrepFault(tamper.exit_code, tamper.message.clone()));
            }
            return Err(PrepFault(EXIT_USAGE, err));
        }
    };
    // The pre-config probe already verified the default lock list; the
    // configured list is re-run only for locks it did not cover, so the
    // same L0 does not run twice when the lists agree (as they do here).
    let extra_locks: Vec<String> = cfg
        .containment
        .hard_control_locks
        .iter()
        .filter(|lock| !default_locks.contains(lock))
        .cloned()
        .collect();
    let l0 = if extra_locks.is_empty() {
        Vec::new()
    } else {
        scope_hook
            .verify_l0_hard_locks(root, &extra_locks)
            .map_err(|err| PrepFault(EXIT_FAULT, format!("L0 scope fault: {}", err.message)))?
    };
    let reader = FsWorkspaceReader;
    let l0_files = reader
        .verify_l0_lockfiles(root)
        .map_err(|err| PrepFault(EXIT_FAULT, format!("L0 lockfile fault: {err:?}")))?;
    let has_error = |diags: &[kernel_ir::idl::telemetry::Diagnostic]| {
        diags.iter().any(|d| d.severity == kernel_ir::idl::telemetry::Severity::Error)
    };
    let l0_fault = if has_error(&l0) || has_error(&l0_files) || has_error(&l0_probe) {
        let first = l0_probe
            .iter()
            .chain(l0.iter())
            .chain(l0_files.iter())
            .find(|d| d.severity == kernel_ir::idl::telemetry::Severity::Error);
        let code = first.map(|d| d.exit_code).unwrap_or(EXIT_FAULT);
        let msg = first.map(|d| d.message.clone()).unwrap_or_else(|| "L0 integrity fault".into());
        Some(PrepFault(code, msg))
    } else {
        None
    };
    let snap = assemble_workspace_snapshot(root, &cfg).map_err(|err| PrepFault(EXIT_USAGE, err))?;
    // Snapshot cache persists only after L0 is clean: persisting a snapshot for a
    // tampered tree would write .lasagna/** state that a failed L0 run must not touch.
    if l0_fault.is_none() {
        persist_workspace_snapshot(root, &snap).map_err(|err| PrepFault(EXIT_FAULT, err))?;
    }
    Ok((cfg, snap, l0_fault))
}

pub(crate) fn prep_die(err: PrepFault) -> ExitCode {
    die(err.0, &err.1)
}

pub(crate) fn hex_trace(trace: [u8; 16]) -> String {
    hex::encode(trace)
}

pub(crate) fn format_str(cfg: &ResolvedGlobalConfig, cli_format: Option<&str>) -> String {
    match cli_format {
        Some(f) => f.to_string(),
        None => match cfg.telemetry.default_format {
            ReportFormat::Tty => "tty".into(),
            ReportFormat::AgentJson => "agent-json".into(),
            ReportFormat::Sarif => "sarif".into(),
        },
    }
}

fn synthesize_filename(
    template: &str,
    command: &str,
    scope: &str,
    trace_id: &str,
    ext: &str,
) -> Result<String, String> {
    let known = ["command", "scope", "trace_id", "phase", "timestamp", "ext"];
    let mut out = template.to_string();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close_rel) = after.find('}') else { break };
        let var = &after[..close_rel];
        if !known.contains(&var) {
            return Err(format!("unknown filename_template variable `{var}` (allowed: {known:?})"));
        }
        rest = &after[close_rel + 1..];
        let value = match var {
            "command" => command.to_string(),
            "scope" => scope.to_string(),
            "trace_id" => trace_id.to_string(),
            "phase" => String::new(),
            "timestamp" => std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs().to_string())
                .unwrap_or_default(),
            "ext" => ext.to_string(),
            _ => String::new(),
        };
        out = out.replace(&format!("{{{var}}}"), &value);
    }
    Ok(out)
}

fn ext_of(format: &str) -> &'static str {
    match format {
        "sarif" => "sarif",
        "agent-json" => "json",
        _ => "txt",
    }
}

/// Resolve `target` against the canonical root with the deepest EXISTING
/// ancestor canonicalized (p3 Agent 4 D2): `..` segments and symlinked
/// directory components collapse to the physical path, while the tail the
/// filesystem has not created yet is preserved verbatim so a not-yet-
/// existing `--output domains/foo/new.json` still compares under the unit
/// root guard.
fn canonical_target(canon_root: &Path, target: &Path) -> PathBuf {
    let absolute = if target.is_absolute() {
        target.to_path_buf()
    } else {
        canon_root.join(target)
    };
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    let mut probe = absolute.clone();
    while !probe.exists() {
        let Some(parent) = probe.parent().map(Path::to_path_buf) else {
            break;
        };
        if let Some(name) = probe.file_name() {
            tail.push(name.to_os_string());
        }
        probe = parent;
    }
    let base = fs::canonicalize(&probe).unwrap_or(probe);
    let mut resolved = base;
    for segment in tail.iter().rev() {
        resolved.push(segment);
    }
    resolved
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn write_report(
    root: &Path,
    cfg: &ResolvedGlobalConfig,
    cli_format: Option<&str>,
    command: &str,
    scope: &str,
    trace_id: &str,
    rendered: &str,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
    strip_ansi: bool,
    // Guarded live-source paths: callers pass unit ROOT DIRS (plus, for
    // `check`, the staged live files) — a target under any of them is a
    // live-source write even when the file does not exist yet.
    live_unit_guards: &[PathBuf],
) -> Option<u8> {
    let format = format_str(cfg, cli_format);
    let cli_target = output_path
        .filter(|raw| *raw != "-")
        .map(|raw| raw.to_string())
        .or_else(|| cfg.reporting.output.clone());
    let Some(raw_target) = cli_target else {
        println!("{rendered}");
        return None;
    };
    let target: PathBuf = if raw_target.ends_with('/') {
        let filename = synthesize_filename(
            &cfg.reporting.filename_template,
            command,
            scope,
            trace_id,
            ext_of(&format),
        )
        .map_err(|err| {
            eprintln!("lasagna: {err}");
            err
        })
        .ok()?;
        Path::new(&raw_target).join(filename)
    } else if Path::new(&raw_target).is_dir() {
        let filename = synthesize_filename(
            &cfg.reporting.filename_template,
            command,
            scope,
            trace_id,
            ext_of(&format),
        )
        .map_err(|err| {
            eprintln!("lasagna: {err}");
            err
        })
        .ok()?;
        Path::new(&raw_target).join(filename)
    } else {
        PathBuf::from(raw_target)
    };
    // Canonical comparison basis (p3 Agent 4 D2): lexical-only comparison
    // misses real containment escapes through symlinked roots (`/var` vs
    // `/private/var`) and relative targets. The root is canonicalized and
    // the target's deepest EXISTING ancestor is canonicalized with the
    // non-existing tail re-joined, so the guard evaluates the path the
    // filesystem will actually write. The write itself still goes to the
    // caller's original target path.
    let canon_root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let canon_target = canonical_target(&canon_root, &target);
    if let Err(err) = check_out_of_scope_output(
        &canon_root,
        &canon_target,
        &canon_root.join(&cfg.reporting.output_dir),
        &cfg.containment.hard_control_locks,
        live_unit_guards,
        &cfg.reporting.filename_template,
        allow_out_of_scope,
    ) {
        return match err {
            domain_containment::flow::guard_scope::ContainmentError::LiveSourceOutputTarget(p) => {
                eprintln!("lasagna: live-source output target rejected: {}", p.display());
                Some(1)
            }
            domain_containment::flow::guard_scope::ContainmentError::InvalidFilenameTemplate(t) => {
                eprintln!("lasagna: invalid filename template {t}");
                Some(1)
            }
            domain_containment::flow::guard_scope::ContainmentError::HardLockTamper(p) => {
                eprintln!("lasagna: hard-lock output target rejected: {}", p.display());
                Some(6)
            }
            domain_containment::flow::guard_scope::ContainmentError::ScopeViolation(p) => {
                eprintln!("lasagna: out-of-scope output target rejected: {} (use --allow-out-of-scope-write)", p.display());
                Some(6)
            }
            other => {
                let (code, message) = containment_exit(other);
                eprintln!("lasagna: {message}");
                Some(code)
            }
        };
    }
    match JsonlTelemetrySink::write_report_atomic(
        &target,
        rendered,
        strip_ansi,
        cfg.reporting.atomic_write,
        cfg.reporting.create_parent_dirs,
        cfg.reporting.max_bytes,
    ) {
        Ok(truncated) => {
            if truncated {
                eprintln!(
                    "lasagna: WARN report truncated at max_bytes {} (marked \"truncated\": true)",
                    cfg.reporting.max_bytes
                );
            }
            None
        }
        Err(err) => {
            eprintln!("lasagna: report sink fault: {err:?}");
            Some(7)
        }
    }
}

pub(crate) fn emit_state_footer(format: &str, output_path: Option<&str>, footer: Option<&kernel_ir::idl::telemetry::CheckStateFooter>) {
    let file_sink = output_path.is_some();
    let structured_stdout = output_path.is_none() && (format == "agent-json" || format == "sarif");
    if !(file_sink || structured_stdout) {
        return;
    }
    if let Some(footer) = footer {
        // `--output -` streams the report body to stdout; the deterministic
        // footer must ride the same stream so pipe consumers never have to
        // scrape stderr for it.
        if output_path == Some("-") {
            println!("{}", JsonlTelemetrySink::render_footer(footer));
        } else {
            eprintln!("{}", JsonlTelemetrySink::render_footer(footer));
        }
    }
}

pub(crate) fn graph_of(snap: &WorkspaceSnapshot) -> DomainGraph {
    let mut nodes: Vec<DomainId> = Vec::new();
    let mut edges: Vec<kernel_ir::idl::module_ir::DomainGraphEdge> = Vec::new();
    for unit in snap.units.values() {
        let consumer = DomainId(unit.manifest.id.0.clone());
        nodes.push(consumer.clone());
        for pin in &unit.manifest.depends_on {
            edges.push(kernel_ir::idl::module_ir::DomainGraphEdge {
                from: consumer.clone(),
                to: DomainId(pin.contract_id.0.clone()),
                via_files: Vec::new(),
            });
        }
    }
    DomainGraph { nodes, edges }
}
pub(crate) fn resolve_lifecycle_schema(
    root: &Path,
    snap: &mut WorkspaceSnapshot,
) -> Result<(), String> {
    let lifecycle = LifecycleSddPlugin;
    let cfg_value = serde_json::to_value(&snap.config).map_err(|err| format!("config serialize: {err}"))?;
    let cache = ModuleCache::open(root, &snap.config);
    let mut key_parts: Vec<u8> = Vec::new();
    key_parts.extend_from_slice(snap.config.lifecycle.plugin.as_bytes());
    key_parts.extend_from_slice(snap.config.lifecycle.preset.as_bytes());
    if let Ok(section) = serde_json::to_vec(&snap.config.lifecycle) {
        key_parts.extend_from_slice(&section);
    }
    let key = blake3::hash(&key_parts);
    if let Ok(Some(schema)) = cache.get_lifecycle(key.as_bytes()) {
        snap.lifecycle_schema = schema;
        return Ok(());
    }
    let schema = lifecycle
        .describe(&cfg_value)
        .map_err(|err| err.message)?;
    let _ = cache.put_lifecycle(key.as_bytes(), &schema);
    snap.lifecycle_schema = schema;
    Ok(())
}
pub(crate) fn containment_exit(err: domain_containment::flow::guard_scope::ContainmentError) -> (u8, String) {
    use domain_containment::flow::guard_scope::ContainmentError as E;
    match err {
        E::NotImplemented => (7, "containment adapter not implemented".into()),
        E::HardLockTamper(p) => (6, format!("hard-lock tamper at {}", p.display())),
        E::ScopeViolation(p) => (6, format!("scope violation at {}", p.display())),
        E::LiveSourceOutputTarget(p) => (1, format!("live-source output target {}", p.display())),
        E::InvalidFilenameTemplate(t) => (1, format!("invalid filename template {t}")),
        E::DirtyTreeRequiresForce => (2, "dirty tree requires --force".into()),
        E::GateBlocked(diags) => {
            let first = diags.first().map(|d| d.message.clone()).unwrap_or_default();
            (2, format!("gate blocked: {first}"))
        }
        E::PromoteGateBlocked { blockers, exit_code, .. } => {
            let first = blockers.first().map(|d| d.message.clone()).unwrap_or_default();
            (exit_code, format!("promote gate blocked: {first}"))
        }
        E::PromoteSignatureDenied { reason, .. } => (2, format!("signature denied: {reason}")),
        E::DemoteGateBlocked { blockers, exit_code, .. } => {
            let first = blockers.first().map(|d| d.message.clone()).unwrap_or_default();
            (exit_code, format!("demote gate blocked: {first}"))
        }
        E::DemoteSignatureDenied { reason, .. } => (2, format!("signature denied: {reason}")),
        E::SignatureRequired(reason) => (2, format!("signature required: {reason}")),
        E::SignatureInvalid(reason) => (2, format!("signature invalid: {reason}")),
        E::GitFault(msg) => (7, format!("git fault: {msg}")),
        E::LockBusy => (7, "containment lock busy".into()),
    }
}

/// CLI page/limit window for report-sink adapters (WO Agent 4 task 2):
/// plugins hand their serialized report envelope to the sink; when the CLI
/// carries a page window (the `preset` receipts), `ActionReceiptReport::items`
/// are windowed before the bytes reach the sink.
#[derive(Clone)]
pub(crate) struct SinkPagination {
    pub(crate) page: u32,
    pub(crate) limit: Option<u32>,
    pub(crate) format: String,
}

/// Report sink adapter routing a plugin's JSON report envelope through the
/// CLI report writer (output dir templates, out-of-scope containment).
struct CliReportSink<'a> {
    root: &'a Path,
    cfg: &'a ResolvedGlobalConfig,
    command: &'a str,
    /// The resolved `--format` (p3 Agent 4 D2): the sink used to hardcode
    /// `"json"`, silently ignoring the requested format for extension
    /// synthesis (`report-….{ext}`) and sarif bypass decisions.
    format: String,
    output_path: Option<&'a str>,
    allow_out_of_scope: bool,
    pagination: Option<SinkPagination>,
    /// Unit root dirs: any `--output` target landing under one of them is a
    /// live-source write and is rejected (mirrors `run_check_command`'s
    /// live-file guard, but covering whole unit roots, not just files that
    /// happen to exist today).
    unit_root_guards: Vec<PathBuf>,
}
impl CliReportSink<'_> {
    /// Apply the CLI page window to an `ActionReceiptReport` envelope when
    /// the plugin bytes are one: `items` keeps the requested page and the
    /// receipt's `pagination` state reflects the resolved window (ARCH
    /// §4.0.2 — file sink and `--format sarif` bypasses included). Bytes that
    /// are not a receipt pass through unchanged.
    fn paginate_receipt_bytes(&self, rendered: &str) -> String {
        let Some(pagination) = &self.pagination else {
            return rendered.to_string();
        };
        let Ok(mut receipt) = serde_json::from_str::<kernel_ir::idl::reports::ActionReceiptReport>(rendered) else {
            return rendered.to_string();
        };
        let window = report_page_window(
            self.cfg,
            &pagination.format,
            self.output_path.is_some(),
            pagination.page,
            pagination.limit,
            receipt.items.len(),
        );
        let range = combined_window(receipt.items.len(), 0, window.start, window.end);
        let original_len = receipt.items.len();
        let had_state = receipt.pagination.is_some();
        let windowed = &receipt.items[range];
        let changed = windowed.len() != original_len || window.resolution.page != 1;
        receipt.items = windowed.to_vec();
        JsonlTelemetrySink::apply_pagination(&mut receipt.pagination, &window.resolution);
        if !changed && !had_state {
            // Default window covering the whole receipt: keep the plugin's own
            // bytes (no formatting drift) instead of re-serializing.
            return rendered.to_string();
        }
        serde_json::to_string_pretty(&receipt).unwrap_or_else(|_| rendered.to_string())
    }
}
impl ReportSink for CliReportSink<'_> {
    fn write_report(&self, bytes: &[u8]) -> Result<(), plugin_abi::idl::hooks::PluginErr> {
        let raw = String::from_utf8_lossy(bytes).into_owned();
        let rendered = self.paginate_receipt_bytes(&raw);
        let trace = JsonlTelemetrySink::new_trace_id();
        match write_report(
            self.root,
            self.cfg,
            Some(self.format.as_str()),
            self.command,
            "global",
            &hex_trace(trace),
            &rendered,
            self.output_path,
            self.allow_out_of_scope,
            self.output_path.is_some(),
            &self.unit_root_guards,
        ) {
            Some(code) => Err(plugin_abi::idl::hooks::PluginErr {
                code: "REPORT_SINK_REJECTED".into(),
                message: format!("report sink rejected the output target (exit {code})"),
            }),
            None => Ok(()),
        }
    }
}
/// Statically linked `CommandPlugin`s (p3 Agent 4 D2): the registration
/// table every builtin subcommand dispatch resolves against — the dispatch
/// site no longer hardcodes `CmdScaffolderPlugin`, so a second command
/// plugin joins by extending this one table (spec parity rides on
/// `builtin_command_specs`, which derives from the same list).
const BUILTIN_COMMAND_PLUGINS: [&dyn CommandPlugin; 1] = [&CmdScaffolderPlugin];

fn command_plugin_for(spec: &plugin_abi::idl::hooks::CommandSpec) -> Option<&'static dyn CommandPlugin> {
    BUILTIN_COMMAND_PLUGINS
        .into_iter()
        .find(|plugin| plugin.spec().name == spec.name)
}

pub(crate) fn dispatch_builtin_command(
    spec: &plugin_abi::idl::hooks::CommandSpec,
    root: &Path,
    args: &[String],
    scope: &kernel_ir::idl::telemetry::ExecutionScope,
    output_path: Option<&str>,
    cli_format: Option<&str>,
) -> ExitCode {
    let Some(plugin) = command_plugin_for(spec) else {
        return die(
            EXIT_USAGE,
            &format!("command `{}` is registered in the spec table but has no linked CommandPlugin", spec.name),
        );
    };
    let (cfg, snap) = match prepare(root) {
        Ok(pair) => pair,
        Err(err) => return prep_die(err),
    };
    let sink = CliReportSink {
        root,
        cfg: &cfg,
        command: &spec.name,
        format: format_str(&cfg, cli_format),
        output_path,
        allow_out_of_scope: false,
        pagination: None,
        unit_root_guards: unit_root_guards(&snap),
    };
    let exit = CommandPlugin::run(plugin, args, Some(&snap), Some(scope.clone()), Some(&sink));
    ExitCode::from(exit.0)
}
/// Unit root dirs of every mapped unit — the live-source guard basis for
/// report-sink targets (a path under any of these is a source-tree write).
pub(crate) fn unit_root_guards(snap: &WorkspaceSnapshot) -> Vec<PathBuf> {
    snap.units.values().map(|unit| unit.root_dir.clone()).collect()
}

pub(crate) fn run_scaffolder_command(
    root: &Path,
    argv: &[String],
    cli_format: Option<&str>,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
    pagination: Option<SinkPagination>,
) -> ExitCode {
    let (cfg, snap) = match prepare(root) {
        Ok(pair) => pair,
        Err(err) => return prep_die(err),
    };
    run_scaffolder_with_snapshot(root, argv, &cfg, &snap, cli_format, output_path, allow_out_of_scope, pagination)
}

fn run_scaffolder_with_snapshot(
    root: &Path,
    argv: &[String],
    cfg: &ResolvedGlobalConfig,
    snap: &WorkspaceSnapshot,
    cli_format: Option<&str>,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
    pagination: Option<SinkPagination>,
) -> ExitCode {
    let sink = CliReportSink {
        root,
        cfg,
        command: "scaffold",
        format: format_str(cfg, cli_format),
        output_path,
        allow_out_of_scope,
        pagination,
        unit_root_guards: unit_root_guards(snap),
    };
    let exit = CommandPlugin::run(&CmdScaffolderPlugin, argv, Some(snap), None, Some(&sink));
    ExitCode::from(exit.0)
}

/// Bootstrap `lasagna init` on a repo with no prior `lasagna.yaml`
/// (ARCH §8.7): `prepare` cannot load a control plane that does not exist
/// yet, so the scaffolder's default control plane template is parsed into
/// the resolved config, a synthesized snapshot (`repo_root = root`) is
/// assembled around it, and the scaffolder's 2PC batch carries the
/// `lasagna.yaml` / `lasagna.lock` / day-1 baseline synthesis (codegendrop
/// Agent 4 pairs with the scaffolder side). The returned snapshot hands
/// the post-commit verification check a freshly loadable control plane.
/// p3stab A4-T2: the bootstrap config itself is flag-aware — the topology
/// flags off the raw init argv are spliced into the default control plane
/// before it is parsed, so the synthesized snapshot matches what the flow
/// commits.
#[allow(clippy::too_many_arguments)]
pub(crate) fn bootstrap_init(
    root: &Path,
    argv: &[String],
    output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    let flag_plan = match plugin_cmd_scaffolder::parse_init_flag_plan(argv) {
        Ok(plan) => plan,
        Err(err) => return die(EXIT_USAGE, &err),
    };
    let plane_yaml = plugin_cmd_scaffolder::apply_init_flags_to_control_plane(
        plugin_cmd_scaffolder::default_control_plane_yaml(),
        &flag_plan,
    );
    let cfg: ResolvedGlobalConfig = match serde_yml::from_str(&plane_yaml) {
        Ok(cfg) => cfg,
        Err(err) => return die(EXIT_USAGE, &format!("default control plane template is not schema-valid: {err}")),
    };
    let (presets, plugins) = match locked_state_of(root, &cfg, true) {
        Ok(pair) => pair,
        Err(err) => return die(EXIT_USAGE, &err),
    };
    let mut snap = match domain_pipeline::adapters::fs_snapshot::FsSnapshotAssembler
        .assemble_snapshot(root, &cfg, &presets, &plugins)
    {
        Ok(snap) => snap,
        Err(err) => return die(EXIT_USAGE, &format!("snapshot assembly fault: {err:?}")),
    };
    if let Err(err) = resolve_lifecycle_schema(root, &mut snap) {
        return die(EXIT_LIFECYCLE, &err);
    }
    run_scaffolder_with_snapshot(root, argv, &cfg, &snap, None, output_path, allow_out_of_scope, None)
}
/// Does the repo have a resolvable git HEAD (a commit whose tree the L0
/// scope verification can diff against)? `.git/HEAD` either points at a
/// ref with a stamped commit or carries a detached sha.
pub(crate) fn has_git_head(root: &Path) -> bool {
    let head = fs::read_to_string(root.join(".git").join("HEAD")).unwrap_or_default();
    let head = head.trim();
    if head.len() == 40 && head.chars().all(|c| c.is_ascii_hexdigit()) {
        return true;
    }
    let Some(branch) = head.strip_prefix("ref: refs/heads/") else {
        return false;
    };
    let branch = branch.trim();
    if root.join(".git").join("refs").join("heads").join(branch).is_file() {
        return true;
    }
    fs::read_to_string(root.join(".git").join("packed-refs"))
        .map(|packed| {
            packed
                .lines()
                .any(|line| line.ends_with(&format!("refs/heads/{branch}")) && !line.starts_with('#'))
        })
        .unwrap_or(false)
}
pub(crate) fn builtin_command_specs() -> Vec<CommandSpec> {
    BUILTIN_COMMAND_PLUGINS
        .into_iter()
        .map(|plugin| plugin.spec())
        .collect()
}

/// `format_str` without a loaded config: the scaffolder path runs before a
/// config is pinned in `run_scaffolder_command`, and the CLI flag wins over
/// every default when it is set (the window only needs the sarif-bypass
/// decision, which needs the requested format string).
pub(crate) fn format_str_cfg(cli_format: Option<&str>) -> String {
    cli_format.map(str::to_string).unwrap_or_else(|| "tty".to_string())
}
