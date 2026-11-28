//! MCP tool workers: thin composition over the shared domain flows (the
//! same adapters `apps/cli` binds; WO-3.3.1 moved the snapshot assembler
//! behind `SnapshotAssemblerPort` so both apps share it). The contract
//! tools live in `mcp-server.contracts.rs` and the promote tool in
//! `mcp-server.promote.rs` (one tool family per flat file).
use std::path::{Path, PathBuf};

use kernel_ir::idl::audit::TelemetrySink;
use kernel_ir::idl::telemetry::{CheckOptions, ExecutionScope, Severity};
use serde_json::{json, Value};

use domain_containment::adapters::gix_worktree::{DetachedSignerAdapter, GixWorktreeAdapter};
use domain_containment::flow::guard_scope::ContainmentPorts;
use domain_pipeline::adapters::fs_snapshot::{
    enforce_yaml_strict, FsSnapshotAssembler,
};
use domain_pipeline::adapters::fs_workspace::{
    FsWorkspaceReader, FsWorkspaceWriter, OsDelegateRunner, RayonTreeSitterPool,
};
use domain_pipeline::adapters::{SnapshotAssemblerPort, WorkspaceReaderPort};
use domain_pipeline::flow::run_check::{execute_check_full, PipelinePorts};
use domain_pipeline::flow::stage_dispatch::collect_cst_modules;
use plugin_abi::idl::hooks::{
    ContextPlugin, ContextSlice, ContextTier, HookBundle, LanguagePlugin, LifecyclePlugin,
    RulePlugin,
};
use plugin_ctx_bpe::CtxBpePlugin;
use plugin_lang_go::LangGoPlugin;
use plugin_lang_python::LangPythonPlugin;
use plugin_lang_rust::LangRustPlugin;
use plugin_lang_typescript::LangTypeScriptPlugin;
use plugin_lifecycle_sdd::LifecycleSddPlugin;
use plugin_rule_dag_purity::RuleDagPurityPlugin;
use plugin_rule_topology::{RuleTopologyCstPlugin, RuleTopologyPlugin};
use plugin_sync_harnesses::SyncHarnessesPlugin;

use domain_containment::ContainmentScopeHook;
use platform_cache::adapters::memory_store::MemoryCacheStore;
use platform_telemetry::adapters::audit_jsonl::JsonlTelemetrySink;

const IO_FAULT: i64 = -32603;
pub(crate) const USAGE_FAULT: i64 = -32602;

pub(crate) struct Prepared {
    pub(crate) cfg: kernel_ir::idl::config::ResolvedGlobalConfig,
    pub(crate) snap: kernel_ir::idl::workspace::WorkspaceSnapshot,
}

pub(crate) fn usage(message: impl Into<String>) -> (i64, String) {
    (USAGE_FAULT, message.into())
}

pub(crate) fn fault(message: impl Into<String>) -> (i64, String) {
    (IO_FAULT, message.into())
}

pub(crate) fn arg_str(args: &Value, key: &str) -> Option<String> {
    args.get(key).and_then(Value::as_str).map(str::to_string)
}

pub(crate) fn arg_bool(args: &Value, key: &str) -> bool {
    args.get(key).and_then(Value::as_bool).unwrap_or(false)
}

