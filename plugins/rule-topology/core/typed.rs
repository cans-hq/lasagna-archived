//! Typed rule-input view over the serialized `global_rule_config`: the
//! snapshot and import edges deserialize once into kernel-ir types instead
//! of ad-hoc `serde_json::Value` walking (`cfg.get("units")...` /
//! `schema_phase_rank`). Frozen-ABI half of the codegendrop
//! `RuleEvalInput` migration (Agent 1 owns the plugin-abi trait change).
//!
//! The DAG law forbids sharing this helper with `rule-dag-purity` /
//! `ctx-bpe`, so each rule crate carries its own minimal typed view.

use std::collections::BTreeMap;
use std::path::PathBuf;

use kernel_ir::idl::workspace::WorkspaceSnapshot;
use serde::Deserialize;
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

/// Serialized import-edge pairs (`src_file`, `dst_file`) for the
/// forbidden-targets namespace check — typed off `cfg["import_edges"]`.
pub(crate) fn import_pairs(cfg: &Value) -> Vec<(String, String)> {
    #[derive(Deserialize)]
    struct EdgeJson {
        src_file: PathBuf,
        dst_file: PathBuf,
    }
    cfg.get("import_edges")
        .and_then(Value::as_array)
        .map(|edges| {
            edges
                .iter()
                .filter_map(|edge| {
                    let parsed: EdgeJson = serde_json::from_value(edge.clone()).ok()?;
                    Some((
                        parsed.src_file.to_string_lossy().into_owned(),
                        parsed.dst_file.to_string_lossy().into_owned(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default()
}
