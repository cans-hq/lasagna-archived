use std::path::{Path, PathBuf};

pub trait PyWorkspacePort: Send + Sync {
    fn read_pyprojects(&self, root: &Path) -> Result<Vec<(PathBuf, String)>, String>;
    fn has_pyproject(&self, unit_root: &Path) -> bool;
}
