use std::path::{Path, PathBuf};

use domain_containment::adapters::gix_worktree::{
    gix_containment_ports, GixScopeHook, GixWorktreeAdapter, SshSignerAdapter,
};
use domain_containment::flow::guard_scope::{run_sweep_report, sync_harness_files};
use domain_containment::flow::transition::{execute_promote, execute_promote_wave};
use domain_pipeline::adapters::fs_workspace::{
    os_pipeline_ports, FsWorkspaceReader, FsWorkspaceWriter, OsDelegateRunner, RayonTreeSitterPool,
};
use domain_pipeline::flow::run_check::{
    collect_workspace_modules, execute_check_full, load_workspace_snapshot,
};
use domain_pipeline::flow::stage_dispatch::run_l1_to_l3_static;
use domain_plugin_registry::adapters::fs_registry::{fs_registry_ports, FsRegistryStore};
use domain_plugin_registry::flow::discover::{
    load_verified_index, plugin_binary_path, read_lockfile_manifest, route_external_command,
    verify_locked_plugins,
};
use domain_sandbox::adapters::stdio_sandbox::{os_sandbox_ports, OsStdioSandbox};
use domain_sandbox::flow::dispatch_cmd::{run_cmd_plugin, SandboxPorts};
use domain_sandbox::flow::dispatch_rule::run_rule_plugin_batch;
use kernel_ir::idl::config::PaginationConfig;
use kernel_ir::idl::lifecycle::{CapabilitySpec, PhaseId};
use kernel_ir::idl::module_ir::{DomainGraph, ParsedModule};
use kernel_ir::idl::telemetry::{CheckOptions, Diagnostic, ExecutionScope, PipelineLayer, Severity};
use kernel_ir::idl::workspace::{DomainId, UnitId, WorkspaceSnapshot};
use platform_cache::adapters::fs_store::FsCacheStore;
use platform_telemetry::adapters::audit_jsonl::JsonlTelemetrySink;
use plugin_abi::idl::hooks::{
    CommandPlugin, ContextPlugin, ContextSlice, ContextTier, ContractDiffHook, HookBundle,
    LanguagePlugin, LifecyclePlugin, PromoteOpts, RepoMapSummary, RepoMapUnitEntry, RulePlugin,
    SyncPlugin,
};
use plugin_abi::idl::wire::InitRequest;
use plugin_cmd_scaffolder::CmdScaffolderPlugin;
use plugin_ctx_bpe::CtxBpePlugin;
use plugin_lang_go::LangGoPlugin;
use plugin_lang_python::LangPythonPlugin;
use plugin_lang_rust::LangRustPlugin;
use plugin_lang_typescript::LangTypeScriptPlugin;
use plugin_lifecycle_sdd::LifecycleSddPlugin;
use plugin_rule_dag_purity::RuleDagPurityPlugin;
use plugin_rule_topology::RuleTopologyPlugin;
use plugin_sync_harnesses::SyncHarnessesPlugin;
use serde_json::{json, Value};

const KERNEL_ABI_VERSION: &str = env!("CARGO_PKG_VERSION");

pub enum McpTransport {
    Stdio,
    Sse(String),
}

pub fn resolve_transport(root: &Path, stdio: bool, sse: Option<&str>) -> McpTransport {
    if let Some(addr) = sse {
        return McpTransport::Sse(addr.into());
    }
    if stdio {
        return McpTransport::Stdio;
    }
    let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None, None);
    if let Ok(snap) = load_workspace_snapshot(root, &p_ports) {
        if snap.config.telemetry.mcp.transport == "sse" {
            return McpTransport::Sse(snap.config.telemetry.mcp.sse_bind);
        }
    }
    McpTransport::Stdio
}

