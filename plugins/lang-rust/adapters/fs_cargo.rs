use std::path::Path;

use crate::ports::RustWorkspacePort;

#[derive(Debug, Default)]
pub struct FsCargoAdapter;

fn package_name_of(manifest: &str) -> Option<String> {
    crate::core::resolver::package_name_of(manifest)
}

impl RustWorkspacePort for FsCargoAdapter {

    fn resolve_package_name(&self, unit_root: &Path) -> Option<String> {
        let manifest = std::fs::read_to_string(unit_root.join("Cargo.toml")).ok()?;
        package_name_of(&manifest)
    }

}
