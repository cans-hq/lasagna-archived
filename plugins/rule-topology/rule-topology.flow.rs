use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use plugin_abi::idl::hooks::RuleEvalInput;

use crate::core::whitelist;

pub fn evaluate_path_batch(batch: &[ParsedModule], input: &RuleEvalInput<'_>) -> Vec<Diagnostic> {
    whitelist::evaluate_path_batch(batch, input)
}

pub fn evaluate_cst_batch(batch: &[ParsedModule], input: &RuleEvalInput<'_>) -> Vec<Diagnostic> {
    whitelist::evaluate_cst_batch(batch, input)
}
