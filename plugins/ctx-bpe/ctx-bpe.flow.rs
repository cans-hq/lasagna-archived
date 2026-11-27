use std::collections::BTreeMap;
use std::path::PathBuf;
use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::reports::ContextPackReport;
use kernel_ir::idl::telemetry::Diagnostic;
use plugin_abi::idl::hooks::{ContextSlice, ContextTier, PluginErr};
use serde_json::Value;

use crate::core::{counter, packer};

/// Max bytes of real source loaded per file for Full/Used context tiers.
/// Larger files still pack, but their snippet is not embedded in the report.
const MAX_SOURCE_BYTES: u64 = 1_048_576;

pub fn serialize_context(slice: &ContextSlice) -> Result<ContextPackReport, PluginErr> {
    let sources = load_slice_sources(slice);
    packer::pack_context_slice(slice, &sources)
}

/// The flow layer owns I/O: for content tiers (Full/Used, and Auto when it
/// resolves to full) the packer needs the real file text, which `core/` may
/// never touch. Sigs tiers never touch the disk.
fn load_slice_sources(slice: &ContextSlice) -> BTreeMap<PathBuf, String> {
    let mut sources = BTreeMap::new();
    if slice.tier == ContextTier::Sigs {
        return sources;
    }
    for module in &slice.modules {
        let path = if module.path.is_absolute() {
            module.path.clone()
        } else {
            slice.root.join(&module.path)
        };
        let Ok(meta) = std::fs::metadata(&path) else { continue };
        if !meta.is_file() || meta.len() > MAX_SOURCE_BYTES {
            continue;
        }
        if let Ok(text) = std::fs::read_to_string(&path) {
            sources.insert(module.path.clone(), text);
        }
    }
    sources
}

pub fn evaluate_l2_tokens(batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
    counter::evaluate_token_budgets(batch, cfg)
}

/// Bridge adapter (codegendrop shared ABI): builds the legacy JSON rule
/// config from the typed `RuleEvalInput` so the existing core walkers keep
/// evaluating unchanged until the typed core migration lands. The root is
/// the serialized snapshot, with `graph` / `import_edges` and the lifecycle
/// sections injected exactly where the walkers expect them.
pub fn rule_input_cfg(input: &plugin_abi::idl::hooks::RuleEvalInput<'_>) -> Value {
    let mut root = serde_json::to_value(input.snapshot).unwrap_or(Value::Null);
    let Some(obj) = root.as_object_mut() else { return root };
    inject_graph_and_edges(obj, input);
    inject_config_sections(obj, &input.snapshot.config);
    inject_lexical_bans(obj, input.snapshot);
    root
}

fn inject_graph_and_edges(obj: &mut serde_json::Map<String, Value>, input: &plugin_abi::idl::hooks::RuleEvalInput<'_>) {
    let graph = serde_json::to_value(input.graph).unwrap_or(Value::Null);
    obj.insert("graph".to_string(), graph);
    let edges: Vec<Value> = input
        .import_edges
        .iter()
        .map(edge_json)
        .collect();
    obj.insert("import_edges".to_string(), Value::Array(edges));
}

fn edge_json(edge: &kernel_ir::idl::module_ir::ImportEdge) -> Value {
    serde_json::json!({
        "src_file": edge.src_file.display().to_string(),
        "dst_file": edge.dst_file.display().to_string(),
        "dst_domain": edge.dst_domain.as_ref().map(|d| d.0.as_str()),
    })
}

fn inject_config_sections(obj: &mut serde_json::Map<String, Value>, config: &kernel_ir::idl::config::ResolvedGlobalConfig) {
    let sections = [
        ("reachability", serde_json::to_value(&config.reachability)),
        ("lifecycle", serde_json::to_value(&config.lifecycle)),
        ("phase_overrides", serde_json::to_value(&config.lifecycle.phase_overrides)),
    ];
    for (key, value) in sections {
        obj.insert(key.to_string(), value.unwrap_or(Value::Null));
    }
}

/// PhaseSpec.lexical_bans ride the unit entries (same contract the pipeline's
/// old `global_rule_config` provided) so purity enforcement can apply them.
fn inject_lexical_bans(obj: &mut serde_json::Map<String, Value>, snapshot: &kernel_ir::idl::workspace::WorkspaceSnapshot) {
    let Some(units) = obj.get_mut("units").and_then(Value::as_object_mut) else { return };
    for (uid, unit) in &snapshot.units {
        let bans = unit_lexical_bans(snapshot, unit);
        if bans.is_empty() {
            continue;
        }
        if let Some(entry) = units.get_mut(&uid.0).and_then(Value::as_object_mut) {
            entry.insert("lexical_bans".to_string(), Value::Array(bans));
        }
    }
}

fn unit_lexical_bans(snapshot: &kernel_ir::idl::workspace::WorkspaceSnapshot, unit: &kernel_ir::idl::workspace::UnitState) -> Vec<Value> {
    let schema = &snapshot.lifecycle_schema;
    let Some(spec) = schema.phases.iter().find(|phase| phase.id == unit.manifest.phase) else {
        return Vec::new();
    };
    let mut bans = spec.lexical_bans.clone();
    if snapshot.config.lifecycle.inherit_lower_phase_rules {
        inherit_lower_bans(schema, spec.rank, &mut bans);
    }
    bans.iter().map(ban_json).collect()
}

fn inherit_lower_bans(schema: &kernel_ir::idl::lifecycle::LifecycleSchema, rank: u32, bans: &mut Vec<(kernel_ir::idl::lifecycle::LayerGlob, Vec<String>)>) {
    let mut lower: Vec<&kernel_ir::idl::lifecycle::PhaseSpec> =
        schema.phases.iter().filter(|phase| phase.rank < rank).collect();
    lower.sort_by_key(|phase| phase.rank);
    for phase in lower {
        for ban in &phase.lexical_bans {
            if !bans.contains(ban) {
                bans.push(ban.clone());
            }
        }
    }
}

fn ban_json(ban: &(kernel_ir::idl::lifecycle::LayerGlob, Vec<String>)) -> Value {
    serde_json::json!({ "target": ban.0 .0, "banned": ban.1 })
}