pub(crate) fn prepare(root: &Path) -> Result<Prepared, (i64, String)> {
    // L0 tamper check runs BEFORE parsing lasagna.yaml (p3stab A4-T3,
    // matching apps/cli/cli.wiring.rs::prepare_inner): a tampered control
    // plane must surface the L0 tamper (HARD_LOCK_TAMPER, exit 6
    // semantics) instead of a downstream parse fault, and nothing reads
    // `lasagna.yaml` before L0 is clean.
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
        .map_err(|err| fault(format!("L0 scope fault: {}", err.message)))?;
    let raw = std::fs::read_to_string(root.join("lasagna.yaml"))
        .map_err(|err| fault(format!("cannot read lasagna.yaml ({}): {err}", root.display())))?;
    enforce_yaml_strict(&raw, "lasagna.yaml").map_err(fault)?;
    let cfg: kernel_ir::idl::config::ResolvedGlobalConfig = match serde_yml::from_str(&raw) {
        Ok(cfg) => cfg,
        Err(err) => {
            // Tamper precedence: when L0 already flagged a HARD_LOCK_TAMPER
            // (exit 6), the tampered `lasagna.yaml` may no longer parse —
            // the tamper is the primary fault, not the parse error.
            if let Some(tamper) = l0_probe
                .iter()
                .find(|diag| diag.severity == Severity::Error && diag.exit_code == 6)
            {
                return Err(fault(format!(
                    "HARD_LOCK_TAMPER (L0, exit {}): {}",
                    tamper.exit_code, tamper.message
                )));
            }
            return Err(usage(format!("lasagna.yaml failed schema validation: {err}")));
        }
    };
    // Configured locks beyond the defaults are verified once more (the
    // pre-config probe already covered the default list).
    let extra_locks: Vec<String> = cfg
        .containment
        .hard_control_locks
        .iter()
        .filter(|lock| !default_locks.contains(lock))
        .cloned()
        .collect();
    let reader = FsWorkspaceReader;
    let l0_extra = if extra_locks.is_empty() {
        Vec::new()
    } else {
        scope_hook
            .verify_l0_hard_locks(root, &extra_locks)
            .map_err(|err| fault(format!("L0 scope fault: {}", err.message)))?
    };
    let l0_files = reader
        .verify_l0_lockfiles(root)
        .map_err(|err| fault(format!("L0 lockfile fault: {err:?}")))?;
    if l0_probe.iter().chain(l0_extra.iter()).chain(l0_files.iter()).any(|diag| diag.severity == Severity::Error) {
        let first = l0_probe
            .iter()
            .chain(l0_extra.iter())
            .chain(l0_files.iter())
            .find(|diag| diag.severity == Severity::Error)
            .expect("error diagnostic present");
        return Err(fault(format!(
            "L0 integrity fault (exit {}): {}",
            first.exit_code, first.message
        )));
    }
    let (presets, plugins) = super::wiring::locked_state_of(root, &cfg).map_err(usage)?;
    let mut snap = FsSnapshotAssembler
        .assemble_snapshot(root, &cfg, &presets, &plugins)
        .map_err(|err| fault(format!("snapshot assembly fault: {err:?}")))?;
    // The assembled snapshot carries an empty lifecycle schema (phases are
    // resolved by LifecycleSddPlugin.describe); without this, tool_ctx's
    // CtxBpePlugin.serialize sees no phases and writable_now/locked come
    // out blank. Every tool shares the resolved schema via prepare().
    let cfg_value = serde_json::to_value(&cfg).map_err(|err| fault(format!("config serialize: {err}")))?;
    snap.lifecycle_schema = LifecyclePlugin::describe(&LifecycleSddPlugin, &cfg_value)
        .map_err(|err| fault(format!("lifecycle describe fault: {}", err.message)))?;
    Ok(Prepared { cfg, snap })
}

/// L4/L5 delegate runner bound to repo policy (env scrub from config),
/// mirroring the CLI composition root.
fn delegate_runner(cfg: &kernel_ir::idl::config::ResolvedGlobalConfig) -> OsDelegateRunner {
    OsDelegateRunner::new().with_env_scrub(cfg.containment.isolation.env_scrub.clone())
}

