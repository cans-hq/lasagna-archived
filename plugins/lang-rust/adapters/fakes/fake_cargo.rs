use std::path::{Path, PathBuf};

use crate::ports::RustWorkspacePort;

#[derive(Debug, Default)]
pub struct FakeCargoAdapter;

impl RustWorkspacePort for FakeCargoAdapter {
    fn read_manifests(&self, _root: &Path) -> Result<Vec<(PathBuf, String)>, String> {
        todo!("fake read Cargo.toml manifests")
    }
    fn resolve_package_name(&self, _unit_root: &Path) -> Option<String> {
        todo!("fake resolve Cargo.toml package name")
    }
}
