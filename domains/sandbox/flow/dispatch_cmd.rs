use std::path::Path;

use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::workspace::PluginHookKind;
use plugin_abi::idl::hooks::ExitCode;
use plugin_abi::idl::wire::{CommandExecRequest, InitRequest};

use crate::core::capability_guard::{validate_caps_subset, validate_hook_capabilities, SandboxFault};
use crate::ports::process_sandbox::StdioProcessPort;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SandboxError {
    NotImplemented,
    CapabilityDenied { hook: PluginHookKind, detail: String },
    TimeoutKilled { timeout_ms: u64 },
    ProtocolFault(String),
    SpawnFault(String),
}

impl From<SandboxFault> for SandboxError {
    fn from(f: SandboxFault) -> Self {
        match f {
            SandboxFault::NotImplemented => Self::NotImplemented,
            SandboxFault::CapabilityDenied { hook, detail } => Self::CapabilityDenied { hook, detail },
            SandboxFault::TimeoutKilled { timeout_ms } => Self::TimeoutKilled { timeout_ms },
            SandboxFault::ProtocolFault(s) => Self::ProtocolFault(s),
            SandboxFault::SpawnFault(s) => Self::SpawnFault(s),
        }
    }
}

pub struct SandboxPorts<'a> {
    pub(crate) process: &'a dyn StdioProcessPort,
}

impl<'a> SandboxPorts<'a> {
    pub fn new(process: &'a dyn StdioProcessPort) -> Self {
        Self { process }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn run_cmd_plugin(
    bin_path: &Path,
    granted_caps: &CapabilitySpec,
    env_scrub: &[String],
    timeout_ms: u64,
    init: &InitRequest,
    command: String,
    args: Vec<String>,
    ports: &SandboxPorts<'_>,
) -> Result<ExitCode, SandboxError> {
    validate_hook_capabilities(&[PluginHookKind::CommandPlugin], granted_caps)?;
    let req = CommandExecRequest { command, args };
    let (manifest, resp) = ports.process.dispatch_command(bin_path, env_scrub, timeout_ms, init, &req)?;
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
    validate_caps_subset(&manifest.requested_caps, granted_caps)?;
    Ok(ExitCode(resp.exit_code))
}
