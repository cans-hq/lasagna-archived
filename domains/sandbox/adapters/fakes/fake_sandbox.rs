use std::path::Path;

use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::PluginHookKind;
use plugin_abi::idl::wire::{
    BatchRuleEvalRequest, BatchRuleEvalResponse, CommandExecRequest, CommandExecResponse,
    InitRequest, PluginManifest,
};

use crate::core::capability_guard::SandboxError;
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
                id: "fake-plugin".into(),
                abi_version: "1.0.0".into(),
                hooks: vec![PluginHookKind::RulePlugin],
                commands: vec![],
                requested_caps: CapabilitySpec {
                    fs_read: vec!["domains/**".into()],
                    fs_write: vec![],
                    exec: vec![],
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
    ) -> Result<(PluginManifest, BatchRuleEvalResponse), SandboxError> {
        Ok((
            self.manifest.clone(),
            BatchRuleEvalResponse {
                diagnostics: self.diagnostics.clone(),
            },
        ))
    }

    fn dispatch_command(
        &self,
        _bin_path: &Path,
        _env_scrub: &[String],
        _timeout_ms: u64,
        _init: &InitRequest,
        _req: &CommandExecRequest,
    ) -> Result<(PluginManifest, CommandExecResponse), SandboxError> {
        Ok((
            self.manifest.clone(),
            CommandExecResponse {
                exit_code: self.exit_code,
            },
        ))
    }
}
