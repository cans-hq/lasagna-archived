use std::path::{Path, PathBuf};

pub trait RustWorkspacePort: Send + Sync {
    fn read_manifests(&self, root: &Path) -> Result<Vec<(PathBuf, String)>, String>;
    fn resolve_package_name(&self, unit_root: &Path) -> Option<String>;
}
