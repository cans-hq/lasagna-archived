use std::path::{Path, PathBuf};

use crate::ports::HarnessTargetPort;

#[derive(Debug, Default)]
pub struct FsHarnessTargetAdapter;

impl HarnessTargetPort for FsHarnessTargetAdapter {
    fn probe_existing_targets(&self, _root: &Path, _candidates: &[PathBuf]) -> Vec<PathBuf> {
        todo!("check existing harness files in workspace root")
    }
}
