//! FS-backed `RustWorkspacePort`: reads workspace `Cargo.toml` manifests from
//! disk (adapters own live IO at P3; the pure core never touches the disk).

use std::fs;
use std::path::{Path, PathBuf};

use crate::core::resolver::package_name_of;
use crate::ports::RustWorkspacePort;

/// Workspace units sit at depth <= 1 below the repo root; depth 3 covers
/// nested manifests defensively.
const MAX_DEPTH: usize = 3;

/// Build artefact / VCS / cache directories never contribute manifests.
const SKIP_DIRS: &[&str] = &["target", ".git", ".lasagna", ".cargo", "node_modules", "dist"];

#[derive(Debug, Default)]
pub struct FsCargoAdapter;

impl FsCargoAdapter {
    /// Depth-bounded walk collecting repo-relative `Cargo.toml` paths. Entries
    /// are buffered per directory so the walk stays batched per level.
    fn collect_manifest_paths(root: &Path) -> Vec<PathBuf> {
        let mut manifests = Vec::new();
        let mut dirs = vec![PathBuf::new()];
        for _ in 0..=MAX_DEPTH {
            let mut next: Vec<PathBuf> = Vec::new();
            for dir in &dirs {
                let abs = root.join(dir);
                let entries = match fs::read_dir(&abs) {
                    Ok(entries) => entries,
                    Err(_) => continue,
                };
                let mut names: Vec<(String, bool)> = Vec::new();
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if SKIP_DIRS.contains(&name.as_str()) {
                        continue;
                    }
                    let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
                    names.push((name, is_dir));
                }
                for (name, is_dir) in names {
                    if is_dir {
                        next.push(dir.join(name));
                    } else if name == "Cargo.toml" {
                        manifests.push(dir.join("Cargo.toml"));
                    }
                }
            }
            if next.is_empty() {
                break;
            }
            dirs = next;
        }
        manifests.sort();
        manifests.dedup();
        manifests
    }
}

impl RustWorkspacePort for FsCargoAdapter {
    fn read_manifests(&self, root: &Path) -> Result<Vec<(PathBuf, String)>, String> {
        let mut out = Vec::new();
        for rel in Self::collect_manifest_paths(root) {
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
}
