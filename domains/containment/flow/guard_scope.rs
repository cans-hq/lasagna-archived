use std::path::{Path, PathBuf};
use kernel_ir::idl::lifecycle::PhaseSpec;
use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, UnitScopeSpec};
use plugin_abi::idl::hooks::{DemotionPlan, TransitionPlan};
use crate::core::scope_guard::{
    evaluate_hard_locks, evaluate_scope_and_write_rules, evaluate_scope_and_write_rules_units,
    is_live_unit_target, normalize_lexical, path_starts_with_os, repo_map_digest_matches,
    REPO_MAP_PATHS,
};
use crate::core::template_gate::validate_filename_template;
use crate::ports::git_containment::{ContainmentFault, SignerVerifyPort, WorktreePort};
#[derive(Debug, Clone)]
pub enum ContainmentError {
    NotImplemented,
    HardLockTamper(PathBuf),
    ScopeViolation(PathBuf),
    InvalidFilenameTemplate(String),
    LiveSourceOutputTarget(PathBuf),
    DirtyTreeRequiresForce,
    GateBlocked(Vec<Diagnostic>),
    PromoteGateBlocked { plan: Box<TransitionPlan>, blockers: Vec<Diagnostic>, exit_code: u8 },
    PromoteSignatureDenied { plan: Box<TransitionPlan>, reason: String },
    DemoteGateBlocked { plan: Box<DemotionPlan>, blockers: Vec<Diagnostic>, exit_code: u8 },
    DemoteSignatureDenied { plan: Box<DemotionPlan>, reason: String },
    SignatureRequired(String),
    SignatureInvalid(String),
    GitFault(String),
    LockBusy,
}
impl From<ContainmentFault> for ContainmentError {
    fn from(err: ContainmentFault) -> Self {
        match err {
            ContainmentFault::NotImplemented => Self::NotImplemented,
            ContainmentFault::HardLockTamper(p) => Self::HardLockTamper(p),
            ContainmentFault::ScopeViolation(p) => Self::ScopeViolation(p),
            ContainmentFault::DirtyTreeRequiresForce => Self::DirtyTreeRequiresForce,
            ContainmentFault::GateBlocked(d) => Self::GateBlocked(d),
            ContainmentFault::SignatureRequired(reason) => Self::SignatureRequired(reason),
            ContainmentFault::SignatureInvalid(s) => Self::SignatureInvalid(s),
            ContainmentFault::GitFault(s) => Self::GitFault(s),
            ContainmentFault::LockBusy => Self::LockBusy,
        }
    }
}
pub struct ContainmentPorts<'a> {
    pub(crate) worktree: &'a dyn WorktreePort,
    pub(crate) signer: &'a dyn SignerVerifyPort,
}
impl<'a> ContainmentPorts<'a> {
    pub fn new(worktree: &'a dyn WorktreePort, signer: &'a dyn SignerVerifyPort) -> Self {
        Self { worktree, signer }
    }
}
fn expand_unit_specs(units: &[UnitScopeSpec]) -> Vec<UnitScopeSpec> {
    units
        .iter()
        .map(|u| {
            let mut spec = u.clone();
            let root_s = u.root_dir.to_string_lossy();
            let short_unit = u.root_dir.file_name().and_then(|s| s.to_str()).unwrap_or(&u.unit.0);
            for wr in &mut spec.phase.write_rules {
                wr.target = wr.target.replace("{unit_root}", &root_s).replace("{unit}", short_unit);
            }
            spec
        })
        .collect()
}
fn repo_relative_lexical(target: &Path, root: &Path) -> PathBuf {
    let norm_target = normalize_lexical(target);
    let norm_root = normalize_lexical(root);
    norm_target.strip_prefix(&norm_root).map(PathBuf::from).unwrap_or(norm_target)
}
pub fn check_out_of_scope_output(
    root: &Path,
    target: &Path,
    output_dir: &Path,
    hard_locks: &[String],
    live_unit_files: &[PathBuf],
    filename_template: &str,
    allow_out_of_scope: bool,
) -> Result<(), ContainmentError> {
    validate_filename_template(filename_template)
        .map_err(ContainmentError::InvalidFilenameTemplate)?;
    let rel_target = repo_relative_lexical(target, root);
    let rel_out = repo_relative_lexical(output_dir, root);
    let guarded_roots: Vec<PathBuf> =
        live_unit_files.iter().map(|f| repo_relative_lexical(f, root)).collect();
    if is_live_unit_target(&rel_target, &guarded_roots) {
        return Err(ContainmentError::LiveSourceOutputTarget(rel_target));
    }
    if hard_locks.iter().any(|l| {
        let prefix = normalize_lexical(Path::new(l.trim_end_matches("/**")));
        path_starts_with_os(&rel_target, &prefix)
    }) && !path_starts_with_os(&rel_target, &rel_out)
    {
        return Err(ContainmentError::HardLockTamper(rel_target));
    }
    if path_starts_with_os(&rel_target, &rel_out) || allow_out_of_scope {
        return Ok(());
    }
    Err(ContainmentError::ScopeViolation(rel_target))
}
/// Repo-map paths whose working-tree bytes match the kernel BLAKE3 stamp.
/// Only these paths are exempt from L6 scope/sweep treatment; a dirty repo
/// map that does not match is a hand edit and trips `REPO_MAP_TAMPER`.
/// Any read failure fails closed to "not exempt".
pub fn exempt_repo_maps(
    root: &Path,
    ports: &ContainmentPorts<'_>,
) -> Vec<PathBuf> {
    let Ok(Some(stamp)) = ports.worktree.repo_map_stamp(root) else {
        return Vec::new();
    };
    REPO_MAP_PATHS
        .iter()
        .filter_map(|rel| {
            let path = PathBuf::from(rel);
            match ports.worktree.read_worktree_blob(root, &path) {
                Ok(bytes) if repo_map_digest_matches(&bytes, &stamp) => Some(path),
                _ => None,
            }
        })
        .collect()
}
/// A dirty sync target is a kernel harness write, not tamper, when its
/// HEAD↔worktree diff lives strictly inside the sync fence. A repo with no
/// `HEAD` commit yet (fresh `lasagna init`, nothing committed) has no HEAD
/// blob to diff against: a target carrying a valid fence pair is then a
/// kernel-written fresh file, not `HARD_LOCK_TAMPER`. Any read failure
/// other than the unborn-HEAD case still fails closed.
fn target_is_fence_only_update(
    ports: &ContainmentPorts<'_>,
    root: &Path,
    dirty: &[PathBuf],
    target: &Path,
    fence_begin: &str,
    fence_end: &str,
) -> bool {
    if !dirty.iter().any(|p| normalize_lexical(p) == *target) {
        return false;
    }
    let Ok(work) = ports.worktree.read_worktree_blob(root, target) else {
        return false;
    };
    match ports.worktree.read_head_blob(root, target) {
        Ok(head) => {
            crate::core::scope_guard::fence_update_only(&head, &work, fence_begin, fence_end)
        }
        Err(_) => {
            // Unborn HEAD: with no commit there is no tamper baseline — a
            // fence pair proves the kernel wrote this file. Repos WITH a
            // HEAD commit but no such blob in it still fail closed below.
            match ports.worktree.head_sha(root) {
                Err(_) => crate::core::scope_guard::fence_fresh_target(
                    &work,
                    fence_begin,
                    fence_end,
                ),
                Ok(_) => false,
            }
        }
    }
}
pub fn verify_l0_hard_locks(
    root: &Path,
    hard_locks: &[String],
    sync_targets: &[PathBuf],
    fence_begin: &str,
    fence_end: &str,
    ports: &ContainmentPorts<'_>,
) -> Result<Vec<Diagnostic>, ContainmentError> {
    let mut state = ports.worktree.dirty_state(root)?;
    // Every configured `containment.sync.targets` file gets the fenced-only
    // tolerance: a dirty sync target whose HEAD↔worktree diff lives strictly
    // inside the sync fence is a kernel harness write, not tamper. The
    // target list comes from config — no hardcoded `AGENTS.md` special case.
    for target in sync_targets {
        let target = normalize_lexical(target);
        if target_is_fence_only_update(ports, root, &state.dirty, &target, fence_begin, fence_end) {
            state.dirty.retain(|p| normalize_lexical(p) != target);
        }
    }
    Ok(evaluate_hard_locks(&state.dirty, hard_locks))
}
pub fn verify_l6_scope_and_locks(
    root: &Path,
    scope: &ExecutionScope,
    phase: &PhaseSpec,
    legacy_paths: &[PathBuf],
    ports: &ContainmentPorts<'_>,
) -> Result<Vec<Diagnostic>, ContainmentError> {
    let state = ports.worktree.dirty_state(root)?;
    let exempt = exempt_repo_maps(root, ports);
    Ok(evaluate_scope_and_write_rules(&state.dirty, &state.added, scope, phase, legacy_paths, &exempt).diagnostics)
}
pub fn verify_l6_scope_and_locks_batch(
    root: &Path,
    scope: &ExecutionScope,
    units: &[UnitScopeSpec],
    legacy_paths: &[PathBuf],
    ports: &ContainmentPorts<'_>,
) -> Result<Vec<Diagnostic>, ContainmentError> {
    let state = ports.worktree.dirty_state(root)?;
    let expanded = expand_unit_specs(units);
    let exempt = exempt_repo_maps(root, ports);
    Ok(evaluate_scope_and_write_rules_units(&state.dirty, &state.added, scope, &expanded, legacy_paths, &exempt).diagnostics)
}
pub fn read_dirty_paths(
    root: &Path,
    ports: &ContainmentPorts<'_>,
) -> Result<Vec<String>, ContainmentError> {
    let state = ports.worktree.dirty_state(root)?;
    Ok(state.dirty.into_iter().map(|p| p.to_string_lossy().into_owned()).collect())
}
pub fn read_head_sha(root: &Path, ports: &ContainmentPorts<'_>) -> Result<String, ContainmentError> {
    Ok(ports.worktree.head_sha(root)?)
}
/// Sweep execution lives in `flow::sweep`; re-exported here so existing
/// `flow::guard_scope::run_sweep_*` call sites keep working.
pub use super::sweep::{run_sweep_batch, run_sweep_report};
