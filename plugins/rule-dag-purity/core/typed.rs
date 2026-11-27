//! Typed rule-input view over the serialized `global_rule_config`: the
//! snapshot, domain graph, and import edges deserialize once into
//! kernel-ir types instead of ad-hoc `serde_json::Value` walking
//! (`cfg.get("units")...` / `schema_phase_rank`). This is the frozen-ABI
//! half of the codegendrop `RuleEvalInput` migration: Agent 1 owns the
//! `contracts/plugin-abi` trait change, Agent 2 owns the pipeline
//! hand-off, so the typed structs are parsed out of the JSON carrier the
//! pipeline still sends today.

use std::collections::BTreeMap;
use std::path::PathBuf;

use kernel_ir::idl::lifecycle::{PhaseId, PhaseSpec};
use kernel_ir::idl::module_ir::{DomainGraph, ImportEdge};
use kernel_ir::idl::workspace::{DomainId, WorkspaceSnapshot};
use serde::Deserialize;
use serde_json::Value;

/// Exactly the field set of `WorkspaceSnapshot` (deny_unknown_fields on
/// the contract type): keeping ONLY these keys makes the typed parse
/// immune to whatever else `global_rule_config` layers on top of the
/// serialized snapshot (graph, import_edges, reachability, ...).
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

pub(crate) struct RuleInput {
    pub snapshot: Option<WorkspaceSnapshot>,
    pub graph: Option<DomainGraph>,
    pub import_edges: Vec<ImportEdge>,
    ranks: BTreeMap<String, u8>,
}

/// Serialized import-edge shape produced by `global_rule_config`
/// (`src_file` / `dst_file` / `dst_domain` — no layer attribution).
#[derive(Deserialize)]
struct EdgeJson {
    src_file: PathBuf,
    dst_file: PathBuf,
    dst_domain: Option<String>,
}

fn typed_snapshot(cfg: &Value) -> Option<WorkspaceSnapshot> {
    let obj = cfg.get("snapshot").unwrap_or(cfg).as_object()?;
    let mut kept = serde_json::Map::new();
    for field in SNAPSHOT_FIELDS {
        if let Some(v) = obj.get(field) {
            kept.insert(field.to_string(), v.clone());
        }
    }
    serde_json::from_value(Value::Object(kept)).ok()
}

impl RuleInput {
    pub(crate) fn parse(cfg: &Value) -> RuleInput {
        let snapshot = typed_snapshot(cfg);
        let ranks = snapshot
            .as_ref()
            .map(|snap| {
                snap.lifecycle_schema
                    .phases
                    .iter()
                    .map(|spec| (spec.id.0.clone(), spec.rank.min(u8::MAX as u32) as u8))
                    .collect::<BTreeMap<String, u8>>()
            })
            .unwrap_or_default();
        let graph = cfg
            .get("graph")
            .and_then(|g| serde_json::from_value::<DomainGraph>(g.clone()).ok());
        let import_edges = cfg
            .get("import_edges")
            .and_then(Value::as_array)
            .map(|edges| {
                edges
                    .iter()
                    .filter_map(|edge| {
                        let parsed: EdgeJson = serde_json::from_value(edge.clone()).ok()?;
                        Some(ImportEdge {
                            src_file: parsed.src_file,
                            dst_file: parsed.dst_file,
                            dst_domain: parsed.dst_domain.map(DomainId),
                            dst_layer: None,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        RuleInput { snapshot, graph, import_edges, ranks }
    }

    /// Rank of a phase id inside the workspace lifecycle schema (the
    /// schema is the only rank authority). Typed replacement for the
    /// retired `kernel_ir::idl::lifecycle::schema_phase_rank` JSON walker.
    pub(crate) fn phase_rank(&self, id: &str) -> Option<u8> {
        self.ranks.get(id).copied()
    }

    /// PhaseSpec for `id`, preset merged with the `phase_overrides` delta
    /// (rule/ban sets union per ARCH §5.2), when the schema defines it.
    pub(crate) fn merged_phase_spec(&self, id: &str) -> Option<PhaseSpec> {
        let snap = self.snapshot.as_ref()?;
        let mut spec = snap
            .lifecycle_schema
            .phases
            .iter()
            .find(|candidate| candidate.id.0 == id)?
            .clone();
        if let Some(delta) = snap.config.lifecycle.phase_overrides.get(&PhaseId(id.to_string())) {
            if let Some(rules) = &delta.rules {
                for rule in rules {
                    if !spec.rules.iter().any(|existing| existing.rule_id == rule.rule_id) {
                        spec.rules.push(rule.clone());
                    }
                }
            }
            if let Some(bans) = &delta.lexical_bans {
                for ban in bans {
                    if !spec.lexical_bans.contains(ban) {
                        spec.lexical_bans.push(ban.clone());
                    }
                }
            }
        }
        Some(spec)
    }

    /// Effective `lexical_bans` for a unit phase: own-phase bans plus
    /// inherited lower-phase bans when `inherit_lower_phase_rules` is set
    /// (the same merge `effective_phase_spec` applies for the pipeline).
    pub(crate) fn lexical_bans(&self, phase: &str) -> Vec<(String, Vec<String>)> {
        let snap = match &self.snapshot {
            Some(snap) => snap,
            None => return Vec::new(),
        };
        let mut out: Vec<(String, Vec<String>)> = Vec::new();
        let merge_bans = |bans: &[(kernel_ir::idl::lifecycle::LayerGlob, Vec<String>)]| {
            let mut merged: Vec<(String, Vec<String>)> = Vec::new();
            for (glob, tokens) in bans {
                let entry = (glob.0.clone(), tokens.clone());
                if !merged.contains(&entry) {
                    merged.push(entry);
                }
            }
            merged
        };
        if let Some(spec) = self.merged_phase_spec(phase) {
            out.extend(merge_bans(&spec.lexical_bans));
        }
        if snap.config.lifecycle.inherit_lower_phase_rules {
            let target = self.phase_rank(phase);
            for lower in &snap.lifecycle_schema.phases {
                if target.is_none_or(|rank| u32::from(lower.rank) >= u32::from(rank)) {
                    continue;
                }
                if let Some(spec) = self.merged_phase_spec(&lower.id.0) {
                    out.extend(merge_bans(&spec.lexical_bans));
                }
            }
        }
        out
    }
}
