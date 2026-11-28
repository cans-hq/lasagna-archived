// lasagna-ignore: ctx-bpe/token-budget (reason: flat app layout: promote verification with structured blocked_json payloads; further split blocked until app layer hybrid at P4, until: P4, approved_by: p3-remediation)
//! MCP `lasagna_promote`: the target-phase transition behind the same
//! shared verification the CLI runs (domains/pipeline flow), plus the
//! manifest commit with harness + REPO_MAP.md sync. p3stab A4-T3: wave
//! verification is the canonical single-pass `verify_wave_target_phase`,
//! with prepare()'s L0-first posture. p3 Agent 4 D2: every blocked path
//! answers the structured `blocked_json` payload (verification-time
//! refusals included — flat error strings are gone); D1: the persistent
//! module cache; `lasagna_demote` moved to `mcp-server.contracts.rs`
//! (token cap).

use std::path::Path;

use domain_containment::adapters::gix_worktree::{DetachedSignerAdapter, GixWorktreeAdapter};
use domain_containment::flow::guard_scope::ContainmentPorts;
use domain_containment::flow::transition::{execute_promote, execute_promote_wave};
use domain_containment::ContainmentScopeHook;
use platform_telemetry::adapters::audit_jsonl::JsonlTelemetrySink;
use plugin_abi::idl::hooks::{PromoteOpts, TransitionPlan};
use plugin_lifecycle_sdd::LifecycleSddPlugin;
use plugin_sync_harnesses::SyncHarnessesPlugin;
use serde_json::{json, Value};

use super::workers::{arg_bool, arg_str, fault, mounted_hooks, prepare, usage, Prepared, USAGE_FAULT};

/// Target-phase verification, shared with the CLI (one implementation).
/// p3 Agent 4 D2: a blocked verification returns the structured
/// `blocked_json` payload like the execute-side refusals below.
fn verify_unit_before_promote(
    root: &Path,
    prepared: &Prepared,
    unit: &kernel_ir::idl::workspace::UnitState,
    target: &kernel_ir::idl::lifecycle::PhaseId,
) -> Result<Option<Value>, (i64, String)> {
    let telemetry = JsonlTelemetrySink::new(root.join(&prepared.cfg.telemetry.audit_log));
    // Persistent module cache (p3 Agent 4 D1), same tier as `tool_check`.
    let cache = super::wiring::ModuleCache::open(root, &prepared.cfg);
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
        Some(cache.hook()),
        &LifecycleSddPlugin,
        true,
        JsonlTelemetrySink::new_trace_id(),
    ) {
        Ok(report) if report.blockers.is_empty() => Ok(None),
        Ok(report) => {
            // Parity with cli.workers.rs::promote_verify_failure: a bare
            // synthesized plan rides on top of the report's own blockers.
            let mut blockers =
                vec![current_complete_blocker_diag(unit, target, report.blockers.len())];
            blockers.extend(report.blockers);
            Ok(Some(blocked_json(
                &bare_promote_plan(
                    kernel_ir::idl::workspace::UnitId(unit.manifest.id.0.clone()),
                    unit.manifest.phase.clone(),
                    target,
                ),
                &blockers,
                report.exit_code,
            )))
        }
        Err(message) => Err(fault(message)),
    }
}

/// Shared blocker scaffold (p3 Agent 4 D2): one constructor for the
/// synthesized refusal diagnostics instead of four struct literals.
pub(crate) fn blocker_diag(
    rule_id: &str,
    message: String,
    file: std::path::PathBuf,
    unit: Option<String>,
    phase: Option<kernel_ir::idl::lifecycle::PhaseId>,
    exit_code: u8,
) -> kernel_ir::idl::telemetry::Diagnostic {
    kernel_ir::idl::telemetry::Diagnostic {
        rule_id: rule_id.to_string(),
        severity: kernel_ir::idl::telemetry::Severity::Error,
        domain: None,
        file,
        span: None,
        message,
        agent_fix_hint: "run `lasagna_check` with the unit scope and fix every error before the transition".to_string(),
        exit_code,
        pipeline_layer: kernel_ir::idl::telemetry::PipelineLayer::L6,
        unit,
        phase,
        symbol: None,
        snippet: None,
        actions: Vec::new(),
    }
}

