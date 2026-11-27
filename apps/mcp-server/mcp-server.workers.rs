//! MCP tool workers: thin composition over the shared domain flows (the
//! same adapters `apps/cli` binds; WO-3.3.1 moved the snapshot assembler
//! behind `SnapshotAssemblerPort` so both apps share it).
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use kernel_ir::idl::telemetry::{CheckOptions, ExecutionScope};
use serde_json::{json, Value};

use domain_containment::adapters::gix_worktree::{GixWorktreeAdapter, SshSignerAdapter};
use domain_containment::flow::guard_scope::ContainmentPorts;
use domain_containment::flow::transition::execute_promote;
use domain_pipeline::adapters::fs_snapshot::{
    enforce_yaml_strict, FsSnapshotAssembler,
};
use domain_pipeline::adapters::fs_workspace::{
    FsWorkspaceReader, OsDelegateRunner, RayonTreeSitterPool,
};
use domain_pipeline::adapters::{SnapshotAssemblerPort, WorkspaceReaderPort};
use domain_pipeline::flow::run_check::{execute_check_full, PipelinePorts};
use domain_pipeline::flow::stage_dispatch::collect_cst_modules;
use domain_plugin_registry::flow::discover::parse_locked_source_uri;
use plugin_abi::idl::hooks::{
    CommandPlugin, ContextPlugin, ContextSlice, ContextTier, ContractDiffHook, HookBundle,
    LanguagePlugin, RulePlugin,
};
use plugin_cmd_scaffolder::CmdScaffolderPlugin;
use plugin_ctx_bpe::CtxBpePlugin;
use plugin_lang_go::LangGoPlugin;
use plugin_lang_python::LangPythonPlugin;
use plugin_lang_rust::LangRustPlugin;
use plugin_lang_typescript::LangTypeScriptPlugin;
use plugin_lifecycle_sdd::LifecycleSddPlugin;
use plugin_rule_dag_purity::RuleDagPurityPlugin;
use plugin_rule_topology::{RuleTopologyCstPlugin, RuleTopologyPlugin};

use domain_containment::ContainmentScopeHook;
use plugin_abi::idl::hooks::ScopeVerifyHook;
use platform_cache::adapters::fs_store::{FsCacheStore, ModuleCacheStore};
use platform_telemetry::adapters::audit_jsonl::JsonlTelemetrySink;

const IO_FAULT: i64 = -32603;
const USAGE_FAULT: i64 = -32602;

struct Prepared {
    cfg: kernel_ir::idl::config::ResolvedGlobalConfig,
    snap: kernel_ir::idl::workspace::WorkspaceSnapshot,
}

fn usage(message: impl Into<String>) -> (i64, String) {
    (USAGE_FAULT, message.into())
}

fn fault(message: impl Into<String>) -> (i64, String) {
    (IO_FAULT, message.into())
}

fn arg_str(args: &Value, key: &str) -> Option<String> {
    args.get(key).and_then(Value::as_str).map(str::to_string)
}

