use std::path::Path;

use plugin_abi::idl::wire::{
    BatchRuleEvalRequest, BatchRuleEvalResponse, CommandExecRequest, CommandExecResponse,
    InitRequest, PluginManifest,
};

use crate::core::capability_guard::SandboxFault;
use crate::flow::dispatch_cmd::SandboxPorts;
use crate::ports::process_sandbox::StdioProcessPort;

#[derive(Debug, Default)]
pub struct OsStdioSandbox;

impl StdioProcessPort for OsStdioSandbox {
    fn dispatch_rule_batch(
        &self,
        _bin_path: &Path,
        _env_scrub: &[String],
        _timeout_ms: u64,
        _init: &InitRequest,
        _req: &BatchRuleEvalRequest,
    ) -> Result<(PluginManifest, BatchRuleEvalResponse), SandboxFault> {
        Err(SandboxFault::NotImplemented)
    }

    fn dispatch_command(
        &self,
        _bin_path: &Path,
        _env_scrub: &[String],
        _timeout_ms: u64,
        _init: &InitRequest,
        _req: &CommandExecRequest,
    ) -> Result<(PluginManifest, CommandExecResponse), SandboxFault> {
        Err(SandboxFault::NotImplemented)
    }
}

pub fn os_sandbox_ports<'a>(process: &'a OsStdioSandbox) -> SandboxPorts<'a> {
    SandboxPorts { process }
}
