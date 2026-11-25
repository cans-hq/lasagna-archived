use std::path::PathBuf;

use crate::ports::ContractDiffGitPort;

#[derive(Debug, Default)]
pub struct GixContractDiffAdapter;

impl ContractDiffGitPort for GixContractDiffAdapter {
    fn read_base_blobs(&self, _base_ref: &str, _paths: &[PathBuf]) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
        todo!("read base-ref contract blobs via gix")
    }
}
