use std::path::{Path, PathBuf};

use crate::ports::ScaffoldIoPort;

#[derive(Debug, Default)]
pub struct FakeScaffolderAdapter;

impl ScaffoldIoPort for FakeScaffolderAdapter {
    fn acquire_lock(&self, _root: &Path) -> Result<(), String> {
        todo!("fake acquire scaffold lock")
    }
    fn stage_and_commit(&self, _root: &Path, _writes: &[(PathBuf, String)]) -> Result<(), String> {
        todo!("fake stage and commit scaffold files")
    }
    fn release_lock(&self, _root: &Path) {
        todo!("fake release scaffold lock")
    }
}
