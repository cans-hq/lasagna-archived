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

pub fn validate_hook_capabilities(
    hooks: &[PluginHookKind],
    caps: &CapabilitySpec,
) -> Result<(), SandboxFault> {
    for hook in hooks {
        let denied = match hook {
            PluginHookKind::RulePlugin
            | PluginHookKind::LanguagePlugin
            | PluginHookKind::ContextPlugin => {
                !caps.fs_write.is_empty() || !caps.exec.is_empty() || caps.net
            }
            PluginHookKind::LifecyclePlugin | PluginHookKind::SyncPlugin => !caps.exec.is_empty() || caps.net,
            PluginHookKind::CommandPlugin | PluginHookKind::CodegenPlugin => false,
        };
        if denied {
            return Err(SandboxFault::CapabilityDenied {
                hook: hook.clone(),
                detail: format!("granted caps overreach {hook:?}: write/exec/net must stay empty"),
            });
        }
    }
    Ok(())
}

pub fn validate_caps_subset(
    requested: &CapabilitySpec,
    granted: &CapabilitySpec,
) -> Result<(), SandboxFault> {
    let missing = |class: &str, req: &[String], got: &[String]| -> Option<String> {
        let got_set: std::collections::BTreeSet<&str> = got.iter().map(String::as_str).collect();
        req.iter()
            .find(|r| !got_set.contains(r.as_str()))
            .map(|r| format!("{class}:{r}"))
    };
    if let Some(m) = missing("fs_read", &requested.fs_read, &granted.fs_read) {
        return Err(SandboxFault::CapabilityDenied { hook: PluginHookKind::CommandPlugin, detail: format!("caps escalation {m}") });
    }
    if let Some(m) = missing("fs_write", &requested.fs_write, &granted.fs_write) {
        return Err(SandboxFault::CapabilityDenied { hook: PluginHookKind::CodegenPlugin, detail: format!("caps escalation {m}") });
    }
    if let Some(m) = missing("exec", &requested.exec, &granted.exec) {
        return Err(SandboxFault::CapabilityDenied { hook: PluginHookKind::CommandPlugin, detail: format!("caps escalation {m}") });
    }
    if requested.net && !granted.net {
        return Err(SandboxFault::CapabilityDenied { hook: PluginHookKind::CommandPlugin, detail: "caps escalation net".into() });
    }
    Ok(())
}

pub fn filter_scrubbed_env_keys(env_keys: &[String], env_scrub: &[String]) -> Vec<String> {
    env_keys
        .iter()
        .filter(|key| {
            !env_scrub.iter().any(|pattern| {
                if let Some(prefix) = pattern.strip_suffix('*') {
                    key.starts_with(prefix) && key.len() > prefix.len()
                } else {
                    key.as_str() == pattern.as_str()
                }
            })
        })
        .cloned()
        .collect()
}
