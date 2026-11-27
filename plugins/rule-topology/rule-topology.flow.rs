use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use serde_json::Value;

use crate::core::whitelist;

pub fn evaluate_path_batch(batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
    whitelist::evaluate_path_batch(batch, cfg)
}

pub fn evaluate_cst_batch(batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
    whitelist::evaluate_cst_batch(batch, cfg)
}
