use std::collections::BTreeMap;
use kernel_ir::idl::config::PhaseSpecDelta;
use kernel_ir::idl::lifecycle::{
    ApprovalEscalationTrigger, ApprovalPolicy, CiPhasePlan, ConfiguredRule, LifecycleSchema,
    MountPolicy, PhaseId, PhaseSpec, QuarantineSpec, RuleId, WriteAccess, WriteRule,
};
use serde_json::{json, Value};
const PRESET_ID: &str = "sdd-5";
fn preset_phases() -> Vec<String> {
    let raw = include_str!("../assets/sdd-5.json");
    let parsed = serde_json::from_str::<Value>(raw).ok().unwrap_or(Value::Null);
    let phases: Vec<String> = parsed
        .get("phases")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    if phases.is_empty() {
        (0..=4).map(|rank| format!("P{rank}")).collect()
    } else {
        phases
    }
}
fn phase_id(id: &str) -> PhaseId {
    PhaseId(id.to_string())
}
fn write_rule(target: &str, access: WriteAccess) -> WriteRule {
    WriteRule { target: target.to_string(), access }
}
fn rule(rule_id: &str, target: &str) -> ConfiguredRule {
    ConfiguredRule {
        rule_id: RuleId(rule_id.to_string()),
        target: target.to_string(),
        exclude: None,
        non_inheritable: false,
        params: json!({}),
    }
}
fn rule_non_inheritable(rule_id: &str, target: &str) -> ConfiguredRule {
    ConfiguredRule { non_inheritable: true, ..rule(rule_id, target) }
}
fn rule_with_params(rule_id: &str, target: &str, params: Value) -> ConfiguredRule {
    ConfiguredRule { params, ..rule(rule_id, target) }
}
/// p3 finish (cross-scope fix, disclosed): the pre-p3stab override plane
/// marked the P1 contract-structure rules `non_inheritable: true` with
/// `exclude: "contracts/*/gen/**"` — the preset dropped both flags, so
/// the rules inherited onto P3+ contract units (kernel-ir/plugin-abi IDLs
/// are real code and rightly carry function bodies). This variant
/// restores the override-plane semantics.
fn rule_non_inheritable_excluded(rule_id: &str, target: &str, exclude: &str) -> ConfiguredRule {
    ConfiguredRule {
        exclude: Some(exclude.to_string()),
        non_inheritable: true,
        ..rule(rule_id, target)
    }
}
fn quarantine(min_upstream: Option<&str>, allow_fake_fallback: bool) -> QuarantineSpec {
    QuarantineSpec {
        min_upstream_phase: min_upstream.map(phase_id),
        allow_fake_fallback,
    }
}
fn canonical_phase(id: &str, rank: u32, next: &str) -> PhaseSpec {
    let escalate_schema_changed = vec![ApprovalEscalationTrigger::SchemaChanged];
    match rank {
        0 => PhaseSpec {
            id: phase_id(id),
            rank,
            allowed_next: vec![phase_id(next)],
            approval: ApprovalPolicy::Auto,
            escalate_signed_if: escalate_schema_changed,
            write_rules: vec![
                write_rule("{unit_root}/manifest.yaml|{unit_root}/AGENT.md", WriteAccess::Writable),
                write_rule("**", WriteAccess::Forbidden),
            ],
            rules: vec![
                rule("rule-dag-purity/zero-cross-domain-imports", "**"),
                rule("rule-dag-purity/no-pre-ship-compat-shims", "**"),
                rule("rule-dag-purity/no-wire-aliases", "**"),
            ],
            lexical_bans: Vec::new(),
            quarantine: quarantine(None, true),
            ci_plan: CiPhasePlan {
                stages: vec![0, 1, 2, 6],
                test_globs: Vec::new(),
                app_mount_policy: MountPolicy::Forbidden,
                strict: false,
            },
        },
        1 => PhaseSpec {
            id: phase_id(id),
            rank,
            allowed_next: vec![phase_id(next)],
            approval: ApprovalPolicy::Signed,
            escalate_signed_if: Vec::new(),
            write_rules: vec![
                write_rule("contracts/{unit}/**", WriteAccess::Writable),
                write_rule("Cargo.toml", WriteAccess::Writable),
                write_rule("domains/**|apps/**|plugins/**", WriteAccess::Forbidden),
            ],
            rules: vec![
                rule_non_inheritable_excluded("rule-dag-purity/no-function-bodies", "contracts/**", "contracts/*/gen/**"),
                rule_non_inheritable_excluded("rule-dag-purity/no-branching-or-defaults", "contracts/**", "contracts/*/gen/**"),
                rule_with_params(
                    "rule-dag-purity/no-untyped-escape-hatches",
                    "contracts/**",
                    json!({ "banned": ["dyn Any", "Box<dyn Any>"], "allow": ["serde_json::Value"] }),
                ),
            ],
            lexical_bans: Vec::new(),
            quarantine: quarantine(Some("P1"), true),
            ci_plan: CiPhasePlan {
                stages: vec![0, 1, 2, 3, 4, 6],
                test_globs: Vec::new(),
                app_mount_policy: MountPolicy::Forbidden,
                strict: false,
            },
        },
        2 => PhaseSpec {
            id: phase_id(id),
            rank,
            allowed_next: vec![phase_id(next)],
            approval: ApprovalPolicy::Auto,
            escalate_signed_if: Vec::new(),
            write_rules: vec![
                write_rule("contracts/{unit}/**", WriteAccess::AdditiveContractOnly),
                write_rule("{unit_root}/**", WriteAccess::Writable),
                write_rule("apps/**", WriteAccess::Writable),
            ],
            rules: vec![
                rule("rule-dag-purity/zero-stubs", "flow/**"),
                rule_with_params("rule-dag-purity/max-cognitive-complexity", "flow/**", json!({ "max": 8 })),
                rule("rule-dag-purity/no-error-erasure", "flow/**"),
                rule("rule-dag-purity/no-io-in-loops", "flow/**"),
                rule(
                    "rule-dag-purity/stubs-with-sentinels",
                    "core/**|adapters/**|routes/**|workers/**|wiring/**",
                ),
                rule_with_params(
                    "rule-dag-purity/max-stubs-per-file",
                    "core/**|adapters/**|routes/**|workers/**|wiring/**",
                    json!({ "max": 15 }),
                ),
                rule("rule-dag-purity/no-silent-slop", "**"),
            ],
            lexical_bans: Vec::new(),
            quarantine: quarantine(Some("P1"), true),
            ci_plan: CiPhasePlan {
                stages: vec![0, 1, 2, 3, 4, 6],
                test_globs: Vec::new(),
                app_mount_policy: MountPolicy::DevFlagged,
                strict: false,
            },
        },
        3 => PhaseSpec {
            id: phase_id(id),
            rank,
            allowed_next: vec![phase_id(next)],
            approval: ApprovalPolicy::Auto,
            escalate_signed_if: escalate_schema_changed,
            write_rules: vec![
                write_rule("contracts/{unit}/**", WriteAccess::Writable),
                write_rule("{unit_root}/**", WriteAccess::Writable),
                write_rule("apps/**", WriteAccess::Writable),
            ],
            rules: vec![
                rule(
                    "rule-dag-purity/zero-stubs",
                    "flow/**|core/**|adapters/**|routes/**|workers/**|wiring/**",
                ),
                rule("rule-dag-purity/pure-only", "core/**"),
                rule("rule-dag-purity/require-pure-value-signatures", "core/**"),
                rule("rule-dag-purity/no-premature-caching", "core/**"),
                rule("rule-dag-purity/no-silent-resilience", "core/**"),
                rule("rule-dag-purity/no-lossy-primitives", "core/**"),
                rule("rule-dag-purity/require-valid-port-boundaries", "ports/**"),
                rule("rule-dag-purity/enforce-namespace-ownership", "adapters/**"),
                rule("rule-dag-purity/require-bounded-io", "adapters/**"),
                rule("rule-dag-purity/no-io-in-loops", "adapters/**"),
                rule("rule-dag-purity/no-unbounded-queries", "adapters/**"),
                rule("rule-dag-purity/require-idempotent-mutations", "adapters/**"),
                rule("rule-dag-purity/no-high-cardinality-labels", "adapters/**"),
                rule(
                    "rule-dag-purity/no-debug-noise",
                    "adapters/**|core/**|routes/**|workers/**|wiring/**",
                ),
                rule("rule-dag-purity/no-insecure-dev-shortcuts", "adapters/**"),
                rule("rule-dag-purity/no-shared-mutable-test-state", "tests/**"),
                rule("rule-dag-purity/require-behavioral-contract-pass", "**"),
                rule("rule-topology/freeze-baseline", "**"),
            ],
            lexical_bans: Vec::new(),
            quarantine: quarantine(Some("P3"), false),
            ci_plan: CiPhasePlan {
                stages: vec![0, 1, 2, 3, 4, 5, 6],
                test_globs: vec![
                    "contracts/*/tests/**".to_string(),
                    "*.smoke.*".to_string(),
                ],
                app_mount_policy: MountPolicy::Staging,
                strict: false,
            },
        },
        _ => PhaseSpec {
            id: phase_id(id),
            rank,
            allowed_next: Vec::new(),
            approval: ApprovalPolicy::Signed,
            escalate_signed_if: Vec::new(),
            write_rules: vec![
                write_rule(
                    "contracts/**|Cargo.toml|Cargo.lock",
                    WriteAccess::Locked,
                ),
                write_rule("{unit_root}/**", WriteAccess::Writable),
                write_rule("apps/**|tests/**", WriteAccess::Writable),
            ],
            rules: vec![
                rule("rule-dag-purity/zero-stubs", "**"),
                rule("rule-dag-purity/require-reachability-bfs", "**"),
                rule("rule-dag-purity/require-pinned-dependencies", "**"),
                rule("rule-dag-purity/enforce-expand-and-contract-ddl", "adapters/**|infra/**"),
                rule("rule-topology/rule-of-three-clones", "core/**"),
                rule("rule-dag-purity/zero-dead-exports", "**"),
                rule("rule-dag-purity/zero-unused-deps", "**"),
                rule("rule-topology/zero-baselined-debt", "{unit_root}/**"),
                rule_with_params(
                    "rule-topology/max-pragmas-per-unit",
                    "{unit_root}/**",
                    json!({ "max": 3 }),
                ),
                rule("rule-topology/zero-phantom-ownership", "**"),
                rule("rule-dag-purity/no-stale-feature-flags", "**"),
                rule("rule-topology/strict-single-file-dir", "**"),
            ],
            lexical_bans: Vec::new(),
            quarantine: quarantine(Some("P4"), false),
            ci_plan: CiPhasePlan {
                stages: vec![1, 2, 3, 4, 5, 6],
                test_globs: vec!["*".to_string()],
                app_mount_policy: MountPolicy::Production,
                strict: true,
            },
        },
    }
}
#[derive(Debug, Default)]
struct LifecycleView {
    plugin: Option<String>,
    preset: Option<String>,
    enforce_monotonic_tightening: Option<bool>,
    phase_overrides: BTreeMap<PhaseId, PhaseSpecDelta>,
}
fn lifecycle_view(cfg: &Value) -> LifecycleView {
    let source = cfg.get("lifecycle").unwrap_or(cfg);
    let obj = source.as_object();
    let get_str = |key: &str| {
        obj.and_then(|o| o.get(key))
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    let phase_overrides = obj
        .and_then(|o| o.get("phase_overrides"))
        .and_then(Value::as_object)
        .map(|map| {
            map.iter()
                .filter_map(|(key, value)| {
                    serde_json::from_value::<PhaseSpecDelta>(value.clone())
                        .ok()
                        .map(|delta| (PhaseId(key.clone()), delta))
                })
                .collect()
        })
        .unwrap_or_default();
    LifecycleView {
        plugin: get_str("plugin"),
        preset: get_str("preset"),
        enforce_monotonic_tightening: obj
            .and_then(|o| o.get("enforce_monotonic_tightening"))
            .and_then(Value::as_bool),
        phase_overrides,
    }
}
pub fn default_sdd_5_schema() -> LifecycleSchema {
    let phases = preset_phases();
    let mut specs = Vec::new();
    for (rank, id) in phases.iter().enumerate() {
        let next = phases
            .get(rank + 1)
            .map(|next| next.as_str())
            .unwrap_or_default();
        specs.push(canonical_phase(id, rank as u32, next));
    }
    LifecycleSchema {
        plugin_id: "lifecycle-sdd".to_string(),
        initial_phase: phase_id(phases.first().map(String::as_str).unwrap_or("P0")),
        phases: specs,
    }
}
fn access_strictness(access: &WriteAccess) -> u8 {
    match access {
        WriteAccess::Writable => 0,
        WriteAccess::AdditiveContractOnly => 1,
        WriteAccess::Locked => 2,
        WriteAccess::Forbidden => 3,
    }
}

fn merge_write_rules_tightening(
    preset: &[WriteRule],
    delta: &[WriteRule],
    phase: &PhaseId,
    enforce_tightening: bool,
) -> Result<Vec<WriteRule>, String> {
    let mut merged: Vec<WriteRule> = Vec::new();
    for rule in preset {
        let tightened = delta
            .iter()
            .find(|candidate| candidate.target == rule.target);
        match tightened {
            Some(candidate) => {
                if enforce_tightening
                    && access_strictness(&candidate.access) < access_strictness(&rule.access)
                {
                    return Err(format!(
                        "CONFIG_RELAXATION_DENIED: phase {} loosens write access for `{}` ({} -> {})",
                        phase.0,
                        rule.target,
                        format_access(&rule.access),
                        format_access(&candidate.access),
                    ));
                }
                merged.push(WriteRule {
                    target: rule.target.clone(),
                    access: if access_strictness(&candidate.access) >= access_strictness(&rule.access) {
                        candidate.access.clone()
                    } else {
                        rule.access.clone()
                    },
                });
            }
            None => merged.push(rule.clone()),
        }
    }
    for rule in delta {
        if !merged.iter().any(|existing| existing.target == rule.target) {
            merged.push(rule.clone());
        }
    }
    Ok(merged)
}

fn format_access(access: &WriteAccess) -> &'static str {
    match access {
        WriteAccess::Writable => "writable",
        WriteAccess::AdditiveContractOnly => "additive-contract-only",
        WriteAccess::Locked => "locked",
        WriteAccess::Forbidden => "forbidden",
    }
}

