//! Pure SDD-5 lifecycle planner: current-phase gate evaluation, promote/demote
//! transition planning, manifest-update batches, and transition-event
//! validation. All functions take immutable kernel-ir structs and perform zero
//! IO — anchors come in as strings and manifests are returned as data.
//!
//! Exit family: lifecycle / approval violations -> exit `2` (ARCH §5.6),
//! emitted from pipeline stage L3 (`run_l3_static` folds lifecycle evals).

// lasagna:waive ctx-bpe/token-budget until:P4 reason: promote/demote planning; split gates from manifests at P4 approved_by: p3-boot-slice
use std::collections::BTreeSet;
use std::path::PathBuf;

use kernel_ir::idl::lifecycle::{ApprovalPolicy, MountPolicy, PhaseId, PhaseSpec, WriteAccess};
use kernel_ir::idl::module_ir::DomainGraph;
use kernel_ir::idl::reports::{CascadeImpactRow, CommitLedgerEntry, GateCheckItem, MutabilityShift};
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer, Severity};
use kernel_ir::idl::workspace::{
    DomainId, DomainManifest, UnitKind, UnitState, WorkspaceSnapshot,
};
use plugin_abi::idl::hooks::{
    DemoteBlocked, DemoteMode, DemoteOpts, DemotionPlan, LifecycleEvalInput, PluginErr,
    PromoteBlocked, PromoteOpts, TransitionEvent, TransitionPlan,
};

const EXIT_LIFECYCLE: u8 = 2;

fn phase_rank(id: &PhaseId) -> u32 {
    id.0.strip_prefix('P').and_then(|digits| digits.parse().ok()).unwrap_or(0)
}

fn phase_spec<'a>(snap: &'a WorkspaceSnapshot, id: &PhaseId) -> Option<&'a PhaseSpec> {
    snap.lifecycle_schema.phases.iter().find(|spec| &spec.id == id)
}

fn hex32(bytes: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

fn lifecycle_diag(
    rule_id: &str,
    severity: Severity,
    unit: &UnitState,
    phase: &PhaseId,
    message: String,
    hint: &str,
) -> Diagnostic {
    Diagnostic {
        rule_id: rule_id.to_string(),
        severity,
        domain: Some(unit.manifest.id.clone()),
        file: unit.root_dir.join("manifest.yaml"),
        span: None,
        message,
        agent_fix_hint: hint.to_string(),
        exit_code: EXIT_LIFECYCLE,
        pipeline_layer: PipelineLayer::L3,
        unit: Some(unit.manifest.id.0.clone()),
        phase: Some(phase.clone()),
        symbol: None,
        snippet: None,
        actions: Vec::new(),
    }
}

fn unit_kind(unit: &UnitState) -> UnitKind {
    unit.manifest.kind.unwrap_or(UnitKind::Domain)
}

fn gate(label: &str, passed: bool, detail: String) -> GateCheckItem {
    GateCheckItem { label: label.to_string(), passed, detail }
}

fn ledger_entry(label: &str, detail: String) -> CommitLedgerEntry {
    CommitLedgerEntry { label: label.to_string(), detail }
}

fn approval_label(policy: ApprovalPolicy) -> &'static str {
    match policy {
        ApprovalPolicy::Auto => "auto",
        ApprovalPolicy::Signed => "signed",
    }
}

fn max_approval(current: ApprovalPolicy, target: ApprovalPolicy) -> ApprovalPolicy {
    match (current, target) {
        (ApprovalPolicy::Signed, _) | (_, ApprovalPolicy::Signed) => ApprovalPolicy::Signed,
        _ => ApprovalPolicy::Auto,
    }
}

fn mount_label(policy: MountPolicy) -> &'static str {
    match policy {
        MountPolicy::Forbidden => "forbidden",
        MountPolicy::DevFlagged => "dev_flagged",
        MountPolicy::Staging => "staging",
        MountPolicy::Production => "production",
    }
}

