use std::path::{Path, PathBuf};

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
}