/// Permissiveness rank of an app mount policy: Forbidden is the tightest
/// pole (0), Production the loosest (3). A delta whose rank exceeds the
/// preset's is a loosening and is denied under
/// `enforce_monotonic_tightening`.
fn mount_permissiveness(policy: &MountPolicy) -> u8 {
    match policy {
        MountPolicy::Forbidden => 0,
        MountPolicy::DevFlagged => 1,
        MountPolicy::Staging => 2,
        MountPolicy::Production => 3,
    }
}

/// Monotonic merge of a `ci_plan` override into the preset phase plan:
/// overrides may raise `strict`, add CI stages, or tighten the app mount
/// policy (Production > Staging > DevFlagged > Forbidden), but lowering
/// `strict` (true -> false), dropping a preset stage, or loosening the
/// mount policy is a CONFIG_RELAXATION_DENIED. `test_globs` pass through
/// from the delta (the preset plan's globs are per-phase authoring data).
fn merge_ci_plan_tightening(
    preset: &CiPhasePlan,
    delta: &CiPhasePlan,
    phase: &PhaseId,
    enforce_tightening: bool,
) -> Result<CiPhasePlan, String> {
    if enforce_tightening {
        if preset.strict && !delta.strict {
            return Err(format!(
                "CONFIG_RELAXATION_DENIED: phase {} lowers ci_plan strict (true -> false)",
                phase.0
            ));
        }
        for stage in &preset.stages {
            if !delta.stages.contains(stage) {
                return Err(format!(
                    "CONFIG_RELAXATION_DENIED: phase {} drops preset ci stage {}",
                    phase.0, stage
                ));
            }
        }
        if mount_permissiveness(&delta.app_mount_policy) > mount_permissiveness(&preset.app_mount_policy) {
            return Err(format!(
                "CONFIG_RELAXATION_DENIED: phase {} loosens ci_plan app_mount_policy ({:?} -> {:?})",
                phase.0, preset.app_mount_policy, delta.app_mount_policy
            ));
        }
    }
    let mut stages = preset.stages.clone();
    for stage in &delta.stages {
        if !stages.contains(stage) {
            stages.push(*stage);
        }
    }
    stages.sort();
    Ok(CiPhasePlan {
        stages,
        test_globs: delta.test_globs.clone(),
        // With tightening on, a legal delta is never looser than the preset;
        // take the stricter of the two so the merged plan never regresses.
        app_mount_policy: if enforce_tightening
            && mount_permissiveness(&delta.app_mount_policy) < mount_permissiveness(&preset.app_mount_policy)
        {
            delta.app_mount_policy
        } else {
            preset.app_mount_policy
        },
        strict: preset.strict || delta.strict,
    })
}

