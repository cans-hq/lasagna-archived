//! MCP contract tools (`lasagna_contract_diff` / `lasagna_contract_pin`):
//! thin transport over the scaffolder's contract command and the purity
//! plugin's diff hook — no business logic at the app root. Split out of
//! `mcp-server.workers.rs` so each flat file stays under its token warn
//! line (codegendrop Agent 4).
use std::path::Path;

use kernel_ir::idl::audit::{
    ActorIdentity, AuditCategory, AuditEvent, AuditOutcome, RepoContext, TelemetrySink,
};
use serde_json::{json, Value};

use plugin_abi::idl::hooks::{CommandPlugin, ContractDiffHook};
use plugin_cmd_scaffolder::CmdScaffolderPlugin;
use plugin_rule_dag_purity::RuleDagPurityPlugin;
use platform_telemetry::adapters::audit_jsonl::JsonlTelemetrySink;

use super::workers::{arg_bool, arg_str, prepare, usage};

pub fn tool_contract_diff(root: &Path, args: &Value) -> Result<Value, (i64, String)> {
    let prepared = prepare(root)?;
    let base = arg_str(args, "base").unwrap_or_else(|| "HEAD".into());
    let report = RuleDagPurityPlugin.diff_contracts(
        &base,
        arg_str(args, "target").as_deref(),
        arg_bool(args, "allow_contract_change"),
        &prepared.snap,
    );
    let exit_code = u32::from(report.exit_code);
    Ok(json!({ "exit_code": exit_code, "report": serde_json::to_value(&report).unwrap_or(Value::Null) }))
}

pub fn tool_contract_pin(root: &Path, args: &Value) -> Result<Value, (i64, String)> {
    let prepared = prepare(root)?;
    let Some(contract) = arg_str(args, "contract") else {
        return Err(usage("lasagna_contract_pin requires a `contract` argument"));
    };
    // A pin rewrites consumer manifests without a signature; it needs a
    // reason on the record (ARCH §4.1 `pin <id> --scope <dom>|--all
    // --reason <txt>`), forwarded to the scaffolder and into the audit log.
    let Some(reason) = arg_str(args, "reason") else {
        return Err(usage("lasagna_contract_pin requires a `reason` argument"));
    };
    let mut argv = vec!["contract".to_string(), "pin".to_string(), contract.clone()];
    if arg_bool(args, "all") {
        argv.push("--all".to_string());
    } else if let Some(scope) = arg_str(args, "scope") {
        argv.push("--scope".to_string());
        argv.push(scope);
    } else {
        return Err(usage("lasagna_contract_pin requires `scope` or `all`"));
    }
    argv.push("--reason".to_string());
    argv.push(reason.clone());
    let exit = CmdScaffolderPlugin.run(&argv, Some(&prepared.snap), None, None);
    let exit_code = u32::from(exit.0);
    let telemetry = JsonlTelemetrySink::new(root.join(&prepared.cfg.telemetry.audit_log));
    telemetry.record_audit(AuditEvent {
        event_id: JsonlTelemetrySink::new_trace_id(),
        timestamp_utc_ns: 0,
        trace_id: JsonlTelemetrySink::new_trace_id(),
        span_id: [0u8; 8],
        actor: ActorIdentity { key_fingerprint: None },
        repo_state: RepoContext {
            repo_id: String::new(),
            branch: String::new(),
            head_sha: String::new(),
            worktree: root.display().to_string(),
            lock_hash: [0u8; 32],
        },
        category: AuditCategory::ContractOverride,
        outcome: if exit_code == 0 { AuditOutcome::Allow } else { AuditOutcome::Deny },
        exit_code: u8::try_from(exit_code).unwrap_or(7),
        forced: false,
        reason: Some(reason),
        target_domain: arg_str(args, "scope")
            .map(kernel_ir::idl::workspace::DomainId),
        transition: None,
        supply_chain: None,
        artifacts: Vec::new(),
    });
    Ok(json!({ "exit_code": exit_code, "committed": exit_code == 0 }))
}
