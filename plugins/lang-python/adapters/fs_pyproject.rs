use std::path::{Path, PathBuf};

use crate::ports::PyWorkspacePort;

#[derive(Debug, Default)]
pub struct FsPyprojectAdapter;

impl PyWorkspacePort for FsPyprojectAdapter {
    fn read_pyprojects(&self, _root: &Path) -> Result<Vec<(PathBuf, String)>, String> {
        todo!("read pyproject.toml manifests from workspace")
    }
    fn has_pyproject(&self, _unit_root: &Path) -> bool {
        todo!("probe pyproject.toml presence in unit_root")
    }
}
