use std::path::{Path, PathBuf};

use kernel_ir::idl::telemetry::{ExecutionScope, QuarantineManifest};

use crate::core::scope_guard::ContainmentError;
use crate::ports::git_containment::WorktreePort;

pub fn check_out_of_scope_output(
    target: &Path,
    output_dir: &Path,
    allow_out_of_scope: bool,
) -> Result<(), ContainmentError> {
    if allow_out_of_scope || target.starts_with(output_dir) || target.starts_with(".lasagna") {
        return Ok(());
    }
    Err(ContainmentError::ScopeViolation(target.to_path_buf()))
}

pub fn run_sweep_batch(
    root: &Path,
    quarantine_dir: &Path,
    candidates: &[PathBuf],
    _scope: &ExecutionScope,
    worktree: &dyn WorktreePort,
) -> Result<QuarantineManifest, ContainmentError> {
    let lock = root.join(".lasagna/.lock");
    worktree.acquire_lock(&lock)?;
    let result = worktree.move_to_quarantine(root, candidates, quarantine_dir);
    let _ = worktree.release_lock(&lock);
    result
}
