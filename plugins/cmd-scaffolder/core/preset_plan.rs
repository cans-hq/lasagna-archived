use std::path::PathBuf;

use kernel_ir::idl::workspace::{
    LockfileManifest, LockfilePluginEntry, LockfilePresetEntry, WorkspaceSnapshot,
};
use plugin_abi::idl::hooks::{ExitCode, PluginErr};

use super::scaffold_plan::{flag_value, usage_exit, LOCKFILE_REL};

/// Serialize the lockfile manifest exactly as pinned on disk (`schema_version`,
/// presets, plugins; builtin plugins stay `abi`-less per the doctor contract).
pub fn render_lockfile(snapshot: &WorkspaceSnapshot) -> Result<String, PluginErr> {
    let mut presets = std::collections::BTreeMap::new();
    for (id, preset) in &snapshot.locked_presets {
        presets.insert(
            id.clone(),
            LockfilePresetEntry {
                source: source_uri_text(&preset.source),
                sha256: hex32(&preset.sha256),
                commit_sha: None,
            },
        );
    }
    let mut plugins = std::collections::BTreeMap::new();
    for (id, plugin) in &snapshot.locked_plugins {
        plugins.insert(
            id.clone(),
            LockfilePluginEntry {
                source: source_uri_text(&plugin.source),
                runtime: None,
                sha256: hex32(&plugin.sha256),
                commit_sha: plugin.commit_sha.clone(),
                hooks: plugin.hooks.clone(),
                abi: None,
            },
        );
    }
    let lock = LockfileManifest { schema_version: 1, presets, plugins };
    serde_yml::to_string(&lock).map_err(|err| PluginErr {
        code: "SCAFFOLD_LOCKFILE_FAULT".into(),
        message: format!("lasagna.lock serialize fault: {err}"),
    })
}

fn source_uri_text(uri: &kernel_ir::idl::workspace::SourceUri) -> String {
    use kernel_ir::idl::workspace::SourceUri::*;
    match uri {
        GitHub { org, repo, subpath, commit_sha } => {
            let sub = subpath
                .as_ref()
                .map(|p| format!("//{}", p.display()))
                .unwrap_or_default();
            format!("github:{org}/{repo}{sub}#{}", hex20(commit_sha))
        }
        GitHttps { url, subpath, commit_sha } => {
            let host = url.strip_prefix("https://").unwrap_or(url);
            let sub = subpath
                .as_ref()
                .map(|p| format!("//{}", p.display()))
                .unwrap_or_default();
            format!("git+https://{host}{sub}#{}", hex20(commit_sha))
        }
        Https { url, sha256 } => format!("{url}#sha256:{}", hex32(sha256)),
        Local { path } => format!("local:{}", path.display()),
    }
}

