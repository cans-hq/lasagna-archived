use std::path::{Path, PathBuf};

use crate::ports::TsWorkspacePort;

/// Test-only workspace oracle: no manifests, no probes.
/// Bound to `*.unit.*` / `*.prop.*` tests only — production flows
/// inject the FS adapter.
#[derive(Debug, Default)]
pub struct FakeTsconfigAdapter;

impl TsWorkspacePort for FakeTsconfigAdapter {
    fn read_tsconfigs(&self, _root: &Path) -> Result<Vec<(PathBuf, String)>, String> {
        Ok(Vec::new())
    }
    fn has_tsconfig(&self, _unit_root: &Path) -> bool {
        false
    }
}