fn access_label(access: WriteAccess) -> &'static str {
    match access {
        WriteAccess::Writable => "writable",
        WriteAccess::AdditiveContractOnly => "additive_contract_only",
        WriteAccess::Locked => "locked",
        WriteAccess::Forbidden => "forbidden",
    }
}

fn mutability_shift(spec: &PhaseSpec) -> MutabilityShift {
    let writable_now: Vec<String> = spec
        .write_rules
        .iter()
        .filter(|rule| rule.access == WriteAccess::Writable)
        .map(|rule| rule.target.clone())
        .collect();
    let locked: Vec<String> = spec
        .write_rules
        .iter()
        .filter(|rule| rule.access != WriteAccess::Writable)
        .map(|rule| format!("{} ({})", rule.target, access_label(rule.access)))
        .collect();
    MutabilityShift {
        writable_now,
        locked,
        app_mount: mount_label(spec.ci_plan.app_mount_policy).to_string(),
    }
}

fn module_in_unit(module: &kernel_ir::idl::module_ir::ParsedModule, unit: &UnitState) -> bool {
    module.domain.as_ref() == Some(&unit.manifest.id)
        || module.path.strip_prefix(&unit.root_dir).is_ok()
}

/// Contract pins of `unit` evaluated against the snapshot: existence, ABI
/// hash parity, and per-pin / quarantine floors. Shared by `evaluate` and the
/// promote planner.
fn pin_blockers(unit: &UnitState, snap: &WorkspaceSnapshot, floor: Option<&PhaseId>) -> Vec<Diagnostic> {
    let mut blockers = Vec::new();
    for pin in &unit.manifest.depends_on {
        let phase = &unit.manifest.phase;
        let Some(contract) = snap.contracts.get(&pin.contract_id) else {
            blockers.push(lifecycle_diag(
                "lifecycle-sdd/missing-contract",
                Severity::Error,
                unit,
                phase,
                format!("depends_on references unknown contract {}", pin.contract_id.0),
                "publish the contract or drop the pin (lasagna contract pin)",
            ));
            continue;
        };
        let pinned = pin.pinned_abi_hash.trim();
        if !pinned.is_empty() && pinned.to_lowercase() != hex32(&contract.abi_hash) {
            blockers.push(lifecycle_diag(
                "lifecycle-sdd/abi-pin-mismatch",
                Severity::Error,
                unit,
                phase,
                format!(
                    "pinned abi {} != live abi {} for {}",
                    pinned,
                    hex32(&contract.abi_hash),
                    pin.contract_id.0
                ),
                "re-pin the contract epoch after an additive change",
            ));
        }
        let contract_rank = phase_rank(&contract.phase);
        if let Some(min_phase) = &pin.min_phase {
            if contract_rank < phase_rank(min_phase) {
                blockers.push(lifecycle_diag(
                    "lifecycle-sdd/pin-min-phase",
                    Severity::Error,
                    unit,
                    phase,
                    format!(
                        "contract {} at {} is below pin floor {}",
                        pin.contract_id.0, contract.phase.0, min_phase.0
                    ),
                    "promote the upstream contract first",
                ));
            }
        }
        if let Some(floor) = floor {
            if contract_rank < phase_rank(floor) {
                blockers.push(lifecycle_diag(
                    "lifecycle-sdd/quarantine-floor",
                    Severity::Error,
                    unit,
                    phase,
                    format!(
                        "contract {} at {} is below quarantine floor {}",
                        pin.contract_id.0, contract.phase.0, floor.0
                    ),
                    "promote the upstream contract to the floor phase first",
                ));
            }
        }
    }
    blockers
}

