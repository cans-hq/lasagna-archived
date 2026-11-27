//! Shared workspace-source discovery for the `lang-*` plugin adapters.
//!
//! One bounded, `ignore`-backed walk (plus the `.lasagna/cache/snapshot.json`
//! fast path through the shared `WorkspaceSnapshot` schema) replaces the four
//! per-language ad-hoc YAML/filesystem walkers.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use kernel_ir::idl::config::{ResolvedGlobalConfig, UnitRootRule};
use kernel_ir::idl::workspace::{DomainManifest, UnitKind, WorkspaceSnapshot};

pub const CONFIG_REL: &str = "lasagna.yaml";
pub const SNAPSHOT_CACHE_REL: &str = ".lasagna/cache/snapshot.json";
pub const MANIFEST_REL: &str = "manifest.yaml";

const MAX_CONFIG_BYTES: u64 = 4 * 1024 * 1024;
const WALK_MAX_DEPTH: usize = 4;
const WALK_MAX_FILES: usize = 4096;
pub const SKIP_DIRS: [&str; 6] = [".git", "target", ".lasagna", "node_modules", "vendor", "__pycache__"];

/// Every manifest name the workspace walk collects in a single bounded pass.
pub const WORKSPACE_MANIFEST_NAMES: [&str; 6] = [
    "manifest.yaml",
    "Cargo.toml",
    "go.mod",
    "package.json",
    "pyproject.toml",
    "tsconfig.json",
];

#[derive(Debug, Default, Clone)]
pub struct WorkspaceSource {
    pub unit_ids: BTreeMap<PathBuf, String>,
    pub contract_ids: BTreeMap<PathBuf, String>,
    pub external_roots: BTreeMap<String, PathBuf>,
    pub macro_roots: Vec<String>,
}

pub fn default_roots() -> Vec<String> {
    vec![
        "domains".into(),
        "plugins".into(),
        "apps".into(),
        "contracts".into(),
        "platform".into(),
        "frontend".into(),
        "infra".into(),
    ]
}

pub fn macro_roots_of(unit_roots: &BTreeMap<String, UnitRootRule>) -> Vec<String> {
    let roots: Vec<String> = unit_roots
        .keys()
        .map(|glob| {
            glob.trim_end_matches('*')
                .trim_end_matches('/')
                .to_string()
        })
        .filter(|root| !root.is_empty() && !root.contains('*'))
        .collect();
    if roots.is_empty() {
        default_roots()
    } else {
        roots
    }
}

pub fn classify_unit(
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

fn read_bounded(path: &Path, limit: u64) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|err| format!("stat {}: {err}", path.display()))?;
    if meta.len() > limit {
        return Err(format!(
            "{} exceeds the {} MiB ceiling",
            path.display(),
            limit / (1024 * 1024)
        ));
    }
    std::fs::read_to_string(path).map_err(|err| format!("read {}: {err}", path.display()))
}

/// One `ignore`-backed bounded walk that collects every workspace manifest
/// (respecting .gitignore), sorted by path for deterministic resolution.
pub fn bounded_manifest_walk(root: &Path) -> Vec<(PathBuf, String)> {
    let mut out: Vec<(PathBuf, String)> = Vec::new();
    let walker = ignore::WalkBuilder::new(root)
        .max_depth(Some(WALK_MAX_DEPTH))
        .hidden(true)
        .git_ignore(true)
        .require_git(false)
        .build_parallel();
    let visited: std::sync::Mutex<Vec<(PathBuf, String)>> = std::sync::Mutex::new(Vec::new());
    let visited_ref = &visited;
    walker.run(|| {
        Box::new(move |entry| {
            let Ok(entry) = entry else { return ignore::WalkState::Continue };
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                return ignore::WalkState::Continue;
            };
            if SKIP_DIRS.contains(&name) {
                return ignore::WalkState::Skip;
            }
            if !WORKSPACE_MANIFEST_NAMES.contains(&name) {
                return ignore::WalkState::Continue;
            }
            if !entry.file_type().is_some_and(|t| t.is_file()) {
                return ignore::WalkState::Continue;
            }
            let rel = path.strip_prefix(root).unwrap_or(path).to_path_buf();
            match read_bounded(path, MAX_CONFIG_BYTES) {
                Ok(text) => {
                    visited_ref.lock().map(|mut guard| guard.push((rel, text))).ok();
                }
                Err(_) => {}
            }
            ignore::WalkState::Continue
        })
    });
    if let Ok(guard) = visited.into_inner() {
        out = guard;
    }
    if out.len() > WALK_MAX_FILES {
        out.truncate(WALK_MAX_FILES);
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out.dedup_by(|a, b| a.0 == b.0);
    out
}

/// Manifests filtered to the given names, relative to the workspace root.
pub fn manifests_named(root: &Path, names: &[&str]) -> Vec<(PathBuf, String)> {
    bounded_manifest_walk(root)
        .into_iter()
        .filter(|(rel, _)| {
            rel.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| names.contains(&n))
        })
        .collect()
}

impl WorkspaceSource {
    /// Snapshot fast path first, bounded config walk as the fallback.
    pub fn of_root(root: &Path) -> WorkspaceSource {
        Self::from_snapshot(root).unwrap_or_else(|| Self::from_config(root))
    }

    pub fn from_snapshot(root: &Path) -> Option<WorkspaceSource> {
        let raw = read_bounded(&root.join(SNAPSHOT_CACHE_REL), MAX_CONFIG_BYTES).ok()?;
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

    pub fn from_config(root: &Path) -> WorkspaceSource {
        let mut source = WorkspaceSource::default();
        let Ok(cfg_raw) = read_bounded(&root.join(CONFIG_REL), MAX_CONFIG_BYTES) else {
            source.macro_roots = default_roots();
            return source;
        };
        let Ok(cfg) = serde_yml::from_str::<ResolvedGlobalConfig>(&cfg_raw) else {
            source.macro_roots = default_roots();
            return source;
        };
        source.macro_roots = macro_roots_of(&cfg.topology.units.unit_roots);
        source.external_roots = cfg.reachability.external_roots.clone();
        for (rel, text) in manifests_named(root, &["manifest.yaml"]) {
            let Some(dir) = rel.parent().filter(|p| !p.as_os_str().is_empty()) else {
                continue;
            };
            let Ok(manifest) = serde_yml::from_str::<DomainManifest>(&text) else {
                continue;
            };
            classify_unit(
                &mut source.unit_ids,
                &mut source.contract_ids,
                dir.to_path_buf(),
                &manifest.id.0,
                manifest.kind,
            );
        }
        source
    }

    pub fn scan_roots(&self) -> Vec<PathBuf> {
        let mut roots: Vec<PathBuf> = self.macro_roots.iter().map(PathBuf::from).collect();
        roots.extend(self.external_roots.values().cloned());
        roots
    }
}
