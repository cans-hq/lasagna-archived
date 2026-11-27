use std::path::Path;

use crate::ports::PyWorkspacePort;

#[derive(Debug, Default)]
pub struct FsPyprojectAdapter;

impl PyWorkspacePort for FsPyprojectAdapter {

    fn has_pyproject(&self, unit_root: &Path) -> bool {
        unit_root.join("pyproject.toml").is_file()
    }

}
