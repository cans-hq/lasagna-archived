//! Immutable source-URI grammar, host-triple resolution, default-deny
//! capability gate, and external-plugin reconciliation (ARCH §7.3–§7.4).
//!
//! Everything here is pure: URI parsing is lexical, the platform mapping uses
//! compile-time `cfg!` target predicates (never a runtime environment read),
//! and no function touches the filesystem, network, clock, or process state.

// lasagna-ignore: ctx-bpe/token-budget (reason: uri grammar + reconcile; split parser from policy at P4, until: P4, approved_by: p3-boot-slice)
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

/// `true` when `name` collides with a reserved kernel CLI verb (§4.1).
/// Matching is ASCII-case-insensitive so plugin registration cannot bypass
/// the guard via casing (`Check`, `CTX`, …).
pub fn is_reserved_verb(name: &str) -> bool {
    RESERVED_VERBS.iter().any(|verb| verb.eq_ignore_ascii_case(name))
}

fn floating(raw: &str) -> RegistryFault {
    RegistryFault::FloatingSourceRejected(raw.to_string())
}

/// Parse one immutable source URI (ARCH §7.3 grammar):
///
/// * `github:<org>/<repo>[//<subpath>]<#|@><40-hex commit sha>`
/// * `git+https://<host>/<path>[.git][//<subpath>]<#|@><40-hex commit sha>`
/// * `https://<host>/<path>#sha256:<64-hex digest>`
/// * `local:<workspace-relative-path>`
///
/// `#` is the canonical pin separator; `@` is accepted as an alias on git
/// sources. Anything that fails to carry a full pin — branch names, tags,
/// short SHAs, naked URLs — is rejected as a floating source (Exit 7).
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

/// Split the immutable pin off a git-style URI spec; `#` (canonical grammar)
/// wins over `@` (accepted alias, last occurrence wins to survive
/// `user@host` userinfo). `None` means the ref floats.
fn split_git_pin(spec: &str) -> Option<(&str, &str)> {
    if let Some(idx) = spec.find('#') {
        Some((&spec[..idx], &spec[idx + 1..]))
    } else if let Some(idx) = spec.rfind('@') {
        Some((&spec[..idx], &spec[idx + 1..]))
    } else {
        None
    }
}

/// Split `[//<subpath>]` off a URI spec; an empty subpath is malformed.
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

/// Local sources must be workspace-relative: no roots, no drive prefixes, no
/// `..` escapes (path-traversal smuggling is rejected at the grammar).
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

/// Immutability gate over a parsed `SourceUri`.
///
/// `GitHub`/`GitHttps` structurally carry a 20-byte commit SHA and `Https` a
/// 32-byte digest, so a genuine pin is guaranteed by construction for
/// anything produced by [`parse_immutable_uri`]; URIs arriving from other
/// paths (deserialized lockfiles, platform-binary tables) still pass through
/// here, and an **all-zero** pin — the "no revision" sentinel — is treated as
/// floating. `Local` sources are workspace-relative by grammar and carry no
/// remote revision.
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

/// Canonical URI text — the exact inverse of [`parse_immutable_uri`], used
/// for fixture digests and diagnostics.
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

/// Canonical Rust target triple for the host this crate was compiled for.
///
/// The mapping uses compile-time `cfg!` predicates only — `core/` never reads
/// the runtime environment. Hosts outside the six canonical triples fall
/// back to `x86_64-unknown-linux-gnu`, which surfaces downstream as
/// `MissingPlatformBinary` (an honest failure) rather than a panic.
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

/// Resolve the artifact URI a plugin fetches for `triple`:
/// `platform_binaries[triple]` when the entry declares per-platform binaries
/// (mandatory for remote stdio plugins, ARCH §7.3), otherwise the entry
/// source itself (local / single-artifact plugins). A declared binary table
/// lacking the host triple is [`RegistryFault::MissingPlatformBinary`].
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

/// Expected SHA-256 hex for `entry` on `triple`: the `#sha256:<hex>` fragment
/// of the platform-binary URL when present, otherwise the entry's pinned
/// `sha256` field (mirrors the flow's `resolve_expected_sha256`, with the
/// triple passed in as data so `core/` stays pure).
pub(crate) fn expected_plugin_sha256(entry: &LockfilePluginEntry, triple: PlatformTriple) -> String {
    let Some(url) = entry.platform_binaries.as_ref().and_then(|bins| bins.get(&triple)) else {
        return entry.sha256.clone();
    };
    match url.split("#sha256:").nth(1) {
        Some(hex) if !hex.is_empty() => hex.to_string(),
        _ => entry.sha256.clone(),
    }
}

/// A capability path pattern must be a non-empty, relative, `..`-free,
/// `:`-free glob — no absolute paths, drive letters, or scheme smugglers.
fn is_workspace_glob(pattern: &str) -> bool {
    !pattern.is_empty()
        && !pattern.starts_with('/')
        && !pattern.starts_with('\\')
        && !pattern.contains(':')
        && !pattern.split(['/', '\\']).any(|segment| segment == "..")
}

/// A declared exec entry is a bare program name (`spectral`, `rustc`), never
/// a path — absolute resolution stays the sandbox's job at spawn time.
fn is_program_name(program: &str) -> bool {
    !program.is_empty() && !program.contains(['/', '\\', ':'])
}

/// Default-deny capability gate for a locked plugin entry (ARCH §7.4):
///
/// | hook | `fs_read` | `fs_write` | `exec` | `net` |
/// |------|-----------|------------|--------|-------|
/// | `rule-*` / `ctx-*` | workspace globs | denied | denied | denied |
/// | `lang-*` | workspace globs | denied | declared compilers | denied |
/// | `codegen-*` | `contracts/**` only | `contracts/**` only | declared compilers | denied |
/// | `lifecycle-*` | workspace globs | denied | declared tools | denied |
/// | `sync-*` / `cmd-*` | workspace globs | declared targets | declared programs | opt-in |
///
/// Multiple hooks intersect: every declared hook must tolerate each
/// capability. Entries with no hooks may hold no capabilities at all, and
/// `net: true` requires every declared hook to be `sync-*`/`cmd-*` (explicit
/// opt-in — verification pipelines still run offline at doctor time).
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
            for pattern in caps.fs_read.iter().chain(caps.fs_write.iter()) {
                if !pattern.starts_with("contracts/") {
                    return denied(format!(
                        "codegen plugins may only touch `contracts/**`, got `{pattern}`"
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

/// Map a lockfile hook string to its `PluginHookKind` (exact variant names,
/// the same identifiers serde writes into `lasagna.lock`).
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

/// Reconcile `lasagna.yaml`'s enabled external plugins against the lockfile
/// pins and the command index (ARCH §7.3 management lifecycle):
///
/// 1. every `external_enabled` id must be pinned in `lasagna.lock` — an
///    enabled-but-unpinned plugin is a floating dependency
///    (`FloatingSourceRejected`);
/// 2. the enabled runtime must match the pinned runtime (missing lockfile
///    `runtime` defaults to `stdio`, as in the doctor flow) — a mismatch is
///    desynced governance data (`IoFault`);
/// 3. every enabled hook must be a subset of the pinned hooks — enabling a
///    hook beyond the pin is a capability escalation (`CapabilityDenied`),
///    and an unknown hook name is malformed config (`IoFault`);
/// 4. every indexed command must route to an enabled plugin id
///    (external or builtin) — stale index entries are `IoFault`.
///
/// Locked entries additionally pass the default-deny capability gate.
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
