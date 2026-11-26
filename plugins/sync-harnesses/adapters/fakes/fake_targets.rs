use std::path::{Path, PathBuf};

use crate::ports::HarnessTargetPort;

/// Test-only target oracle: reports every candidate as existing.
/// Bound to `*.unit.*` / `*.prop.*` tests only — production flows inject
/// `FsHarnessTargetAdapter`.
#[derive(Debug, Default)]
pub struct FakeHarnessTargetAdapter;

impl HarnessTargetPort for FakeHarnessTargetAdapter {
    fn probe_existing_targets(&self, _root: &Path, candidates: &[PathBuf]) -> Vec<PathBuf> {
        candidates.to_vec()
    }
}
