use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use kernel_ir::idl::config::UnitRootRule;
use kernel_ir::idl::workspace::{UnitKind, WorkspaceSnapshot};

use crate::core::resolver::WorkspaceIndex;
use crate::ports::PyWorkspacePort;

const MAX_MANIFEST_BYTES: u64 = 16 * 1024 * 1024;
const DEFAULT_ROOTS: &[&str] = &[
    "domains", "plugins", "apps", "contracts", "platform", "frontend", "infra",
];
const SNAPSHOT_CACHE_REL: &str = ".lasagna/cache/snapshot.json";

#[derive(Debug, Default)]
pub struct FsPyprojectAdapter;

#[derive(Debug, Default)]
struct WorkspaceSource {
    macro_roots: Vec<String>,
    unit_ids: BTreeMap<PathBuf, String>,
    contract_ids: BTreeMap<PathBuf, String>,
    external_roots: BTreeMap<String, PathBuf>,
}

fn default_roots() -> Vec<String> {
    DEFAULT_ROOTS.iter().map(|root| root.to_string()).collect()
}

fn macro_roots_of(unit_roots: &BTreeMap<String, UnitRootRule>) -> Vec<String> {
    let roots: Vec<String> = unit_roots
        .keys()
        .map(|key| key.trim_end_matches('*').trim_end_matches('/').to_string())
        .filter(|root| !root.is_empty() && !root.contains('*'))
        .collect();
    if roots.is_empty() {
        default_roots()
    } else {
        roots
    }
}

fn classify_unit(
    unit_ids: &mut BTreeMap<PathBuf, String>,
    contract_ids: &mut BTreeMap<PathBuf, String>,
    root_dir: PathBuf,
    id: &str,
    kind: Option<UnitKind>,
) {
    if kind == Some(UnitKind::Contract) {
        contract_ids.insert(root_dir, format!("contracts.{id}"));
    } else {
        unit_ids.insert(root_dir, id.to_string());
    }
}

fn unquote_yaml(value: &str) -> String {
    let v = value.trim();
    let v = v
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .or_else(|| v.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
        .unwrap_or(v);
    v.trim().to_string()
}

fn yaml_block_entries(text: &str, key: &str) -> Vec<(String, String)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<(String, String)> = Vec::new();
    let mut idx = 0usize;
    while idx < lines.len() {
        let line = lines[idx];
        idx += 1;
        let trimmed = line.split('#').next().unwrap_or(line).trim_start();
        let Some(rest) = trimmed.strip_prefix(key) else { continue };
        if !rest.starts_with(':') {
            continue;
        }
        let header_indent = line.len() - line.trim_start().len();
        while idx < lines.len() {
            let next = lines[idx];
            let next_trimmed = next.split('#').next().unwrap_or(next).trim();
            if next_trimmed.is_empty() {
                idx += 1;
                continue;
            }
            if next.len() - next.trim_start().len() <= header_indent {
                break;
            }
            idx += 1;
            if let Some((entry_key, value)) = next_trimmed.split_once(':') {
                out.push((unquote_yaml(entry_key), value.trim().to_string()));
            }
        }
    }
    out
}

fn yaml_unit_roots(text: &str) -> Vec<String> {
    let roots: Vec<String> = yaml_block_entries(text, "unit_roots")
        .into_iter()
        .map(|(key, _)| key.trim_end_matches('*').trim_end_matches('/').to_string())
        .filter(|root| !root.is_empty() && !root.contains('*'))
        .collect();
    if roots.is_empty() {
        default_roots()
    } else {
        roots
    }
}

fn yaml_external_roots(text: &str) -> BTreeMap<String, PathBuf> {
    yaml_block_entries(text, "external_roots")
        .into_iter()
        .filter_map(|(name, value)| {
            let value = value.trim();
            if value.is_empty() || value.starts_with('{') || value.starts_with('[') {
                return None;
            }
            Some((name, PathBuf::from(unquote_yaml(value))))
        })
        .collect()
}

fn manifest_field(raw: &str, field: &str) -> Option<String> {
    for line in raw.lines() {
        if line.starts_with(' ') || line.starts_with('\t') || line.trim().is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else { continue };
        if key.trim() == field {
            let value = value.split('#').next().unwrap_or(value).trim();
            let value = unquote_yaml(value);
            if value.is_empty() {
                return None;
            }
            return Some(value);
        }
    }
    None
}

