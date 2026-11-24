mod core;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use plugin_abi::idl::hooks::RulePlugin;
use serde_json::Value;

pub struct RuleDagPurityPlugin;

impl RulePlugin for RuleDagPurityPlugin {
    fn evaluate(&self, batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
        if batch.is_empty() {
            return Vec::new();
        }
        core::dag::evaluate_batch(batch, cfg)
    }
}
