// lasagna:waive ctx-bpe/token-budget until:P4 reason: uri grammar + reconcile; split parser from policy at P4 approved_by: p3-boot-slice
use std::path::{Component, PathBuf};
use kernel_ir::idl::config::PluginsConfig;
use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::workspace::{
    LockfileManifest, LockfilePluginEntry, PlatformTriple, PluginHookKind, PluginIndex, SourceUri,
};
use super::abi_verifier::{decode_hex, hex_encode};
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RegistryFault {
    NotImplemented,
    FloatingSourceRejected(String),
    DigestMismatch { plugin_id: String },
    AbiMajorMismatch { expected: String, actual: String },
    ReservedVerbShadowed(String),
    OfflineNetworkForbidden,
    CapabilityDenied(String),
    MissingPlatformBinary { plugin_id: String, triple: PlatformTriple },
    IoFault(String),
}
pub const RESERVED_VERBS: &[&str] = &[
    "init", "domain", "contract", "check", "ctx", "promote", "demote", "sweep", "preset",
    "plugin", "mcp", "x",
];
pub fn is_reserved_verb(name: &str) -> bool {
    RESERVED_VERBS.iter().any(|verb| verb.eq_ignore_ascii_case(name))
}
fn floating(raw: &str) -> RegistryFault {
    RegistryFault::FloatingSourceRejected(raw.to_string())
}
pub(crate) fn parse_immutable_uri(raw: &str) -> Result<SourceUri, RegistryFault> {
    if let Some(rest) = raw.strip_prefix("github:") {
        parse_github(rest).ok_or_else(|| floating(raw))
    } else if let Some(rest) = raw.strip_prefix("git+https://") {
        parse_git_https(rest).ok_or_else(|| floating(raw))
    } else if let Some(rest) = raw.strip_prefix("https://") {
        parse_https(rest).ok_or_else(|| floating(raw))
    } else if let Some(rest) = raw.strip_prefix("local:") {
        parse_local(rest).ok_or_else(|| floating(raw))
    } else {
        Err(floating(raw))
    }
}
fn split_git_pin(spec: &str) -> Option<(&str, &str)> {
    let idx = spec.find('#')?;
    Some((&spec[..idx], &spec[idx + 1..]))
}
fn split_subpath(spec: &str) -> Option<(&str, Option<&str>)> {
    match spec.find("//") {
        Some(idx) => {
            let subpath = &spec[idx + 2..];
            if subpath.is_empty() {
                None
            } else {
                Some((&spec[..idx], Some(subpath)))
            }
        }
        None => Some((spec, None)),
    }
}
fn parse_github(rest: &str) -> Option<SourceUri> {
    let (spec, pin) = split_git_pin(rest)?;
    let commit_sha = decode_hex::<20>(pin)?;
    let (org_repo, subpath) = split_subpath(spec)?;
    let (org, repo) = org_repo.split_once('/')?;
    if org.is_empty() || repo.is_empty() || repo.contains('/') {
        return None;
    }
    Some(SourceUri::GitHub {
        org: org.to_string(),
        repo: repo.to_string(),
        subpath: subpath.map(PathBuf::from),
        commit_sha,
    })
}
fn parse_git_https(rest: &str) -> Option<SourceUri> {
    let (spec, pin) = split_git_pin(rest)?;
    let commit_sha = decode_hex::<20>(pin)?;
    let (url_part, subpath) = split_subpath(spec)?;
    if url_part.is_empty() {
        return None;
    }
    Some(SourceUri::GitHttps {
        url: format!("https://{url_part}"),
        subpath: subpath.map(PathBuf::from),
        commit_sha,
    })
}
fn parse_https(rest: &str) -> Option<SourceUri> {
    let idx = rest.find('#')?;
    let url_part = &rest[..idx];
    let fragment = &rest[idx + 1..];
    let hex = fragment.strip_prefix("sha256:")?;
    let sha256 = decode_hex::<32>(hex)?;
    if url_part.is_empty() {
        return None;
    }
    Some(SourceUri::Https {
        url: format!("https://{url_part}"),
        sha256,
    })
}
fn parse_local(rest: &str) -> Option<SourceUri> {
    if rest.is_empty() {
        return None;
    }
    let path = PathBuf::from(rest);
    let escapes = path.has_root()
        || path
            .components()
            .any(|component| matches!(component, Component::ParentDir | Component::Prefix(_)));
    if escapes {
        return None;
    }
    Some(SourceUri::Local { path })
}
pub(crate) fn validate_source_uri(uri: &SourceUri) -> Result<(), RegistryFault> {
    let zero_pinned = |kind: &str| {
        RegistryFault::FloatingSourceRejected(format!(
            "{kind} pinned to an all-zero digest — no immutable revision"
        ))
    };
    match uri {
        SourceUri::GitHub { commit_sha, .. } | SourceUri::GitHttps { commit_sha, .. } => {
            if commit_sha.iter().all(|byte| *byte == 0) {
                Err(zero_pinned("git source"))
            } else {
                Ok(())
            }
        }
        SourceUri::Https { sha256, .. } => {
            if sha256.iter().all(|byte| *byte == 0) {
                Err(zero_pinned("https source"))
            } else {
                Ok(())
            }
        }
        SourceUri::Local { .. } => Ok(()),
    }
}
pub(crate) fn canonical_uri_text(uri: &SourceUri) -> String {
    match uri {
        SourceUri::GitHub {
            org,
            repo,
            subpath,
            commit_sha,
        } => {
            let mut text = format!("github:{org}/{repo}");
            if let Some(path) = subpath {
                text.push_str("//");
                text.push_str(&path.to_string_lossy());
            }
            text.push('#');
            text.push_str(&hex_encode(commit_sha));
            text
        }
        SourceUri::GitHttps {
            url,
            subpath,
            commit_sha,
        } => {
            let host_path = url.strip_prefix("https://").unwrap_or(url);
            let mut text = format!("git+https://{host_path}");
            if let Some(path) = subpath {
                text.push_str("//");
                text.push_str(&path.to_string_lossy());
            }
            text.push('#');
            text.push_str(&hex_encode(commit_sha));
            text
        }
        SourceUri::Https { url, sha256 } => format!("{url}#sha256:{}", hex_encode(sha256)),
        SourceUri::Local { path } => format!("local:{}", path.to_string_lossy()),
    }
}
pub(crate) fn host_platform_triple() -> PlatformTriple {
    if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        PlatformTriple::Aarch64UnknownLinuxGnu
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64", target_env = "musl")) {
        PlatformTriple::X86_64UnknownLinuxMusl
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        PlatformTriple::X86_64UnknownLinuxGnu
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        PlatformTriple::Aarch64AppleDarwin
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        PlatformTriple::X86_64AppleDarwin
    } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        PlatformTriple::X86_64PcWindowsMsvc
    } else {
        PlatformTriple::X86_64UnknownLinuxGnu
    }
}
pub(crate) fn resolve_plugin_binary_uri(
    id: &str,
    entry: &LockfilePluginEntry,
    triple: PlatformTriple,
) -> Result<SourceUri, RegistryFault> {
    match entry.platform_binaries.as_ref().and_then(|bins| bins.get(&triple)) {
        Some(url) => parse_immutable_uri(url),
        None => {
            if entry.platform_binaries.is_some() {
                Err(RegistryFault::MissingPlatformBinary {
                    plugin_id: id.to_string(),
                    triple,
                })
            } else {
                parse_immutable_uri(&entry.source)
            }
        }
    }
}
pub(crate) fn expected_plugin_sha256(entry: &LockfilePluginEntry, triple: PlatformTriple) -> String {
    let Some(url) = entry.platform_binaries.as_ref().and_then(|bins| bins.get(&triple)) else {
        return entry.sha256.clone();
    };
    match url.split("#sha256:").nth(1) {
        Some(hex) if !hex.is_empty() => hex.to_string(),
        _ => entry.sha256.clone(),
    }
}
fn is_workspace_glob(pattern: &str) -> bool {
    !pattern.is_empty()
        && !pattern.starts_with('/')
        && !pattern.starts_with('\\')
        && !pattern.contains(':')
        && !pattern.split(['/', '\\']).any(|segment| segment == "..")
}
fn is_program_name(program: &str) -> bool {
    !program.is_empty() && !program.contains(['/', '\\', ':'])
}
fn is_codegen_layer_glob(pattern: &str, layer: &str) -> bool {
    let mut segments = pattern.split('/');
    if segments.next() != Some("contracts") {
        return false;
    }
    let unit = segments.next().unwrap_or("");
    if unit.is_empty() || (unit.contains('*') && unit != "*") {
        return false;
    }
    if segments.next() != Some(layer) {
        return false;
    }
    let rest: Vec<&str> = segments.collect();
    !rest.is_empty() && rest.iter().all(|segment| !segment.is_empty())
}
pub(crate) fn validate_entry_capabilities(
    hooks: &[PluginHookKind],
    caps: &CapabilitySpec,
) -> Result<(), RegistryFault> {
    let denied = |detail: String| Err(RegistryFault::CapabilityDenied(detail));
    if hooks.is_empty()
        && (!caps.fs_read.is_empty() || !caps.fs_write.is_empty() || !caps.exec.is_empty() || caps.net)
    {
        return denied("no hooks declared; default-deny forbids every capability".to_string());
    }
    for pattern in caps.fs_read.iter().chain(caps.fs_write.iter()) {
        if !is_workspace_glob(pattern) {
            return denied(format!("path pattern `{pattern}` is not workspace-relative"));
        }
    }
    for hook in hooks {
        let fs_write_denied = !matches!(
            hook,
            PluginHookKind::CodegenPlugin | PluginHookKind::SyncPlugin | PluginHookKind::CommandPlugin
        );
        if fs_write_denied && !caps.fs_write.is_empty() {
            return denied(format!("fs_write is denied for `{hook:?}` plugins"));
        }
        if matches!(hook, PluginHookKind::CodegenPlugin) {
            for pattern in &caps.fs_read {
                if !is_codegen_layer_glob(pattern, "idl") {
                    return denied(format!(
                        "codegen fs_read is confined to `contracts/*/idl/**`, got `{pattern}`"
                    ));
                }
            }
            for pattern in &caps.fs_write {
                if !is_codegen_layer_glob(pattern, "gen") {
                    return denied(format!(
                        "codegen fs_write is confined to `contracts/*/gen/**`, got `{pattern}`"
                    ));
                }
            }
        } else {
            for pattern in &caps.fs_write {
                if pattern == "**" {
                    return denied(format!("fs_write `[\"**\"]` is denied for `{hook:?}` plugins"));
                }
            }
        }
        let exec_denied = matches!(hook, PluginHookKind::RulePlugin | PluginHookKind::ContextPlugin);
        if exec_denied && !caps.exec.is_empty() {
            return denied(format!("exec is denied for `{hook:?}` plugins"));
        }
    }
    for program in &caps.exec {
        if !is_program_name(program) {
            return denied(format!(
                "exec entry `{program}` must be a declared program name, not a path"
            ));
        }
    }
    let net_opt_in = hooks
        .iter()
        .all(|hook| matches!(hook, PluginHookKind::SyncPlugin | PluginHookKind::CommandPlugin));
    if caps.net && !net_opt_in {
        return denied(
            "net requires explicit opt-in (sync-*/cmd-* only); verification pipelines run offline"
                .to_string(),
        );
    }
    Ok(())
}
fn parse_hook_kind(name: &str) -> Option<PluginHookKind> {
    match name {
        "LanguagePlugin" => Some(PluginHookKind::LanguagePlugin),
        "RulePlugin" => Some(PluginHookKind::RulePlugin),
        "LifecyclePlugin" => Some(PluginHookKind::LifecyclePlugin),
        "ContextPlugin" => Some(PluginHookKind::ContextPlugin),
        "SyncPlugin" => Some(PluginHookKind::SyncPlugin),
        "CodegenPlugin" => Some(PluginHookKind::CodegenPlugin),
        "CommandPlugin" => Some(PluginHookKind::CommandPlugin),
        _ => None,
    }
}
pub(crate) fn reconcile_external_plugins(
    cfg: &PluginsConfig,
    lock: &LockfileManifest,
    index: &PluginIndex,
) -> Result<(), RegistryFault> {
    for ext in &cfg.external_enabled {
        let Some(entry) = lock.plugins.get(&ext.id) else {
            return Err(RegistryFault::FloatingSourceRejected(format!(
                "plugin `{}` is enabled in lasagna.yaml but not pinned in lasagna.lock",
                ext.id
            )));
        };
        let pinned_runtime = entry.runtime.as_deref().unwrap_or("stdio");
        if !pinned_runtime.eq_ignore_ascii_case(&ext.runtime) {
            return Err(RegistryFault::IoFault(format!(
                "plugin `{}` runtime mismatch: lasagna.lock pins `{pinned_runtime}`, lasagna.yaml enables `{}`",
                ext.id, ext.runtime
            )));
        }
        for hook in &ext.hooks {
            let Some(kind) = parse_hook_kind(hook) else {
                return Err(RegistryFault::IoFault(format!(
                    "plugin `{}` declares unknown hook kind `{hook}`",
                    ext.id
                )));
            };
            if !entry.hooks.contains(&kind) {
                return Err(RegistryFault::CapabilityDenied(format!(
                    "plugin `{}` enables hook `{hook}` beyond the lasagna.lock pin",
                    ext.id
                )));
            }
        }
        validate_entry_capabilities(&entry.hooks, &entry.capabilities)?;
    }
    for command in &index.commands {
        let enabled = cfg.external_enabled.iter().any(|ext| ext.id == command.plugin_id)
            || cfg.builtin_enabled.iter().any(|id| *id == command.plugin_id);
        if !enabled {
            return Err(RegistryFault::IoFault(format!(
                "indexed command `{}` routes to non-enabled plugin `{}`",
                command.name, command.plugin_id
            )));
        }
    }
    Ok(())
}