/// Evaluate current-phase `LifecycleSchema` gates for one unit (invoked per
/// unit from pipeline stage L3).
pub fn evaluate_unit_lifecycle(input: &LifecycleEvalInput<'_>) -> Vec<Diagnostic> {
    let unit = input.unit;
    let snap = input.snapshot;
    let current = &unit.manifest.phase;
    let mut diags = Vec::new();

    let Some(spec) = phase_spec(snap, current) else {
        return vec![lifecycle_diag(
            "lifecycle-sdd/unknown-phase",
            Severity::Error,
            unit,
            current,
            format!("phase {} is not defined by the lifecycle schema", current.0),
            "align manifest.phase with the lifecycle preset phases",
        )];
    };
    let rank = spec.rank;

    diags.extend(pin_blockers(unit, snap, spec.quarantine.min_upstream_phase.as_ref()));

    if !spec.quarantine.allow_fake_fallback && !unit.manifest.quarantined_fakes.is_empty() {
        diags.push(lifecycle_diag(
            "lifecycle-sdd/fake-fallback-forbidden",
            Severity::Error,
            unit,
            current,
            format!(
                "quarantined fakes present at {} (allow_fake_fallback: false)",
                current.0
            ),
            "replace the fake adapter binding with the real port implementation",
        ));
    }

    if !unit.manifest.phase_anchors.contains_key(current) {
        diags.push(lifecycle_diag(
            "lifecycle-sdd/anchor-missing",
            Severity::Warning,
            unit,
            current,
            format!("phase_anchors has no entry for the current phase {}", current.0),
            "promote through the lifecycle so the phase anchor gets stamped",
        ));
    }

    // Phase completion: stub sentinels are illegal on flow/** since P2 and on
    // every impl layer at P3+; expired pragmas must be removed.
    for module in input.modules {
        if !module_in_unit(module, unit) {
            continue;
        }
        let stub_hits = module.captures.get("stubs").map(|hits| hits.len()).unwrap_or(0);
        if stub_hits > 0 {
            let severity = match (module.layer, rank) {
                (Some(kernel_ir::idl::workspace::LayerKind::Flow), r) if r >= 2 => Severity::Error,
                (_, r) if r >= 3 => Severity::Error,
                (_, 2) => Severity::Warning,
                _ => Severity::Info,
            };
            diags.push(lifecycle_diag(
                "lifecycle-sdd/phase-incomplete",
                severity,
                unit,
                current,
                format!(
                    "{} stub sentinel(s) remain in {} at phase {}",
                    stub_hits,
                    module.path.display(),
                    current.0
                ),
                "implement the sentinels before the phase counts as complete",
            ));
        }
        for pragma in &module.pragmas {
            if phase_rank(&pragma.until) <= rank {
                diags.push(lifecycle_diag(
                    "lifecycle-sdd/expired-pragma",
                    Severity::Warning,
                    unit,
                    current,
                    format!(
                        "pragma for rule {} expired at {} but still present in {}",
                        pragma.rule_id,
                        pragma.until.0,
                        module.path.display()
                    ),
                    "remove the expired lasagna-ignore pragma",
                ));
            }
        }
    }

    diags
}

fn base_plan(unit: &UnitState, target: &PhaseId, target_spec: &PhaseSpec) -> TransitionPlan {
    TransitionPlan {
        unit: kernel_ir::idl::workspace::UnitId(unit.manifest.id.0.clone()),
        from_phase: unit.manifest.phase.clone(),
        to_phase: target.clone(),
        approval: target_spec.approval,
        stages: target_spec.ci_plan.stages.clone(),
        test_globs: target_spec.ci_plan.test_globs.clone(),
        requires_signature: target_spec.approval == ApprovalPolicy::Signed,
        gate_checks: Vec::new(),
        e2e_passed: 0,
        e2e_total: target_spec.ci_plan.test_globs.len() as u32,
        upstream_floor: target_spec.quarantine.min_upstream_phase.clone(),
        allow_fake_fallback: target_spec.quarantine.allow_fake_fallback,
        mutability_shift: Some(mutability_shift(target_spec)),
        ledger: vec![
            ledger_entry(
                "manifest.phase",
                format!(
                    "{}: phase {} -> {}",
                    unit.root_dir.join("manifest.yaml").display(),
                    unit.manifest.phase.0,
                    target.0
                ),
            ),
            ledger_entry(
                "manifest.phase_anchors",
                format!("phase_anchors[{}] = transition anchor sha", target.0),
            ),
            ledger_entry(
                "harnesses.sync",
                "AGENTS.md fence body + REPO_MAP.md regenerated after commit".to_string(),
            ),
        ],
    }
}

