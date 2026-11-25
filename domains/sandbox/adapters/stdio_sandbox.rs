use std::path::Path;

use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::workspace::PluginHookKind;
use kernel_ir::idl::lifecycle::CapabilitySpec;
use plugin_abi::idl::wire::{
    BatchRuleEvalRequest, BatchRuleEvalResponse, CommandExecRequest, CommandExecResponse,
    InitRequest, PluginManifest,
};
use serde_json::Value;

use crate::core::capability_guard::SandboxFault;
use crate::ports::process_sandbox::StdioProcessPort;

#[derive(Debug, Default)]
pub struct OsStdioSandbox;

impl StdioProcessPort for OsStdioSandbox {
    fn dispatch_rule_batch(
        &self,
        _granted_caps: &CapabilitySpec,
        _bin_path: &Path,
        _granted_caps: &CapabilitySpec,
        _expected_hooks: &[PluginHookKind],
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
        _granted_caps: &CapabilitySpec,
        _expected_hooks: &[PluginHookKind],
        _granted_caps: &CapabilitySpec,
        _env_scrub: &[String],
        _timeout_ms: u64,
        _init: &InitRequest,
        _req: &CommandExecRequest,
    ) -> Result<(PluginManifest, CommandExecResponse), SandboxFault> {
        Err(SandboxFault::NotImplemented)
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
        Err(SandboxFault::NotImplemented)
    }
}
