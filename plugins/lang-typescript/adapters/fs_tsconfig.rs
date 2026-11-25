use std::path::{Path, PathBuf};

use crate::ports::TsWorkspacePort;

#[derive(Debug, Default)]
pub struct FsTsconfigAdapter;

impl TsWorkspacePort for FsTsconfigAdapter {
    fn read_tsconfigs(&self, _root: &Path) -> Result<Vec<(PathBuf, String)>, String> {
        todo!("read tsconfig.json and package.json files from workspace")
    }
    fn has_tsconfig(&self, _unit_root: &Path) -> bool {
        todo!("probe tsconfig.json presence in unit_root")
    }
}
