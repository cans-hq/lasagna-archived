use std::path::{Path, PathBuf};

use kernel_ir::idl::config::SyncConfig;

use crate::ports::HarnessTargetPort;

#[derive(Debug, Default)]
pub struct FakeHarnessTargetAdapter;

impl HarnessTargetPort for FakeHarnessTargetAdapter {
    fn probe_existing_targets(&self, _root: &Path, candidates: &[PathBuf]) -> Vec<PathBuf> {
        candidates.to_vec()
    }
    fn read_sync_config(&self, _root: &Path) -> Option<SyncConfig> {
        None
    }
}
