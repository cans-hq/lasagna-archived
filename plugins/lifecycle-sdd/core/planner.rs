
// lasagna-ignore: ctx-bpe/token-budget (reason: promote/demote planning; split gates from manifests at P4, until: P4, approved_by: p3-boot-slice)
use std::collections::BTreeSet;
use std::path::PathBuf;
use kernel_ir::idl::lifecycle::{ApprovalPolicy, MountPolicy, PhaseId, PhaseSpec, WriteAccess};
use kernel_ir::idl::module_ir::DomainGraph;
use kernel_ir::idl::reports::{CascadeImpactRow, CommitLedgerEntry, GateCheckItem, MutabilityShift};
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer, Severity};
use kernel_ir::idl::workspace::{
    ContractMode, DomainId, DomainManifest, UnitKind, UnitState, WorkspaceSnapshot,
};
use plugin_abi::idl::hooks::{
    DemoteBlocked, DemoteMode, DemoteOpts, DemotionPlan, LifecycleEvalInput, PluginErr,
    PromoteBlocked, PromoteOpts, TransitionEvent, TransitionPlan,
};
const EXIT_LIFECYCLE: u8 = 2;
fn phase_spec<'a>(snap: &'a WorkspaceSnapshot, id: &PhaseId) -> Option<&'a PhaseSpec> {
    snap.lifecycle_schema.phases.iter().find(|spec| &spec.id == id)
}
fn hex32(bytes: &[u8; 32]) -> String {
    kernel_ir::idl::module_ir::hex_encode(bytes)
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
/// Stub-sentinel severity at a phase, derived from the phase's own
/// `PhaseSpec` properties instead of rank thresholds (WO Agent 2,
/// microkernel leak):
/// - `Error` when the phase forbids fake fallback
///   (`quarantine.allow_fake_fallback: false`), or schedules
///   `rule-dag-purity/zero-stubs` covering the module's layer dir;
/// - `Warning` when the phase schedules the stub-tolerant rules
///   (`stubs-with-sentinels`, `max-stubs-per-file`) covering the layer;
/// - `Info` otherwise.
fn stub_severity(spec: &PhaseSpec, unit: &UnitState, module: &kernel_ir::idl::module_ir::ParsedModule) -> Severity {
    if !spec.quarantine.allow_fake_fallback {
        return Severity::Error;
    }
    let layer_dir = module
        .path
        .strip_prefix(&unit.root_dir)
        .ok()
        .and_then(|rel| rel.components().next())
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .unwrap_or_default();
    let schedules = |rule_id: &str| {
        spec.rules.iter().any(|configured| {
            configured.rule_id.0 == rule_id
                && configured
                    .target
                    .split('|')
                    .any(|target| layer_rule_covers(target.trim(), &layer_dir))
        })
    };
    if schedules("rule-dag-purity/zero-stubs") {
        Severity::Error
    } else if schedules("rule-dag-purity/stubs-with-sentinels")
        || schedules("rule-dag-purity/max-stubs-per-file")
    {
        Severity::Warning
    } else {
        Severity::Info
    }
}

/// Whether a phase rule target (`"flow/**"`, `"core/**|adapters/**"`, …)
/// names a unit layer dir.
fn layer_rule_covers(target: &str, layer_dir: &str) -> bool {
    if layer_dir.is_empty() {
        return false;
    }
    let trimmed = target.trim_end_matches("/**").trim_end_matches("/*");
    trimmed
        .split('/')
        .next()
        .is_some_and(|segment| segment == layer_dir)
}
fn module_in_unit(module: &kernel_ir::idl::module_ir::ParsedModule, unit: &UnitState) -> bool {
    module.domain.as_ref() == Some(&unit.manifest.id)
        || module.path.strip_prefix(&unit.root_dir).is_ok()
}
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
        let pre_ship = contract.published_anchor.is_none();
        if !pre_ship && !pinned.is_empty() && pinned.to_lowercase() != hex32(&contract.abi_hash) {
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
        let contract_rank =
            phase_spec(snap, &contract.phase).map(|spec| spec.rank).unwrap_or(0);
        if let Some(min_phase) = &pin.min_phase {
            if contract_rank < phase_spec(snap, min_phase).map(|spec| spec.rank).unwrap_or(0) {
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
            if contract_rank < phase_spec(snap, floor).map(|spec| spec.rank).unwrap_or(0) {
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
fn implements_blockers(
    unit: &UnitState,
    snap: &WorkspaceSnapshot,
    spec: &PhaseSpec,
) -> Vec<Diagnostic> {
    let mut blockers = Vec::new();
    if unit.manifest.contract_mode != ContractMode::Consumer {
        return blockers;
    }
    let phase = &unit.manifest.phase;
    let Some(implements) = &unit.manifest.implements else {
        return blockers;
    };
    let Some(contract) = snap.contracts.get(implements) else {
        blockers.push(lifecycle_diag(
            "lifecycle-sdd/implements-unknown-contract",
            Severity::Error,
            unit,
            phase,
            format!("implements references unknown contract {}", implements.0),
            "publish the implemented contract or drop the implements declaration",
        ));
        return blockers;
    };
    let pinned = unit
        .manifest
        .depends_on
        .iter()
        .any(|pin| pin.contract_id == *implements);
    if !pinned {
        blockers.push(lifecycle_diag(
            "lifecycle-sdd/implements-parity",
            Severity::Error,
            unit,
            phase,
            format!(
                "consumer unit implements {} without a depends_on pin",
                implements.0
            ),
            "pin the implemented contract so its abi epoch governs the binding",
        ));
    }
    if let Some(floor) = &spec.quarantine.min_upstream_phase {
        if phase_spec(snap, &contract.phase).map(|spec| spec.rank).unwrap_or(0)
            < phase_spec(snap, floor).map(|spec| spec.rank).unwrap_or(0)
        {
            blockers.push(lifecycle_diag(
                "lifecycle-sdd/implements-floor",
                Severity::Error,
                unit,
                phase,
                format!(
                    "implemented contract {} at {} is below floor {}",
                    implements.0,
                    contract.phase.0,
                    floor.0
                ),
                "promote the implemented contract to the floor phase first",
            ));
        }
    }
    blockers
}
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
    diags.extend(implements_blockers(unit, snap, spec));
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
    for module in input.modules {
        if !module_in_unit(module, unit) {
            continue;
        }
        let stub_hits = module.captures.get("stubs").map(|hits| hits.len()).unwrap_or(0);
        if stub_hits > 0 {
            let severity = stub_severity(spec, unit, module);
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
            if phase_spec(snap, &pragma.until).map(|spec| spec.rank).unwrap_or(0) <= rank {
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
        let plan = blocked_plan(unit, target, gates, snap);
        return Err(PromoteBlocked { plan, blockers, exit_code: EXIT_LIFECYCLE });
    };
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
    } else if !sequential {
        blockers.push(lifecycle_diag(
            "lifecycle-sdd/non-sequential-phase",
            Severity::Error,
            unit,
            current,
            format!(
                "promotion {} -> {} skips the declared phase ladder",
                current.0, target.0
            ),
            "promote one phase at a time through the allowed_next ladder",
        ));
    }
    gates.push(gate(
        "sequential-phase-entry",
        upward && sequential,
        format!(
            "rank {} -> {} | wave: {}",
            current_rank,
            target_spec.rank,
            opts.wave.is_some()
        ),
    ));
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
    let zero_stubs = target_spec.quarantine.allow_fake_fallback
        || unit.manifest.quarantined_fakes.is_empty();
    if !target_spec.quarantine.allow_fake_fallback && !unit.manifest.quarantined_fakes.is_empty() {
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
    let (target_gates, target_blockers) =
        target_phase_entry_gates(unit, current, target, target_spec, snap);
    gates.extend(target_gates);
    blockers.extend(target_blockers);
    let (mount_gates, mount_blockers) = app_mount_gates(unit, target, target_spec, snap);
    gates.extend(mount_gates);
    blockers.extend(mount_blockers);
    let mut plan = base_plan(unit, target, target_spec);
    plan.gate_checks = gates;
    if blockers.is_empty() {
        Ok(plan)
    } else {
        Err(PromoteBlocked { plan, blockers, exit_code: EXIT_LIFECYCLE })
    }
}
/// Canonical gate rules per target rank, driven by the sdd-5 baseline
/// preset schema instead of hardcoded foreign plugin rule ids: the required
/// set for a phase is exactly that phase's direct rule list in
/// `default_sdd_5_schema()` (the same baseline `lasagna.yaml`
/// `lifecycle.phase_overrides` mirrors). The planner checks these against
/// the merged target `PhaseSpec.rules`, which carries only the phase's
/// direct rules (lower-phase inheritance is applied by the pipeline via
/// `effective_phase_spec`, not in the schema), so overrides may add rules
/// but dropping any baseline gate rule fails the gate. Ranks the preset
/// does not define require no baseline rules.
fn baseline_target_rules(rank: u32) -> Vec<String> {
    let schema = super::schema::default_sdd_5_schema();
    schema
        .phases
        .iter()
        .find(|spec| spec.rank == rank)
        .map(|spec| {
            spec.rules
                .iter()
                .map(|configured| configured.rule_id.0.clone())
                .collect()
        })
        .unwrap_or_default()
}
fn target_phase_entry_gates(
    unit: &UnitState,
    current: &PhaseId,
    target: &PhaseId,
    target_spec: &PhaseSpec,
    snap: &WorkspaceSnapshot,
) -> (Vec<GateCheckItem>, Vec<Diagnostic>) {
    let mut gates = Vec::new();
    let mut blockers = Vec::new();
    let required = baseline_target_rules(target_spec.rank);
    let missing: Vec<String> = required
        .iter()
        .filter(|rule_id| {
            !target_spec
                .rules
                .iter()
                .any(|configured| &configured.rule_id.0 == *rule_id)
        })
        .cloned()
        .collect();
    if !missing.is_empty() {
        blockers.push(lifecycle_diag(
            "lifecycle-sdd/target-phase-rules",
            Severity::Error,
            unit,
            current,
            format!(
                "target phase {} does not schedule canonical gate rules: {}",
                target.0,
                missing.join(", ")
            ),
            "keep the canonical sdd-5 rule set for the target phase in the lifecycle schema",
        ));
    }
    gates.push(gate(
        "target-phase-rules",
        missing.is_empty(),
        format!("{} canonical rules scheduled at {}", required.len(), target.0),
    ));
    // Required test tiers are CONFIG-DERIVED (WO Agent 2, microkernel
    // leak): `topology.naming.test_tiers` names the tier globs
    // (`unit: "*.unit.*"`, …) and a tier is required at the target phase
    // exactly when the phase's `ci_plan.test_globs` schedule covers it
    // (`*` covers every tier; a named tier glob is covered when a test
    // glob names its stem). No hardcoded `*.unit.*` list, no `rank >= 4`.
    let test_names: Vec<String> = unit
        .layers
        .get(&kernel_ir::idl::workspace::LayerKind::Tests)
        .map(|files| {
            files
                .iter()
                .filter_map(|path| path.file_name().and_then(|name| name.to_str()))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let required_tiers: Vec<(String, String)> = snap
        .config
        .topology
        .naming
        .test_tiers
        .iter()
        .filter(|(tier, glob)| phase_schedules_tier(&target_spec.ci_plan.test_globs, tier, glob))
        .map(|(tier, glob)| (tier.clone(), glob.clone()))
        .collect();
    if !required_tiers.is_empty() {
        let missing_tiers: Vec<String> = required_tiers
            .iter()
            .filter(|(tier, _)| {
                let stem = format!(".{tier}.");
                !test_names.iter().any(|name| name.contains(&stem))
            })
            .map(|(tier, glob)| format!("{tier} ({glob})"))
            .collect();
        if !missing_tiers.is_empty() {
            blockers.push(lifecycle_diag(
                "lifecycle-sdd/target-test-tiers",
                Severity::Error,
                unit,
                current,
                format!(
                    "target phase {} requires authored test tiers: {}",
                    target.0,
                    missing_tiers.join(", ")
                ),
                format!(
                    "author the missing {} suites in tests/ before promoting to {}",
                    required_tiers
                        .iter()
                        .map(|(tier, _)| format!("`*.{tier}.*`"))
                        .collect::<Vec<_>>()
                        .join(" / "),
                    target.0
                )
                .as_str(),
            ));
        }
        gates.push(gate(
            "target-test-tiers",
            missing_tiers.is_empty(),
            format!(
                "{} required tier(s) from topology.naming.test_tiers; {} test file(s) in tests/ layer",
                required_tiers.len(),
                test_names.len()
            ),
        ));
    }
    (gates, blockers)
}

/// Whether a phase's `ci_plan.test_globs` schedule covers a configured
/// test tier: `*` covers every tier; otherwise a test glob covers the tier
/// when it names the tier's stem (`.unit.` etc.) or equals the tier's own
/// glob. Config-driven — no phase-rank magic.
fn phase_schedules_tier(test_globs: &[String], tier: &str, tier_glob: &str) -> bool {
    let tier_stem = format!(".{tier}.");
    test_globs.iter().any(|glob| {
        glob == "*"
            || glob == tier_glob
            || glob.split(',').any(|alternative| {
                let alternative = alternative.trim();
                alternative == "*"
                    || alternative == tier_glob
                    || alternative.contains(&tier_stem)
            })
    })
}
fn app_mount_gates(
    unit: &UnitState,
    phase: &PhaseId,
    spec: &PhaseSpec,
    snap: &WorkspaceSnapshot,
) -> (Vec<GateCheckItem>, Vec<Diagnostic>) {
    let mut gates = Vec::new();
    let mut diags = Vec::new();
    if !matches!(unit_kind(unit), UnitKind::App | UnitKind::Frontend) {
        return (gates, diags);
    }
    let policy = spec.ci_plan.app_mount_policy;
    let mounts = &unit.manifest.depends_on;
    let flagged = unit
        .manifest
        .owns_env
        .iter()
        .any(|env| {
            let upper = env.to_uppercase();
            upper.contains("FLAG") || upper.contains("FEATURE")
        });
    match policy {
        MountPolicy::Forbidden => {
            if !mounts.is_empty() {
                diags.push(lifecycle_diag(
                    "lifecycle-sdd/app-mount-forbidden",
                    Severity::Error,
                    unit,
                    phase,
                    format!(
                        "apps/** mounts are forbidden at {} but {} pin(s) are declared",
                        phase.0,
                        mounts.len()
                    ),
                    "drop the app depends_on mounts or target a phase that permits mounts",
                ));
            }
        }
        MountPolicy::DevFlagged => {
            if !mounts.is_empty() && !flagged {
                diags.push(lifecycle_diag(
                    "lifecycle-sdd/app-mount-dev-unflagged",
                    Severity::Error,
                    unit,
                    phase,
                    format!(
                        "{} mount(s) at {} lack feature-flag gating (dev_flagged)",
                        mounts.len(),
                        phase.0
                    ),
                    "declare a feature-flag env in owns_env gating the dev mounts",
                ));
            }
        }
        MountPolicy::Staging | MountPolicy::Production => {
            let floor = spec.quarantine.min_upstream_phase.as_ref();
            for pin in mounts {
                let Some(contract) = snap.contracts.get(&pin.contract_id) else {
                    continue;
                };
                let Some(floor) = floor else {
                    continue;
                };
                if phase_spec(snap, &contract.phase).map(|spec| spec.rank).unwrap_or(0)
                    < phase_spec(snap, floor).map(|spec| spec.rank).unwrap_or(0)
                {
                    diags.push(lifecycle_diag(
                        "lifecycle-sdd/app-mount-floor",
                        Severity::Error,
                        unit,
                        phase,
                        format!(
                            "mount {} at {} is below the {} upstream floor {}",
                            pin.contract_id.0,
                            contract.phase.0,
                            mount_label(policy),
                            floor.0
                        ),
                        "promote the mounted contract to the floor phase first",
                    ));
                }
            }
        }
    }
    gates.push(gate(
        "app-mount-policy",
        !diags.iter().any(|d| d.severity == Severity::Error),
        format!(
            "{} | {} mount(s) at {}",
            mount_label(policy),
            mounts.len(),
            phase.0
        ),
    ));
    (gates, diags)
}
pub fn evaluate_target_phase_entry(input: &LifecycleEvalInput<'_>, target: &PhaseId) -> Vec<Diagnostic> {
    let unit = input.unit;
    let snap = input.snapshot;
    let current = &unit.manifest.phase;
    let mut diags = Vec::new();
    let Some(spec) = phase_spec(snap, target) else {
        return vec![lifecycle_diag(
            "lifecycle-sdd/unknown-target-phase",
            Severity::Error,
            unit,
            current,
            format!("target phase {} is not defined by the lifecycle schema", target.0),
            "promote to a phase declared by the lifecycle preset",
        )];
    };
    let rank = spec.rank;
    diags.extend(pin_blockers(unit, snap, spec.quarantine.min_upstream_phase.as_ref()));
    if !spec.quarantine.allow_fake_fallback && !unit.manifest.quarantined_fakes.is_empty() {
        diags.push(lifecycle_diag(
            "lifecycle-sdd/stubs-remaining",
            Severity::Error,
            unit,
            target,
            format!(
                "quarantined fakes remain while {} forbids fake fallback",
                target.0
            ),
            "implement the real adapters before promoting to a phase that forbids fake fallback",
        ));
    }
    for module in input.modules {
        if !module_in_unit(module, unit) {
            continue;
        }
        let stub_hits = module.captures.get("stubs").map(|hits| hits.len()).unwrap_or(0);
        if stub_hits > 0 {
            let severity = stub_severity(spec, unit, module);
            diags.push(lifecycle_diag(
                "lifecycle-sdd/target-phase-incomplete",
                severity,
                unit,
                target,
                format!(
                    "{} stub sentinel(s) would remain in {} at target phase {}",
                    stub_hits,
                    module.path.display(),
                    target.0
                ),
                "implement the sentinels before entering the target phase",
            ));
        }
        for pragma in &module.pragmas {
            if phase_spec(snap, &pragma.until).map(|spec| spec.rank).unwrap_or(0) <= rank {
                diags.push(lifecycle_diag(
                    "lifecycle-sdd/expired-pragma-target",
                    Severity::Error,
                    unit,
                    target,
                    format!(
                        "pragma for rule {} expires at or before target phase {} but is still present in {}",
                        pragma.rule_id,
                        pragma.until.0,
                        module.path.display()
                    ),
                    "remove the expired lasagna-ignore pragma before promoting",
                ));
            }
        }
    }
    diags
}
fn blocked_plan(
    unit: &UnitState,
    target: &PhaseId,
    gates: Vec<GateCheckItem>,
    snap: &WorkspaceSnapshot,
) -> TransitionPlan {
    let fallback = kernel_ir::idl::lifecycle::PhaseSpec {
        id: target.clone(),
        rank: phase_spec(snap, target).map(|spec| spec.rank).unwrap_or(0),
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
/// `ANCHOR_MISSING` (p3stab A4-T1): a `--restore` demote whose target phase
/// carries no recorded `phase_anchors` entry has nothing to rewind to —
/// `plan_demote_unit` emits this blocker so `domains/containment`'s
/// restore path never reaches its no-anchor GitFault un-gated.
pub fn restore_anchor_missing_diag(
    unit: &UnitState,
    target: &PhaseId,
) -> Diagnostic {
    lifecycle_diag(
        "lifecycle-sdd/anchor-missing",
        Severity::Error,
        unit,
        &unit.manifest.phase,
        format!(
            "restore to phase {} refused: unit `{}` has no phase anchor for the target phase (ANCHOR_MISSING)",
            target.0, unit.manifest.id.0
        ),
        "restore needs an anchored target: pick a phase the unit recorded an anchor for, or demote --soft",
    )
}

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
    if opts.reason.trim().is_empty() {
        blockers.push(lifecycle_diag(
            "lifecycle-sdd/reason-required",
            Severity::Error,
            unit,
            current,
            "demotion requires an explicit --reason (audit trail)".to_string(),
            "re-run with `--reason <why>` describing the rollback cause",
        ));
    }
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
    // p3stab A4-T1: a restore-shaped demote (`DemoteMode::Restore`, added
    // to the ABI by the Agent 1 wave) must be anchored — an unanchored
    // target emits `ANCHOR_MISSING` here so containment's
    // `run_demote_restore` never reaches its no-anchor fault un-gated. The
    // plan also carries that phase's recorded `phase_anchors` SHA
    // (`restore_anchor_sha`), which the restore executor consults when the
    // manifest itself lacks the entry; an unanchored target stays soft-only
    // (`None`).
    if matches!(opts.mode, DemoteMode::Restore { .. })
        && !unit.manifest.phase_anchors.contains_key(target)
    {
        blockers.push(restore_anchor_missing_diag(unit, target));
    }
    let restore_anchor_sha: Option<String> = unit.manifest.phase_anchors.get(target).cloned();
    if let Some(spec) = target_spec {
        let (_, mount_blockers) = app_mount_gates(unit, target, spec, snap);
        blockers.extend(mount_blockers);
    }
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
        let from_phase = manifest.phase.clone();
        manifest.phase = target.clone();
        if phase_spec(snap, target).map(|spec| spec.rank).unwrap_or(0)
            < phase_spec(snap, &from_phase).map(|spec| spec.rank).unwrap_or(0)
        {
            manifest.phase_anchors.insert(from_phase, anchor_sha.to_string());
            manifest
                .phase_anchors
                .entry(target.clone())
                .or_insert_with(|| anchor_sha.to_string());
        } else {
            manifest
                .phase_anchors
                .insert(target.clone(), anchor_sha.to_string());
        }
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
