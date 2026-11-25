#[path = "ctx-bpe.flow.rs"]
mod flow;
mod core;

use kernel_ir::idl::telemetry::ContextPackReport;
use plugin_abi::idl::hooks::{ContextPlugin, ContextSlice, PluginErr};

pub struct CtxBpePlugin;

impl ContextPlugin for CtxBpePlugin {
    fn serialize(&self, slice: &ContextSlice) -> Result<ContextPackReport, PluginErr> {
        flow::serialize_context(slice)
    }
}
