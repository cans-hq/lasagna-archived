use std::path::{Path, PathBuf};

use kernel_ir::idl::config::SyncConfig;

pub trait HarnessTargetPort: Send + Sync {
    fn probe_existing_targets(&self, root: &Path, candidates: &[PathBuf]) -> Vec<PathBuf>;
    fn read_sync_config(&self, root: &Path) -> Option<SyncConfig>;
}
