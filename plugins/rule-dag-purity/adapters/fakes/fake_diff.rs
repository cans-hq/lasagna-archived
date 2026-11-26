use std::path::{Path, PathBuf};

use crate::ports::ContractDiffGitPort;

#[derive(Debug, Default)]
pub struct FakeContractDiffAdapter;

impl ContractDiffGitPort for FakeContractDiffAdapter {
    fn read_base_blobs(&self, _root: &std::path::Path, _base_ref: &str, _paths: &[PathBuf]) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
        Ok(Vec::new())
    }

    fn read_live_blobs(&self, _root: &Path, paths: &[PathBuf]) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
        Ok(paths.iter().map(|p| (p.clone(), Vec::new())).collect())
    }
}
