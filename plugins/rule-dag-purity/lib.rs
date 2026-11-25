#[path = "rule-dag-purity.flow.rs"]
mod flow;
#[path = "rule-dag-purity.ports.rs"]
mod ports;
mod core;
pub mod adapters;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::reports::ContractDiffReport;
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer};
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use plugin_abi::idl::hooks::{ContractDiffHook, RulePlugin};
use serde_json::Value;

pub struct RuleDagPurityPlugin;

impl ContractDiffHook for RuleDagPurityPlugin {
    fn diff_contracts(
        &self, base_ref: &str, target: Option<&str>, allow_contract_change: bool, snap: &WorkspaceSnapshot,
    ) -> ContractDiffReport {
        flow::diff_contracts(base_ref, target, allow_contract_change, snap, &adapters::gix_diff::GixContractDiffAdapter)
    }
}

impl RulePlugin for RuleDagPurityPlugin {
    fn target_layer(&self) -> PipelineLayer { PipelineLayer::L3 }
    fn evaluate(&self, batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> { flow::evaluate_batch(batch, cfg) }
}
