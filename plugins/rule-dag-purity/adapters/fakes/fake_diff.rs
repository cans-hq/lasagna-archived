use std::path::PathBuf;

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
}
