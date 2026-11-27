#[path = "rule-topology.flow.rs"]
mod flow;
mod core;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer};
use plugin_abi::idl::hooks::{RuleEvalInput, RulePlugin};

/// This plugin's rules registry (same file the docs test-plan lint reads);
/// `core/whitelist.rs` uses it to recognize pragmas targeting
/// `rule-topology/*` rules by kebab id or CODE spelling.
pub(crate) const RULES_REGISTRY_JSON: &str = include_str!("assets/rules.json");

pub struct RuleTopologyPlugin;

pub struct RuleTopologyCstPlugin;

impl RulePlugin for RuleTopologyPlugin {
    // Cheap FS/path checks run pre-CST on the light pass: they never touch
    // capture data, so they stay usable when tree-sitter did not run yet.
    fn target_layer(&self) -> PipelineLayer { PipelineLayer::L1 }

    fn evaluate(&self, batch: &[ParsedModule], input: &RuleEvalInput<'_>) -> Vec<Diagnostic> {
        flow::evaluate_path_batch(batch, &flow::rule_input_cfg(input))
    }
}

impl RulePlugin for RuleTopologyCstPlugin {
    // Stem/clone/phantom/barrel/forbidden-target checks read captures and
    // import edges, so they must run post-CST on parsed modules (WO-1.1.2).
    fn target_layer(&self) -> PipelineLayer { PipelineLayer::L3 }

    fn evaluate(&self, batch: &[ParsedModule], input: &RuleEvalInput<'_>) -> Vec<Diagnostic> {
        flow::evaluate_cst_batch(batch, &flow::rule_input_cfg(input))
    }
}
