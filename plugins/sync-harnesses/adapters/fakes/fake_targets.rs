use std::path::{Path, PathBuf};

use crate::ports::HarnessTargetPort;

#[derive(Debug, Default)]
pub struct FakeHarnessTargetAdapter;

impl HarnessTargetPort for FakeHarnessTargetAdapter {
    fn probe_existing_targets(&self, _root: &Path, _candidates: &[PathBuf]) -> Vec<PathBuf> {
        todo!("fake probe harness target files")
    }
}
