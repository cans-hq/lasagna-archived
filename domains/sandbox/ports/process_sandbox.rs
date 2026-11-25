use std::path::Path;

use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::workspace::PluginHookKind;
use plugin_abi::idl::wire::{
    BatchRuleEvalRequest, BatchRuleEvalResponse, CommandExecRequest, CommandExecResponse,
    InitRequest, PluginManifest,
};
use serde_json::Value;

use crate::core::capability_guard::SandboxFault;

pub trait StdioProcessPort: Send + Sync {
    #[allow(clippy::too_many_arguments)]
    fn dispatch_rule_batch(
        &self,
        bin_path: &Path,
        granted_caps: &CapabilitySpec,
        expected_hooks: &[PluginHookKind],
        env_scrub: &[String],
        timeout_ms: u64,
        init: &InitRequest,
        req: &BatchRuleEvalRequest,
    ) -> Result<(PluginManifest, BatchRuleEvalResponse), SandboxFault>;

    #[allow(clippy::too_many_arguments)]
    fn dispatch_command(
        &self,
        bin_path: &Path,
        granted_caps: &CapabilitySpec,
        expected_hooks: &[PluginHookKind],
        env_scrub: &[String],
        timeout_ms: u64,
        init: &InitRequest,
        req: &CommandExecRequest,
    ) -> Result<(PluginManifest, CommandExecResponse), SandboxFault>;

    #[allow(clippy::too_many_arguments)]
    fn dispatch_hook(
        &self,
        bin_path: &Path,
        granted_caps: &CapabilitySpec,
        env_scrub: &[String],
        timeout_ms: u64,
        init: &InitRequest,
        method: &str,
        params: &Value,
    ) -> Result<(PluginManifest, Value), SandboxFault>;
}
