//! MCP `lasagna_promote`: target-phase promotion behind the same shared
//! verification the CLI runs (domains/pipeline flow), plus the manifest
//! commit with harness + REPO_MAP.md sync. Split out of `workers.rs`:
//! the token-budget rule caps one file at 4200 BPE tokens.

use std::path::Path;

use domain_containment::adapters::gix_worktree::{GixWorktreeAdapter, SshSignerAdapter};
use domain_containment::flow::guard_scope::ContainmentPorts;
use domain_containment::flow::transition::execute_promote;
use domain_containment::ContainmentScopeHook;
use platform_cache::adapters::fs_store::FsCacheStore;
use platform_telemetry::adapters::audit_jsonl::JsonlTelemetrySink;
use plugin_abi::idl::hooks::PromoteOpts;
use plugin_lifecycle_sdd::LifecycleSddPlugin;
use plugin_sync_harnesses::SyncHarnessesPlugin;
use serde_json::{json, Value};

use super::workers::{
    arg_bool, arg_str, fault, mounted_hooks, prepare, usage, Prepared, USAGE_FAULT,
};

/// Target-phase verification, shared with the CLI through the
/// domains/pipeline flow (one implementation, not two copies). MCP
/// `prepare` runs no L0, so the pipeline's own L0 run stays enabled here
/// (unlike the CLI, whose prepare already verified L0 once).
fn verify_unit_before_promote(
    root: &Path,
    prepared: &Prepared,
    unit: &kernel_ir::idl::workspace::UnitState,
    target: &kernel_ir::idl::lifecycle::PhaseId,
) -> Result<(), (i64, String)> {
    let telemetry = JsonlTelemetrySink::new(root.join(&prepared.cfg.telemetry.audit_log));
    let cache = FsCacheStore::new(root.join(&prepared.cfg.platform.cache_dir));
    let scope_hook = ContainmentScopeHook;
    let hooks = mounted_hooks(Some(&telemetry));
    match domain_pipeline::flow::verify_promote::verify_target_phase(
        root,
        &prepared.cfg,
        &prepared.snap,
        unit,
        target,
        &hooks,
        Some(&scope_hook),
        Some(&cache),
        &LifecycleSddPlugin,
        false,
        JsonlTelemetrySink::new_trace_id(),
    ) {
        Ok(report) if report.blockers.is_empty() => Ok(()),
        Ok(report) => {
            let blockers: Vec<String> = report
                .blockers
                .iter()
                .map(|diag| format!("{}: {}", diag.rule_id, diag.message))
                .collect();
            Err((
                USAGE_FAULT,
                format!(
                    "promote verification failed for `{}` -> {} ({} blocker(s)): {}",
                    unit.manifest.id.0,
                    target.0,
                    blockers.len(),
                    blockers.join(" | ")
                ),
            ))
        }
        Err(message) => Err(fault(message)),
    }
}

fn graph_of(snap: &kernel_ir::idl::workspace::WorkspaceSnapshot) -> kernel_ir::idl::module_ir::DomainGraph {
    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    for unit in snap.units.values() {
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
    kernel_ir::idl::module_ir::DomainGraph { nodes, edges }
}

pub fn tool_promote(root: &Path, args: &Value) -> Result<Value, (i64, String)> {
    let prepared = prepare(root)?;
    let Some(unit_id) = arg_str(args, "unit") else {
        return Err(usage("lasagna_promote requires a `unit` argument"));
    };
    let Some(phase) = arg_str(args, "phase") else {
        return Err(usage("lasagna_promote requires a `phase` argument"));
    };
    let target = kernel_ir::idl::lifecycle::PhaseId(phase);
    let unit = prepared
        .snap
        .units
        .get(&kernel_ir::idl::workspace::UnitId(unit_id.clone()))
        .cloned()
        .ok_or_else(|| usage(format!("unit `{unit_id}` not found")))?;
    verify_unit_before_promote(root, &prepared, &unit, &target)?;
    let lock_path = root.join(".lasagna/.lock");
    let graph = graph_of(&prepared.snap);
    let worktree = GixWorktreeAdapter;
    let signer = SshSignerAdapter;
    let ports = ContainmentPorts::new(&worktree, &signer);
    let telemetry = JsonlTelemetrySink::new(root.join(&prepared.cfg.telemetry.audit_log));
    let sign = arg_bool(args, "sign");
    let sig = arg_str(args, "sig");
    let opts = PromoteOpts { wave: None, dry_run: arg_bool(args, "dry_run") };
    let outcome = execute_promote(
        root,
        &lock_path,
        &unit,
        &target,
        &opts,
        sign,
        sig.as_deref().map(Path::new),
        &LifecycleSddPlugin,
        &graph,
        &prepared.snap,
        &ports,
        Some(&telemetry),
        // SyncHarnessesPlugin: commit_promote syncs harness fences and
        // re-renders REPO_MAP.md through it after the manifests commit.
        Some(&SyncHarnessesPlugin),
    )
    .map_err(|err| fault(format!("promote fault: {err:?}")))?;
    Ok(json!({ "from": outcome.plan.from_phase.0, "to": outcome.plan.to_phase.0, "dry_run": arg_bool(args, "dry_run") }))
}

