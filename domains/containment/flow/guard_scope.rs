use std::path::{Path, PathBuf};

use kernel_ir::idl::lifecycle::PhaseSpec;
use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, QuarantineManifest, UnitScopeSpec};

use crate::core::quarantine::plan_sweep_targets;
use crate::core::scope_guard::{
    evaluate_hard_locks, evaluate_scope_and_write_rules, evaluate_scope_and_write_rules_units,
    normalize_lexical, path_starts_with_os, ContainmentError,
};
use crate::ports::git_containment::WorktreePort;
use kernel_ir::idl::telemetry::SweepReport;

pub fn check_out_of_scope_output(
    target: &Path,
    output_dir: &Path,
    hard_locks: &[String],
    allow_out_of_scope: bool,
) -> Result<(), ContainmentError> {
    let norm_target = normalize_lexical(target);
    let norm_out = normalize_lexical(output_dir);
    let reports_root = Path::new(".lasagna/reports");
    if hard_locks.iter().any(|l| {
        let prefix = normalize_lexical(Path::new(l.trim_end_matches("/**")));
        path_starts_with_os(&norm_target, &prefix)
    }) && !path_starts_with_os(&norm_target, reports_root)
    {
        return Err(ContainmentError::HardLockTamper(norm_target));
    }
    if path_starts_with_os(&norm_target, &norm_out) || path_starts_with_os(&norm_target, reports_root) {
        return Ok(());
    }
    if allow_out_of_scope {
        return Ok(());
    }
    Err(ContainmentError::ScopeViolation(norm_target))
}

pub fn verify_l0_hard_locks(
    root: &Path,
    hard_locks: &[String],
    worktree: &dyn WorktreePort,
) -> Result<Vec<Diagnostic>, ContainmentError> {
    let dirty = worktree.dirty_files(root)?;
    Ok(evaluate_hard_locks(&dirty, hard_locks))
}

pub fn verify_l6_scope_and_locks(
    root: &Path,
    scope: &ExecutionScope,
    phase: &PhaseSpec,
    legacy_paths: &[PathBuf],
    worktree: &dyn WorktreePort,
) -> Result<Vec<Diagnostic>, ContainmentError> {
    let dirty = worktree.dirty_files(root)?;
    Ok(evaluate_scope_and_write_rules(&dirty, scope, phase, legacy_paths).diagnostics)
}

pub fn verify_l6_scope_and_locks_batch(
    root: &Path,
    scope: &ExecutionScope,
    units: &[UnitScopeSpec],
    legacy_paths: &[PathBuf],
    worktree: &dyn WorktreePort,
) -> Result<Vec<Diagnostic>, ContainmentError> {
    let dirty = worktree.dirty_files(root)?;
    Ok(evaluate_scope_and_write_rules_units(&dirty, scope, units, legacy_paths).diagnostics)
}

pub fn run_sweep_batch(
    root: &Path,
    quarantine_dir: &Path,
    candidates: &[PathBuf],
    scope: &ExecutionScope,
    auto_purge_patterns: &[String],
    worktree: &dyn WorktreePort,
) -> Result<QuarantineManifest, ContainmentError> {
    let lock = root.join(".lasagna/.lock");
    worktree.acquire_lock(&lock)?;
    let targets = if candidates.is_empty() {
        let dirty = worktree.dirty_files(root)?;
        plan_sweep_targets(&dirty, scope, auto_purge_patterns).quarantine_targets
    } else {
        candidates.to_vec()
    };
    let result = worktree.move_to_quarantine(root, &targets, quarantine_dir);
    worktree.release_lock(&lock)?;
    result
}

pub fn run_sweep_report(
    root: &Path,
    quarantine_dir: &Path,
    scope: &ExecutionScope,
    auto_purge_patterns: &[String],
    restore_id: Option<&str>,
    worktree: &dyn WorktreePort,
) -> Result<SweepReport, ContainmentError> {
    let base_sha = worktree.head_sha(root)?;
    let manifest = match restore_id {
        Some(qid) => {
            let lock = root.join(".lasagna/.lock");
            worktree.acquire_lock(&lock)?;
            let res = worktree.restore_from_quarantine(root, quarantine_dir, qid);
            worktree.release_lock(&lock)?;
            res?
        }
        None => run_sweep_batch(root, quarantine_dir, &[], scope, auto_purge_patterns, worktree)?,
    };
    Ok(SweepReport {
        scope: scope.clone(),
        base_sha,
        quarantine_id: manifest.quarantine_id,
        quarantine_dir: quarantine_dir.to_path_buf(),
        tamper_detected: false,
        total_artifacts: manifest.entries.len() as u32,
        total_bytes: 0,
        rows: Vec::new(),
        post_sweep_warning: None,
        exit_code: 0,
        next_actions: Vec::new(),
    })
}
