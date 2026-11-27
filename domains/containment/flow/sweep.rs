use std::path::{Path, PathBuf};
use std::time::Instant;

use kernel_ir::idl::audit::{
    ActorIdentity, ArtifactRef, AuditCategory, AuditEvent, AuditOutcome, QuarantineEntry,
    QuarantineManifest, RepoContext, TelemetrySink,
};
use kernel_ir::idl::reports::{SweepArtifactRow, SweepReport, SweepViolationKind};
use kernel_ir::idl::telemetry::{ExecutionScope, UnitScopeSpec};

use crate::core::quarantine::plan_sweep_targets;
use crate::flow::guard_scope::{exempt_repo_maps, ContainmentError, ContainmentPorts};
use crate::ports::git_containment::ContainmentFault;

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
            let exempt = exempt_repo_maps(root, ports);
            let t = plan_sweep_targets(&state.dirty, scope, auto_purge_patterns, legacy_paths, hard_control_locks, units, &exempt)
                .quarantine_targets;
            ports.worktree.move_to_quarantine(root, &t, quarantine_dir, legacy_paths, auto_purge_patterns, hard_control_locks)
        })
    } else {
        ports.worktree.move_to_quarantine(root, candidates, quarantine_dir, legacy_paths, auto_purge_patterns, hard_control_locks)
    };
    let lock_res = ports.worktree.release_lock(lock_path);
    let manifest = res?;
    lock_res?;
    Ok(manifest)
}
/// Restore a quarantined batch under the lock, refusing when the restore
/// would clobber live files unless `force` is set.
fn restore_quarantine(
    root: &Path,
    lock_path: &Path,
    quarantine_dir: &Path,
    qid: &str,
    force: bool,
    ports: &ContainmentPorts<'_>,
) -> Result<QuarantineManifest, ContainmentError> {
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
    Ok(m)
}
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
        Some(qid) => restore_quarantine(root, lock_path, quarantine_dir, qid, force, ports)?,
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
