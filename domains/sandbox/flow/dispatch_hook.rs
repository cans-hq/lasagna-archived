use std::path::Path;

use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::workspace::PluginHookKind;
use plugin_abi::idl::wire::{
    CodegenCompileRequest, CodegenCompileResponse, ContextSerializeRequest,
    ContextSerializeResponse, InitRequest, LifecycleEvalRequest, LifecycleEvalResponse,
    SemanticEvalRequest, SemanticEvalResponse, SyncRenderRequest, SyncRenderResponse,
};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::core::capability_guard::validate_hook_capabilities;
use crate::flow::dispatch_cmd::{
    decode_hook_payload, emit_sandbox_audit, verify_plugin_manifest, SandboxError, SandboxPorts,
};

#[allow(clippy::too_many_arguments)]
fn invoke_typed_hook<Req: Serialize, Resp: DeserializeOwned>(
    bin_path: &Path,
    hook: PluginHookKind,
    method: &str,
    granted_caps: &CapabilitySpec,
    env_scrub: &[String],
    timeout_ms: u64,
    init: &InitRequest,
    req: &Req,
    ports: &SandboxPorts<'_>,
) -> Result<Resp, SandboxError> {
    validate_hook_capabilities(&[hook], granted_caps)?;
    let params = serde_json::to_value(req).map_err(|e| SandboxError::ProtocolFault(e.to_string()))?;
    let (manifest, raw) = ports
        .process
        .dispatch_hook(bin_path, granted_caps, env_scrub, timeout_ms, init, method, &params)?;
    if let Err(err) = verify_plugin_manifest(init, &manifest, hook, granted_caps) {
        emit_sandbox_audit(ports.telemetry, false, 7, Some(format!("{err:?}")));
        return Err(err);
    }
    emit_sandbox_audit(ports.telemetry, true, 0, Some(manifest.id));
    decode_hook_payload(raw)
}

#[allow(clippy::too_many_arguments)]
pub fn run_semantic_eval_plugin(
    bin_path: &Path, caps: &CapabilitySpec, env_scrub: &[String], timeout_ms: u64,
    init: &InitRequest, req: &SemanticEvalRequest, ports: &SandboxPorts<'_>,
) -> Result<SemanticEvalResponse, SandboxError> {
    invoke_typed_hook(bin_path, PluginHookKind::LanguagePlugin, "language/evaluate_semantics", caps, env_scrub, timeout_ms, init, req, ports)
}

#[allow(clippy::too_many_arguments)]
pub fn run_lifecycle_eval_plugin(
    bin_path: &Path, caps: &CapabilitySpec, env_scrub: &[String], timeout_ms: u64,
    init: &InitRequest, req: &LifecycleEvalRequest, ports: &SandboxPorts<'_>,
) -> Result<LifecycleEvalResponse, SandboxError> {
    invoke_typed_hook(bin_path, PluginHookKind::LifecyclePlugin, "lifecycle/evaluate_domain", caps, env_scrub, timeout_ms, init, req, ports)
}

#[allow(clippy::too_many_arguments)]
pub fn run_context_serialize_plugin(
    bin_path: &Path, caps: &CapabilitySpec, env_scrub: &[String], timeout_ms: u64,
    init: &InitRequest, req: &ContextSerializeRequest, ports: &SandboxPorts<'_>,
) -> Result<ContextSerializeResponse, SandboxError> {
    invoke_typed_hook(bin_path, PluginHookKind::ContextPlugin, "context/serialize", caps, env_scrub, timeout_ms, init, req, ports)
}

#[allow(clippy::too_many_arguments)]
pub fn run_sync_render_plugin(
    bin_path: &Path, caps: &CapabilitySpec, env_scrub: &[String], timeout_ms: u64,
    init: &InitRequest, req: &SyncRenderRequest, ports: &SandboxPorts<'_>,
) -> Result<SyncRenderResponse, SandboxError> {
    invoke_typed_hook(bin_path, PluginHookKind::SyncPlugin, "sync/render_fence", caps, env_scrub, timeout_ms, init, req, ports)
}

#[allow(clippy::too_many_arguments)]
pub fn run_codegen_compile_plugin(
    bin_path: &Path, caps: &CapabilitySpec, env_scrub: &[String], timeout_ms: u64,
    init: &InitRequest, req: &CodegenCompileRequest, ports: &SandboxPorts<'_>,
) -> Result<CodegenCompileResponse, SandboxError> {
    invoke_typed_hook(bin_path, PluginHookKind::CodegenPlugin, "codegen/compile_idl", caps, env_scrub, timeout_ms, init, req, ports)
}
