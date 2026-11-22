mod core;

use kernel_ir::idl::telemetry::ContextPackReport;
use plugin_abi::idl::hooks::{ContextPlugin, ContextSlice, PluginErr};

pub struct CtxBpePlugin;

impl ContextPlugin for CtxBpePlugin {
    fn serialize(&self, _slice: &ContextSlice) -> Result<ContextPackReport, PluginErr> {
        todo!("pack context slice into BPE-bounded report")
    }
}
