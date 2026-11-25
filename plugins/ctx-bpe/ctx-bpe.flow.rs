use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::reports::ContextPackReport;
use kernel_ir::idl::telemetry::Diagnostic;
use plugin_abi::idl::hooks::{ContextSlice, PluginErr};
use serde_json::Value;

use crate::core::{counter, packer};

pub fn serialize_context(slice: &ContextSlice) -> Result<ContextPackReport, PluginErr> {
    packer::pack_context_slice(slice)
}

pub fn evaluate_l2_tokens(batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
    counter::evaluate_token_budgets(batch, cfg)
}
