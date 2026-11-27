use std::path::Path;

pub trait TsWorkspacePort: Send + Sync {
    fn has_tsconfig(&self, unit_root: &Path) -> bool;
}
