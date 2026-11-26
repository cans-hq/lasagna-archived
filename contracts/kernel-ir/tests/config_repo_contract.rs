//! Behavioral contract suite for `kernel-ir` config surface.
//!
//! Parses the repository's own `lasagna.yaml` through the full
//! `ResolvedGlobalConfig` schema (deny_unknown_fields) and asserts the
//! governance invariants the P3 boot slice depends on.

use std::collections::BTreeSet;
use std::path::PathBuf;

use kernel_ir::idl::config::ResolvedGlobalConfig;
use kernel_ir::idl::lifecycle::PhaseId;

const REPO_YAML: &str = "../../lasagna.yaml";

fn load() -> ResolvedGlobalConfig {
    let raw = std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(REPO_YAML))
        .expect("repo lasagna.yaml must be readable from contract tests");
    serde_yml::from_str(&raw).expect("lasagna.yaml must satisfy ResolvedGlobalConfig schema")
}

#[test]
fn repo_config_parses_strictly() {
    let cfg = load();
    assert_eq!(cfg.schema_version, 1);
    assert_eq!(
        cfg.workspace.as_ref().map(|w| w.mode),
        Some(kernel_ir::idl::config::WorkspaceMode::Greenfield)
    );
}

#[test]
fn repo_config_declares_all_five_phases() {
    let cfg = load();
    let keys: BTreeSet<String> = cfg
        .lifecycle
        .phase_overrides
        .keys()
        .map(|p: &PhaseId| p.0.clone())
        .collect();
    for phase in ["P0", "P1", "P2", "P3", "P4"] {
        assert!(keys.contains(phase), "phase {phase} must be configured in lasagna.yaml");
    }
    assert_eq!(cfg.lifecycle.plugin, "lifecycle-sdd");
    assert_eq!(cfg.lifecycle.preset, "local:builtin/sdd-5");
}

#[test]
fn p3_quarantine_blocks_low_upstream_and_fakes() {
    let cfg = load();
    let p3 = cfg
        .lifecycle
        .phase_overrides
        .get(&PhaseId("P3".into()))
        .expect("P3 override must exist");
    let quarantine = p3.quarantine.as_ref().expect("P3 must declare quarantine");
    assert_eq!(quarantine.min_upstream_phase, Some(PhaseId("P3".into())));
    assert!(!quarantine.allow_fake_fallback, "P3 forbids fake fallback");

    let p4 = cfg
        .lifecycle
        .phase_overrides
        .get(&PhaseId("P4".into()))
        .expect("P4 override must exist");
    let quarantine = p4.quarantine.as_ref().expect("P4 must declare quarantine");
    assert_eq!(quarantine.min_upstream_phase, Some(PhaseId("P4".into())));
    assert!(!quarantine.allow_fake_fallback);
}

#[test]
fn phase_rules_are_deduplicated() {
    let cfg = load();
    for (phase, delta) in &cfg.lifecycle.phase_overrides {
        let Some(rules) = &delta.rules else { continue };
        let mut seen = BTreeSet::new();
        for rule in rules {
            let identity = (rule.rule_id.0.clone(), rule.target.clone());
            assert!(
                seen.insert(identity.clone()),
                "duplicate rule {identity:?} in phase {} — P3/P4 rule lists must be deduplicated",
                phase.0
            );
        }
    }
}

#[test]
fn mount_policy_ladder_is_monotonic() {
    let cfg = load();
    let mount = |phase: &str| {
        cfg.lifecycle
            .phase_overrides
            .get(&PhaseId(phase.into()))
            .and_then(|d| d.ci_plan.as_ref())
            .map(|c| c.app_mount_policy)
            .expect("ci_plan must exist for every phase")
    };
    use kernel_ir::idl::lifecycle::MountPolicy::*;
    assert_eq!(mount("P0"), Forbidden);
    assert_eq!(mount("P1"), Forbidden);
    assert_eq!(mount("P2"), DevFlagged);
    assert_eq!(mount("P3"), Staging);
    assert_eq!(mount("P4"), Production);

    let p4_strict = cfg
        .lifecycle
        .phase_overrides
        .get(&PhaseId("P4".into()))
        .and_then(|d| d.ci_plan.as_ref())
        .expect("P4 ci_plan");
    assert!(p4_strict.strict, "P4 CI must be strict");
    let p4_stages = &p4_strict.stages;
    assert!(!p4_stages.contains(&0), "P4 drops stage-0 bootstrap");
}

