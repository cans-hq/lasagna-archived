use std::path::{Path, PathBuf};

use crate::ports::GoWorkspacePort;

#[derive(Debug, Default)]
pub struct FakeGomodAdapter;

impl GoWorkspacePort for FakeGomodAdapter {
    fn read_gomods(&self, _root: &Path) -> Result<Vec<(PathBuf, String)>, String> {
        Ok(Vec::new())
    }
    fn has_gomod(&self, _unit_root: &Path) -> bool {
        false
    }
}
