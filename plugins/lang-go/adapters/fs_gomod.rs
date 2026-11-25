use std::path::{Path, PathBuf};

use crate::ports::GoWorkspacePort;

#[derive(Debug, Default)]
pub struct FsGomodAdapter;

impl GoWorkspacePort for FsGomodAdapter {
    fn read_gomods(&self, _root: &Path) -> Result<Vec<(PathBuf, String)>, String> {
        todo!("read go.mod and go.work files from workspace")
    }
    fn has_gomod(&self, _unit_root: &Path) -> bool {
        todo!("probe go.mod presence in unit_root")
    }
}
