use std::path::{Path, PathBuf};

use crate::core::resolver::WorkspaceIndex;

pub trait RustWorkspacePort: Send + Sync {
    fn read_manifests(&self, root: &Path) -> Result<Vec<(PathBuf, String)>, String>;
    fn resolve_package_name(&self, unit_root: &Path) -> Option<String>;
    fn read_workspace_index(&self, root: &Path) -> WorkspaceIndex;
}
