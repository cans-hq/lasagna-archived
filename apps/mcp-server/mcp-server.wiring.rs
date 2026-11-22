use std::path::{Path, PathBuf};

use domain_containment::adapters::gix_worktree::{GixWorktreeAdapter, SshSignerAdapter};
use domain_containment::flow::guard_scope::{
    run_sweep_batch, verify_l0_hard_locks, verify_l6_scope_and_locks_batch,
};
use domain_containment::flow::transition::execute_promote;
use domain_pipeline::adapters::fs_workspace::{
    CheckOptions, FsWorkspaceReader, HookBundle, OsDelegateRunner, PipelineError,
    RayonTreeSitterPool, ScopeVerifyPort, WorkspaceReaderPort,
};
use domain_pipeline::flow::run_check::execute_check_full;
use domain_pipeline::flow::stage_dispatch::run_l1_to_l3_static;
use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::DomainGraph;
use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, UnitScopeSpec};
use kernel_ir::idl::workspace::DomainId;
use platform_telemetry::adapters::audit_jsonl::JsonlTelemetrySink;
use plugin_abi::idl::hooks::{CommandPlugin, ContextPlugin, ContextSlice, ContextTier, ContractDiffHook, LanguagePlugin, PromoteOpts, RulePlugin};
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

struct McpScopeBridge<'a>(&'a GixWorktreeAdapter);

impl<'a> ScopeVerifyPort for McpScopeBridge<'a> {
    fn verify_l0_hard_locks(&self, root: &Path, hard_locks: &[String]) -> Result<Vec<Diagnostic>, PipelineError> {
        verify_l0_hard_locks(root, hard_locks, self.0).map_err(|e| PipelineError::LockTamper(format!("{e:?}")))
    }
    fn verify_l6_scope_batch(&self, root: &Path, scope: &ExecutionScope, units: &[UnitScopeSpec], legacy_paths: &[PathBuf]) -> Result<Vec<Diagnostic>, PipelineError> {
        verify_l6_scope_and_locks_batch(root, scope, units, legacy_paths, self.0).map_err(|e| PipelineError::LockTamper(format!("{e:?}")))
    }
}

