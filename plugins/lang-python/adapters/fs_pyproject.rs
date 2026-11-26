use std::path::{Path, PathBuf};

use crate::ports::PyWorkspacePort;

/// Bounded per-manifest read ceiling (16 MiB).
const MAX_MANIFEST_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug, Default)]
pub struct FsPyprojectAdapter;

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
}
