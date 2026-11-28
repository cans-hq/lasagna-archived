//! Shared language-plugin helper grammar (P3 WO A1 task 5): the four
//! `lang-*` crates each carried private byte-equivalent copies of
//! `base_env`, `tier_filter`, `module_in_unit`, and `phase_schedules`
//! (identical logic, no language-specific behavior). The DAG law forbids
//! binding `lang-*` crates together, so the shared helpers live here —
//! additive to the ABI, pure, and I/O-free.

use std::collections::BTreeMap;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::workspace::UnitState;

use super::hooks::SemanticEvalInput;

/// Delegate environment base: a deterministic `CI=1` marker so language
/// toolchains (cargo, tsc, go, mypy) take their non-interactive code
/// paths. Identical for every language — each `lang-*` delegate spec
/// previously rebuilt this one-entry map privately.
pub fn base_env() -> BTreeMap<String, String> {
    BTreeMap::from([("CI".to_string(), "1".to_string())])
}

/// Test-tier selector out of a lifecycle test glob (`*.<tier>.*`): the
/// cargo `--tests <tier>` / tsc `--testMatch` style filter, or `None`
/// when the glob is not a plain tier shape.
pub fn tier_filter(glob: &str) -> Option<String> {
    let tier = glob
        .strip_prefix("*.")
        .and_then(|g| g.strip_suffix(".*"))?;
    if tier.is_empty() || tier.contains('*') || tier.contains('.') || tier.contains('/') {
        return None;
    }
    Some(tier.to_string())
}

/// Does this parsed module belong to the unit under evaluation? Module
/// domain attribution wins; otherwise the module sits under the unit's
/// root directory.
pub fn module_in_unit(module: &ParsedModule, unit: &UnitState) -> bool {
    module.domain.as_ref() == Some(&unit.manifest.id)
        || module.path.strip_prefix(&unit.root_dir).is_ok()
}

/// Is `rule_id` scheduled by the target phase's `PhaseSpec.rules` in the
/// workspace lifecycle schema? The schema (merged with the yaml
/// `phase_overrides` by `LifecyclePlugin::describe`) is the only rule
/// activation authority — never a hardcoded rank threshold.
pub fn phase_schedules(input: &SemanticEvalInput<'_>, rule_id: &str) -> bool {
    input
        .lifecycle_schema
        .phases
        .iter()
        .find(|spec| spec.id == input.target_phase)
        .is_some_and(|spec| {
            spec.rules
                .iter()
                .any(|configured| configured.rule_id.0 == rule_id)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_env_marks_ci() {
        let env = base_env();
        assert_eq!(env.get("CI").map(String::as_str), Some("1"));
    }

    #[test]
    fn tier_filter_extracts_plain_tiers() {
        assert_eq!(tier_filter("*.smoke.*").as_deref(), Some("smoke"));
        assert_eq!(tier_filter("*.unit.*").as_deref(), Some("unit"));
        assert_eq!(tier_filter("*.a.b.*"), None);
        assert_eq!(tier_filter("*.smoke"), None);
        assert_eq!(tier_filter("tests/foo.rs"), None);
    }

    #[test]
    fn module_in_unit_by_domain_or_root() {
        let unit = serde_json::from_value::<kernel_ir::idl::workspace::UnitState>(serde_json::json!({
            "manifest": {
                "id": "cli",
                "kind": "app",
                "language": "rust",
                "contract_mode": "consumer",
                "reachability": {"discovery": "static"},
                "phase": "P3",
            },
            "root_dir": "apps/cli",
            "layers": {},
            "root_files": [],
            "topology_mode": "Dir",
        }))
        .expect("unit state deserializes");
        let module = ParsedModule {
            path: "apps/cli/lib.rs".into(),
            domain: None,
            layer: None,
            blake3_hash: [0u8; 32],
            bpe_tokens: 0,
            has_impl_bodies: false,
            is_fake_adapter: false,
            exports: Vec::new(),
            raw_imports: Vec::new(),
            pragmas: Vec::new(),
            captures: Default::default(),
            cache_key: [0u8; 32],
        };
        assert!(module_in_unit(&module, &unit));
        let mut attributed = module.clone();
        attributed.domain = Some(kernel_ir::idl::workspace::DomainId("cli".to_string()));
        assert!(module_in_unit(&attributed, &unit));
        let mut foreign = module;
        foreign.path = "domains/containment/lib.rs".into();
        assert!(!module_in_unit(&foreign, &unit));
    }
}
