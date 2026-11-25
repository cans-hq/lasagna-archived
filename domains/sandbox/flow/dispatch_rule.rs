use std::path::Path;

use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::PluginHookKind;
use plugin_abi::idl::wire::{BatchRuleEvalRequest, InitRequest};

use crate::core::capability_guard::validate_hook_capabilities;
use crate::flow::dispatch_cmd::{emit_sandbox_audit, verify_plugin_manifest, SandboxError, SandboxPorts};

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
    let (manifest, resp) = ports.process.dispatch_rule_batch(
        bin_path,
        granted_caps,
        &[PluginHookKind::RulePlugin],
        env_scrub,
        timeout_ms,
        init,
        &req,
    )?;
    if let Err(err) = verify_plugin_manifest(init, &manifest, PluginHookKind::RulePlugin, granted_caps) {
        emit_sandbox_audit(ports.telemetry, false, 7, Some(format!("{err:?}")));
        return Err(err);
    }
    emit_sandbox_audit(ports.telemetry, true, 0, Some(manifest.id));
    Ok(resp.diagnostics)
}