pub fn merge_sdd_5_schema(cfg: &Value) -> Result<LifecycleSchema, String> {
    let view = lifecycle_view(cfg);
    if let Some(preset) = &view.preset {
        if !preset.contains(PRESET_ID) {
            return Err(format!("unsupported lifecycle preset `{preset}` (expected {PRESET_ID})"));
        }
    }
    let enforce_tightening = view.enforce_monotonic_tightening.unwrap_or(true);
    let mut schema = default_sdd_5_schema();
    // Rank authority for `min_upstream_phase` ids while merging: the preset
    // schema's own phases, snapshotted before the mutable `spec` borrow
    // below so the lookup stays legal.
    let preset_ranks: Vec<(PhaseId, u32)> =
        schema.phases.iter().map(|spec| (spec.id.clone(), spec.rank)).collect();
    let rank_of = |id: &PhaseId| {
        preset_ranks.iter().find(|(phase, _)| phase == id).map(|(_, rank)| *rank).unwrap_or(0)
    };
    if let Some(plugin) = view.plugin {
        schema.plugin_id = plugin;
    }
    for (phase_id, delta) in &view.phase_overrides {
        let spec = schema
            .phases
            .iter_mut()
            .find(|spec| &spec.id == phase_id)
            .ok_or_else(|| {
                format!("phase_overrides references unknown phase {}", phase_id.0)
            })?;
        // Arch §5.2: overrides tighten the preset — strongest approval and
        // quarantine floor win, rule/ban/escalation sets union, write rules
        // merge per-target with strictness (never weaker than the preset).
        if let Some(approval) = delta.approval {
            let preset_rank = match spec.approval {
                ApprovalPolicy::Auto => 0u8,
                ApprovalPolicy::Signed => 1,
            };
            let delta_rank = match approval {
                ApprovalPolicy::Auto => 0u8,
                ApprovalPolicy::Signed => 1,
            };
            if delta_rank >= preset_rank {
                spec.approval = approval;
            }
        }
        if let Some(escalate_signed_if) = &delta.escalate_signed_if {
            for trigger in escalate_signed_if.clone() {
                if !spec.escalate_signed_if.contains(&trigger) {
                    spec.escalate_signed_if.push(trigger);
                }
            }
        }
        if let Some(write_rules) = &delta.write_rules {
            spec.write_rules =
                merge_write_rules_tightening(&spec.write_rules, write_rules, phase_id, enforce_tightening)?;
        }
        if let Some(rules) = &delta.rules {
            for new_rule in rules {
                if !spec.rules.iter().any(|existing| existing.rule_id == new_rule.rule_id) {
                    spec.rules.push(new_rule.clone());
                }
            }
        }
        if let Some(lexical_bans) = &delta.lexical_bans {
            for ban in lexical_bans {
                if !spec.lexical_bans.contains(ban) {
                    spec.lexical_bans.push(ban.clone());
                }
            }
        }
        if let Some(quarantine_spec) = &delta.quarantine {
            let preset_floor = spec
                .quarantine
                .min_upstream_phase
                .as_ref()
                .map(&rank_of)
                .unwrap_or(0);
            let delta_floor = quarantine_spec
                .min_upstream_phase
                .as_ref()
                .map(&rank_of)
                .unwrap_or(0);
            spec.quarantine.min_upstream_phase = if delta_floor >= preset_floor {
                quarantine_spec.min_upstream_phase.clone()
            } else {
                spec.quarantine.min_upstream_phase.clone()
            };
            // allow_fake_fallback: false is the stricter pole.
            spec.quarantine.allow_fake_fallback =
                spec.quarantine.allow_fake_fallback && quarantine_spec.allow_fake_fallback;
        }
        if let Some(ci_plan) = &delta.ci_plan {
            spec.ci_plan = merge_ci_plan_tightening(&spec.ci_plan, ci_plan, phase_id, enforce_tightening)?;
        }
    }
    schema.phases.sort_by_key(|spec| spec.rank);
    for pair in schema.phases.windows(2) {
        if pair[0].rank >= pair[1].rank {
            return Err(format!(
                "phase_overrides break monotonic rank order: {} (rank {}) before {} (rank {})",
                pair[0].id.0, pair[0].rank, pair[1].id.0, pair[1].rank
            ));
        }
    }
    if enforce_tightening {
        let mut floor_rank: Option<u32> = None;
        for spec in &schema.phases {
            let current = spec
                .quarantine
                .min_upstream_phase
                .as_ref()
                .map(&rank_of)
                .unwrap_or(0);
            if floor_rank.is_some_and(|previous| current < previous) {
                return Err(format!(
                    "phase_overrides loosen quarantine floor at {} ({} < previous {})",
                    spec.id.0,
                    current,
                    floor_rank.unwrap_or(0),
                ));
            }
            floor_rank = Some(current.max(floor_rank.unwrap_or(0)));
        }
    }
    Ok(schema)
}
