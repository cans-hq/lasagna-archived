//! MCP `lasagna_promote` / `lasagna_demote`: target-phase transitions
//! behind the same shared verification the CLI runs (domains/pipeline
//! flow), plus the manifest commit with harness + REPO_MAP.md sync. Split
//! out of `workers.rs`: the token-budget rule caps one file at 4200 BPE
//! tokens. p3stab A4-T3: wave verification runs the canonical single-pass
//! `verify_wave_target_phase` (no O(N) per-unit loop), with the CLI's
//! `current_complete_blocker` parity on the failing unit; prepare() now
//! verifies L0 first, so the shared verify paths run with
//! `l0_verified = true` exactly like `cli.workers.rs`.

use std::path::Path;

use domain_containment::adapters::gix_worktree::{DetachedSignerAdapter, GixWorktreeAdapter};
use domain_containment::flow::guard_scope::ContainmentPorts;
use domain_containment::flow::transition::{execute_demote, execute_promote, execute_promote_wave, PromoteOutcome};
use domain_containment::ContainmentScopeHook;
use platform_cache::adapters::memory_store::MemoryCacheStore;
use platform_telemetry::adapters::audit_jsonl::JsonlTelemetrySink;
use plugin_abi::idl::hooks::{DemoteMode, DemoteOpts, PromoteOpts};
use plugin_lifecycle_sdd::LifecycleSddPlugin;
use plugin_sync_harnesses::SyncHarnessesPlugin;
use serde_json::{json, Value};

use super::workers::{
    arg_bool, arg_str, fault, mounted_hooks, prepare, usage, Prepared, USAGE_FAULT,
};

