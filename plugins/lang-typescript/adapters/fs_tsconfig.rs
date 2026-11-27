use std::path::Path;

use crate::ports::TsWorkspacePort;

#[derive(Debug, Default)]
pub struct FsTsconfigAdapter;

impl TsWorkspacePort for FsTsconfigAdapter {

    fn has_tsconfig(&self, unit_root: &Path) -> bool {
        unit_root.join("tsconfig.json").is_file()
    }

}
