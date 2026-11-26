use std::fs;
use std::path::{Path, PathBuf};
use crate::core::resolver::package_name_of;
use crate::ports::RustWorkspacePort;
const MAX_DEPTH: usize = 3;
const SKIP_DIRS: &[&str] = &["target", ".git", ".lasagna", ".cargo", "node_modules", "dist"];
const MACRO_ROOTS: &[&str] = &[
    "domains", "plugins", "apps", "contracts", "platform", "frontend", "infra",
];
#[derive(Debug, Default)]
pub struct FsCargoAdapter;
impl FsCargoAdapter {
    fn collect_manifest_paths(root: &Path) -> Vec<PathBuf> {
        let mut manifests = vec![PathBuf::from("Cargo.toml")];
        let mut dirs: Vec<PathBuf> = Vec::new();
        for macro_root in MACRO_ROOTS {
            let entries = match fs::read_dir(root.join(macro_root)) {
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
                    dirs.push(PathBuf::from(macro_root).join(name));
                } else if name == "Cargo.toml" {
                    manifests.push(PathBuf::from(macro_root).join("Cargo.toml"));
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
