use std::path::Path;

use plugin_abi::idl::wire::{
    BatchRuleEvalRequest, BatchRuleEvalResponse, CommandExecRequest, CommandExecResponse,
    InitRequest, PluginManifest,
};

pub use crate::core::capability_guard::SandboxError;
pub use crate::core::wire_codec::{decode_command_response, encode_rule_batch_rpc};
pub use crate::ports::process_sandbox::StdioProcessPort;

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
    ) -> Result<(PluginManifest, BatchRuleEvalResponse), SandboxError> {
        Err(SandboxError::NotImplemented)
    }

    fn dispatch_command(
        &self,
        _bin_path: &Path,
        _env_scrub: &[String],
        _timeout_ms: u64,
        _init: &InitRequest,
        _req: &CommandExecRequest,
    ) -> Result<(PluginManifest, CommandExecResponse), SandboxError> {
        Err(SandboxError::NotImplemented)
    }
}
