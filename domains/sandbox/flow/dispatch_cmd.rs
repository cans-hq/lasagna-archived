use std::path::Path;

use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::workspace::PluginHookKind;
use plugin_abi::idl::hooks::ExitCode;
use plugin_abi::idl::wire::{CommandExecRequest, InitRequest};

use crate::core::capability_guard::{resolve_scrubbed_env, validate_hook_capabilities, SandboxError};
use crate::ports::process_sandbox::StdioProcessPort;

pub fn run_cmd_plugin(
    bin_path: &Path,
    granted_caps: &CapabilitySpec,
    env_scrub: &[String],
    timeout_ms: u64,
    init: &InitRequest,
    command: String,
    args: Vec<String>,
    port: &dyn StdioProcessPort,
) -> Result<ExitCode, SandboxError> {
    validate_hook_capabilities(&[PluginHookKind::CommandPlugin], granted_caps)?;
    let scrubbed = if env_scrub.is_empty() { Vec::new() } else { resolve_scrubbed_env(env_scrub) };
    let req = CommandExecRequest { command, args };
    let (manifest, resp) = port.dispatch_command(bin_path, &scrubbed, timeout_ms, init, &req)?;
    let host_major = init.abi_version.split('.').next().unwrap_or("");
    let plugin_major = manifest.abi_version.split('.').next().unwrap_or("");
    if host_major.is_empty() || host_major != plugin_major {
        return Err(SandboxError::ProtocolFault(format!("abi mismatch: {} != {}", init.abi_version, manifest.abi_version)));
    }
    if !manifest.hooks.contains(&PluginHookKind::CommandPlugin) {
        return Err(SandboxError::CapabilityDenied {
            hook: PluginHookKind::CommandPlugin,
            detail: "manifest does not declare CommandPlugin hook".into(),
        });
    }
    validate_hook_capabilities(&manifest.hooks, &manifest.requested_caps)?;
    Ok(ExitCode(resp.exit_code))
}
