use std::path::Path;

use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::PluginHookKind;
use plugin_abi::idl::wire::{BatchRuleEvalRequest, InitRequest};

use crate::core::capability_guard::{validate_hook_capabilities, SandboxError};
use crate::ports::process_sandbox::StdioProcessPort;

pub fn run_rule_plugin_batch(
    bin_path: &Path,
    granted_caps: &CapabilitySpec,
    env_scrub: &[String],
    timeout_ms: u64,
    init: &InitRequest,
    modules: Vec<ParsedModule>,
    plugin_cfg: serde_json::Value,
    port: &dyn StdioProcessPort,
) -> Result<Vec<Diagnostic>, SandboxError> {
    validate_hook_capabilities(&[PluginHookKind::RulePlugin], granted_caps)?;
    let req = BatchRuleEvalRequest {
        modules,
        config: plugin_cfg,
    };
    let (manifest, resp) = port.dispatch_rule_batch(bin_path, env_scrub, timeout_ms, init, &req)?;
    validate_hook_capabilities(&manifest.hooks, &manifest.requested_caps)?;
    Ok(resp.diagnostics)
}
