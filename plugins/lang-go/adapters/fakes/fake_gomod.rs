use std::path::{Path, PathBuf};

use crate::ports::GoWorkspacePort;

/// Test-only workspace oracle: no manifests, no probes.
/// Bound to `*.unit.*` / `*.prop.*` tests only — production flows
/// inject the FS adapter.
#[derive(Debug, Default)]
pub struct FakeGomodAdapter;

impl GoWorkspacePort for FakeGomodAdapter {
    fn read_gomods(&self, _root: &Path) -> Result<Vec<(PathBuf, String)>, String> {
        Ok(Vec::new())
    }
    fn has_gomod(&self, _unit_root: &Path) -> bool {
        false
    }
}
