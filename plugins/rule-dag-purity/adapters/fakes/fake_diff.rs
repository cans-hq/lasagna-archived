use std::path::PathBuf;

use crate::ports::ContractDiffGitPort;

#[derive(Debug, Default)]
pub struct FakeContractDiffAdapter;

impl ContractDiffGitPort for FakeContractDiffAdapter {
    fn read_base_blobs(&self, _base_ref: &str, _paths: &[PathBuf]) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
        todo!("fake read base-ref contract blobs")
    }
}