pub(crate) fn mounted_hooks<'a>(telemetry: Option<&'a JsonlTelemetrySink>) -> HookBundle<'a> {
    let languages: &'a [&'a dyn LanguagePlugin] =
        &[&LangRustPlugin, &LangTypeScriptPlugin, &LangGoPlugin, &LangPythonPlugin];
    let rules: &'a [&'a dyn RulePlugin] = &[
        &RuleTopologyPlugin,
        &RuleTopologyCstPlugin,
        &RuleDagPurityPlugin,
        &plugin_rule_dag_purity::RuleDagPurityCstPlugin,
        &CtxBpePlugin,
    ];
    HookBundle {
        languages,
        rules,
        lifecycle: Some(&LifecycleSddPlugin),
        telemetry: telemetry.map(|sink| sink as &dyn TelemetrySink),
        sync: Some(&SyncHarnessesPlugin),
        contract_diff: Some(&RuleDagPurityPlugin),
    }
}

pub fn tool_check(root: &Path, args: &Value) -> Result<Value, (i64, String)> {
    let prepared = prepare(root)?;
    let scope_raw = arg_str(args, "scope").unwrap_or_else(|| "global".into());
    let scope = match scope_raw.as_str() {
        "global" => ExecutionScope::Global,
        raw if raw.starts_with("app:") => ExecutionScope::App { target: raw[4..].to_string() },
        raw => ExecutionScope::Domain { target: raw.to_string() },
    };
    let reader = FsWorkspaceReader;
    let runner = delegate_runner(&prepared.cfg);
    let cst_pool = RayonTreeSitterPool;
    // The workspace writer rides the same ports as the CLI composition
    // root: MCP `lasagna_check` refreshes REPO_MAP.md, syncs harness fences
    // and validates `--strict` identically to `lasagna check` instead of
    // running a write-blind check (codegendrop Agent 4).
    let writer = FsWorkspaceWriter;
    let telemetry = JsonlTelemetrySink::new(root.join(&prepared.cfg.telemetry.audit_log));
    let ports = PipelinePorts::new(&reader, &runner, Some(&cst_pool), Some(&writer), Some(prepared.snap.clone()))
        .with_affected_dirty(arg_bool(args, "affected"));
    let cache = MemoryCacheStore::default();
    let opts = CheckOptions {
        scope,
        fail_fast: true,
        strict: arg_bool(args, "strict"),
        base_ref: arg_str(args, "base"),
        page: 1,
        limit: 50,
        tokens: false,
        all: true,
        units_page: 1,
        bypass_pagination: false,
        no_sync: true,
        frozen: false,
        trace_id: JsonlTelemetrySink::new_trace_id(),
        prune_baseline: false,
        prune_reason: None,
        hard_control_locks: prepared.cfg.containment.hard_control_locks.clone(),
    };
    let report = execute_check_full(root, &opts, &ports, &mounted_hooks(Some(&telemetry)), Some(&ContainmentScopeHook), Some(&cache))
        .map_err(|err| fault(format!("check fault: {err:?}")))?;
    let exit_code = u32::from(report.exit_code);
    Ok(json!({ "exit_code": exit_code, "report": serde_json::to_value(&report).unwrap_or(Value::Null) }))
}

