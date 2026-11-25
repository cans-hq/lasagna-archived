use std::path::{Path, PathBuf};

use domain_containment::adapters::gix_worktree::{
    gix_containment_ports, GixScopeHook, GixWorktreeAdapter, SshSignerAdapter,
};
use domain_containment::flow::guard_scope::run_sweep_batch;
use domain_containment::flow::transition::execute_promote;
use domain_pipeline::adapters::fs_workspace::{
    os_pipeline_ports, FsWorkspaceReader, OsDelegateRunner, RayonTreeSitterPool,
};
use domain_pipeline::flow::run_check::{
    collect_workspace_modules, execute_check_full, load_workspace_snapshot,
};
use domain_pipeline::flow::stage_dispatch::run_l1_to_l3_static;
use domain_plugin_registry::adapters::fs_registry::{fs_registry_ports, FsRegistryStore};
use domain_plugin_registry::flow::discover::{plugin_binary_path, verify_locked_plugins};
use domain_sandbox::adapters::stdio_sandbox::{os_sandbox_ports, OsStdioSandbox};
use domain_sandbox::flow::dispatch_cmd::SandboxPorts;
use domain_sandbox::flow::dispatch_rule::run_rule_plugin_batch;
use kernel_ir::idl::lifecycle::{CapabilitySpec, PhaseId};
use kernel_ir::idl::module_ir::{DomainGraph, ParsedModule};
use kernel_ir::idl::telemetry::{CheckOptions, Diagnostic, ExecutionScope, PipelineLayer, Severity};
use kernel_ir::idl::workspace::DomainId;
use platform_telemetry::adapters::audit_jsonl::JsonlTelemetrySink;
use plugin_abi::idl::hooks::{
    CommandPlugin, ContextPlugin, ContextSlice, ContextTier, ContractDiffHook, HookBundle,
    LanguagePlugin, LifecyclePlugin, PromoteOpts, RulePlugin, SyncPlugin,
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

pub const MCP_TOOLS: &[&str] = &[
    "lasagna_ctx",
    "lasagna_check",
    "lasagna_promote",
    "lasagna_sweep",
    "lasagna_contract_diff",
    "lasagna_contract_pin",
];

pub fn list_tool_names() -> &'static [&'static str] {
    MCP_TOOLS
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
            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, Some(&RayonTreeSitterPool));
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
            let opts = CheckOptions {
                scope: parse_scope(args),
                fail_fast: args.get("fail_fast").and_then(Value::as_bool).unwrap_or(true),
                strict: args.get("strict").and_then(Value::as_bool).unwrap_or(false),
                base_ref: args.get("base").and_then(Value::as_str).map(String::from),
                page: args.get("page").and_then(Value::as_u64).unwrap_or(1) as u32,
                limit: args.get("limit").and_then(Value::as_u64).unwrap_or(snap.config.reporting.pagination.default_page_size as u64) as u32,
                tokens: args.get("tokens").and_then(Value::as_bool).unwrap_or(false),
                all: args.get("all").and_then(Value::as_bool).unwrap_or(false),
                units_page: args.get("units_page").and_then(Value::as_u64).unwrap_or(1) as u32,
                bypass_pagination: false,
                no_sync: args.get("no_sync").and_then(Value::as_bool).unwrap_or(false),
                frozen: args.get("frozen").and_then(Value::as_bool).unwrap_or(false),
                trace_id: JsonlTelemetrySink::new_trace_id(),
                prune_baseline: false,
                prune_reason: None,
                hard_control_locks: snap.config.containment.hard_control_locks.clone(),
            };
            execute_check_full(root, &opts, &p_ports, &hooks, Some(&GixScopeHook), None)
                .map(|r| serde_json::to_value(r).unwrap_or_else(|e| json!({ "error": e.to_string() })))
                .map_err(|e| (-32000, format!("{e:?}")))
        }
        "lasagna_sweep" => {
            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None);
            let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
            let c_ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
            run_sweep_batch(root, &root.join(".lasagna/.lock"), &root.join(&snap.config.containment.sweep.quarantine_dir), &[], &ExecutionScope::Global, &snap.config.containment.sweep.auto_purge_patterns, &c_ports)
                .map(|m| serde_json::to_value(m).unwrap_or_else(|e| json!({ "error": e.to_string() })))
                .map_err(|e| (-32000, format!("{e:?}")))
        }
        "lasagna_ctx" => {
            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None);
            let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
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
                target_domain: args.get("unit").and_then(Value::as_str).map(|s| DomainId(s.into())),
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
            let uid = args.get("unit").and_then(Value::as_str).ok_or((-32602, "missing unit".into()))?;
            let ph = args.get("phase").and_then(Value::as_str).ok_or((-32602, "missing phase".into()))?;
            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None);
            let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
            let unit = snap.units.values().find(|u| u.manifest.id.0 == uid).ok_or((-32602, "unknown unit".into()))?;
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
            let opts = PromoteOpts { wave: None, dry_run: args.get("dry_run").and_then(Value::as_bool).unwrap_or(true) };
            let c_ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
            execute_promote(root, &root.join(".lasagna/.lock"), unit, &PhaseId(ph.into()), &opts, false, None, lc, &graph, &snap, &c_ports, Some(&sink), sync)
                .map(|o| serde_json::to_value(o.plan).unwrap_or_else(|e| json!({ "error": e.to_string() })))
                .map_err(|e| (-32000, format!("{e:?}")))
        }
        "lasagna_contract_diff" => {
            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None);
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
            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None);
            let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
            let contract = args.get("contract_id").and_then(Value::as_str).ok_or((-32602, "missing contract_id".into()))?;
            let reason = args.get("reason").and_then(Value::as_str).unwrap_or("mcp_pin");
            let mut argv = vec!["contract".into(), "pin".into(), contract.into(), "--reason".into(), reason.into()];
            if let Some(s) = args.get("scope").and_then(Value::as_str) {
                argv.extend(["--scope".into(), s.into()]);
            }
            let cmd: &dyn CommandPlugin = enabled(&snap.config.plugins.builtin_enabled, "cmd-scaffolder")
                .then_some(&CmdScaffolderPlugin as &dyn CommandPlugin)
                .ok_or((-32000, "cmd-scaffolder disabled".into()))?;
            let code = cmd.run(&argv, Some(&snap), None, None);
            Ok(json!({ "exit_code": code.0 }))
        }
        _ => Err((-32601, format!("unknown tool: {tool}"))),
    }
}
