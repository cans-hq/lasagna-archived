use kernel_ir::idl::telemetry::ContextPackReport;
use plugin_abi::idl::hooks::{ContextSlice, PluginErr};

use crate::core::{counter, packer};

pub fn serialize_context(slice: &ContextSlice) -> Result<ContextPackReport, PluginErr> {
    if slice.budget_only {
        let _ = counter::count_bpe_tokens(&slice.config.token_budget.tokenizer, "");
    }
    packer::pack_context_slice(slice)
}
