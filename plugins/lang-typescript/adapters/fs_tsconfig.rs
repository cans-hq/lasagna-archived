use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use kernel_ir::idl::workspace::{UnitKind, WorkspaceSnapshot};

use crate::core::resolver::WorkspaceIndex;
use crate::ports::TsWorkspacePort;

const MAX_MANIFEST_BYTES: u64 = 16 * 1024 * 1024;
const SNAPSHOT_CACHE_REL: &str = ".lasagna/cache/snapshot.json";
const DEFAULT_ROOTS: &[&str] = &[
    "domains", "plugins", "apps", "contracts", "platform", "frontend", "infra",
];

#[derive(Debug, Default)]
pub struct FsTsconfigAdapter;

fn read_bounded(path: &Path) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|err| format!("stat {}: {err}", path.display()))?;
    if meta.len() > MAX_MANIFEST_BYTES {
        return Err(format!("{} exceeds the 16 MiB manifest ceiling", path.display()));
    }
    fs::read_to_string(path).map_err(|err| format!("read {}: {err}", path.display()))
}

fn walk_manifests(root: &Path, names: &[&str]) -> Result<Vec<(PathBuf, String)>, String> {
    let mut out: Vec<(PathBuf, String)> = Vec::new();
    let mut queue: Vec<(PathBuf, usize)> = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = queue.pop() {
        if depth > 4 {
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        let mut entries: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
        entries.sort();
        for entry in entries {
            let Some(name) = entry.file_name().and_then(|n| n.to_str()) else { continue };
            if name == ".git" || name == "target" || name == "node_modules" || name == ".lasagna" {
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

fn default_roots() -> Vec<String> {
    DEFAULT_ROOTS.iter().map(|root| root.to_string()).collect()
}

fn macro_roots_of(unit_roots: &BTreeMap<String, kernel_ir::idl::config::UnitRootRule>) -> Vec<String> {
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

fn kind_of(kind: &str) -> Option<UnitKind> {
    let kind = match kind {
        "domain" => UnitKind::Domain,
        "kernel" => UnitKind::Kernel,
        "plugin" => UnitKind::Plugin,
        "contract" => UnitKind::Contract,
        "app" => UnitKind::App,
        "frontend" => UnitKind::Frontend,
        "platform" => UnitKind::Platform,
        "package" => UnitKind::Package,
        "infra" => UnitKind::Infra,
        _ => return None,
    };
    Some(kind)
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

fn yaml_pairs_under(text: &str, keys: &[&str]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut stack: Vec<(usize, String)> = Vec::new();
    for raw in text.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = raw.len() - raw.trim_start().len();
        let Some((key, value)) = trimmed.split_once(':') else { continue };
        let key = key.trim().trim_matches('"').trim_matches('\'');
        let value = value.trim();
        while stack.last().is_some_and(|(i, _)| *i >= indent) {
            stack.pop();
        }
        if stack.iter().map(|(_, k)| k.as_str()).eq(keys.iter().copied()) {
            out.push((key.to_string(), value.trim_matches('"').trim_matches('\'').to_string()));
        }
        if value.is_empty() {
            stack.push((indent, key.to_string()));
        }
    }
    out
}

fn yaml_top_scalar(text: &str, key: &str) -> Option<String> {
    for raw in text.lines() {
        let trimmed = raw.trim_start();
        if raw.len() != trimmed.len() {
            continue;
        }
        let Some((k, value)) = trimmed.split_once(':') else { continue };
        if k.trim() != key {
            continue;
        }
        let value = value.trim().trim_matches('"').trim_matches('\'');
        return (!value.is_empty()).then(|| value.to_string());
    }
    None
}

#[derive(Debug, Default)]
struct WorkspaceSource {
    macro_roots: Vec<String>,
    unit_ids: BTreeMap<PathBuf, String>,
    contract_ids: BTreeMap<PathBuf, String>,
    external_roots: BTreeMap<String, PathBuf>,
}

impl WorkspaceSource {
    fn of_root(root: &Path) -> WorkspaceSource {
        if let Some(source) = Self::from_snapshot(root) {
            return source;
        }
        Self::from_config(root)
    }

    fn from_snapshot(root: &Path) -> Option<WorkspaceSource> {
        let raw = fs::read_to_string(root.join(SNAPSHOT_CACHE_REL)).ok()?;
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
        let raw = fs::read_to_string(root.join("lasagna.yaml")).unwrap_or_default();
        let mut roots: Vec<String> = yaml_pairs_under(&raw, &["topology", "units", "unit_roots"])
            .into_iter()
            .map(|(key, _)| key.trim_end_matches('*').trim_end_matches('/').to_string())
            .filter(|root| !root.is_empty() && !root.contains('*'))
            .collect();
        roots.sort();
        roots.dedup();
        source.macro_roots = if roots.is_empty() { default_roots() } else { roots };
        source.external_roots = yaml_pairs_under(&raw, &["reachability", "external_roots"])
            .into_iter()
            .filter(|(name, path)| !name.is_empty() && !path.is_empty())
            .map(|(name, path)| (name, PathBuf::from(path)))
            .collect();
        for macro_root in &source.macro_roots {
            let entries = match fs::read_dir(root.join(macro_root)) {
                Ok(entries) => entries,
                Err(_) => continue,
            };
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(name) = name.to_str() else { continue };
                let unit_dir = PathBuf::from(macro_root).join(name);
                let Ok(manifest) = fs::read_to_string(root.join(unit_dir.join("manifest.yaml"))) else {
                    continue;
                };
                let id = yaml_top_scalar(&manifest, "id").unwrap_or_else(|| name.to_string());
                let kind = yaml_top_scalar(&manifest, "kind").and_then(|k| kind_of(&k));
                classify_unit(&mut source.unit_ids, &mut source.contract_ids, unit_dir, &id, kind);
            }
        }
        source
    }
}

impl TsWorkspacePort for FsTsconfigAdapter {
    fn read_tsconfigs(&self, root: &Path) -> Result<Vec<(PathBuf, String)>, String> {
        walk_manifests(root, &["tsconfig.json", "package.json"])
    }
    fn has_tsconfig(&self, unit_root: &Path) -> bool {
        unit_root.join("tsconfig.json").is_file()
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
