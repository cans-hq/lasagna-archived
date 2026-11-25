use std::path::{Path, PathBuf};

use crate::ports::PyWorkspacePort;

#[derive(Debug, Default)]
pub struct FakePyprojectAdapter;

impl PyWorkspacePort for FakePyprojectAdapter {
    fn read_pyprojects(&self, _root: &Path) -> Result<Vec<(PathBuf, String)>, String> {
        todo!("fake read pyproject.toml files")
    }
    fn has_pyproject(&self, _unit_root: &Path) -> bool {
        todo!("fake probe pyproject.toml")
    }
}