pub fn dispatch_tool_call(root: &Path, tool: &str, args: &Value) -> Result<Value, (i64, String)> {
    match tool {
        "lasagna_check" => {
            let langs: [&dyn LanguagePlugin; 4] = [&LangRustPlugin, &LangTypeScriptPlugin, &LangGoPlugin, &LangPythonPlugin];
            let rules: [&dyn RulePlugin; 2] = [&RuleTopologyPlugin, &RuleDagPurityPlugin];
            let sink = JsonlTelemetrySink::new(root.join(".lasagna/audit/events.jsonl"));
            let hooks = HookBundle { languages: &langs, rules: &rules, lifecycle: Some(&LifecycleSddPlugin), telemetry: Some(&sink), sync: Some(&SyncHarnessesPlugin), contract_diff: Some(&RuleDagPurityPlugin) };
            let opts = CheckOptions {
                scope: parse_scope(args),
                fail_fast: args.get("fail_fast").and_then(Value::as_bool).unwrap_or(true),
                strict: args.get("strict").and_then(Value::as_bool).unwrap_or(false),
                base_ref: args.get("base").and_then(Value::as_str).map(String::from),
                page: args.get("page").and_then(Value::as_u64).unwrap_or(1) as u32,
                limit: args.get("limit").and_then(Value::as_u64).unwrap_or(50) as u32,
                tokens: args.get("tokens").and_then(Value::as_bool).unwrap_or(false),
                all: args.get("all").and_then(Value::as_bool).unwrap_or(false),
                units_page: args.get("units_page").and_then(Value::as_u64).unwrap_or(1) as u32,
                bypass_pagination: false,
                no_sync: args.get("no_sync").and_then(Value::as_bool).unwrap_or(false),
                frozen: args.get("frozen").and_then(Value::as_bool).unwrap_or(false),
                trace_id: JsonlTelemetrySink::new_trace_id(),
                prune_baseline: false,
                prune_reason: None,
            };
            let worktree = GixWorktreeAdapter;
            execute_check_full(root, &opts, &FsWorkspaceReader, &OsDelegateRunner, &hooks, Some(&RayonTreeSitterPool), Some(&McpScopeBridge(&worktree)), None)
                .map(|r| serde_json::to_value(r).unwrap_or_else(|e| json!({ "error": e.to_string() })))
                .map_err(|e| (-32000, format!("{e:?}")))
        }
        "lasagna_sweep" => {
            run_sweep_batch(root, &root.join(".lasagna/quarantine"), &[], &ExecutionScope::Global, &[], &GixWorktreeAdapter)
                .map(|m| serde_json::to_value(m).unwrap_or_else(|e| json!({ "error": e.to_string() })))
                .map_err(|e| (-32000, format!("{e:?}")))
        }
        "lasagna_ctx" => {
            let snap = FsWorkspaceReader.load_snapshot(root).map_err(|e| (-32000, format!("{e:?}")))?;
            let modules = FsWorkspaceReader.collect_modules(&snap).map_err(|e| (-32000, format!("{e:?}")))?;
            let tier = match args.get("tier").and_then(Value::as_str) {
                Some("full") => ContextTier::Full,
                Some("sigs") => ContextTier::Sigs,
                Some("used") => ContextTier::Used,
                _ => ContextTier::Auto,
            };
            let layer = args.get("layer").and_then(Value::as_str).and_then(|l| serde_json::from_str(&format!("\"{l}\"")).ok());
            let slice = ContextSlice {
                target_domain: args.get("unit").and_then(Value::as_str).map(|s| DomainId(s.into())),
                layer,
                tier,
                cursor: args.get("cursor").and_then(Value::as_str).map(String::from),
                config: snap.config, modules, contracts: snap.contracts.into_values().collect(),
            };
            CtxBpePlugin
                .serialize(&slice)
                .map(|r| serde_json::to_value(r).unwrap_or_else(|e| json!({ "error": e.to_string() })))
                .map_err(|e| (-32000, e.message))
        }
        "lasagna_promote" => {
            let uid = args.get("unit").and_then(Value::as_str).ok_or((-32602, "missing unit".into()))?;
            let ph = args.get("phase").and_then(Value::as_str).ok_or((-32602, "missing phase".into()))?;
            let snap = FsWorkspaceReader.load_snapshot(root).map_err(|e| (-32000, format!("{e:?}")))?;
            let unit = snap.units.values().find(|u| u.manifest.id.0 == uid).ok_or((-32602, "unknown unit".into()))?;
            let sink = JsonlTelemetrySink::new(root.join(".lasagna/audit/events.jsonl"));
            let langs: [&dyn LanguagePlugin; 4] = [&LangRustPlugin, &LangTypeScriptPlugin, &LangGoPlugin, &LangPythonPlugin];
            let rules: [&dyn RulePlugin; 2] = [&RuleTopologyPlugin, &RuleDagPurityPlugin];
            let hooks = HookBundle { languages: &langs, rules: &rules, lifecycle: Some(&LifecycleSddPlugin), telemetry: Some(&sink), sync: Some(&SyncHarnessesPlugin), contract_diff: Some(&RuleDagPurityPlugin) };
            let modules = FsWorkspaceReader.collect_modules(&snap).unwrap_or_default();
            let graph = run_l1_to_l3_static(root, &hooks, &modules, &snap).map(|(_, g)| g).unwrap_or_else(|_| DomainGraph(Default::default()));
            let opts = PromoteOpts { wave: None, dry_run: args.get("dry_run").and_then(Value::as_bool).unwrap_or(true) };
            execute_promote(root, unit, &PhaseId(ph.into()), &opts, false, None, &LifecycleSddPlugin, &graph, &snap, &GixWorktreeAdapter, &SshSignerAdapter, Some(&sink), Some(&SyncHarnessesPlugin))
                .map(|p| serde_json::to_value(p).unwrap_or_else(|e| json!({ "error": e.to_string() })))
                .map_err(|e| (-32000, format!("{e:?}")))
        }
        "lasagna_contract_diff" => {
            let snap = FsWorkspaceReader.load_snapshot(root).map_err(|e| (-32000, format!("{e:?}")))?;
            let base = args.get("base").and_then(Value::as_str).unwrap_or("HEAD~1");
            let target = args.get("target").and_then(Value::as_str);
            let allow = args.get("allow_contract_change").and_then(Value::as_bool).unwrap_or(false);
            let diff_hook: &dyn ContractDiffHook = &RuleDagPurityPlugin;
            let report = diff_hook.diff_contracts(base, target, allow, &snap);
            serde_json::to_value(report).map_err(|e| (-32000, e.to_string()))
        }
        "lasagna_contract_pin" => {
            let snap = FsWorkspaceReader.load_snapshot(root).map_err(|e| (-32000, format!("{e:?}")))?;
            let contract = args.get("contract_id").and_then(Value::as_str).ok_or((-32602, "missing contract_id".into()))?;
            let reason = args.get("reason").and_then(Value::as_str).unwrap_or("mcp_pin");
            let mut argv = vec!["contract".into(), "pin".into(), contract.into(), "--reason".into(), reason.into()];
            if let Some(s) = args.get("scope").and_then(Value::as_str) {
                argv.extend(["--scope".into(), s.into()]);
            }
            let code = CmdScaffolderPlugin.run(&argv, &snap, None, None);
            Ok(json!({ "exit_code": code.0 }))
        }
        _ => Err((-32601, format!("unknown tool: {tool}"))),
    }
}
