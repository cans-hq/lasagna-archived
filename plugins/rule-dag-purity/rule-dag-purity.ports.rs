use std::path::PathBuf;

pub trait ContractDiffGitPort: Send + Sync {
    fn read_base_blobs(&self, root: &std::path::Path, base_ref: &str, paths: &[PathBuf]) -> Result<Vec<(PathBuf, Vec<u8>)>, String>;
    fn read_live_blobs(&self, root: &std::path::Path, paths: &[PathBuf]) -> Result<Vec<(PathBuf, Vec<u8>)>, String>;
}