/// Verify current completion and target phase entry gates for a promotion
/// (ARCH §5.4 sequential promotion invariant).
pub fn plan_promote_unit(
    unit: &UnitState,
    target: &PhaseId,
    opts: &PromoteOpts,
    _graph: &DomainGraph,
    snap: &WorkspaceSnapshot,
) -> Result<TransitionPlan, PromoteBlocked> {
    let current = &unit.manifest.phase;
    let current_spec = phase_spec(snap, current);
    let target_spec = phase_spec(snap, target);
    let mut blockers: Vec<Diagnostic> = Vec::new();
    let mut gates: Vec<GateCheckItem> = Vec::new();

    if !current_spec.is_some() {
        blockers.push(lifecycle_diag(
            "lifecycle-sdd/unknown-phase",
            Severity::Error,
            unit,
            current,
            format!("phase {} is not defined by the lifecycle schema", current.0),
            "align manifest.phase with the lifecycle preset phases",
        ));
    }
    let Some(target_spec) = target_spec else {
        blockers.push(lifecycle_diag(
            "lifecycle-sdd/unknown-target-phase",
            Severity::Error,
            unit,
            current,
            format!("target phase {} is not defined by the lifecycle schema", target.0),
            "promote to a phase declared by the lifecycle preset",
        ));
        let plan = blocked_plan(unit, target, gates);
        return Err(PromoteBlocked { plan, blockers, exit_code: EXIT_LIFECYCLE });
    };

    // Gate 1 — current phase complete (full-completion signal: the current
    // phase anchor is stamped; AST stub counts are enforced by the check
    // pipeline L1–L4 which must run green before promote).
    let requires_full_completion = snap.config.lifecycle.promote_requires_full_completion;
    let anchor_stamped = unit.manifest.phase_anchors.contains_key(current);
    if requires_full_completion && !anchor_stamped {
        blockers.push(lifecycle_diag(
            "lifecycle-sdd/promote-requires-current-complete",
            Severity::Error,
            unit,
            current,
            format!("current phase {} has no stamped anchor (incomplete)", current.0),
            "run `lasagna check` green and complete the current phase first",
        ));
    }
    gates.push(gate(
        "current-phase-complete",
        !requires_full_completion || anchor_stamped,
        format!(
            "anchor {} | AST gates enforced by check pipeline (L1-L4)",
            if anchor_stamped { "stamped" } else { "missing" }
        ),
    ));

    // Gate 2 — target phase entry: strictly upward; single promotions must
    // follow `allowed_next` (waves may lift several ranks at once).
    let current_rank = current_spec.map(|spec| spec.rank).unwrap_or(0);
    let upward = target_spec.rank > current_rank;
    let sequential = current_spec
        .map(|spec| spec.allowed_next.contains(target))
        .unwrap_or(false);
    if !upward {
        blockers.push(lifecycle_diag(
            "lifecycle-sdd/promote-noop",
            Severity::Error,
            unit,
            current,
            format!("target phase {} is not above current phase {}", target.0, current.0),
            "promote moves strictly upward; use demote to go down",
        ));
    } else if !sequential && opts.wave.is_none() {
        blockers.push(lifecycle_diag(
            "lifecycle-sdd/non-sequential-phase",
            Severity::Error,
            unit,
            current,
            format!(
                "promotion {} -> {} skips the declared phase ladder",
                current.0, target.0
            ),
            "promote one phase at a time or use a wave promotion",
        ));
    }
    gates.push(gate(
        "sequential-phase-entry",
        upward && (sequential || opts.wave.is_some()),
        format!(
            "rank {} -> {} | wave: {}",
            current_rank,
            target_spec.rank,
            opts.wave.is_some()
        ),
    ));

    // Gate 3 — upstream quarantine floor: depends_on pins must resolve and sit
    // at or above the target floor.
    let floor = target_spec.quarantine.min_upstream_phase.as_ref();
    let mut pin_blockers = pin_blockers(unit, snap, floor);
    let pins_ok = pin_blockers.is_empty();
    gates.push(gate(
        "upstream-quarantine-floor",
        pins_ok,
        match floor {
            Some(floor) => format!("pins >= {} | {} checked", floor.0, unit.manifest.depends_on.len()),
            None => format!("no floor | {} checked", unit.manifest.depends_on.len()),
        },
    ));
    blockers.append(&mut pin_blockers);

    // Gate 4 — zero stubs at P3+: no quarantined fakes may survive the
    // transition (P3+ forbids fake fallback; AST stub counting itself is the
    // check pipeline's L1-L4 gate which must run green before promote).
    let zero_stubs = target_spec.rank < 3 || unit.manifest.quarantined_fakes.is_empty();
    if target_spec.rank >= 3 && !unit.manifest.quarantined_fakes.is_empty() {
        blockers.push(lifecycle_diag(
            "lifecycle-sdd/stubs-remaining",
            Severity::Error,
            unit,
            current,
            format!(
                "quarantined fakes remain while {} forbids fake fallback",
                target.0
            ),
            "implement the real adapters before promoting to P3+",
        ));
    }
    gates.push(gate(
        "zero-stubs-at-target",
        zero_stubs,
        format!(
            "quarantined_fakes: {} | allow_fake_fallback: {}",
            unit.manifest.quarantined_fakes.len(),
            target_spec.quarantine.allow_fake_fallback
        ),
    ));

    let mut plan = base_plan(unit, target, target_spec);
    plan.gate_checks = gates;
    if blockers.is_empty() {
        Ok(plan)
    } else {
        Err(PromoteBlocked { plan, blockers, exit_code: EXIT_LIFECYCLE })
    }
}

