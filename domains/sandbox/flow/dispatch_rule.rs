use std::path::Path;

use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::PluginHookKind;
use plugin_abi::idl::wire::{BatchRuleEvalRequest, InitRequest};

use crate::core::capability_guard::{validate_caps_subset, validate_hook_capabilities};
use crate::flow::dispatch_cmd::{SandboxError, SandboxPorts};

#[allow(clippy::too_many_arguments)]
pub fn run_rule_plugin_batch(
    bin_path: &Path,
    granted_caps: &CapabilitySpec,
    env_scrub: &[String],
    timeout_ms: u64,
    init: &InitRequest,
    modules: Vec<ParsedModule>,
    plugin_cfg: serde_json::Value,
    ports: &SandboxPorts<'_>,
) -> Result<Vec<Diagnostic>, SandboxError> {
    validate_hook_capabilities(&[PluginHookKind::RulePlugin], granted_caps)?;
    let req = BatchRuleEvalRequest {
        modules,
        config: plugin_cfg,
    };
    let (manifest, resp) = ports.process.dispatch_rule_batch(bin_path, env_scrub, timeout_ms, init, &req)?;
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
    validate_caps_subset(&manifest.requested_caps, granted_caps)?;
    Ok(resp.diagnostics)
}
