#[path = "rule-dag-purity.flow.rs"]
mod flow;
#[path = "rule-dag-purity.ports.rs"]
mod ports;
mod core;
mod adapters;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::reports::ContractDiffReport;
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer};
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use plugin_abi::idl::hooks::{ContractDiffHook, RuleEvalInput, RulePlugin};
use serde_json::Value;

/// Per-module AST purity plugin (p3 workorder Agent 3, D1): the
/// capture-driven detector family — stubs, slop, purity shapes, lexical
/// bans, pragmas — evaluated module-by-module through `RuleCtx`, plus the
/// structural `ContractDiffHook`. Every rule it runs is `per_module` in
/// `assets/rules.json` and needs `ParsedModule.captures`.
pub struct RuleDagPurityPlugin;

/// Whole-batch DAG-law plugin (p3 workorder Agent 3, D1): the workspace
/// graph rules — cross-domain imports, cycles, legacy contagion, dead
/// exports, reachability, blast radius, consumer parity — evaluated once
/// per batch over the snapshot's graph and import edges (never per
/// module, never over captures). Both plugins legitimately live at L3
/// (edges and captures both exist only post-parse); collapsing them into
/// one evaluate call would break the apps' registered plugin lists, so
/// the split is by input shape instead: captures vs graph.
pub struct RuleDagPurityCstPlugin;

use self::core::context::{Gate, RuleDef};

#[derive(serde::Deserialize)]
struct RegistryRule {
    id: String,
    code: String,
    exit_code: u8,
    #[serde(default)]
    target: String,
    gate: String,
    #[serde(default)]
    hard: bool,
    #[serde(default)]
    soft: bool,
    #[serde(default)]
    per_module: bool,
    #[serde(default)]
    non_suppressible: bool,
}

const RULES_REGISTRY_JSON: &str = include_str!("assets/rules.json");

pub(crate) fn rule_defs() -> &'static [RuleDef] {
    static REGISTRY: std::sync::OnceLock<Vec<RuleDef>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        let doc: Value = serde_json::from_str(RULES_REGISTRY_JSON).unwrap_or(Value::Null);
        doc.get("rules")
            .and_then(Value::as_array)
            .map(|rules| {
                rules
                    .iter()
                    .filter_map(|r| {
                        let entry: RegistryRule = serde_json::from_value(r.clone()).ok()?;
                        Some(RuleDef {
                            kebab: entry.id,
                            code: entry.code,
                            exit: entry.exit_code,
                            target: entry.target,
                            gate: Gate::parse(&entry.gate)?,
                            hard: entry.hard,
                            soft: entry.soft,
                            per_module: entry.per_module,
                            non_suppressible: entry.non_suppressible,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    })
}


impl ContractDiffHook for RuleDagPurityPlugin {
    fn diff_contracts(
        &self, base_ref: &str, target: Option<&str>, allow_contract_change: bool, snap: &WorkspaceSnapshot,
    ) -> ContractDiffReport {
        flow::diff_contracts(base_ref, target, allow_contract_change, snap, &adapters::gix_diff::GixContractDiffAdapter)
    }
}

impl RulePlugin for RuleDagPurityPlugin {
    // AST purity rules are capture-dependent: they must execute post-CST (L3)
    // against parsed modules, never on the unparsed light pass (WO-1.1.2).
    fn target_layer(&self) -> PipelineLayer { PipelineLayer::L3 }
    fn evaluate(&self, batch: &[ParsedModule], input: &RuleEvalInput<'_>) -> Vec<Diagnostic> { flow::evaluate_purity(batch, input) }
}

impl RulePlugin for RuleDagPurityCstPlugin {
    fn target_layer(&self) -> PipelineLayer { PipelineLayer::L3 }
    fn evaluate(&self, batch: &[ParsedModule], input: &RuleEvalInput<'_>) -> Vec<Diagnostic> { flow::evaluate_dag(batch, input) }
}
