use std::path::Path;

use plugin_abi::idl::wire::{
    BatchRuleEvalRequest, BatchRuleEvalResponse, CommandExecRequest, CommandExecResponse,
    InitRequest, PluginManifest,
};

use crate::core::capability_guard::SandboxError;

pub trait StdioProcessPort: Send + Sync {
    fn dispatch_rule_batch(
        &self,
        bin_path: &Path,
        env_scrub: &[String],
        timeout_ms: u64,
        init: &InitRequest,
        req: &BatchRuleEvalRequest,
    ) -> Result<(PluginManifest, BatchRuleEvalResponse), SandboxError>;

    fn dispatch_command(
        &self,
        bin_path: &Path,
        env_scrub: &[String],
        timeout_ms: u64,
        init: &InitRequest,
        req: &CommandExecRequest,
    ) -> Result<(PluginManifest, CommandExecResponse), SandboxError>;
}
