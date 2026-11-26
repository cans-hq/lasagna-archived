use std::path::{Path, PathBuf};

use crate::ports::PyWorkspacePort;

/// Test-only workspace oracle: no manifests, no probes.
/// Bound to `*.unit.*` / `*.prop.*` tests only — production flows
/// inject the FS adapter.
#[derive(Debug, Default)]
pub struct FakePyprojectAdapter;

impl PyWorkspacePort for FakePyprojectAdapter {
    fn read_pyprojects(&self, _root: &Path) -> Result<Vec<(PathBuf, String)>, String> {
        Ok(Vec::new())
    }
    fn has_pyproject(&self, _unit_root: &Path) -> bool {
        false
    }
}