pub fn tool_ctx(root: &Path, args: &Value) -> Result<Value, (i64, String)> {
    let prepared = prepare(root)?;
    let Some(domain) = arg_str(args, "domain") else {
        return Err(usage("lasagna_ctx requires a `domain` argument"));
    };
    let reader = FsWorkspaceReader;
    let runner = delegate_runner(&prepared.cfg);
    let cst_pool = RayonTreeSitterPool;
    let hooks = mounted_hooks(None);
    let ports = PipelinePorts::new(&reader, &runner, Some(&cst_pool), None, Some(prepared.snap.clone()));
    let baseline = reader
        .load_baseline(root)
        .map_err(|err| fault(format!("baseline read fault: {err:?}")))?;
    let baseline_digest = *blake3::hash(&serde_json::to_vec(&baseline).unwrap_or_default()).as_bytes();
    let modules = collect_cst_modules(&ports, &hooks, &prepared.snap, None, Some(baseline_digest))
        .map_err(|err| fault(format!("module staging fault: {err:?}")))?
        .0;
    let tier = match arg_str(args, "tier").as_deref() {
        Some("full") => ContextTier::Full,
        Some("sigs") => ContextTier::Sigs,
        Some("used") => ContextTier::Used,
        _ => ContextTier::Auto,
    };
    let slice = ContextSlice {
        trace_id: JsonlTelemetrySink::new_trace_id(),
        target_domain: Some(kernel_ir::idl::workspace::DomainId(domain)),
        layer: None,
        tier,
        budget_only: arg_bool(args, "budget"),
        cursor: arg_str(args, "cursor"),
        config: prepared.cfg.clone(),
        modules,
        contracts: Vec::new(),
        root: root.to_path_buf(),
        lifecycle_schema: prepared.snap.lifecycle_schema.clone(),
    };
    let report = CtxBpePlugin
        .serialize(&slice)
        .map_err(|err| fault(format!("ctx pack fault: {}", err.message)))?;
    let exit_code = u32::from(report.exit_code);
    Ok(json!({ "exit_code": exit_code, "report": serde_json::to_value(&report).unwrap_or(Value::Null) }))
}

pub fn tool_sweep(root: &Path, args: &Value) -> Result<Value, (i64, String)> {
    let prepared = prepare(root)?;
    let lock_path = root.join(".lasagna/.lock");
    let quarantine_dir = root.join(&prepared.cfg.containment.sweep.quarantine_dir);
    let worktree = GixWorktreeAdapter;
    let signer = DetachedSignerAdapter;
    let ports = ContainmentPorts::new(&worktree, &signer);
    let telemetry = JsonlTelemetrySink::new(root.join(&prepared.cfg.telemetry.audit_log));
    let patterns = prepared.cfg.containment.sweep.auto_purge_patterns.clone();
    let legacy_paths: Vec<PathBuf> = prepared.cfg.topology.legacy_paths.iter().map(PathBuf::from).collect();
    let hard_locks = prepared.cfg.containment.hard_control_locks.clone();
    let unit_specs = domain_pipeline::flow::stage_dispatch::unit_specs_of(&prepared.snap);
    let report = domain_containment::flow::guard_scope::run_sweep_report(
        root,
        &lock_path,
        &quarantine_dir,
        &ExecutionScope::Global,
        &patterns,
        &legacy_paths,
        &hard_locks,
        &unit_specs,
        arg_str(args, "restore").as_deref(),
        JsonlTelemetrySink::new_trace_id(),
        &ports,
        arg_bool(args, "force"),
        arg_str(args, "reason").as_deref(),
        Some(&telemetry),
    )
    .map_err(|err| fault(format!("sweep fault: {err:?}")))?;
    let exit_code = u32::from(report.exit_code);
    Ok(json!({ "exit_code": exit_code, "quarantine_id": report.quarantine_id, "report": serde_json::to_value(&report).unwrap_or(Value::Null) }))
}

/// `lasagna_domain_add` (p3stab A4-T3 MCP tool parity): the scaffolder's
/// `domain add` flow through the shared composition (the CLI routes the same
/// CmdScaffolderPlugin; the 2PC commit rides the scaffolder's IO port).
pub fn tool_domain_add(root: &Path, args: &Value) -> Result<Value, (i64, String)> {
    let prepared = prepare(root)?;
    let Some(id) = arg_str(args, "id") else {
        return Err(usage("lasagna_domain_add requires an `id` argument"));
    };
    let mut argv = vec!["domain".to_string(), "add".to_string(), id];
    if let Some(lang) = arg_str(args, "lang") {
        argv.push("--lang".to_string());
        argv.push(lang);
    }
    if let Some(layout) = arg_str(args, "layout") {
        argv.push("--layout".to_string());
        argv.push(layout);
    }
    let exit = plugin_abi::idl::hooks::CommandPlugin::run(
        &plugin_cmd_scaffolder::CmdScaffolderPlugin,
        &argv,
        Some(&prepared.snap),
        None,
        None,
    );
    let code = exit.0;
    if code == 0 {
        Ok(json!({
            "exit_code": code,
            "domain": argv[2],
            "committed": ["manifest.yaml", "AGENT.md", "REPO_MAP.md"],
        }))
    } else {
        Err((USAGE_FAULT, format!("domain add failed (exit {code})")))
    }
}

