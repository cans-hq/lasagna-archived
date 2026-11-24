use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::workspace::PluginHookKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SandboxError {
    NotImplemented,
    CapabilityDenied { hook: PluginHookKind, detail: String },
    TimeoutSigkill { timeout_ms: u64 },
    ProtocolFault(String),
    SpawnFault(String),
}

pub fn validate_hook_capabilities(
    hooks: &[PluginHookKind],
    caps: &CapabilitySpec,
) -> Result<(), SandboxError> {
    for hook in hooks {
        match hook {
            PluginHookKind::RulePlugin | PluginHookKind::ContextPlugin => {
                if !caps.fs_write.is_empty() || !caps.exec.is_empty() || caps.net {
                    return Err(SandboxError::CapabilityDenied {
                        hook: *hook,
                        detail: "rule/ctx plugins forbid fs_write, exec, and net".into(),
                    });
                }
            }
            PluginHookKind::LanguagePlugin | PluginHookKind::CodegenPlugin | PluginHookKind::LifecyclePlugin => {
                if caps.net {
                    return Err(SandboxError::CapabilityDenied {
                        hook: *hook,
                        detail: "net capability forbidden".into(),
                    });
                }
            }
            PluginHookKind::SyncPlugin | PluginHookKind::CommandPlugin => {}
        }
    }
    Ok(())
}

pub fn resolve_scrubbed_env(_env_scrub: &[String]) -> Vec<String> {
    todo!("expand env_scrub glob patterns against process environment") // stub-until: P3
}
