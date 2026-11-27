use std::path::{Path, PathBuf};

use plugin_abi::idl::workspace_source::{manifests_named, WorkspaceSource};

use crate::core::resolver::WorkspaceIndex;
use crate::ports::RustWorkspacePort;

#[derive(Debug, Default)]
pub struct FsCargoAdapter;

fn package_name_of(manifest: &str) -> Option<String> {
    let mut in_package_table = false;
    for raw_line in manifest.lines() {
        let line = raw_line.trim();
        if let Some(header) = line.strip_prefix('[') {
            let header = header.strip_suffix(']').unwrap_or(header);
            in_package_table = header.trim() == "package";
            continue;
        }
        if !in_package_table || line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        if key.trim() == "name" {
            let trimmed = value.trim();
            let inner = trimmed.strip_prefix('"').unwrap_or(trimmed);
            let inner = inner.strip_suffix('"').unwrap_or(inner);
            return Some(inner.to_string());
        }
    }
    None
}

fn index_from_source(source: &WorkspaceSource) -> WorkspaceIndex {
    WorkspaceIndex {
        unit_ids: source.unit_ids.clone(),
        contract_ids: source.contract_ids.clone(),
        external_roots: source.external_roots.clone(),
    }
}

impl RustWorkspacePort for FsCargoAdapter {
    fn read_manifests(&self, root: &Path) -> Result<Vec<(PathBuf, String)>, String> {
        // One shared bounded walk (plugin-abi workspace_source) replaces the
        // per-language ad-hoc walker; this adapter only filters Cargo.toml.
        let mut out: Vec<(PathBuf, String)> = manifests_named(root, &["Cargo.toml"]);
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out.dedup_by(|a, b| a.0 == b.0);
        Ok(out)
    }
    fn resolve_package_name(&self, unit_root: &Path) -> Option<String> {
        let manifest = std::fs::read_to_string(unit_root.join("Cargo.toml")).ok()?;
        package_name_of(&manifest)
    }
    fn read_workspace_index(&self, root: &Path) -> WorkspaceIndex {
        index_from_source(&WorkspaceSource::of_root(root))
    }
}