/// `lasagna_preset` (p3stab A4-T3 MCP tool parity): preset list / validate
/// / pin through the scaffolder flow.
pub fn tool_preset(root: &Path, args: &Value) -> Result<Value, (i64, String)> {
    let prepared = prepare(root)?;
    let verb = arg_str(args, "verb").unwrap_or_else(|| "list".to_string());
    let mut argv = vec!["preset".to_string(), verb.clone()];
    if let Some(preset) = arg_str(args, "preset") {
        argv.push(preset);
    }
    let exit = plugin_abi::idl::hooks::CommandPlugin::run(
        &plugin_cmd_scaffolder::CmdScaffolderPlugin,
        &argv,
        Some(&prepared.snap),
        None,
        None,
    );
    let code = exit.0;
    if code == 0 {
        Ok(json!({
            "exit_code": code,
            "verb": verb,
            "locked_presets": prepared.snap.locked_presets.keys().cloned().collect::<Vec<_>>(),
        }))
    } else {
        Err((USAGE_FAULT, format!("preset `{verb}` failed (exit {code})")))
    }
}

/// `lasagna_plugin` (p3stab A4-T3 MCP tool parity): `list` (built-ins +
/// locked plugin ledger) or `doctor` (offline/immutable pin health; a zero
/// sha256 digest on a locked entry is a fault).
pub fn tool_plugin(root: &Path, args: &Value) -> Result<Value, (i64, String)> {
    let prepared = prepare(root)?;
    let verb = arg_str(args, "verb").unwrap_or_else(|| "list".to_string());
    match verb.as_str() {
        "list" => {
            let builtins: Vec<String> = prepared.cfg.plugins.builtin_enabled.clone();
            let locked: Vec<Value> = prepared
                .snap
                .locked_plugins
                .values()
                .map(|plugin| json!({
                    "id": plugin.id,
                    "sha256": hex::encode(plugin.sha256),
                    "hooks": plugin.hooks.iter().map(|h| format!("{h:?}")).collect::<Vec<_>>(),
                }))
                .collect();
            Ok(json!({ "exit_code": 0, "builtin": builtins, "locked": locked }))
        }
        "doctor" => {
            let mut rows: Vec<Value> = prepared
                .cfg
                .plugins
                .builtin_enabled
                .iter()
                .map(|id| json!({ "id": id, "runtime": "builtin", "passed": true, "diagnostic": "statically linked, built-in enabled" }))
                .collect();
            let mut faults: Vec<String> = Vec::new();
            for plugin in prepared.snap.locked_plugins.values() {
                let zero_digest = plugin.sha256.iter().all(|byte| *byte == 0);
                if zero_digest {
                    faults.push(format!("plugin `{}`: zero sha256 digest (unpinned)", plugin.id));
                }
                rows.push(json!({
                    "id": plugin.id,
                    "runtime": "locked",
                    "passed": !zero_digest,
                    "diagnostic": if zero_digest { "zero sha256 digest (unpinned)" } else { "immutable pin ok" },
                }));
            }
            let exit_code = if faults.is_empty() { 0 } else { 7 };
            Ok(json!({
                "exit_code": exit_code,
                "lockfile": prepared.cfg.plugins.lockfile,
                "offline": true,
                "rows": rows,
                "faults": faults,
            }))
        }
        other => Err(usage(format!(
            "unknown plugin verb `{other}` (list|doctor)"
        ))),
    }
}
