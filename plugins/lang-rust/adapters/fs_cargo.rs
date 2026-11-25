use std::path::{Path, PathBuf};

use crate::ports::RustWorkspacePort;

#[derive(Debug, Default)]
pub struct FsCargoAdapter;

impl RustWorkspacePort for FsCargoAdapter {
    fn read_manifests(&self, _root: &Path) -> Result<Vec<(PathBuf, String)>, String> {
        todo!("read Cargo.toml manifests from workspace")
    }
    fn resolve_package_name(&self, _unit_root: &Path) -> Option<String> {
        todo!("extract Cargo.toml [package].name")
    }
}
