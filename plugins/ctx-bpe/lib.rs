#[path = "ctx-bpe.flow.rs"]
mod flow;
mod core;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::reports::ContextPackReport;
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer};
use plugin_abi::idl::hooks::{ContextPlugin, ContextSlice, PluginErr, RuleEvalInput, RulePlugin};

pub struct CtxBpePlugin;

impl ContextPlugin for CtxBpePlugin {
    fn serialize(&self, slice: &ContextSlice) -> Result<ContextPackReport, PluginErr> {
        flow::serialize_context(slice)
    }
}

impl RulePlugin for CtxBpePlugin {
    fn target_layer(&self) -> PipelineLayer {
        PipelineLayer::L2
    }
    fn evaluate(&self, batch: &[ParsedModule], input: &RuleEvalInput<'_>) -> Vec<Diagnostic> {
        flow::evaluate_l2_tokens(batch, &flow::rule_input_cfg(input))
    }
}
