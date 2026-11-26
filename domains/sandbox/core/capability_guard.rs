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

/// Default-deny per-hook capability matrix (ARCH §7.4): a hook only mounts
/// when the granted `CapabilitySpec` covers every capability class the hook
/// kind requires. `CommandPlugin` additionally requires `exec` entries.
pub fn validate_hook_capabilities(
    hooks: &[PluginHookKind],
    caps: &CapabilitySpec,
) -> Result<(), SandboxFault> {
    for hook in hooks {
        let denied = match hook {
            PluginHookKind::CommandPlugin => caps.exec.is_empty(),
            PluginHookKind::CodegenPlugin => caps.fs_write.is_empty(),
            PluginHookKind::RulePlugin
            | PluginHookKind::LanguagePlugin
            | PluginHookKind::ContextPlugin
            | PluginHookKind::LifecyclePlugin
            | PluginHookKind::SyncPlugin => false,
        };
        if denied {
            return Err(SandboxFault::CapabilityDenied {
                hook: hook.clone(),
                detail: format!("granted caps deny {hook:?}: exec/fs_write empty"),
            });
        }
    }
    Ok(())
}

/// Requested caps must be a subset of granted caps (per class, element-wise;
/// `net: true` requested requires `net: true` granted).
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

/// Glob-style `env_scrub` matching (ARCH §7.3 `isolation.env_scrub`):
/// `LD_*` matches `LD_PRELOAD` but not `GOLD`; exact names match verbatim.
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
