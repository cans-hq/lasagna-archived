mod core;

use plugin_abi::idl::hooks::{ContextPlugin, ContextSlice, PluginErr};

pub struct CtxBpePlugin;

impl ContextPlugin for CtxBpePlugin {
    fn serialize(&self, slice: &ContextSlice) -> Result<String, PluginErr> {
        if slice.modules.is_empty() && slice.contracts.is_empty() {
            return Err(PluginErr {
                code: "EMPTY_CONTEXT_SLICE".into(),
                message: "no modules or contracts supplied".into(),
            });
        }
        core::packer::pack_context_slice(slice)
    }
}