fn blocked_plan(
    unit: &UnitState,
    target: &PhaseId,
    gates: Vec<GateCheckItem>,
) -> TransitionPlan {
    // Degenerate plan for unknown-target-phase failures: carries identity +
    // gate list only; every field is derived from the manifest itself.
    let fallback = kernel_ir::idl::lifecycle::PhaseSpec {
        id: target.clone(),
        rank: phase_rank(target),
        allowed_next: Vec::new(),
        approval: ApprovalPolicy::Signed,
        escalate_signed_if: Vec::new(),
        write_rules: Vec::new(),
        rules: Vec::new(),
        lexical_bans: Vec::new(),
        quarantine: kernel_ir::idl::lifecycle::QuarantineSpec {
            min_upstream_phase: None,
            allow_fake_fallback: true,
        },
        ci_plan: kernel_ir::idl::lifecycle::CiPhasePlan {
            stages: Vec::new(),
            test_globs: Vec::new(),
            app_mount_policy: MountPolicy::Forbidden,
            strict: false,
        },
    };
    let mut plan = base_plan(unit, target, &fallback);
    plan.gate_checks = gates;
    plan
}

/// Transitive consumers of the contracts owned by `domain`: units whose
/// `depends_on` pins a contract owned by `domain` (BFS over the reversed
/// owns-edge, deterministic via BTreeSet).
fn cascade_consumers(snap: &WorkspaceSnapshot, root: &DomainId) -> BTreeSet<DomainId> {
    let mut queue = vec![root.clone()];
    let mut seen: BTreeSet<DomainId> = BTreeSet::new();
    while let Some(current) = queue.pop() {
        for unit in snap.units.values() {
            if unit.manifest.id == current || seen.contains(&unit.manifest.id) {
                continue;
            }
            let consumes = unit.manifest.depends_on.iter().any(|pin| {
                matches!(
                    snap.contracts.get(&pin.contract_id),
                    Some(contract) if contract.owner_domain == current
                )
            });
            if consumes {
                seen.insert(unit.manifest.id.clone());
                queue.push(unit.manifest.id.clone());
            }
        }
    }
    seen
}

