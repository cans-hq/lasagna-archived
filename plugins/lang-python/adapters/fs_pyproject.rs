use std::path::{Path, PathBuf};

use plugin_abi::idl::workspace_source::{manifests_named, WorkspaceSource};

use crate::core::resolver::WorkspaceIndex;
use crate::ports::PyWorkspacePort;

#[derive(Debug, Default)]
pub struct FsPyprojectAdapter;

fn index_from_source(source: &WorkspaceSource) -> WorkspaceIndex {
    WorkspaceIndex {
        unit_ids: source.unit_ids.clone(),
        contract_ids: source.contract_ids.clone(),
        external_roots: source.external_roots.clone(),
    }
}

impl PyWorkspacePort for FsPyprojectAdapter {
    fn read_pyprojects(&self, root: &Path) -> Result<Vec<(PathBuf, String)>, String> {
        // Shared bounded walk (plugin-abi workspace_source) replaces the
        // ad-hoc per-language YAML/filesystem walker.
        let mut out: Vec<(PathBuf, String)> = manifests_named(root, &["pyproject.toml"]);
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out.dedup_by(|a, b| a.0 == b.0);
        Ok(out)
    }
    fn has_pyproject(&self, unit_root: &Path) -> bool {
        unit_root.join("pyproject.toml").is_file()
    }
    fn read_workspace_index(&self, root: &Path) -> WorkspaceIndex {
        index_from_source(&WorkspaceSource::of_root(root))
    }
}