fn manifest_kind_of(raw: &str) -> Option<UnitKind> {
    match manifest_field(raw, "kind")?.as_str() {
        "domain" => Some(UnitKind::Domain),
        "kernel" => Some(UnitKind::Kernel),
        "plugin" => Some(UnitKind::Plugin),
        "contract" => Some(UnitKind::Contract),
        "app" => Some(UnitKind::App),
        "frontend" => Some(UnitKind::Frontend),
        "platform" => Some(UnitKind::Platform),
        "package" => Some(UnitKind::Package),
        "infra" => Some(UnitKind::Infra),
        _ => None,
    }
}

impl WorkspaceSource {
    fn of_root(root: &Path) -> WorkspaceSource {
        if let Some(source) = Self::from_snapshot(root) {
            return source;
        }
        Self::from_config(root)
    }

    fn from_snapshot(root: &Path) -> Option<WorkspaceSource> {
        let raw = std::fs::read_to_string(root.join(SNAPSHOT_CACHE_REL)).ok()?;
        let snap = serde_json::from_str::<WorkspaceSnapshot>(&raw).ok()?;
        let mut source = WorkspaceSource {
            macro_roots: macro_roots_of(&snap.config.topology.units.unit_roots),
            external_roots: snap.external_roots.clone(),
            ..WorkspaceSource::default()
        };
        for state in snap.units.values() {
            classify_unit(
                &mut source.unit_ids,
                &mut source.contract_ids,
                state.root_dir.clone(),
                &state.manifest.id.0,
                state.manifest.kind,
            );
        }
        Some(source)
    }

    fn from_config(root: &Path) -> WorkspaceSource {
        let mut source = WorkspaceSource::default();
        let Ok(raw) = std::fs::read_to_string(root.join("lasagna.yaml")) else {
            source.macro_roots = default_roots();
            return source;
        };
        source.macro_roots = yaml_unit_roots(&raw);
        source.external_roots = yaml_external_roots(&raw);
        for macro_root in &source.macro_roots {
            let Ok(entries) = std::fs::read_dir(root.join(macro_root)) else { continue };
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(name) = name.to_str() else { continue };
                let Ok(manifest_raw) =
                    std::fs::read_to_string(root.join(macro_root).join(name).join("manifest.yaml"))
                else {
                    continue;
                };
                let Some(id) = manifest_field(&manifest_raw, "id") else { continue };
                classify_unit(
                    &mut source.unit_ids,
                    &mut source.contract_ids,
                    PathBuf::from(macro_root).join(name),
                    &id,
                    manifest_kind_of(&manifest_raw),
                );
            }
        }
        source
    }
}

fn read_bounded(path: &Path) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|err| format!("stat {}: {err}", path.display()))?;
    if meta.len() > MAX_MANIFEST_BYTES {
        return Err(format!("{} exceeds the 16 MiB manifest ceiling", path.display()));
    }
    std::fs::read_to_string(path).map_err(|err| format!("read {}: {err}", path.display()))
}

fn walk_manifests(root: &Path, names: &[&str]) -> Result<Vec<(PathBuf, String)>, String> {
    let mut out: Vec<(PathBuf, String)> = Vec::new();
    let mut queue: Vec<(PathBuf, usize)> = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = queue.pop() {
        if depth > 4 {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        let mut entries: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
        entries.sort();
        for entry in entries {
            let Some(name) = entry.file_name().and_then(|n| n.to_str()) else { continue };
            if name == ".git" || name == "target" || name == ".venv" || name == ".lasagna" {
                continue;
            }
            if entry.is_dir() {
                queue.push((entry, depth + 1));
            } else if names.contains(&name) {
                let rel = entry.strip_prefix(root).unwrap_or(&entry).to_path_buf();
                out.push((rel, read_bounded(&entry)?));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

impl PyWorkspacePort for FsPyprojectAdapter {
    fn read_pyprojects(&self, root: &Path) -> Result<Vec<(PathBuf, String)>, String> {
        walk_manifests(root, &["pyproject.toml"])
    }
    fn has_pyproject(&self, unit_root: &Path) -> bool {
        unit_root.join("pyproject.toml").is_file()
    }
    fn read_workspace_index(&self, root: &Path) -> WorkspaceIndex {
        let source = WorkspaceSource::of_root(root);
        WorkspaceIndex {
            unit_ids: source.unit_ids,
            contract_ids: source.contract_ids,
            external_roots: source.external_roots,
        }
    }
}
