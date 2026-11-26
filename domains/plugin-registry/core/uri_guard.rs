
// lasagna-ignore: ctx-bpe/token-budget (reason: uri grammar + reconcile; split parser from policy at P4, until: P4, approved_by: p3-boot-slice)
use std::path::{Component, PathBuf};

use kernel_ir::idl::config::PluginsConfig;
use kernel_ir::idl::workspace::{LockfileManifest, PluginIndex, SourceUri};

use super::abi_verifier::{decode_hex, hex_encode};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RegistryFault {
    NotImplemented,
    FloatingSourceRejected(String),
    DigestMismatch { plugin_id: String },
    AbiMajorMismatch { expected: String, actual: String },
    ReservedVerbShadowed(String),
    OfflineNetworkForbidden,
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
    if let Some(idx) = spec.find('#') {
        Some((&spec[..idx], &spec[idx + 1..]))
    } else {
        None
    }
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

pub(crate) fn reconcile_external_plugins(
    cfg: &PluginsConfig,
    lock: &LockfileManifest,
    index: &PluginIndex,
) -> Result<(), RegistryFault> {
    let _ = lock;
    for command in &index.commands {
        let enabled = cfg.builtin_enabled.iter().any(|id| *id == command.plugin_id);
        if !enabled {
            return Err(RegistryFault::IoFault(format!(
                "indexed command `{}` routes to non-enabled plugin `{}`",
                command.name, command.plugin_id
            )));
        }
    }
    Ok(())
}
