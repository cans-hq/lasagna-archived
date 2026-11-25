use std::path::Path;

use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::PluginHookKind;
use plugin_abi::idl::wire::{
    BatchRuleEvalRequest, BatchRuleEvalResponse, CommandExecRequest, CommandExecResponse,
    InitRequest, PluginManifest,
};

use crate::core::capability_guard::SandboxFault;
use crate::flow::dispatch_cmd::SandboxPorts;
use crate::ports::process_sandbox::StdioProcessPort;

pub struct FakeStdioSandbox {
    pub manifest: PluginManifest,
    pub diagnostics: Vec<Diagnostic>,
    pub exit_code: u8,
}

impl Default for FakeStdioSandbox {
    fn default() -> Self {
        Self {
            manifest: PluginManifest {
                id: String::new(),
                abi_version: String::new(),
                hooks: Vec::new(),
                commands: Vec::new(),
                requested_caps: CapabilitySpec {
                    fs_read: Vec::new(),
                    fs_write: Vec::new(),
                    exec: Vec::new(),
                    net: false,
                },
            },
            diagnostics: Vec::new(),
            exit_code: 0,
        }
    }
}

impl StdioProcessPort for FakeStdioSandbox {
    fn dispatch_rule_batch(
        &self,
        _bin_path: &Path,
        _env_scrub: &[String],
        _timeout_ms: u64,
        _init: &InitRequest,
        _req: &BatchRuleEvalRequest,
    ) -> Result<(PluginManifest, BatchRuleEvalResponse), SandboxFault> {
        todo!("fake dispatch rule evaluation batch over stdio")
    }

    fn dispatch_command(
        &self,
        _bin_path: &Path,
        _env_scrub: &[String],
        _timeout_ms: u64,
        _init: &InitRequest,
        _req: &CommandExecRequest,
    ) -> Result<(PluginManifest, CommandExecResponse), SandboxFault> {
        todo!("fake dispatch command execution over stdio")
    }
}

pub fn fake_sandbox_ports<'a>(process: &'a FakeStdioSandbox) -> SandboxPorts<'a> {
    SandboxPorts { process }
}