/// Compute the demotion cascade and the restore anchor for a demotion
/// (soft or restore mode).
pub fn plan_demote_unit(
    unit: &UnitState,
    target: &PhaseId,
    opts: &DemoteOpts,
    _graph: &DomainGraph,
    snap: &WorkspaceSnapshot,
) -> Result<DemotionPlan, DemoteBlocked> {
    let current = &unit.manifest.phase;
    let current_spec = phase_spec(snap, current);
    let target_spec = phase_spec(snap, target);
    let mut blockers: Vec<Diagnostic> = Vec::new();

    if current_spec.is_none() {
        blockers.push(lifecycle_diag(
            "lifecycle-sdd/unknown-phase",
            Severity::Error,
            unit,
            current,
            format!("phase {} is not defined by the lifecycle schema", current.0),
            "align manifest.phase with the lifecycle preset phases",
        ));
    }
    if target_spec.is_none() {
        blockers.push(lifecycle_diag(
            "lifecycle-sdd/unknown-target-phase",
            Severity::Error,
            unit,
            current,
            format!("target phase {} is not defined by the lifecycle schema", target.0),
            "demote to a phase declared by the lifecycle preset",
        ));
    }
    let target_rank = target_spec.map(|spec| spec.rank).unwrap_or(0);
    let current_rank = current_spec.map(|spec| spec.rank).unwrap_or(0);
    if target_rank >= current_rank {
        blockers.push(lifecycle_diag(
            "lifecycle-sdd/demote-noop",
            Severity::Error,
            unit,
            current,
            format!(
                "target phase {} is not below current phase {}",
                target.0, current.0
            ),
            "demote moves strictly downward; use promote to go up",
        ));
    }

    let cascade = matches!(opts.mode, DemoteMode::Soft { cascade: true });
    let restore = matches!(opts.mode, DemoteMode::Restore);

    let mut restore_anchor_sha: Option<String> = None;
    if restore {
        restore_anchor_sha = unit.manifest.phase_anchors.get(target).cloned();
        if restore_anchor_sha.is_none() {
            blockers.push(lifecycle_diag(
                "lifecycle-sdd/anchor-missing",
                Severity::Error,
                unit,
                current,
                format!("no phase anchor recorded for restore target {}", target.0),
                "restore needs a stamped phase_anchors entry for the target phase",
            ));
        }
    }

    // Cascade: consumers of the unit's owned contracts above the target rank
    // demote with the provider; without --cascade they only hold.
    let consumers = cascade_consumers(snap, &unit.manifest.id);
    let mut cascaded_domains: Vec<DomainId> = Vec::new();
    let mut impact_rows: Vec<CascadeImpactRow> = Vec::new();
    for consumer_id in &consumers {
        let Some(consumer) = snap
            .units
            .values()
            .find(|u| &u.manifest.id == consumer_id)
        else {
            continue;
        };
        let consumer_rank = phase_spec(snap, &consumer.manifest.phase)
            .map(|spec| spec.rank)
            .unwrap_or(0);
        let (to_label, impact, cascaded) = if consumer_rank > target_rank {
            if cascade {
                (
                    target.0.clone(),
                    format!(
                        "upstream floor {} broken by provider demote -> cascades to {}",
                        consumer.manifest.phase.0, target.0
                    ),
                    true,
                )
            } else {
                (
                    "hold".to_string(),
                    format!(
                        "upstream floor {} broken by provider demote (cascade not requested)",
                        consumer.manifest.phase.0
                    ),
                    false,
                )
            }
        } else {
            (
                consumer.manifest.phase.0.clone(),
                "at or below target phase (no transition)".to_string(),
                false,
            )
        };
        if cascaded {
            cascaded_domains.push(consumer_id.clone());
        }
        impact_rows.push(CascadeImpactRow {
            unit: kernel_ir::idl::workspace::UnitId(consumer.manifest.id.0.clone()),
            kind: unit_kind(consumer),
            from_phase: consumer.manifest.phase.clone(),
            to_label,
            impact,
            approval_label: approval_label(
                phase_spec(snap, &consumer.manifest.phase)
                    .map(|spec| spec.approval)
                    .unwrap_or(ApprovalPolicy::Signed),
            )
            .to_string(),
        });
    }

    let unit_approval = max_approval(
        current_spec.map(|spec| spec.approval).unwrap_or(ApprovalPolicy::Signed),
        target_spec.map(|spec| spec.approval).unwrap_or(ApprovalPolicy::Signed),
    );
    // Cascading revocation escalates to Signed when any impacted consumer sits
    // in a Signed phase.
    let requires_signature = unit_approval == ApprovalPolicy::Signed
        || cascaded_domains.iter().any(|domain_id| {
            snap.units
                .values()
                .find(|u| &u.manifest.id == domain_id)
                .and_then(|u| phase_spec(snap, &u.manifest.phase))
                .map(|spec| spec.approval == ApprovalPolicy::Signed)
                .unwrap_or(false)
        });
    let approval_label_str = if requires_signature { "signed" } else { "auto" }.to_string();

    impact_rows.insert(
        0,
        CascadeImpactRow {
            unit: kernel_ir::idl::workspace::UnitId(unit.manifest.id.0.clone()),
            kind: unit_kind(unit),
            from_phase: unit.manifest.phase.clone(),
            to_label: target.0.clone(),
            impact: format!(
                "app mounts restricted to {} at {}",
                mount_label(
                    target_spec
                        .map(|spec| spec.ci_plan.app_mount_policy)
                        .unwrap_or(MountPolicy::Forbidden)
                ),
                target.0
            ),
            approval_label: approval_label(unit_approval).to_string(),
        },
    );

    let plan = DemotionPlan {
        unit: kernel_ir::idl::workspace::UnitId(unit.manifest.id.0.clone()),
        from_phase: unit.manifest.phase.clone(),
        to_phase: target.clone(),
        approval_label: approval_label_str,
        cascaded_domains,
        restore_anchor_sha,
        requires_signature,
        impact_rows,
        pre_restore_diff_hash: None,
    };

    if blockers.is_empty() {
        Ok(plan)
    } else {
        Err(DemoteBlocked { plan, blockers, exit_code: EXIT_LIFECYCLE })
    }
}

