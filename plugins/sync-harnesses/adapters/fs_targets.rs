use std::fs;
use std::path::{Path, PathBuf};

use kernel_ir::idl::config::{ResolvedGlobalConfig, SyncConfig};

use crate::ports::HarnessTargetPort;

#[derive(Debug, Default)]
pub struct FsHarnessTargetAdapter;

impl HarnessTargetPort for FsHarnessTargetAdapter {
    fn probe_existing_targets(&self, _root: &Path, candidates: &[PathBuf]) -> Vec<PathBuf> {
        candidates
            .iter()
            .filter(|c| c.is_file())
            .cloned()
            .collect()
    }
    fn read_sync_config(&self, root: &Path) -> Option<SyncConfig> {
        let raw = fs::read_to_string(root.join("lasagna.yaml")).ok()?;
        let cfg = serde_yml::from_str::<ResolvedGlobalConfig>(&raw).ok()?;
        Some(cfg.containment.sync)
    }
}
