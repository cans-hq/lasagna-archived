use std::path::Path;

pub trait GoWorkspacePort: Send + Sync {
    fn has_gomod(&self, unit_root: &Path) -> bool;
}
