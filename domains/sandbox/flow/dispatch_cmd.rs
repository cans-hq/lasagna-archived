use std::path::Path;

use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::workspace::PluginHookKind;
use plugin_abi::idl::hooks::ExitCode;
use plugin_abi::idl::wire::{CommandExecRequest, InitRequest};

use crate::core::capability_guard::{validate_hook_capabilities, SandboxError};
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
    let req = CommandExecRequest { command, args };
    let (manifest, resp) = port.dispatch_command(bin_path, env_scrub, timeout_ms, init, &req)?;
    validate_hook_capabilities(&manifest.hooks, &manifest.requested_caps)?;
    Ok(ExitCode(resp.exit_code))
}
