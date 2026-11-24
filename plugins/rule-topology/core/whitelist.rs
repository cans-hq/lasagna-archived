use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use serde_json::Value;

pub fn evaluate_batch(_batch: &[ParsedModule], _cfg: &Value) -> Vec<Diagnostic> {
    todo!("enforce whitelist, depth, file_limits, banned_stems, and zero-loc") // stub-until: P3
}
