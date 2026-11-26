use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use kernel_ir::idl::config::ResolvedGlobalConfig;
use kernel_ir::idl::workspace::{DomainManifest, UnitKind, WorkspaceSnapshot};

use crate::core::resolver::{WorkspaceIndex, package_name_of};
use crate::ports::RustWorkspacePort;

const MAX_DEPTH: usize = 3;
const SKIP_DIRS: &[&str] = &["target", ".git", ".lasagna", ".cargo", "node_modules", "dist"];
const DEFAULT_ROOTS: &[&str] = &[
    "domains", "plugins", "apps", "contracts", "platform", "frontend", "infra",
];
const SNAPSHOT_CACHE_REL: &str = ".lasagna/cache/snapshot.json";

#[derive(Debug, Default)]
pub struct FsCargoAdapter;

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

fn read_config(root: &Path) -> Option<ResolvedGlobalConfig> {
    let raw = fs::read_to_string(root.join("lasagna.yaml")).ok()?;
    serde_yml::from_str::<ResolvedGlobalConfig>(&raw).ok()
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
        let Some(cfg) = read_config(root) else {
            source.macro_roots = default_roots();
            return source;
        };
        source.macro_roots = macro_roots_of(&cfg.topology.units.unit_roots);
        source.external_roots = cfg.reachability.external_roots.clone();
        for macro_root in &source.macro_roots {
            let entries = match fs::read_dir(root.join(macro_root)) {
                Ok(entries) => entries,
                Err(_) => continue,
            };
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(name) = name.to_str() else { continue };
                let manifest_path = PathBuf::from(macro_root).join(name).join("manifest.yaml");
                let Ok(raw) = fs::read_to_string(root.join(&manifest_path)) else { continue };
                let Ok(manifest) = serde_yml::from_str::<DomainManifest>(&raw) else { continue };
                classify_unit(
                    &mut source.unit_ids,
                    &mut source.contract_ids,
                    PathBuf::from(macro_root).join(name),
                    &manifest.id.0,
                    manifest.kind,
                );
            }
        }
        source
    }

    fn scan_roots(&self) -> Vec<PathBuf> {
        let mut roots: Vec<PathBuf> = self.macro_roots.iter().map(PathBuf::from).collect();
        roots.extend(self.external_roots.values().cloned());
        roots
    }
}

impl FsCargoAdapter {
    fn collect_manifest_paths(root: &Path, scan_roots: &[PathBuf]) -> Vec<PathBuf> {
        let mut manifests = vec![PathBuf::from("Cargo.toml")];
        let mut dirs: Vec<PathBuf> = Vec::new();
        for scan_root in scan_roots {
            let entries = match fs::read_dir(root.join(scan_root)) {
                Ok(entries) => entries,
                Err(_) => continue,
            };
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if SKIP_DIRS.contains(&name.as_str()) {
                    continue;
                }
                let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
                if is_dir {
                    dirs.push(scan_root.join(name));
                } else if name == "Cargo.toml" {
                    manifests.push(scan_root.join("Cargo.toml"));
                }
            }
        }
        for _ in 0..MAX_DEPTH {
            let mut frontier: Vec<PathBuf> = Vec::new();
            for dir in &dirs {
                let entries = match fs::read_dir(root.join(dir)) {
                    Ok(entries) => entries,
                    Err(_) => continue,
                };
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if SKIP_DIRS.contains(&name.as_str()) {
                        continue;
                    }
                    let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
                    if is_dir {
                        frontier.push(dir.join(name));
                    } else if name == "Cargo.toml" {
                        manifests.push(dir.join("Cargo.toml"));
                    }
                }
            }
            if frontier.is_empty() {
                break;
            }
            dirs = frontier;
        }
        manifests.sort();
        manifests.dedup();
        manifests
    }
}
impl RustWorkspacePort for FsCargoAdapter {
    fn read_manifests(&self, root: &Path) -> Result<Vec<(PathBuf, String)>, String> {
        let source = WorkspaceSource::of_root(root);
        let mut out = Vec::new();
        for rel in Self::collect_manifest_paths(root, &source.scan_roots()) {
            let contents = fs::read_to_string(root.join(&rel))
                .map_err(|err| format!("read {}: {err}", rel.display()))?;
            out.push((rel, contents));
        }
        Ok(out)
    }
    fn resolve_package_name(&self, unit_root: &Path) -> Option<String> {
        let manifest = fs::read_to_string(unit_root.join("Cargo.toml")).ok()?;
        package_name_of(&manifest)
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