pub fn list_tool_definitions(root: &Path) -> Vec<Value> {
    let mut tools = vec![
        json!({ "name": "lasagna_ctx", "description": "Pack token-budgeted unit/contract context", "inputSchema": { "type": "object", "properties": { "domain": { "type": "string" }, "unit": { "type": "string" }, "contracts_all": { "type": "boolean" }, "layer": { "type": "string" }, "tier": { "type": "string" }, "budget": { "type": "boolean" }, "cursor": { "type": "string" } } } }),
        json!({ "name": "lasagna_check", "description": "Run L0-L6 fail-fast governance check", "inputSchema": { "type": "object", "properties": { "scope": { "type": "string" }, "strict": { "type": "boolean" }, "fail_fast": { "type": "boolean" }, "base": { "type": "string" }, "tokens": { "type": "boolean" }, "prune_baseline": { "type": "boolean" }, "reason": { "type": "string" }, "no_sync": { "type": "boolean" }, "frozen": { "type": "boolean" }, "page": { "type": "integer" }, "limit": { "type": "integer" }, "all": { "type": "boolean" }, "units_page": { "type": "integer" } } } }),
        json!({ "name": "lasagna_promote", "description": "Verify target phase gates and promote unit or wave", "inputSchema": { "type": "object", "required": ["phase"], "properties": { "unit": { "type": "string" }, "wave": { "type": "string" }, "phase": { "type": "string" }, "dry_run": { "type": "boolean" }, "sign": { "type": "boolean" }, "sig": { "type": "string" } } } }),
        json!({ "name": "lasagna_sweep", "description": "Quarantine out-of-scope or legacy debris", "inputSchema": { "type": "object", "properties": { "scope": { "type": "string" }, "restore": { "type": "string" }, "force": { "type": "boolean" }, "reason": { "type": "string" } } } }),
        json!({ "name": "lasagna_contract_diff", "description": "Compute semantic contract AST diff and blast radius", "inputSchema": { "type": "object", "properties": { "base": { "type": "string" }, "target": { "type": "string" }, "allow_contract_change": { "type": "boolean" } } } }),
        json!({ "name": "lasagna_contract_pin", "description": "Update consumer contract ABI hash pins", "inputSchema": { "type": "object", "required": ["contract_id"], "properties": { "contract_id": { "type": "string" }, "scope": { "type": "string" }, "all": { "type": "boolean" }, "reason": { "type": "string" } } } }),
    ];
    let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None, None);
    if let Ok(snap) = load_workspace_snapshot(root, &p_ports) {
        let reg_ports = fs_registry_ports(&FsRegistryStore, None);
        if let Ok(idx) = load_verified_index(&reg_ports, &root.join(&snap.config.plugins.index_cache)) {
            for cmd in idx.commands {
                tools.push(json!({
                    "name": format!("lasagna_cmd_{}", cmd.name),
                    "description": cmd.about,
                    "inputSchema": { "type": "object", "properties": { "args": { "type": "array", "items": { "type": "string" } } } }
                }));
            }
        }
    }
    tools
}

fn parse_scope(args: &Value) -> ExecutionScope {
    match args.get("scope").and_then(Value::as_str) {
        None | Some("global") => ExecutionScope::Global,
        Some(s) if s.starts_with("app:") => ExecutionScope::App { target: s[4..].into() },
        Some(s) if s.starts_with("wave:") => ExecutionScope::Wave { target: s[5..].into() },
        Some(s) => ExecutionScope::Domain { target: s.into() },
    }
}

fn enabled(list: &[String], id: &str) -> bool {
    list.is_empty() || list.iter().any(|x| x == id)
}

fn builtin_languages(enabled_ids: &[String]) -> Vec<&'static dyn LanguagePlugin> {
    let all: [(&str, &'static dyn LanguagePlugin); 4] = [
        ("lang-rust", &LangRustPlugin),
        ("lang-typescript", &LangTypeScriptPlugin),
        ("lang-go", &LangGoPlugin),
        ("lang-python", &LangPythonPlugin),
    ];
    all.into_iter().filter(|(id, _)| enabled(enabled_ids, id)).map(|(_, p)| p).collect()
}

fn builtin_rules<'a>(enabled_ids: &[String]) -> Vec<&'a dyn RulePlugin> {
    let all: [(&str, &'a dyn RulePlugin); 2] = [
        ("rule-topology", &RuleTopologyPlugin),
        ("rule-dag-purity", &RuleDagPurityPlugin),
    ];
    all.into_iter().filter(|(id, _)| enabled(enabled_ids, id)).map(|(_, p)| p).collect()
}

struct SandboxedRulePlugin<'a> {
    id: String,
    bin_path: PathBuf,
    caps: CapabilitySpec,
    env_scrub: Vec<String>,
    timeout_ms: u64,
    init: InitRequest,
    ports: SandboxPorts<'a>,
}

