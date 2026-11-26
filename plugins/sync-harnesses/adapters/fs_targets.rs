use std::fs;
use std::path::{Path, PathBuf};

use kernel_ir::idl::config::{ResolvedGlobalConfig, SyncConfig};

use crate::ports::HarnessTargetPort;

#[derive(Debug, Default)]
pub struct FsHarnessTargetAdapter;

impl HarnessTargetPort for FsHarnessTargetAdapter {
    fn probe_existing_targets(&self, _root: &Path, candidates: &[PathBuf]) -> Vec<PathBuf> {
        // A missing default target (e.g. fresh `AGENTS.md`) must stay a
        // sync candidate so the harness can create it cleanly: keep the
        // candidate when the file exists OR its parent directory can
        // receive it. Only targets with no writable parent are dropped.
        candidates
            .iter()
            .filter(|c| c.is_file() || c.parent().is_some_and(|p| p.is_dir()))
            .cloned()
            .collect()
    }
    fn read_sync_config(&self, root: &Path) -> Option<SyncConfig> {
        let raw = fs::read_to_string(root.join("lasagna.yaml")).ok()?;
        let cfg = serde_yml::from_str::<ResolvedGlobalConfig>(&raw).ok()?;
        Some(cfg.containment.sync)
    }
}
