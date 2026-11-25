use std::path::{Path, PathBuf};

pub trait HarnessTargetPort: Send + Sync {
    fn probe_existing_targets(&self, root: &Path, candidates: &[PathBuf]) -> Vec<PathBuf>;
}
