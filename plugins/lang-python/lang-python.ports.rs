use std::path::Path;

pub trait PyWorkspacePort: Send + Sync {
    fn has_pyproject(&self, unit_root: &Path) -> bool;
}