fn hex32(bytes: &[u8; 32]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn hex20(bytes: &[u8; 20]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}


/// `lasagna preset add|update` lockfile writes. Remote sources are refused:
/// remote pins belong to the `plugin add` network flow (ARCH §7.3).
pub fn plan_preset_cmd(args: &[String], snapshot: &WorkspaceSnapshot) -> Result<Vec<(PathBuf, String)>, ExitCode> {
    let verb = args.first().map(String::as_str).unwrap_or_default();
    let id = match args.get(1) {
        Some(id) => id.clone(),
        None => return Err(usage_exit(&format!("preset {verb} requires <id>"))),
    };
    let sha256 = match flag_value(args, "--sha256") {
        Ok(value) => value,
        Err(err) => return Err(usage_exit(&err.message)),
    };
    let source = match flag_value(args, "--source") {
        Ok(value) => value,
        Err(err) => return Err(usage_exit(&err.message)),
    };
    let locked = snapshot.locked_presets.contains_key(&id);
    match verb {
        "add" => {
            if locked {
                return Err(usage_exit(&format!("preset `{id}` is already locked (use preset update)")));
            }
            let (source, sha256) = match (source, sha256) {
                (Some(source), Some(sha256)) => (source, sha256),
                _ => return Err(usage_exit("preset add requires --source <local:path> --sha256 <hex64>")),
            };
            let sha = parse_hex32(&sha256).map_err(|err| usage_exit(&err))?;
            let mut augmented = snapshot.clone();
            augmented.locked_presets.insert(
                id.clone(),
                kernel_ir::idl::workspace::LockedPreset {
                    id: id.clone(),
                    source: local_source(&source).map_err(|fault| usage_exit(&fault))?,
                    sha256: sha,
                },
            );
            let lock_text = render_lockfile(&augmented).map_err(|err| usage_exit(&err.message))?;
            Ok(vec![(PathBuf::from(LOCKFILE_REL), lock_text)])
        }
        "update" => {
            if !locked {
                return Err(usage_exit(&format!("preset `{id}` is not locked (use preset add)")));
            }
            let Some(sha256) = sha256 else {
                return Err(usage_exit("preset update requires --sha256 <hex64>"));
            };
            let sha = parse_hex32(&sha256).map_err(|err| usage_exit(&err))?;
            let mut augmented = snapshot.clone();
            if let Some(entry) = augmented.locked_presets.get_mut(&id) {
                entry.sha256 = sha;
            }
            let lock_text = render_lockfile(&augmented).map_err(|err| usage_exit(&err.message))?;
            Ok(vec![(PathBuf::from(LOCKFILE_REL), lock_text)])
        }
        other => Err(usage_exit(&format!("unknown preset subcommand `{other}` (add|update|list|validate)"))),
    }
}

fn local_source(source: &str) -> Result<kernel_ir::idl::workspace::SourceUri, String> {
    let rest = source.strip_prefix("local:").ok_or_else(|| {
        format!("remote preset source `{source}` refused: remote pins belong to `lasagna plugin add` (ARCH §7.3 offline runtime)")
    })?;
    if rest.is_empty() || rest.starts_with('/') || rest.split('/').any(|part| part == "..") {
        return Err(format!("local preset path `{source}` must be relative and escape-free"));
    }
    Ok(kernel_ir::idl::workspace::SourceUri::Local { path: PathBuf::from(rest) })
}

fn parse_hex32(raw: &str) -> Result<[u8; 32], String> {
    let mut out = [0u8; 32];
    if raw.len() != 64 || !raw.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("sha256 `{raw}` must be 64 hex chars"));
    }
    for (idx, chunk) in raw.as_bytes().chunks(2).enumerate() {
        let hi = (chunk[0] as char).to_digit(16).unwrap_or(0) as u8;
        let lo = (chunk[1] as char).to_digit(16).unwrap_or(0) as u8;
        out[idx] = hi * 16 + lo;
    }
    Ok(out)
}

/// `lasagna preset list` lines (locked presets + the active lifecycle preset).
pub fn preset_list_lines(snapshot: &WorkspaceSnapshot) -> Vec<String> {
    let mut lines = vec![format!("active: {}", snapshot.config.lifecycle.preset)];
    if snapshot.locked_presets.is_empty() {
        lines.push("locked presets: (none)".into());
        return lines;
    }
    lines.push("locked presets:".into());
    for (id, preset) in &snapshot.locked_presets {
        let sha: String = preset.sha256.iter().map(|byte| format!("{byte:02x}")).collect();
        lines.push(format!("  {id}  sha256:{sha}"));
    }
    lines
}

/// `lasagna preset validate`: locked pins must carry non-zero digests.
pub fn preset_validate(snapshot: &WorkspaceSnapshot) -> Result<(), String> {
    for (id, preset) in &snapshot.locked_presets {
        if preset.sha256.iter().all(|byte| *byte == 0) {
            return Err(format!("preset `{id}` pins an all-zero digest (no immutable revision)"));
        }
    }
    Ok(())
}
