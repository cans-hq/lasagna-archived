use std::path::{Path, PathBuf};

use crate::ports::ScaffoldIoPort;

#[derive(Debug, Default)]
pub struct FsScaffolderAdapter;

impl ScaffoldIoPort for FsScaffolderAdapter {
    fn acquire_lock(&self, _root: &Path) -> Result<(), String> {
        todo!("acquire .lasagna/.lock for 2PC scaffold")
    }
    fn stage_and_commit(&self, _root: &Path, _writes: &[(PathBuf, String)]) -> Result<(), String> {
        todo!("stage .lasagna/tmp and atomically rename files")
    }
    fn release_lock(&self, _root: &Path) {
        todo!("release .lasagna/.lock")
    }
}
