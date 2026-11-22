use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::workspace::PluginHookKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SandboxError {
    NotImplemented,
    CapabilityDenied { hook: PluginHookKind, detail: String },
    TimeoutKilled { timeout_ms: u64 },
    ProtocolFault(String),
    SpawnFault(String),
}

pub fn validate_hook_capabilities(
    _hooks: &[PluginHookKind],
    _caps: &CapabilitySpec,
) -> Result<(), SandboxError> {
    todo!("enforce default-deny CapabilitySpec per PluginHookKind")
}

pub fn resolve_scrubbed_env(_env_scrub: &[String]) -> Vec<String> {
    todo!("expand env_scrub glob patterns against process environment") // stub-until: P3
}