#[test]
fn p3_test_globs_unlock_contract_tests_only() {
    let cfg = load();
    let p3 = cfg
        .lifecycle
        .phase_overrides
        .get(&PhaseId("P3".into()))
        .and_then(|d| d.ci_plan.as_ref())
        .expect("P3 ci_plan");
    assert!(p3.test_globs.iter().any(|g| g == "contracts/*/tests/**"));
    assert!(p3.stages.contains(&5), "P3 CI includes stage-5 tests");
}

#[test]
fn token_budget_caps_are_wired() {
    let cfg = load();
    assert_eq!(cfg.token_budget.tokenizer, "cl100k_base");
    assert_eq!(cfg.token_budget.caps.task_pack, 12000);
    assert_eq!(cfg.token_budget.caps.per_file, 3000);
    assert!(cfg.token_budget.warn_threshold > 0.0 && cfg.token_budget.warn_threshold <= 1.0);
    assert_eq!(cfg.token_budget.context_packing.overflow_action, "error");
}

#[test]
fn non_suppressible_rules_are_pinned() {
    let cfg = load();
    let dag_purity = cfg
        .plugin_configs
        .get("rule-dag-purity")
        .expect("rule-dag-purity plugin config must exist");
    let non_suppressible: Vec<String> = dag_purity
        .get("non_suppressible_rules")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .expect("non_suppressible_rules list");
    for pinned in [
        "NO_SILENT_SLOP",
        "DAG_CYCLE_DETECTED",
        "CROSS_DOMAIN_IMPORT",
        "ABI_PIN_MISMATCH",
        "CONTAINMENT_VIOLATION",
    ] {
        assert!(
            non_suppressible.iter().any(|r| r == pinned),
            "{pinned} must stay non-suppressible"
        );
    }
}

#[test]
fn hard_control_locks_cover_lasagna_control_plane() {
    let cfg = load();
    for lock in ["lasagna.yaml", "lasagna.lock", "AGENTS.md", ".git/**"] {
        assert!(
            cfg.containment.hard_control_locks.iter().any(|l| l == lock),
            "{lock} must be a hard control lock"
        );
    }
    assert!(cfg.containment.negative_invariants.required);
    assert_eq!(cfg.containment.negative_invariants.anchor, "Negative Invariants");
}

#[test]
fn lifecycle_plugin_config_pins_boot_slice_plugin() {
    let cfg = load();
    let builtin = &cfg.plugins.builtin_enabled;
    for id in [
        "lang-rust",
        "lifecycle-sdd",
        "rule-topology",
        "rule-dag-purity",
        "ctx-bpe",
    ] {
        assert!(builtin.iter().any(|b| b == id), "{id} must be builtin-enabled");
    }
    assert!(cfg.plugins.external_enabled.is_empty());
    assert!(cfg.plugins.remote.enforce_offline_runtime);
    assert!(cfg.plugins.remote.require_immutable_rev);
}

#[test]
fn pipeline_fail_fast_and_single_worker_budget() {
    let cfg = load();
    assert!(cfg.pipeline.fail_fast);
    assert_eq!(cfg.pipeline.affected_pruning, true);
    assert_eq!(cfg.pipeline.l4_l5_max_workers, "1");
    assert_eq!(cfg.pipeline.baseline_ratchet, PathBuf::from(".lasagna/baseline.json"));
}

#[test]
fn reporting_is_atomic_and_bounded() {
    let cfg = load();
    assert!(cfg.reporting.atomic_write);
    assert!(cfg.reporting.create_parent_dirs);
    assert_eq!(cfg.reporting.max_bytes, 10485760);
    assert!(!cfg.reporting.allow_out_of_scope);
    assert_eq!(cfg.reporting.pagination.default_page_size, 50);
    assert!(cfg.reporting.pagination.bypass_for_sarif);
}
