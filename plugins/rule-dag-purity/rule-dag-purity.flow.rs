use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::reports::ContractDiffReport;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use serde_json::Value;

use crate::core::{dag, purity};
use crate::ports::ContractDiffGitPort;

pub fn diff_contracts(
    base_ref: &str, target: Option<&str>, allow_contract_change: bool, snap: &WorkspaceSnapshot, port: &dyn ContractDiffGitPort,
) -> ContractDiffReport {
    // Resolve the target contract and scope the blob reads to exactly its
    // own files (explicit target, else the first contract in
    // `snap.contracts`, else an aggregate of every contract unit). Reading
    // base blobs for ALL contract units while hashing live bytes only for
    // the target made every multi-contract repo report false drift on a
    // clean tree: the two ABI hashes summed different file sets.
    let (target_id, contract_paths) = dag::contract_diff_scope(target, snap);
    let root = snap.repo_root.clone();
    let blobs = port.read_base_blobs(&root, base_ref, &contract_paths);
    let live = port.read_live_blobs(&root, &contract_paths);
    dag::compute_contract_diff(
        base_ref,
        &target_id,
        allow_contract_change,
        snap,
        contract_paths,
        blobs,
        live,
    )
}

pub fn evaluate_dag(batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
    dag::evaluate_batch(batch, cfg)
}

pub fn evaluate_purity(batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
    let ctx = crate::core::context::RuleCtx::new(cfg);
    let mut diags = Vec::new();
    for m in batch {
        diags.extend(purity::evaluate_module_purity(&ctx, m));
    }
    diags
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
