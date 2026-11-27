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

pub struct RuleDagPurityPlugin;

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
    fn evaluate(&self, batch: &[ParsedModule], input: &RuleEvalInput<'_>) -> Vec<Diagnostic> { flow::evaluate_purity(batch, &flow::rule_input_cfg(input)) }
}

impl RulePlugin for RuleDagPurityCstPlugin {
    fn target_layer(&self) -> PipelineLayer { PipelineLayer::L3 }
    fn evaluate(&self, batch: &[ParsedModule], input: &RuleEvalInput<'_>) -> Vec<Diagnostic> { flow::evaluate_dag(batch, &flow::rule_input_cfg(input)) }
}
