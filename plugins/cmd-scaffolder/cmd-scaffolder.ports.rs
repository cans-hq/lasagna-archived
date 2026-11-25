use std::path::{Path, PathBuf};

pub trait ScaffoldIoPort: Send + Sync {
    fn acquire_lock(&self, root: &Path) -> Result<(), String>;
    fn stage_and_commit(&self, root: &Path, writes: &[(PathBuf, String)]) -> Result<(), String>;
    fn release_lock(&self, root: &Path);
}
