use std::path::{Path, PathBuf};

use crate::core::resolver::WorkspaceIndex;

pub trait TsWorkspacePort: Send + Sync {
    fn read_tsconfigs(&self, root: &Path) -> Result<Vec<(PathBuf, String)>, String>;
    fn has_tsconfig(&self, unit_root: &Path) -> bool;
    fn read_workspace_index(&self, root: &Path) -> WorkspaceIndex;
}
