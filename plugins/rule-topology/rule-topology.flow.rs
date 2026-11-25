use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use serde_json::Value;

use crate::core::whitelist;

pub fn evaluate_batch(batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
    whitelist::evaluate_batch(batch, cfg)
}