impl RulePlugin for SandboxedRulePlugin<'_> {
    fn target_layer(&self) -> PipelineLayer {
        PipelineLayer::L3
    }

    fn evaluate(&self, batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
        run_rule_plugin_batch(&self.bin_path, &self.caps, &self.env_scrub, self.timeout_ms, &self.init, batch.to_vec(), cfg.clone(), &self.ports)
            .unwrap_or_else(|err| vec![Diagnostic {
                rule_id: "PLUGIN_SANDBOX_FAULT".into(),
                severity: Severity::Error,
                domain: None,
                file: self.bin_path.clone(),
                span: None,
                message: format!("{}: {err:?}", self.id),
                agent_fix_hint: "lasagna plugin doctor".into(),
                exit_code: 7,
                pipeline_layer: PipelineLayer::L0,
                unit: Some(self.id.clone()),
                phase: None,
                symbol: None,
                snippet: None,
                actions: Vec::new(),
            }])
    }
}

pub fn dispatch_tool_call(root: &Path, tool: &str, args: &Value) -> Result<Value, (i64, String)> {
    match tool {
        "lasagna_check" => {
            let writer = FsWorkspaceWriter;
            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, Some(&RayonTreeSitterPool), Some(&writer));
            let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
            let reg_ports = fs_registry_ports(&FsRegistryStore, None);
            let download_dir = root.join(&snap.config.plugins.remote.download_dir);
            let lock = verify_locked_plugins(&root.join(&snap.config.plugins.lockfile), &download_dir, &reg_ports)
                .map_err(|e| (-32000, format!("{e:?}")))?;
            let stdio_sandbox = OsStdioSandbox;
            let ext_rules: Vec<SandboxedRulePlugin<'_>> = snap.config.plugins.external_enabled.iter()
                .filter(|e| e.hooks.iter().any(|h| h == "RulePlugin"))
                .filter_map(|e| {
                    let entry = lock.plugins.get(&e.id)?;
                    Some(SandboxedRulePlugin {
                        id: e.id.clone(),
                        bin_path: plugin_binary_path(&download_dir, &e.id),
                        caps: entry.capabilities.clone(),
                        env_scrub: snap.config.containment.isolation.env_scrub.clone(),
                        timeout_ms: snap.config.plugins.sandbox.stdio_process_timeout_ms,
                        init: InitRequest {
                            abi_version: KERNEL_ABI_VERSION.into(),
                            repo_root: root.to_path_buf(),
                            plugin_config: snap.config.plugin_configs.get(&e.id).cloned().unwrap_or_default(),
                            active_domains: snap.units.values().map(|u| u.manifest.id.clone()).collect(),
                        },
                        ports: os_sandbox_ports(&stdio_sandbox),
                    })
                })
                .collect();
            let langs = builtin_languages(&snap.config.plugins.builtin_enabled);
            let mut rules = builtin_rules(&snap.config.plugins.builtin_enabled);
            rules.extend(ext_rules.iter().map(|r| r as &dyn RulePlugin));
            let sink = JsonlTelemetrySink::new(root.join(&snap.config.telemetry.audit_log));
            let lc = (snap.config.lifecycle.plugin == "lifecycle-sdd").then_some(&LifecycleSddPlugin as &dyn LifecyclePlugin);
            let sync = enabled(&snap.config.plugins.builtin_enabled, "sync-harnesses").then_some(&SyncHarnessesPlugin as &dyn SyncPlugin);
            let cdiff = enabled(&snap.config.plugins.builtin_enabled, "rule-dag-purity").then_some(&RuleDagPurityPlugin as &dyn ContractDiffHook);
            let hooks = HookBundle {
                languages: &langs,
                rules: &rules,
                lifecycle: lc,
                telemetry: Some(&sink),
                sync,
                contract_diff: cdiff,
            };
            let page = args.get("page").and_then(Value::as_u64).unwrap_or(1) as u32;
            let req_limit = args.get("limit").and_then(Value::as_u64).map(|v| v as u32);
            if page == 0 || req_limit == Some(0) {
                return Err((-32602, "page and limit must be >= 1".into()));
            }
            let prune_baseline = args.get("prune_baseline").and_then(Value::as_bool).unwrap_or(false);
            let prune_reason = args.get("reason").and_then(Value::as_str).map(String::from);
            if prune_baseline && prune_reason.as_deref().is_none_or(|r| r.trim().is_empty()) {
                return Err((-32602, "prune_baseline requires non-empty reason".into()));
            }
            let pag_cfg: &PaginationConfig = &snap.config.reporting.pagination;
            let pag_probe = JsonlTelemetrySink::resolve_pagination(page, req_limit, 1, 0, "agent-json", false, pag_cfg);
            let opts = CheckOptions {
                scope: parse_scope(args),
                fail_fast: args.get("fail_fast").and_then(Value::as_bool).unwrap_or(snap.config.pipeline.fail_fast),
                strict: args.get("strict").and_then(Value::as_bool).unwrap_or(false),
                base_ref: args.get("base").and_then(Value::as_str).map(String::from),
                page,
                limit: pag_probe.effective_limit,
                tokens: args.get("tokens").and_then(Value::as_bool).unwrap_or(false),
                all: args.get("all").and_then(Value::as_bool).unwrap_or(false),
                units_page: args.get("units_page").and_then(Value::as_u64).unwrap_or(1) as u32,
                bypass_pagination: false,
                no_sync: args.get("no_sync").and_then(Value::as_bool).unwrap_or(false),
                frozen: args.get("frozen").and_then(Value::as_bool).unwrap_or(false),
                trace_id: JsonlTelemetrySink::new_trace_id(),
                prune_baseline,
                prune_reason,
                hard_control_locks: snap.config.containment.hard_control_locks.clone(),
            };
            let mut cache = FsCacheStore::new(root.join(&snap.config.platform.cache_dir));
            cache.domain_config_hash = snap.resolver_configs_hash;
            cache.preset_sha256 = snap.locked_presets.values().next().map(|p| p.sha256).unwrap_or([0u8; 32]);
            cache.resolver_configs_hash = snap.resolver_configs_hash;
            cache.external_contracts_hash = snap.external_contracts_hash;
            cache.plugin_abi_hash = snap.locked_plugins.values().next().map(|p| p.sha256).unwrap_or([0u8; 32]);
            execute_check_full(root, &opts, &p_ports, &hooks, Some(&GixScopeHook), Some(&cache))
                .map(|mut r| {
                    let pag = JsonlTelemetrySink::resolve_pagination(page, req_limit, r.diagnostics_page.total_pages, r.diagnostics_page.total_diagnostics, "agent-json", false, pag_cfg);
                    JsonlTelemetrySink::apply_pagination(&mut r.pagination, &pag);
                    if r.exit_code == 0 && !opts.no_sync && !opts.strict {
                        if let Some(sp) = sync { let _ = sync_check_harnesses(root, &snap, sp); }
                    }
                    r
                })
                .map(|r| serde_json::to_value(r).unwrap_or_else(|e| json!({ "error": e.to_string() })))
                .map_err(|e| (-32000, format!("{e:?}")))
        }
        "lasagna_sweep" => {
            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None, None);
            let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
            let c_ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
            let scope = parse_scope(args);
            let restore = args.get("restore").and_then(Value::as_str);
            let force = args.get("force").and_then(Value::as_bool).unwrap_or(false);
            let reason = args.get("reason").and_then(Value::as_str);
            let sink = JsonlTelemetrySink::new(root.join(&snap.config.telemetry.audit_log));
            let tid = JsonlTelemetrySink::new_trace_id();
            run_sweep_report(root, &root.join(".lasagna/.lock"), &root.join(&snap.config.containment.sweep.quarantine_dir), &scope, &snap.config.containment.sweep.auto_purge_patterns, restore, tid, &c_ports, force, reason, Some(&sink))
                .map(|m| serde_json::to_value(m).unwrap_or_else(|e| json!({ "error": e.to_string() })))
                .map_err(|e| (-32000, format!("{e:?}")))
        }
        "lasagna_ctx" => {
            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None, None);
            let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
            let target_dom = args.get("domain").or_else(|| args.get("unit")).and_then(Value::as_str);
            let contracts_all = args.get("contracts_all").and_then(Value::as_bool).unwrap_or(false);
            if target_dom.is_none() && !contracts_all {
                return Err((-32602, "missing domain/unit or contracts_all".into()));
            }
            let modules = collect_workspace_modules(&snap, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
            let tier = match args.get("tier").and_then(Value::as_str) {
                Some("full") => ContextTier::Full,
                Some("sigs") => ContextTier::Sigs,
                Some("used") => ContextTier::Used,
                _ => ContextTier::Auto,
            };
            let layer = args.get("layer").and_then(Value::as_str).and_then(|l| serde_json::from_str(&format!("\"{l}\"")).ok());
            let slice = ContextSlice {
                trace_id: JsonlTelemetrySink::new_trace_id(),
                target_domain: target_dom.map(|s| DomainId(s.into())),
                layer,
                tier,
                budget_only: args.get("budget").and_then(Value::as_bool).unwrap_or(false),
                cursor: args.get("cursor").and_then(Value::as_str).map(String::from),
                config: snap.config, modules, contracts: snap.contracts.into_values().collect(),
            };
            let ctx: &dyn ContextPlugin = enabled(&slice.config.plugins.builtin_enabled, "ctx-bpe")
                .then_some(&CtxBpePlugin as &dyn ContextPlugin)
                .ok_or((-32000, "ctx-bpe disabled".into()))?;
            ctx
                .serialize(&slice)
                .map(|r| serde_json::to_value(r).unwrap_or_else(|e| json!({ "error": e.to_string() })))
                .map_err(|e| (-32000, e.message))
        }
        "lasagna_promote" => {
            let uid = args.get("unit").and_then(Value::as_str);
            let wave = args.get("wave").and_then(Value::as_str);
            if uid.is_none() && wave.is_none() {
                return Err((-32602, "missing unit or wave".into()));
            }
            let ph = args.get("phase").and_then(Value::as_str).ok_or((-32602, "missing phase".into()))?;
            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None, None);
            let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
            let sink = JsonlTelemetrySink::new(root.join(&snap.config.telemetry.audit_log));
            let langs = builtin_languages(&snap.config.plugins.builtin_enabled);
            let rules = builtin_rules(&snap.config.plugins.builtin_enabled);
            let lc: &dyn LifecyclePlugin = (snap.config.lifecycle.plugin == "lifecycle-sdd")
                .then_some(&LifecycleSddPlugin as &dyn LifecyclePlugin)
                .ok_or((-32000, format!("unknown lifecycle plugin: {}", snap.config.lifecycle.plugin)))?;
            let sync = enabled(&snap.config.plugins.builtin_enabled, "sync-harnesses").then_some(&SyncHarnessesPlugin as &dyn SyncPlugin);
            let cdiff = enabled(&snap.config.plugins.builtin_enabled, "rule-dag-purity").then_some(&RuleDagPurityPlugin as &dyn ContractDiffHook);
            let hooks = HookBundle { languages: &langs, rules: &rules, lifecycle: Some(lc), telemetry: Some(&sink), sync, contract_diff: cdiff };
            let modules = collect_workspace_modules(&snap, &p_ports).unwrap_or_default();
            let graph = run_l1_to_l3_static(root, &hooks, &modules, &snap).map(|(_, g)| g).unwrap_or(DomainGraph { nodes: Vec::new(), edges: Vec::new() });
            let opts = PromoteOpts { wave: wave.map(|w| PhaseId(w.into())), dry_run: args.get("dry_run").and_then(Value::as_bool).unwrap_or(true) };
            let sign = args.get("sign").and_then(Value::as_bool).unwrap_or(false);
            let sig = args.get("sig").and_then(Value::as_str).map(Path::new);
            let c_ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
            if let Some(id) = uid {
                let unit = snap.units.values().find(|u| u.manifest.id.0 == id).ok_or((-32602, "unknown unit".into()))?;
                execute_promote(root, &root.join(".lasagna/.lock"), unit, &PhaseId(ph.into()), &opts, sign, sig, lc, &graph, &snap, &c_ports, Some(&sink), sync)
                    .map(|o| serde_json::to_value(o.plan).unwrap_or_else(|e| json!({ "error": e.to_string() })))
                    .map_err(|e| (-32000, format!("{e:?}")))
            } else {
                execute_promote_wave(root, &root.join(".lasagna/.lock"), &PhaseId(ph.into()), &opts, sign, sig, lc, &graph, &snap, &c_ports, Some(&sink), sync)
                    .map(|os| serde_json::to_value(os.into_iter().map(|o| o.plan).collect::<Vec<_>>()).unwrap_or_else(|e| json!({ "error": e.to_string() })))
                    .map_err(|e| (-32000, format!("{e:?}")))
            }
        }
        "lasagna_contract_diff" => {
            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None, None);
            let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
            let base = args.get("base").and_then(Value::as_str).unwrap_or("HEAD~1");
            let target = args.get("target").and_then(Value::as_str);
            let allow = args.get("allow_contract_change").and_then(Value::as_bool).unwrap_or(false);
            let diff_hook: &dyn ContractDiffHook = enabled(&snap.config.plugins.builtin_enabled, "rule-dag-purity")
                .then_some(&RuleDagPurityPlugin as &dyn ContractDiffHook)
                .ok_or((-32000, "rule-dag-purity disabled".into()))?;
            let report = diff_hook.diff_contracts(base, target, allow, &snap);
            serde_json::to_value(report).map_err(|e| (-32000, e.to_string()))
        }
        "lasagna_contract_pin" => {
            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None, None);
            let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
            let contract = args.get("contract_id").and_then(Value::as_str).ok_or((-32602, "missing contract_id".into()))?;
            let reason = args.get("reason").and_then(Value::as_str).unwrap_or("mcp_pin");
            let mut argv = vec!["contract".into(), "pin".into(), contract.into(), "--reason".into(), reason.into()];
            if let Some(s) = args.get("scope").and_then(Value::as_str) {
                argv.extend(["--scope".into(), s.into()]);
            }
            if args.get("all").and_then(Value::as_bool).unwrap_or(false) {
                argv.push("--all".into());
            }
            let cmd: &dyn CommandPlugin = enabled(&snap.config.plugins.builtin_enabled, "cmd-scaffolder")
                .then_some(&CmdScaffolderPlugin as &dyn CommandPlugin)
                .ok_or((-32000, "cmd-scaffolder disabled".into()))?;
            let code = cmd.run(&argv, Some(&snap), None, None);
            Ok(json!({ "exit_code": code.0 }))
        }
        tool if tool.starts_with("lasagna_cmd_") => {
            let verb = &tool["lasagna_cmd_".len()..];
            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None, None);
            let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
            let reg_ports = fs_registry_ports(&FsRegistryStore, None);
            let idx = load_verified_index(&reg_ports, &root.join(&snap.config.plugins.index_cache))
                .map_err(|e| (-32000, format!("{e:?}")))?;
            let spec = route_external_command(&idx, verb).ok_or((-32601, format!("unknown command: {verb}")))?;
            let lock = read_lockfile_manifest(&reg_ports, &root.join(&snap.config.plugins.lockfile))
                .map_err(|e| (-32000, format!("{e:?}")))?;
            let entry = lock.plugins.get(&spec.plugin_id).ok_or((-32000, "missing lockfile entry".into()))?;
            let bin = plugin_binary_path(&root.join(&snap.config.plugins.remote.download_dir), &spec.plugin_id);
            let cmd_args: Vec<String> = args.get("args").and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
                .unwrap_or_default();
            let init = InitRequest {
                abi_version: KERNEL_ABI_VERSION.into(),
                repo_root: root.to_path_buf(),
                plugin_config: snap.config.plugin_configs.get(&spec.plugin_id).cloned().unwrap_or_default(),
                active_domains: snap.units.values().map(|u| u.manifest.id.clone()).collect(),
            };
            let s_ports = os_sandbox_ports(&OsStdioSandbox);
            run_cmd_plugin(&bin, &entry.capabilities, &snap.config.containment.isolation.env_scrub, snap.config.plugins.sandbox.stdio_process_timeout_ms, &init, verb.into(), cmd_args, &s_ports)
                .map(|c| json!({ "exit_code": c.0 }))
                .map_err(|e| (-32000, format!("{e:?}")))
        }
        _ => Err((-32601, format!("unknown tool: {tool}"))),
    }
}

fn sync_check_harnesses(root: &Path, snap: &WorkspaceSnapshot, sync: &dyn SyncPlugin) -> Result<(), ()> {
    let entries = snap.units.values().map(|u| RepoMapUnitEntry {
        unit: UnitId(u.manifest.id.0.clone()),
        phase: u.manifest.phase.clone(),
        depends_on: u.manifest.depends_on.iter().map(|d| d.contract_id.clone()).collect(),
    }).collect();
    let body = sync.render_fence(&RepoMapSummary { units: entries, config: snap.config.clone() });
    let updates: Vec<(PathBuf, String)> = sync.target_files(root).into_iter().map(|p| (p, body.clone())).collect();
    let c_ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
    sync_harness_files(&updates, &c_ports).map_err(|_| ())
}
