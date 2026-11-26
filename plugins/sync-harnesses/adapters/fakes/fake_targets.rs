use std::path::{Path, PathBuf};

use crate::ports::HarnessTargetPort;

#[derive(Debug, Default)]
pub struct FakeHarnessTargetAdapter;

impl HarnessTargetPort for FakeHarnessTargetAdapter {
    fn probe_existing_targets(&self, _root: &Path, candidates: &[PathBuf]) -> Vec<PathBuf> {
        candidates.to_vec()
    }
}
