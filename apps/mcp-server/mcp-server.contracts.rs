// lasagna-ignore: ctx-bpe/token-budget (reason: flat app layout: tool catalog plus four tool families (contract diff/pin, demote, sweep); further split blocked until app layer hybrid at P4, until: P4, approved_by: p3-remediation)
//! MCP tool catalog + contract/demotion/sweep tools: the `tools/list`
//! definitions and the `lasagna_contract_diff` / `lasagna_contract_pin` /
//! `lasagna_demote` / `lasagna_sweep` families — thin transport over the
//! scaffolder, the purity diff hook and the containment flows, no
//! business logic at the app root. Split across flat files so each stays
//! under its token cap (codegendrop Agent 4; p3 Agent 4 moved demote and
//! the catalog here for the same reason).
use std::path::{Path, PathBuf};

use kernel_ir::idl::audit::{
    ActorIdentity, AuditCategory, AuditEvent, AuditOutcome, RepoContext, TelemetrySink,
};
use kernel_ir::idl::telemetry::ExecutionScope;
use serde_json::{json, Value};

use domain_containment::adapters::gix_worktree::{DetachedSignerAdapter, GixWorktreeAdapter};
use domain_containment::flow::guard_scope::{read_head_sha, ContainmentPorts};
use domain_containment::flow::transition::execute_demote;
use plugin_abi::idl::hooks::{CommandPlugin, ContractDiffHook, DemoteMode, DemoteOpts};
use plugin_cmd_scaffolder::CmdScaffolderPlugin;
use plugin_lifecycle_sdd::LifecycleSddPlugin;
use plugin_rule_dag_purity::RuleDagPurityPlugin;
use platform_telemetry::adapters::audit_jsonl::JsonlTelemetrySink;

use super::promote::{blocker_diag, graph_of};
use super::workers::{arg_bool, arg_str, fault, prepare, usage, Prepared, USAGE_FAULT};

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
    // p3 Agent 4 D2 (audit parity): the pin event's RepoContext carries the
    // real repo state — the head SHA through the same worktree port the
    // containment flows use, the branch from `.git/HEAD` (the app-level
    // read `cli.wiring.rs::has_git_head` also uses; the worktree port
    // exposes no public branch reader). An unreadable git state degrades
    // to empty strings with the worktree path still identifying the repo,
    // never a silent empty repo_id+branch+head triple.
    let ports = ContainmentPorts::new(&GixWorktreeAdapter, &DetachedSignerAdapter);
    let head_sha = read_head_sha(root, &ports).unwrap_or_default();
    let branch = std::fs::read_to_string(root.join(".git").join("HEAD"))
        .ok()
        .and_then(|head| head.trim().strip_prefix("ref: refs/heads/").map(str::to_string))
        .unwrap_or_default();
    telemetry.record_audit(AuditEvent {
        event_id: JsonlTelemetrySink::new_trace_id(),
        timestamp_utc_ns: 0,
        trace_id: JsonlTelemetrySink::new_trace_id(),
        span_id: [0u8; 8],
        actor: ActorIdentity { key_fingerprint: None },
        repo_state: RepoContext {
            repo_id: format!("{}@{}", root.display(), head_sha),
            branch,
            head_sha,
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

/// Structured demotion plan JSON (p3stab A4-T3 MCP tool parity):
/// the plan (with its `restore_anchor_sha` signal when the target phase is
/// anchored) plus blockers on refusal.
fn demote_plan_json(plan: &plugin_abi::idl::hooks::DemotionPlan, blockers: &[kernel_ir::idl::telemetry::Diagnostic], exit_code: u8) -> Value {
    json!({
        "blocked": !blockers.is_empty(),
        "exit_code": exit_code,
        "plan": {
            "unit": plan.unit.0,
            "from_phase": plan.from_phase.0,
            "to_phase": plan.to_phase.0,
            "approval_label": plan.approval_label,
            "cascaded_domains": plan.cascaded_domains.iter().map(|d| d.0.clone()).collect::<Vec<_>>(),
            "restore_anchor_sha": plan.restore_anchor_sha,
            "requires_signature": plan.requires_signature,
        },
        "blockers": blockers,
    })
}

/// `lasagna_demote` (p3stab A4-T3): soft demotion through the same shared
/// containment flow the CLI runs. `restore: true` mirrors the CLI's
/// `--restore` (the destructive `DemoteMode::Restore` rewind against the
/// target phase's anchor; `force` skips its clean-unit gate): an
/// unanchored target phase is ANCHOR_MISSING (exit 2 semantics), an
/// anchored target carries the recorded phase anchor SHA on the plan.
pub fn tool_demote(root: &Path, args: &Value) -> Result<Value, (i64, String)> {
    let prepared = prepare(root)?;
    let Some(unit_id) = arg_str(args, "unit") else {
        return Err(usage("lasagna_demote requires a `unit` argument"));
    };
    let Some(phase) = arg_str(args, "phase") else {
        return Err(usage("lasagna_demote requires a `phase` argument"));
    };
    let reason = arg_str(args, "reason").unwrap_or_default();
    let target = kernel_ir::idl::lifecycle::PhaseId(phase);
    let unit = prepared
        .snap
        .units
        .get(&kernel_ir::idl::workspace::UnitId(unit_id.clone()))
        .cloned()
        .ok_or_else(|| usage(format!("unit `{unit_id}` not found")))?;
    if arg_bool(args, "restore") && !unit.manifest.phase_anchors.contains_key(&target) {
        let blocker = plugin_lifecycle_sdd::restore_anchor_missing_diag(&unit, &target);
        return Err((
            USAGE_FAULT,
            format!("ANCHOR_MISSING (exit {}): {}", blocker.exit_code, blocker.message),
        ));
    }
    let lock_path = root.join(".lasagna/.lock");
    let graph = super::promote::graph_of(&prepared.snap);
    let worktree = GixWorktreeAdapter;
    let signer = DetachedSignerAdapter;
    let ports = ContainmentPorts::new(&worktree, &signer);
    let telemetry = JsonlTelemetrySink::new(root.join(&prepared.cfg.telemetry.audit_log));
    let opts = DemoteOpts {
        mode: if arg_bool(args, "restore") {
            DemoteMode::Restore { forced: arg_bool(args, "force") }
        } else {
            DemoteMode::Soft { cascade: arg_bool(args, "cascade") }
        },
        reason,
    };
    match execute_demote(
        root,
        &lock_path,
        &unit,
        &target,
        &opts,
        arg_bool(args, "sign"),
        arg_str(args, "sig").as_deref().map(Path::new),
        &LifecycleSddPlugin,
        &graph,
        &prepared.snap,
        &ports,
        Some(&telemetry),
        None,
    ) {
        Ok(plan) => Ok(json!({
            "exit_code": 0,
            "demoted": [demote_plan_json(&plan, &[], 0)],
        })),
        Err(domain_containment::flow::guard_scope::ContainmentError::DemoteGateBlocked { plan, blockers, exit_code }) => {
            Ok(demote_plan_json(&plan, &blockers, exit_code))
        }
        Err(domain_containment::flow::guard_scope::ContainmentError::DemoteSignatureDenied { plan, reason }) => {
            let blocker = blocker_diag(
                "MISSING_CRYPTO_SIGNATURE",
                reason,
                unit.root_dir.join("manifest.yaml"),
                Some(unit.manifest.id.0.clone()),
                Some(plan.from_phase.clone()),
                2,
            );
            Ok(demote_plan_json(&plan, &[blocker], 2))
        }
        Err(err) => Err(fault(format!("demote fault: {err:?}"))),
    }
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
