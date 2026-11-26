use std::path::{Path, PathBuf};

use crate::ports::ContractDiffGitPort;

/// Test-only contract-diff oracle: reports an empty base (every live file
/// counts as new evidence). Bound to `*.unit.*` / `*.prop.*` tests only —
/// production flows must inject `GixContractDiffAdapter`.
#[derive(Debug, Default)]
pub struct FakeContractDiffAdapter;

impl ContractDiffGitPort for FakeContractDiffAdapter {
    fn read_base_blobs(&self, _base_ref: &str, _paths: &[PathBuf]) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
        Ok(Vec::new())
    }

    fn read_live_blobs(&self, _root: &Path, paths: &[PathBuf]) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
        Ok(paths.iter().map(|p| (p.clone(), Vec::new())).collect())
    }
}
