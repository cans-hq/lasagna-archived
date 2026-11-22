mod core;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use plugin_abi::idl::hooks::RulePlugin;
use serde_json::Value;

pub struct RuleTopologyPlugin;

impl RulePlugin for RuleTopologyPlugin {
    fn evaluate(&self, _batch: &[ParsedModule], _cfg: &Value) -> Vec<Diagnostic> {
        todo!("evaluate topology whitelist rules over module batch")
    }
}
