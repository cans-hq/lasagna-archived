//! The single bounded workspace-manifest walk, run once per check.
//!
//! The `lang-*` plugins used to each re-walk the workspace (via
//! `contracts/plugin-abi`, which must stay I/O-free). The pipeline owns
//! the only walk now: it collects every workspace manifest once, builds
//! one `WorkspaceIndex` from the snapshot it already holds, and passes
//! both into `LanguagePlugin::resolve_imports`.

use std::path::{Path, PathBuf};

use kernel_ir::idl::workspace::{UnitKind, WorkspaceSnapshot};
use plugin_abi::idl::workspace_index::WorkspaceIndex;

const MAX_CONFIG_BYTES: u64 = 4 * 1024 * 1024;
const WALK_MAX_DEPTH: usize = 4;
const WALK_MAX_FILES: usize = 4096;
const SKIP_DIRS: [&str; 6] = [".git", "target", ".lasagna", "node_modules", "vendor", "__pycache__"];

/// Every manifest name the workspace walk collects in a single bounded pass.
pub const WORKSPACE_MANIFEST_NAMES: [&str; 6] = [
    "manifest.yaml",
    "Cargo.toml",
    "go.mod",
    "package.json",
    "pyproject.toml",
    "tsconfig.json",
];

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

/// The pre-indexed workspace metadata for one check: the index is the
/// snapshot's own unit/contract/external-root maps (the same mapping the
/// old snapshot fast path produced), and the manifests are the single
/// bounded walk above. Each language plugin filters the manifest list
/// by the names it owns.
pub fn workspace_index_for(
    root: &Path,
    snap: &WorkspaceSnapshot,
) -> (WorkspaceIndex, Vec<(PathBuf, String)>) {
    let mut index = WorkspaceIndex::default();
    for state in snap.units.values() {
        if state.manifest.kind == Some(UnitKind::Contract) {
            index.contract_ids.insert(
                state.root_dir.clone(),
                format!("contracts.{}", state.manifest.id.0),
            );
        } else {
            index.unit_ids.insert(state.root_dir.clone(), state.manifest.id.0.clone());
        }
    }
    index.external_roots = snap.external_roots.clone();
    (index, bounded_manifest_walk(root))
}
