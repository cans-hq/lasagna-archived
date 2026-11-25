use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::workspace::PluginHookKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SandboxFault {
    NotImplemented,
    CapabilityDenied { hook: PluginHookKind, detail: String },
    TimeoutKilled { timeout_ms: u64 },
    ProtocolFault(String),
    SpawnFault(String),
}

pub(crate) fn validate_hook_capabilities(
    _hooks: &[PluginHookKind],
    _caps: &CapabilitySpec,
) -> Result<(), SandboxFault> {
    todo!("enforce default-deny CapabilitySpec per PluginHookKind")
}

pub(crate) fn validate_caps_subset(
    _requested: &CapabilitySpec,
    _granted: &CapabilitySpec,
) -> Result<(), SandboxFault> {
    todo!("verify requested_caps are within granted_caps")
}

pub fn filter_scrubbed_env_keys(_env_keys: &[String], _env_scrub: &[String]) -> Vec<String> {
    todo!("match env_scrub glob patterns against provided key list")
}