/// `PROMOTE_REQUIRES_CURRENT_COMPLETE` blocker (cli parity), riding on
/// top of the report blockers as a structured Diagnostic.
fn current_complete_blocker_diag(
    unit: &kernel_ir::idl::workspace::UnitState,
    target: &kernel_ir::idl::lifecycle::PhaseId,
    errors: usize,
) -> kernel_ir::idl::telemetry::Diagnostic {
    blocker_diag(
        "PROMOTE_REQUIRES_CURRENT_COMPLETE",
        format!(
            "unit `{}` must complete phase {} before entering {} ({} blocking error(s))",
            unit.manifest.id.0, unit.manifest.phase.0, target.0, errors
        ),
        unit.root_dir.join("manifest.yaml"),
        Some(unit.manifest.id.0.clone()),
        Some(unit.manifest.phase.clone()),
        2,
    )
}

/// Bare synthesized plan for verification-time refusals (cli parity):
/// `blocked_json` needs a plan; a verify failure has none yet, so the
/// requested from/to transition is carried verbatim.
fn bare_promote_plan(
    unit: kernel_ir::idl::workspace::UnitId,
    from_phase: kernel_ir::idl::lifecycle::PhaseId,
    target: &kernel_ir::idl::lifecycle::PhaseId,
) -> TransitionPlan {
    TransitionPlan {
        unit,
        from_phase,
        to_phase: target.clone(),
        approval: kernel_ir::idl::lifecycle::ApprovalPolicy::Auto,
        stages: Vec::new(),
        test_globs: Vec::new(),
        requires_signature: false,
        gate_checks: Vec::new(),
        e2e_passed: 0,
        e2e_total: 0,
        upstream_floor: None,
        allow_fake_fallback: false,
        mutability_shift: None,
        ledger: Vec::new(),
    }
}

/// Single-pass wave verification (p3stab A4-T3): one global pass over
/// the simulated target-phase snapshot. p3 Agent 4 D2: a blocked wave
/// returns the structured `blocked_json` payload.
fn verify_wave_before_promote(
    root: &Path,
    prepared: &Prepared,
    target: &kernel_ir::idl::lifecycle::PhaseId,
) -> Result<Option<Value>, (i64, String)> {
    let telemetry = JsonlTelemetrySink::new(root.join(&prepared.cfg.telemetry.audit_log));
    // Persistent module cache (p3 Agent 4 D1), same tier as `tool_check`.
    let cache = super::wiring::ModuleCache::open(root, &prepared.cfg);
    let scope_hook = ContainmentScopeHook;
    let hooks = mounted_hooks(Some(&telemetry));
    match domain_pipeline::flow::verify_promote::verify_wave_target_phase(
        root,
        &prepared.cfg,
        &prepared.snap,
        target,
        &hooks,
        Some(&scope_hook),
        Some(cache.hook()),
        &LifecycleSddPlugin,
        JsonlTelemetrySink::new_trace_id(),
    ) {
        Ok(report) if report.blockers.is_empty() => Ok(None),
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
            let mut blockers = vec![blocker_diag(
                "PROMOTE_REQUIRES_CURRENT_COMPLETE",
                format!(
                    "unit `{failing_unit}` must complete its current phase before entering {} ({} blocking error(s))",
                    target.0,
                    report.blockers.len()
                ),
                std::path::PathBuf::new(),
                Some(failing_unit),
                None,
                2,
            )];
            blockers.extend(report.blockers);
            Ok(Some(blocked_json(
                &bare_promote_plan(
                    kernel_ir::idl::workspace::UnitId(String::new()),
                    kernel_ir::idl::lifecycle::PhaseId("P0".into()),
                    target,
                ),
                &blockers,
                report.exit_code,
            )))
        }
        Err(message) => Err(fault(format!("wave verification fault: {message}"))),
    }
}

pub(crate) fn graph_of(snap: &kernel_ir::idl::workspace::WorkspaceSnapshot) -> kernel_ir::idl::module_ir::DomainGraph {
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
        if let Some(blocked) = verify_wave_before_promote(root, &prepared, &target)? {
            return Ok(blocked);
        }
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
    if let Some(blocked) = verify_unit_before_promote(root, &prepared, &unit, &target)? {
        return Ok(blocked);
    }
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
    blocker_diag(
        "MISSING_CRYPTO_SIGNATURE",
        reason.to_string(),
        std::path::PathBuf::from(&plan.unit.0),
        Some(plan.unit.0.clone()),
        Some(plan.to_phase.clone()),
        2,
    )
}
