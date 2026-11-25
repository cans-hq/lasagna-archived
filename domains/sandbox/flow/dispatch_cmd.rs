use std::path::Path;

use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::audit::{ActorIdentity, AuditCategory, AuditEvent, AuditOutcome, RepoContext, TelemetrySink};
use kernel_ir::idl::workspace::PluginHookKind;
use plugin_abi::idl::hooks::ExitCode;
use plugin_abi::idl::wire::{CommandExecRequest, InitRequest, PluginManifest};
use serde::de::DeserializeOwned;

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
    pub(crate) telemetry: Option<&'a dyn TelemetrySink>,
}

impl<'a> SandboxPorts<'a> {
    pub fn new(process: &'a dyn StdioProcessPort, telemetry: Option<&'a dyn TelemetrySink>) -> Self {
        Self { process, telemetry }
    }
}

pub(crate) fn verify_plugin_manifest(
    init: &InitRequest,
    manifest: &PluginManifest,
    expected_hook: PluginHookKind,
    granted_caps: &CapabilitySpec,
) -> Result<(), SandboxError> {
    let host_major = init.abi_version.split('.').next().unwrap_or("");
    let plugin_major = manifest.abi_version.split('.').next().unwrap_or("");
    if host_major.is_empty() || host_major != plugin_major {
        return Err(SandboxError::ProtocolFault(format!("abi mismatch: {} != {}", init.abi_version, manifest.abi_version)));
    }
    if !manifest.hooks.contains(&expected_hook) {
        return Err(SandboxError::CapabilityDenied {
            hook: expected_hook,
            detail: format!("manifest does not declare {expected_hook:?} hook"),
        });
    }
    validate_hook_capabilities(&manifest.hooks, &manifest.requested_caps)?;
    validate_caps_subset(&manifest.requested_caps, granted_caps)?;
    Ok(())
}

pub(crate) fn emit_sandbox_audit(
    telemetry: Option<&dyn TelemetrySink>,
    ok: bool,
    exit_code: u8,
    detail: Option<String>,
) {
    let Some(sink) = telemetry else { return };
    sink.record_audit(AuditEvent {
        event_id: [0u8; 16],
        timestamp_utc_ns: 0,
        trace_id: [0u8; 16],
        span_id: [0u8; 8],
        actor: ActorIdentity { key_fingerprint: None },
        repo_state: RepoContext {
            repo_id: String::new(), branch: String::new(), head_sha: String::new(),
            worktree: String::new(), lock_hash: [0u8; 32],
        },
        category: AuditCategory::PluginSandbox,
        outcome: if ok { AuditOutcome::Allow } else { AuditOutcome::Deny },
        exit_code,
        forced: false,
        reason: detail,
        target_domain: None,
        transition: None,
        supply_chain: None,
        artifacts: Vec::new(),
    });
}

pub(crate) fn decode_hook_payload<T: DeserializeOwned>(val: serde_json::Value) -> Result<T, SandboxError> {
    serde_json::from_value(val).map_err(|e| SandboxError::ProtocolFault(e.to_string()))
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
    let (manifest, resp) = ports.process.dispatch_command(
        bin_path,
        granted_caps,
        &[PluginHookKind::CommandPlugin],
        env_scrub,
        timeout_ms,
        init,
        &req,
    )?;
    if let Err(err) = verify_plugin_manifest(init, &manifest, PluginHookKind::CommandPlugin, granted_caps) {
        emit_sandbox_audit(ports.telemetry, false, 7, Some(format!("{err:?}")));
        return Err(err);
    }
    emit_sandbox_audit(ports.telemetry, true, resp.exit_code, Some(manifest.id));
    Ok(ExitCode(resp.exit_code))
}
