use std::path::Path;

use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::PluginHookKind;
use plugin_abi::idl::wire::{
    BatchRuleEvalRequest, BatchRuleEvalResponse, CommandExecRequest, CommandExecResponse,
    InitRequest, PluginManifest,
};
use serde_json::Value;

use crate::core::capability_guard::SandboxFault;
use crate::ports::process_sandbox::StdioProcessPort;

pub struct FakeStdioSandbox {
    pub manifest: PluginManifest,
    pub diagnostics: Vec<Diagnostic>,
    pub exit_code: u8,
}

impl StdioProcessPort for FakeStdioSandbox {
        _granted_caps: &CapabilitySpec,
    fn dispatch_rule_batch(
        &self,
        _bin_path: &Path,
        _granted_caps: &CapabilitySpec,
        _expected_hooks: &[PluginHookKind],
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
        _granted_caps: &CapabilitySpec,
        _expected_hooks: &[PluginHookKind],
        _granted_caps: &CapabilitySpec,
        _env_scrub: &[String],
        _timeout_ms: u64,
        _init: &InitRequest,
        _req: &CommandExecRequest,
    ) -> Result<(PluginManifest, CommandExecResponse), SandboxFault> {
        todo!("fake dispatch command execution over stdio")
    }

    fn dispatch_hook(
        &self,
        _bin_path: &Path,
        _granted_caps: &CapabilitySpec,
        _env_scrub: &[String],
        _timeout_ms: u64,
        _init: &InitRequest,
        _method: &str,
        _params: &Value,
    ) -> Result<(PluginManifest, Value), SandboxFault> {
        todo!("fake dispatch generic hook over stdio")
    }
}
