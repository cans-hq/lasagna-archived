use std::path::Path;

use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::PluginHookKind;
use plugin_abi::idl::wire::{BatchRuleEvalRequest, InitRequest};

use crate::core::capability_guard::{resolve_scrubbed_env, validate_hook_capabilities, SandboxError};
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
    let scrubbed = if env_scrub.is_empty() { Vec::new() } else { resolve_scrubbed_env(env_scrub) };
    let req = BatchRuleEvalRequest {
        modules,
        config: plugin_cfg,
    };
    let (manifest, resp) = port.dispatch_rule_batch(bin_path, &scrubbed, timeout_ms, init, &req)?;
    let host_major = init.abi_version.split('.').next().unwrap_or("");
    let plugin_major = manifest.abi_version.split('.').next().unwrap_or("");
    if host_major.is_empty() || host_major != plugin_major {
        return Err(SandboxError::ProtocolFault(format!("abi mismatch: {} != {}", init.abi_version, manifest.abi_version)));
    }
    if !manifest.hooks.contains(&PluginHookKind::RulePlugin) {
        return Err(SandboxError::CapabilityDenied {
            hook: PluginHookKind::RulePlugin,
            detail: "manifest does not declare RulePlugin hook".into(),
        });
    }
    validate_hook_capabilities(&manifest.hooks, &manifest.requested_caps)?;
    Ok(resp.diagnostics)
}
