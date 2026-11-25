mod core;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::{ContractDiffReport, Diagnostic, PipelineLayer};
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use plugin_abi::idl::hooks::{ContractDiffHook, RulePlugin};
use serde_json::Value;

pub struct RuleDagPurityPlugin;

impl ContractDiffHook for RuleDagPurityPlugin {
    fn diff_contracts(
        &self,
        _base_ref: &str,
        _target: Option<&str>,
        _allow_contract_change: bool,
        _snap: &WorkspaceSnapshot,
    ) -> ContractDiffReport {
        todo!("compute branch-aware contract diff report")
    }
}

impl RulePlugin for RuleDagPurityPlugin {
    fn target_layer(&self) -> PipelineLayer {
        PipelineLayer::L3
    }

    fn evaluate(&self, _batch: &[ParsedModule], _cfg: &Value) -> Vec<Diagnostic> {
        todo!("evaluate DAG and purity rules over module batch")
    }
}
