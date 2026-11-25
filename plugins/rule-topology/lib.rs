#[path = "rule-topology.flow.rs"]
mod flow;
mod core;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer};
use plugin_abi::idl::hooks::RulePlugin;
use serde_json::Value;

pub struct RuleTopologyPlugin;

impl RulePlugin for RuleTopologyPlugin {
    fn target_layer(&self) -> PipelineLayer { PipelineLayer::L1 }

    fn evaluate(&self, batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
        flow::evaluate_batch(batch, cfg)
    }
}