fn arg_bool(args: &Value, key: &str) -> bool {
    args.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn prepare(root: &Path) -> Result<Prepared, (i64, String)> {
    let raw = std::fs::read_to_string(root.join("lasagna.yaml"))
        .map_err(|err| fault(format!("cannot read lasagna.yaml ({}): {err}", root.display())))?;
    enforce_yaml_strict(&raw, "lasagna.yaml").map_err(fault)?;
    let cfg: kernel_ir::idl::config::ResolvedGlobalConfig = serde_yml::from_str(&raw)
        .map_err(|err| usage(format!("lasagna.yaml failed schema validation: {err}")))?;
    let (presets, plugins) = super::wiring::locked_state_of(root, &cfg).map_err(usage)?;
    let snap = FsSnapshotAssembler
        .assemble_snapshot(root, &cfg, &presets, &plugins)
        .map_err(|err| fault(format!("snapshot assembly fault: {err:?}")))?;
    Ok(Prepared { cfg, snap })
}

fn mounted_hooks<'a>() -> HookBundle<'a> {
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
        telemetry: None,
        sync: None,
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
    let runner = OsDelegateRunner;
    let cst_pool = RayonTreeSitterPool;
    let ports = PipelinePorts::new(&reader, &runner, Some(&cst_pool), None, Some(prepared.snap.clone()));
    let cache = FsCacheStore::new(root.join(&prepared.cfg.platform.cache_dir));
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
    let report = execute_check_full(root, &opts, &ports, &mounted_hooks(), Some(&ContainmentScopeHook), Some(&cache))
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
    let runner = OsDelegateRunner;
    let cst_pool = RayonTreeSitterPool;
    let hooks = mounted_hooks();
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

pub fn tool_promote(root: &Path, args: &Value) -> Result<Value, (i64, String)> {
    let mut prepared = prepare(root)?;
    let Some(unit_id) = arg_str(args, "unit") else {
        return Err(usage("lasagna_promote requires a `unit` argument"));
    };
    let Some(phase) = arg_str(args, "phase") else {
        return Err(usage("lasagna_promote requires a `phase` argument"));
    };
    let target = kernel_ir::idl::lifecycle::PhaseId(phase);
    let cfg_value = serde_json::to_value(&prepared.cfg).map_err(|err| fault(format!("config serialize: {err}")))?;
    prepared.snap.lifecycle_schema = plugin_abi::idl::hooks::LifecyclePlugin::describe(&LifecycleSddPlugin, &cfg_value)
        .map_err(|err| fault(format!("lifecycle describe fault: {}", err.message)))?;
    let unit = prepared
        .snap
        .units
        .get(&kernel_ir::idl::workspace::UnitId(unit_id.clone()))
        .cloned()
        .ok_or_else(|| usage(format!("unit `{unit_id}` not found")))?;
    let lock_path = root.join(".lasagna/.lock");
    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    for unit in prepared.snap.units.values() {
        let consumer = kernel_ir::idl::workspace::DomainId(unit.manifest.id.0.clone());
        nodes.push(consumer.clone());
        for pin in &unit.manifest.depends_on {
            edges.push(kernel_ir::idl::module_ir::DomainGraphEdge {
                from: consumer.clone(),
                to: kernel_ir::idl::workspace::DomainId(pin.contract_id.0.clone()),
                via_files: Vec::new(),
            });
        }
    }
    let graph = kernel_ir::idl::module_ir::DomainGraph { nodes, edges };
    let worktree = GixWorktreeAdapter;
    let signer = SshSignerAdapter;
    let ports = ContainmentPorts::new(&worktree, &signer);
    let opts = plugin_abi::idl::hooks::PromoteOpts { wave: None, dry_run: arg_bool(args, "dry_run") };
    let outcome = execute_promote(
        root,
        &lock_path,
        &unit,
        &target,
        &opts,
        false,
        None,
        &LifecycleSddPlugin,
        &graph,
        &prepared.snap,
        &ports,
        None,
        None,
    )
    .map_err(|err| fault(format!("promote fault: {err:?}")))?;
    Ok(json!({ "from": outcome.plan.from_phase.0, "to": outcome.plan.to_phase.0, "dry_run": arg_bool(args, "dry_run") }))
}

pub fn tool_sweep(root: &Path, args: &Value) -> Result<Value, (i64, String)> {
    let prepared = prepare(root)?;
    let lock_path = root.join(".lasagna/.lock");
    let quarantine_dir = root.join(&prepared.cfg.containment.sweep.quarantine_dir);
    let worktree = GixWorktreeAdapter;
    let signer = SshSignerAdapter;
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

pub fn tool_contract_diff(root: &Path, args: &Value) -> Result<Value, (i64, String)> {
    let prepared = prepare(root)?;
    let base = arg_str(args, "base").unwrap_or_else(|| "HEAD".into());
    let report = RuleDagPurityPlugin.diff_contracts(&base, arg_str(args, "target").as_deref(), false, &prepared.snap);
    let exit_code = u32::from(report.exit_code);
    Ok(json!({ "exit_code": exit_code, "report": serde_json::to_value(&report).unwrap_or(Value::Null) }))
}

pub fn tool_contract_pin(root: &Path, args: &Value) -> Result<Value, (i64, String)> {
    let prepared = prepare(root)?;
    let Some(contract) = arg_str(args, "contract") else {
        return Err(usage("lasagna_contract_pin requires a `contract` argument"));
    };
    let mut argv = vec!["contract".to_string(), "pin".to_string(), contract];
    if arg_bool(args, "all") {
        argv.push("--all".to_string());
    } else if let Some(scope) = arg_str(args, "scope") {
        argv.push("--scope".to_string());
        argv.push(scope);
    } else {
        return Err(usage("lasagna_contract_pin requires `scope` or `all`"));
    }
    let exit = CmdScaffolderPlugin.run(&argv, Some(&prepared.snap), None, None);
    let exit_code = u32::from(exit.0);
    Ok(json!({ "exit_code": exit_code, "committed": exit_code == 0 }))
}