/// Build the updated `DomainManifest` batch for a transition: the unit itself
/// plus every cascaded domain (when `cascade`), each stamped with the target
/// phase and the transition anchor. Paths are `<root_dir>/manifest.yaml` —
/// the rollback contract used by `domains/containment`.
pub fn build_manifest_updates(
    unit: &UnitState,
    target: &PhaseId,
    anchor_sha: &str,
    cascaded_domains: &[DomainId],
    cascade: bool,
    snap: &WorkspaceSnapshot,
) -> Vec<(PathBuf, DomainManifest)> {
    let mut updates = Vec::new();
    let stamped = |mut manifest: DomainManifest| {
        manifest.phase = target.clone();
        manifest
            .phase_anchors
            .insert(target.clone(), anchor_sha.to_string());
        manifest
    };
    updates.push((
        unit.root_dir.join("manifest.yaml"),
        stamped(unit.manifest.clone()),
    ));
    if cascade {
        for domain in cascaded_domains {
            let Some(cascaded) = snap
                .units
                .values()
                .find(|u| &u.manifest.id == domain)
            else {
                continue;
            };
            updates.push((
                cascaded.root_dir.join("manifest.yaml"),
                stamped(cascaded.manifest.clone()),
            ));
        }
    }
    updates
}

/// Validate a transition event: the anchor must be a non-empty sha and the
/// event must actually move the unit between phases.
pub fn handle_transition_event(event: TransitionEvent) -> Result<(), PluginErr> {
    if event.anchor_sha.trim().is_empty() {
        return Err(PluginErr {
            code: "TRANSITION_ANCHOR_EMPTY".to_string(),
            message: "anchor_sha missing".to_string(),
        });
    }
    if event.from_phase == event.to_phase {
        return Err(PluginErr {
            code: "TRANSITION_NOOP".to_string(),
            message: format!("unchanged phase {}", event.to_phase.0),
        });
    }
    Ok(())
}
