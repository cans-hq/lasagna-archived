use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use kernel_ir::idl::workspace::{UnitKind, WorkspaceSnapshot};

use crate::core::resolver::WorkspaceIndex;
use crate::ports::GoWorkspacePort;

const MAX_MANIFEST_BYTES: u64 = 16 * 1024 * 1024;
const SNAPSHOT_CACHE_REL: &str = ".lasagna/cache/snapshot.json";
const DEFAULT_ROOTS: &[&str] = &[
    "domains", "plugins", "apps", "contracts", "platform", "frontend", "infra",
];

#[derive(Debug, Default)]
pub struct FsGomodAdapter;

#[derive(Debug, Default)]
struct WorkspaceSource {
    unit_ids: BTreeMap<PathBuf, String>,
    contract_ids: BTreeMap<PathBuf, String>,
    external_roots: BTreeMap<String, PathBuf>,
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
            if name == ".git" || name == "target" || name == ".lasagna" {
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

fn indent_of(line: &str) -> usize {
    line.chars().take_while(|c| *c == ' ' || *c == '\t').count()
}

fn default_roots() -> Vec<String> {
    DEFAULT_ROOTS.iter().map(|root| root.to_string()).collect()
}

fn unit_roots_of_yaml(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let Some(idx) = lines
        .iter()
        .position(|line| line.trim_start().starts_with("unit_roots:"))
    else {
        return default_roots();
    };
    let base_indent = indent_of(lines[idx]);
    let mut roots = Vec::new();
    for line in lines.iter().skip(idx + 1) {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if indent_of(line) <= base_indent {
            break;
        }
        let Some(key) = trimmed.split(':').next() else { continue };
        let key = key.trim().trim_matches('"').trim_matches('\'');
        let root = key.trim_end_matches('*').trim_end_matches('/');
        if !root.is_empty() && !root.contains('*') {
            roots.push(root.to_string());
        }
    }
    if roots.is_empty() {
        default_roots()
    } else {
        roots
    }
}

fn external_roots_of_yaml(text: &str) -> BTreeMap<String, PathBuf> {
    let mut out: BTreeMap<String, PathBuf> = BTreeMap::new();
    let lines: Vec<&str> = text.lines().collect();
    let Some(idx) = lines
        .iter()
        .position(|line| line.trim_start().starts_with("external_roots:"))
    else {
        return out;
    };
    let base_indent = indent_of(lines[idx]);
    let inline = lines[idx]
        .trim_start()
        .strip_prefix("external_roots:")
        .unwrap_or("")
        .trim();
    let mut entries: Vec<String> = Vec::new();
    if let Some(map) = inline.strip_prefix('{').and_then(|m| m.strip_suffix('}')) {
        entries.extend(
            map.split(',')
                .map(str::trim)
                .filter(|pair| !pair.is_empty())
                .map(str::to_string),
        );
    } else {
        for line in lines.iter().skip(idx + 1) {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if indent_of(line) <= base_indent {
                break;
            }
            entries.push(trimmed.to_string());
        }
    }
    for entry in entries {
        let Some((name, path)) = entry.split_once(':') else { continue };
        let path = path.trim().trim_matches('"').trim_matches('\'');
        if !name.trim().is_empty() && !path.is_empty() {
            out.insert(name.trim().to_string(), PathBuf::from(path));
        }
    }
    out
}

fn manifest_field(text: &str, key: &str) -> Option<String> {
    let prefix = format!("{key}:");
    text.lines().find_map(|line| {
        let rest = line.strip_prefix(&prefix)?;
        let value = rest.trim().trim_matches('"').trim_matches('\'');
        (!value.is_empty()).then(|| value.to_string())
    })
}

fn classify_unit(
    unit_ids: &mut BTreeMap<PathBuf, String>,
    contract_ids: &mut BTreeMap<PathBuf, String>,
    root_dir: PathBuf,
    id: &str,
    is_contract: bool,
) {
    if is_contract {
        contract_ids.insert(root_dir, format!("contracts.{id}"));
    } else {
        unit_ids.insert(root_dir, id.to_string());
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
            external_roots: snap.external_roots.clone(),
            ..WorkspaceSource::default()
        };
        for state in snap.units.values() {
            let is_contract = state.manifest.kind == Some(UnitKind::Contract);
            classify_unit(
                &mut source.unit_ids,
                &mut source.contract_ids,
                state.root_dir.clone(),
                &state.manifest.id.0,
                is_contract,
            );
        }
        Some(source)
    }

    fn from_config(root: &Path) -> WorkspaceSource {
        let mut source = WorkspaceSource::default();
        let Ok(raw) = std::fs::read_to_string(root.join("lasagna.yaml")) else {
            return source;
        };
        source.external_roots = external_roots_of_yaml(&raw);
        for macro_root in unit_roots_of_yaml(&raw) {
            let Ok(entries) = std::fs::read_dir(root.join(&macro_root)) else { continue };
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(name) = name.to_str() else { continue };
                let manifest_rel = PathBuf::from(&macro_root).join(name).join("manifest.yaml");
                let Ok(manifest_raw) = read_bounded(&root.join(&manifest_rel)) else { continue };
                let Some(id) = manifest_field(&manifest_raw, "id") else { continue };
                let is_contract = manifest_field(&manifest_raw, "kind").as_deref() == Some("contract");
                classify_unit(
                    &mut source.unit_ids,
                    &mut source.contract_ids,
                    PathBuf::from(&macro_root).join(name),
                    &id,
                    is_contract,
                );
            }
        }
        source
    }
}

impl GoWorkspacePort for FsGomodAdapter {
    fn read_gomods(&self, root: &Path) -> Result<Vec<(PathBuf, String)>, String> {
        walk_manifests(root, &["go.mod", "go.work"])
    }
    fn has_gomod(&self, unit_root: &Path) -> bool {
        unit_root.join("go.mod").is_file()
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
