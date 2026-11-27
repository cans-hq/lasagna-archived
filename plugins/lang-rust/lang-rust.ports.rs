use std::path::Path;

pub trait RustWorkspacePort: Send + Sync {
    fn resolve_package_name(&self, unit_root: &Path) -> Option<String>;
}
