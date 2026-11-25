use std::path::{Path, PathBuf};

pub trait GoWorkspacePort: Send + Sync {
    fn read_gomods(&self, root: &Path) -> Result<Vec<(PathBuf, String)>, String>;
    fn has_gomod(&self, unit_root: &Path) -> bool;
}
