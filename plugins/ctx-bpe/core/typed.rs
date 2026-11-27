//! Typed rule-input view for `ctx-bpe`: the snapshot deserializes once
//! into kernel-ir types instead of ad-hoc `serde_json::Value` walking
//! (`cfg.get("units")...` / `schema_phase_rank`). Frozen-ABI half of the
//! codegendrop `RuleEvalInput` migration. The DAG law forbids sharing
//! this helper with the other rule crates, so it lives here minimally.

use std::collections::BTreeMap;
use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use serde_json::Value;

const SNAPSHOT_FIELDS: [&str; 13] = [
    "schema_version",
    "repo_root",
    "config",
    "legacy_paths",
    "lifecycle_schema",
    "resolver_configs_hash",
    "external_contracts_hash",
    "external_roots",
    "units",
    "contracts",
    "locked_presets",
    "locked_plugins",
    "unmapped_files",
];

pub(crate) fn typed_snapshot(cfg: &Value) -> Option<WorkspaceSnapshot> {
    let obj = cfg.get("snapshot").unwrap_or(cfg).as_object()?;
    let mut kept = serde_json::Map::new();
    for field in SNAPSHOT_FIELDS {
        if let Some(v) = obj.get(field) {
            kept.insert(field.to_string(), v.clone());
        }
    }
    serde_json::from_value(Value::Object(kept)).ok()
}

/// Phase id -> rank from the workspace lifecycle schema (the only rank
/// authority). Typed replacement for the retired
/// `kernel_ir::idl::lifecycle::schema_phase_rank` JSON walker.
pub(crate) fn phase_ranks(cfg: &Value) -> BTreeMap<String, u8> {
    typed_snapshot(cfg)
        .map(|snap| {
            snap.lifecycle_schema
                .phases
                .iter()
                .map(|spec| (spec.id.0.clone(), spec.rank.min(u8::MAX as u32) as u8))
                .collect()
        })
        .unwrap_or_default()
}

/// The unit owning `module` (longest `root_dir` prefix match), typed off
/// the snapshot.
pub(crate) fn owning_unit<'a>(
    snap: &'a WorkspaceSnapshot,
    module: &ParsedModule,
) -> Option<&'a kernel_ir::idl::workspace::UnitState> {
    let path = module.path.to_string_lossy();
    snap.units
        .values()
        .filter(|unit| {
            let root = unit.root_dir.to_string_lossy();
            !root.is_empty() && path.starts_with(root.as_ref())
        })
        .max_by_key(|unit| unit.root_dir.to_string_lossy().len())
}
