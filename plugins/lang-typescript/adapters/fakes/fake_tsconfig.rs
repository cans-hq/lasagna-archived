use std::path::{Path, PathBuf};

use crate::ports::TsWorkspacePort;

#[derive(Debug, Default)]
pub struct FakeTsconfigAdapter;

impl TsWorkspacePort for FakeTsconfigAdapter {
    fn read_tsconfigs(&self, _root: &Path) -> Result<Vec<(PathBuf, String)>, String> {
        todo!("fake read tsconfig.json files")
    }
    fn has_tsconfig(&self, _unit_root: &Path) -> bool {
        todo!("fake probe tsconfig.json")
    }
}