/// Target-phase verification, shared with the CLI through the
/// domains/pipeline flow (one implementation, not two copies). MCP
/// `prepare` verifies L0 first (p3stab A4-T3), so the shared verify runs
/// with `l0_verified = true` — the same posture `cli.workers.rs` passes
/// after its own prepare.
fn verify_unit_before_promote(
    root: &Path,
    prepared: &Prepared,
    unit: &kernel_ir::idl::workspace::UnitState,
    target: &kernel_ir::idl::lifecycle::PhaseId,
) -> Result<(), (i64, String)> {
    let telemetry = JsonlTelemetrySink::new(root.join(&prepared.cfg.telemetry.audit_log));
    let cache = MemoryCacheStore::default();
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
        true,
        JsonlTelemetrySink::new_trace_id(),
    ) {
        Ok(report) if report.blockers.is_empty() => Ok(()),
        Ok(report) => {
            let mut blockers =
                vec![current_complete_blocker(unit, target, report.blockers.len())];
            blockers.extend(
                report
                    .blockers
                    .iter()
                    .map(|diag| format!("{}: {}", diag.rule_id, diag.message)),
            );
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

/// p3stab A4-T3 parity with `cli.workers.rs::current_complete_blocker`:
/// the synthesized `PROMOTE_REQUIRES_CURRENT_COMPLETE` blocker rides on
/// top of the wave/per-unit report blockers.
fn current_complete_blocker(
    unit: &kernel_ir::idl::workspace::UnitState,
    target: &kernel_ir::idl::lifecycle::PhaseId,
    errors: usize,
) -> String {
    format!(
        "PROMOTE_REQUIRES_CURRENT_COMPLETE: unit `{}` must complete phase {} before entering {} ({} blocking error(s))",
        unit.manifest.id.0,
        unit.manifest.phase.0,
        target.0,
        errors
    )
}

/// Single-pass wave verification (p3stab A4-T3): the canonical
/// `verify_wave_target_phase` consolidation (domains/pipeline) replaces the
/// former O(N) per-unit loop — one global pass over the simulated
/// target-phase snapshot, blockers reported with the failing unit.
fn verify_wave_before_promote(
    root: &Path,
    prepared: &Prepared,
    target: &kernel_ir::idl::lifecycle::PhaseId,
) -> Result<(), (i64, String)> {
    let telemetry = JsonlTelemetrySink::new(root.join(&prepared.cfg.telemetry.audit_log));
    let cache = MemoryCacheStore::default();
    let scope_hook = ContainmentScopeHook;
    let hooks = mounted_hooks(Some(&telemetry));
    match domain_pipeline::flow::verify_promote::verify_wave_target_phase(
        root,
        &prepared.cfg,
        &prepared.snap,
        target,
        &hooks,
        Some(&scope_hook),
        Some(&cache),
        &LifecycleSddPlugin,
        JsonlTelemetrySink::new_trace_id(),
    ) {
        Ok(report) if report.blockers.is_empty() => Ok(()),
        Ok(report) => {
            let failing_unit = report
                .blockers
                .iter()
                .find_map(|diag| diag.unit.clone())
                .filter(|uid| {
                    prepared
                        .snap
                        .units
                        .get(&kernel_ir::idl::workspace::UnitId(uid.clone()))
                        .is_some_and(|unit| {
                            prepared
                                .snap
                                .lifecycle_schema
                                .phase_rank(&unit.manifest.phase)
                                .is_some_and(|rank| {
                                    rank < prepared
                                        .snap
                                        .lifecycle_schema
                                        .phase_rank(target)
                                        .unwrap_or(u32::MAX)
                                })
                        })
                })
                .unwrap_or_default();
            let mut blockers =
                vec![format!(
                    "PROMOTE_REQUIRES_CURRENT_COMPLETE: unit `{failing_unit}` must complete its current phase before entering {} ({} blocking error(s))",
                    target.0,
                    report.blockers.len()
                )];
            blockers.extend(
                report
                    .blockers
                    .iter()
                    .map(|diag| format!("{}: {}", diag.rule_id, diag.message)),
            );
            Err((
                USAGE_FAULT,
                format!(
                    "wave promote verification to `{}` failed ({} blocker(s)): {}",
                    target.0,
                    blockers.len(),
                    blockers.join(" | ")
                ),
            ))
        }
        Err(message) => Err(fault(format!("wave verification fault: {message}"))),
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

/// Serialized promotion receipt for one outcome (structured JSON, not a
/// flat string): the full transition plan with its gate ledger.
fn outcome_json(outcome: &domain_containment::flow::transition::PromoteOutcome) -> Value {
    json!({
        "unit": outcome.plan.unit.0,
        "from_phase": outcome.plan.from_phase.0,
        "to_phase": outcome.plan.to_phase.0,
        "requires_signature": outcome.plan.requires_signature,
        "stages": outcome.plan.stages,
        "test_globs": outcome.plan.test_globs,
        "gate_checks": outcome.plan.gate_checks,
        "ledger": outcome.plan.ledger,
        "signed_by": outcome.signer,
    })
}

/// Structured blocked-promotion payload: the plan plus its blockers, so a
/// client can render the failing gates instead of parsing prose.
fn blocked_json(
    plan: &plugin_abi::idl::hooks::TransitionPlan,
    blockers: &[kernel_ir::idl::telemetry::Diagnostic],
    exit_code: u8,
) -> Value {
    json!({
        "blocked": true,
        "exit_code": exit_code,
        "plan": {
            "unit": plan.unit.0,
            "from_phase": plan.from_phase.0,
            "to_phase": plan.to_phase.0,
            "requires_signature": plan.requires_signature,
            "stages": plan.stages,
            "test_globs": plan.test_globs,
            "gate_checks": plan.gate_checks,
            "ledger": plan.ledger,
        },
        "blockers": blockers,
    })
}

pub fn tool_promote(root: &Path, args: &Value) -> Result<Value, (i64, String)> {
    let prepared = prepare(root)?;
    let dry_run = arg_bool(args, "dry_run");
    let lock_path = root.join(".lasagna/.lock");
    let graph = graph_of(&prepared.snap);
    let worktree = GixWorktreeAdapter;
    let signer = DetachedSignerAdapter;
    let ports = ContainmentPorts::new(&worktree, &signer);
    let telemetry = JsonlTelemetrySink::new(root.join(&prepared.cfg.telemetry.audit_log));
    let sign = arg_bool(args, "sign");
    let sig = arg_str(args, "sig");

    // Wave promotions (`wave` argument): the canonical single-pass
    // verification (domains/pipeline `verify_wave_target_phase`) runs
    // once over the simulated target-phase snapshot (p3stab A4-T3), then
    // one wave execution.
    if let Some(wave) = arg_str(args, "wave") {
        let target = kernel_ir::idl::lifecycle::PhaseId(wave);
        let target_rank = prepared
            .snap
            .lifecycle_schema
            .phase_rank(&target)
            .ok_or_else(|| usage(format!("unknown wave target phase `{}`", target.0)))?;
        let wave_units: Vec<kernel_ir::idl::workspace::UnitState> = prepared
            .snap
            .units
            .values()
            .filter(|unit| {
                prepared
                    .snap
                    .lifecycle_schema
                    .phase_rank(&unit.manifest.phase)
                    .is_some_and(|rank| rank < target_rank)
            })
            .cloned()
            .collect();
        if wave_units.is_empty() {
            return Err(usage(format!(
                "wave promote to `{}` covers no unit below the target phase",
                target.0
            )));
        }
        verify_wave_before_promote(root, &prepared, &target)?;
        let opts = PromoteOpts { wave: Some(target.clone()), dry_run };
        return match execute_promote_wave(
            root,
            &lock_path,
            &target,
            &opts,
            sign,
            sig.as_deref().map(Path::new),
            &LifecycleSddPlugin,
            &graph,
            &prepared.snap,
            &ports,
            Some(&telemetry),
            // SyncHarnessesPlugin: the wave commit syncs harness fences
            // and re-renders REPO_MAP.md through it after the manifests
            // commit, exactly like the CLI wave path.
            Some(&SyncHarnessesPlugin),
        ) {
            Ok(outcomes) => Ok(json!({
                "exit_code": 0,
                "wave": target.0,
                "dry_run": dry_run,
                "promoted": outcomes.iter().map(outcome_json).collect::<Vec<_>>(),
            })),
            Err(domain_containment::flow::guard_scope::ContainmentError::PromoteGateBlocked { plan, blockers, exit_code }) => {
                Ok(blocked_json(&plan, &blockers, exit_code))
            }
            Err(domain_containment::flow::guard_scope::ContainmentError::PromoteSignatureDenied { plan, reason }) => {
                Ok(blocked_json(&plan, &[signature_denied_diag(&plan, &reason)], 2))
            }
            Err(err) => Err(fault(format!("wave promote fault: {err:?}"))),
        };
    }

    let Some(unit_id) = arg_str(args, "unit") else {
        return Err(usage("lasagna_promote requires a `unit` (or `wave`) argument"));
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
    let opts = PromoteOpts { wave: None, dry_run };
    match execute_promote(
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
    ) {
        Ok(outcome) => Ok(json!({
            "exit_code": 0,
            "dry_run": dry_run,
            "promoted": [outcome_json(&outcome)],
        })),
        Err(domain_containment::flow::guard_scope::ContainmentError::PromoteGateBlocked { plan, blockers, exit_code }) => {
            Ok(blocked_json(&plan, &blockers, exit_code))
        }
        Err(domain_containment::flow::guard_scope::ContainmentError::PromoteSignatureDenied { plan, reason }) => {
            Ok(blocked_json(&plan, &[signature_denied_diag(&plan, &reason)], 2))
        }
        Err(err) => Err(fault(format!("promote fault: {err:?}"))),
    }
}

fn signature_denied_diag(
    plan: &plugin_abi::idl::hooks::TransitionPlan,
    reason: &str,
) -> kernel_ir::idl::telemetry::Diagnostic {
    kernel_ir::idl::telemetry::Diagnostic {
        rule_id: "MISSING_CRYPTO_SIGNATURE".to_string(),
        severity: kernel_ir::idl::telemetry::Severity::Error,
        domain: None,
        file: std::path::PathBuf::from(&plan.unit.0),
        span: None,
        message: reason.to_string(),
        agent_fix_hint: "re-run with `sign` matching `.lasagna/allowed_signers`".to_string(),
        exit_code: 2,
        pipeline_layer: kernel_ir::idl::telemetry::PipelineLayer::L5,
        unit: Some(plan.unit.0.clone()),
        phase: Some(plan.to_phase.clone()),
        symbol: None,
        snippet: None,
        actions: Vec::new(),
    }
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
    let graph = graph_of(&prepared.snap);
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
            let blocker = kernel_ir::idl::telemetry::Diagnostic {
                rule_id: "MISSING_CRYPTO_SIGNATURE".to_string(),
                severity: kernel_ir::idl::telemetry::Severity::Error,
                domain: None,
                file: unit.root_dir.join("manifest.yaml"),
                span: None,
                message: reason,
                agent_fix_hint: "re-run with `sign` matching `.lasagna/allowed_signers`".to_string(),
                exit_code: 2,
                pipeline_layer: kernel_ir::idl::telemetry::PipelineLayer::L6,
                unit: Some(unit.manifest.id.0.clone()),
                phase: Some(plan.from_phase.clone()),
                symbol: None,
                snippet: None,
                actions: Vec::new(),
            };
            Ok(demote_plan_json(&plan, &[blocker], 2))
        }
        Err(err) => Err(fault(format!("demote fault: {err:?}"))),
    }
}
