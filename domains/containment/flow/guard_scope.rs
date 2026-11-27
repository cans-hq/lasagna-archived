use std::path::{Path, PathBuf};
use std::time::Instant;
use kernel_ir::idl::audit::{
    ActorIdentity, ArtifactRef, AuditCategory, AuditEvent, AuditOutcome, QuarantineEntry,
    QuarantineManifest, RepoContext, TelemetrySink,
};
use kernel_ir::idl::lifecycle::PhaseSpec;
use kernel_ir::idl::reports::{SweepArtifactRow, SweepReport, SweepViolationKind};
use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, UnitScopeSpec};
use plugin_abi::idl::hooks::{DemotionPlan, TransitionPlan};
use crate::core::quarantine::plan_sweep_targets;
use crate::core::scope_guard::{
    evaluate_hard_locks, evaluate_scope_and_write_rules, evaluate_scope_and_write_rules_units,
    is_live_unit_target, normalize_lexical, path_starts_with_os, validate_filename_template,
};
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
pub fn verify_l0_hard_locks(
    root: &Path,
    hard_locks: &[String],
    fence_begin: &str,
    fence_end: &str,
    ports: &ContainmentPorts<'_>,
) -> Result<Vec<Diagnostic>, ContainmentError> {
    let mut state = ports.worktree.dirty_state(root)?;
    if hard_locks.iter().any(|l| l == "AGENTS.md") {
        let agents = Path::new("AGENTS.md");
        if state.dirty.iter().any(|p| p == agents) {
            let head = ports.worktree.read_head_blob(root, agents);
            let work = ports.worktree.read_worktree_blob(root, agents);
            if let (Ok(head), Ok(work)) = (head, work) {
                if crate::core::scope_guard::fence_update_only(&head, &work, fence_begin, fence_end) {
                    state.dirty.retain(|p| p != agents);
                }
            }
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
    Ok(evaluate_scope_and_write_rules(&state.dirty, &state.added, scope, phase, legacy_paths).diagnostics)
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
    Ok(evaluate_scope_and_write_rules_units(&state.dirty, &state.added, scope, &expanded, legacy_paths).diagnostics)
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
pub fn sync_harness_files(
    updates: &[(PathBuf, String)],
    fence_begin: &str,
    fence_end: &str,
    ports: &ContainmentPorts<'_>,
) -> Result<(), ContainmentError> {
    Ok(ports.worktree.sync_harnesses_batch(updates, fence_begin, fence_end)?)
}
pub fn run_sweep_batch(
    root: &Path,
    lock_path: &Path,
    quarantine_dir: &Path,
    candidates: &[PathBuf],
    scope: &ExecutionScope,
    auto_purge_patterns: &[String],
    legacy_paths: &[PathBuf],
    hard_control_locks: &[String],
    units: &[UnitScopeSpec],
    ports: &ContainmentPorts<'_>,
) -> Result<QuarantineManifest, ContainmentError> {
    ports.worktree.acquire_lock(lock_path)?;
    let res = if candidates.is_empty() {
        ports.worktree.dirty_state(root).and_then(|state| {
            let t = plan_sweep_targets(&state.dirty, scope, auto_purge_patterns, legacy_paths, hard_control_locks, units)
                .quarantine_targets;
            ports.worktree.move_to_quarantine(root, &t, quarantine_dir, legacy_paths)
        })
    } else {
        ports.worktree.move_to_quarantine(root, candidates, quarantine_dir, legacy_paths)
    };
    let lock_res = ports.worktree.release_lock(lock_path);
    let manifest = res?;
    lock_res?;
    Ok(manifest)
}
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
pub fn run_sweep_report(
    root: &Path,
    lock_path: &Path,
    quarantine_dir: &Path,
    scope: &ExecutionScope,
    auto_purge_patterns: &[String],
    legacy_paths: &[PathBuf],
    hard_control_locks: &[String],
    units: &[UnitScopeSpec],
    restore_id: Option<&str>,
    trace_id: [u8; 16],
    ports: &ContainmentPorts<'_>,
    force: bool,
    reason: Option<&str>,
    telemetry: Option<&dyn TelemetrySink>,
) -> Result<SweepReport, ContainmentError> {
    let started = Instant::now();
    let base_sha = ports.worktree.head_sha(root)?;
    let manifest = match restore_id {
        Some(qid) => {
            ports.worktree.acquire_lock(lock_path)?;
            let res = ports
                .worktree
                .restore_from_quarantine(root, quarantine_dir, qid)
                .and_then(|manifest| {
                    if !force {
                        let clobbered: Vec<_> = manifest
                            .entries
                            .iter()
                            .filter(|entry| root.join(&entry.original_path).exists())
                            .map(|entry| entry.original_path.display().to_string())
                            .collect();
                        if !clobbered.is_empty() {
                            return Err(ContainmentFault::DirtyTreeRequiresForce);
                        }
                    }
                    Ok(manifest)
                });
            let lock_res = ports.worktree.release_lock(lock_path);
            let m = res?;
            lock_res?;
            m
        }
        None => run_sweep_batch(
            root, lock_path, quarantine_dir, &[], scope, auto_purge_patterns, legacy_paths,
            hard_control_locks, units, ports,
        )?,
    };
    let rows: Vec<SweepArtifactRow> = manifest.entries.iter().map(entry_to_row).collect();
    let total_bytes: u64 = manifest.entries.iter().map(|e| e.bytes).sum();
    let tamper_detected = rows.iter().any(|r| r.violation == SweepViolationKind::HardLockTamper);
    let exit_code = if tamper_detected { 6 } else { 0 };
    emit_sweep_audit(telemetry, trace_id, &base_sha, exit_code, force, reason, &manifest.entries);
    Ok(SweepReport {
        trace_id,
        elapsed_ms: started.elapsed().as_millis() as u64,
        scope: scope.clone(),
        non_destructive: true,
        base_sha,
        quarantine_id: manifest.quarantine_id,
        quarantine_dir: quarantine_dir.to_path_buf(),
        tamper_detected,
        total_artifacts: manifest.entries.len() as u32,
        total_bytes,
        rows,
        post_sweep_warning: None,
        exit_code,
        next_actions: Vec::new(),
    })
}
#[allow(clippy::too_many_arguments)]
fn emit_sweep_audit(
    telemetry: Option<&dyn TelemetrySink>,
    trace_id: [u8; 16],
    head_sha: &str,
    exit_code: u8,
    forced: bool,
    reason: Option<&str>,
    entries: &[QuarantineEntry],
) {
    let Some(sink) = telemetry else { return };
    let artifacts = entries
        .iter()
        .map(|e| ArtifactRef { path: e.original_path.clone(), pre_blake3: Some(e.pre_blake3), post_blake3: None })
        .collect();
    sink.record_audit(AuditEvent {
        event_id: [0u8; 16],
        timestamp_utc_ns: 0,
        trace_id,
        span_id: [0u8; 8],
        actor: ActorIdentity { key_fingerprint: None },
        repo_state: RepoContext { repo_id: String::new(), branch: String::new(), head_sha: head_sha.into(), worktree: String::new(), lock_hash: [0u8; 32] },
        category: AuditCategory::ContainmentViolation,
        outcome: if exit_code == 6 { AuditOutcome::Deny } else { AuditOutcome::Revert },
        exit_code,
        forced,
        reason: reason.map(String::from),
        target_domain: None,
        transition: None,
        supply_chain: None,
        artifacts,
    });
}
fn classify_entry_kind(reason: &str) -> SweepViolationKind {
    if reason.contains("HARD_LOCK_TAMPER") {
        SweepViolationKind::HardLockTamper
    } else if reason.contains("LEGACY_EXPANSION") {
        SweepViolationKind::LegacyExpansion
    } else if reason.contains("AUTO_PURGE") {
        SweepViolationKind::AutoPurgeStem
    } else {
        SweepViolationKind::OutOfScope
    }
}
fn entry_to_row(e: &QuarantineEntry) -> SweepArtifactRow {
    let hex: String = e.pre_blake3[..4].iter().map(|b| format!("{b:02x}")).collect();
    SweepArtifactRow {
        violation: classify_entry_kind(&e.reason),
        path: e.original_path.to_string_lossy().into_owned(),
        pre_blake3_short: hex,
        disposition: e.quarantined_path.to_string_lossy().into_owned(),
        count: 1,
    }
}
