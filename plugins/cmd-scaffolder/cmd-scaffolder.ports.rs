use std::path::{Path, PathBuf};

pub trait ScaffoldIoPort: Send + Sync {
    /// Acquire the 2PC OS lock (`.lasagna/.lock`, create-new semantics).
    fn acquire_lock(&self, root: &Path) -> Result<(), String>;
    /// Stage writes under `.lasagna/tmp/init/` (validated), back up existing
    /// targets, then atomically rename them into place; roll back and purge
    /// the staging dir on any fault (ARCH §8.7.6).
    fn stage_and_commit(&self, root: &Path, writes: &[(PathBuf, String)]) -> Result<(), String>;
    /// Release the 2PC OS lock.
    fn release_lock(&self, root: &Path);
    /// Bounded read of a worktree UTF-8 file (consumer manifests for pin
    /// splices).
    fn read_text(&self, path: &Path) -> Result<String, String>;
    /// Bounded line count over unit sources (inspection mass for `init`;
    /// `Err` when the walk is unavailable — the snapshot file mass is the
    /// fallback).
    fn measure_repo_loc(&self, root: &Path) -> Result<u64, String>;
}
