use std::path::Path;

use crate::ports::GoWorkspacePort;

#[derive(Debug, Default)]
pub struct FsGomodAdapter;

impl GoWorkspacePort for FsGomodAdapter {

    fn has_gomod(&self, unit_root: &Path) -> bool {
        unit_root.join("go.mod").is_file()
    }

}
