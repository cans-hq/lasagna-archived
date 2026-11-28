use std::collections::BTreeMap;
use std::path::PathBuf;
use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::reports::ContextPackReport;
use kernel_ir::idl::telemetry::Diagnostic;
use plugin_abi::idl::hooks::{ContextSlice, ContextTier, PluginErr};

use crate::core::{counter, packer};

/// Max bytes of real source loaded per file for Full/Used context tiers.
/// Larger files still pack, but their snippet is not embedded in the report.
const MAX_SOURCE_BYTES: u64 = 1_048_576;

pub fn serialize_context(slice: &ContextSlice) -> Result<ContextPackReport, PluginErr> {
    let sources = load_slice_sources(slice);
    packer::pack_context_slice(slice, &sources)
}

/// The flow layer owns I/O: for content tiers (Full/Used, and Auto when it
/// resolves to full) the packer needs the real file text, which `core/` may
/// never touch. Sigs tiers never touch the disk.
fn load_slice_sources(slice: &ContextSlice) -> BTreeMap<PathBuf, String> {
    let mut sources = BTreeMap::new();
    if slice.tier == ContextTier::Sigs {
        return sources;
    }
    for module in &slice.modules {
        let path = if module.path.is_absolute() {
            module.path.clone()
        } else {
            slice.root.join(&module.path)
        };
        let Ok(meta) = std::fs::metadata(&path) else { continue };
        if !meta.is_file() || meta.len() > MAX_SOURCE_BYTES {
            continue;
        }
        if let Ok(text) = std::fs::read_to_string(&path) {
            sources.insert(module.path.clone(), text);
        }
    }
    sources
}

pub fn evaluate_l2_tokens(
    batch: &[ParsedModule],
    input: &plugin_abi::idl::hooks::RuleEvalInput<'_>,
) -> Vec<Diagnostic> {
    counter::evaluate_token_budgets(batch, input)
}

