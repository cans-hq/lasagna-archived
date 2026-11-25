use kernel_ir::idl::telemetry::ContextPackReport;
use plugin_abi::idl::hooks::{ContextSlice, PluginErr};

use crate::core::packer;

pub fn serialize_context(slice: &ContextSlice) -> Result<ContextPackReport, PluginErr> {
    packer::pack_context_slice(slice)
}
