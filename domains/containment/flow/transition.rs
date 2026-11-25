use std::path::{Path, PathBuf};

use kernel_ir::idl::lifecycle::{ApprovalPolicy, PhaseId};
use kernel_ir::idl::module_ir::DomainGraph;
use kernel_ir::idl::telemetry::{
    ActorIdentity, ArtifactRef, AuditCategory, AuditEvent, AuditOutcome, RepoContext,
    TelemetrySink, TransitionAuditDetail, TransitionKind,
};
use kernel_ir::idl::workspace::{UnitId, UnitState, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{
    DemoteMode, DemoteOpts, DemotionPlan, LifecyclePlugin, PromoteOpts, RepoMapSummary,
    RepoMapUnitEntry, SyncPlugin, TransitionEvent, TransitionPlan,
};

use crate::core::quarantine::required_demote_approval;
use crate::flow::guard_scope::{ContainmentError, ContainmentPorts};
use crate::ports::git_containment::WorktreePort;

#[derive(Debug, Clone)]
pub struct PromoteOutcome {
    pub plan: TransitionPlan,
    pub signer: Option<String>,
}

fn verify_sig_or_deny(
    root: &Path,
    sign_requested: bool,
    sig_path: Option<&Path>,
    unit_id: &str,
    snap: &WorkspaceSnapshot,
    ports: &ContainmentPorts<'_>,
) -> Result<String, String> {
    if !sign_requested && sig_path.is_none() {
        return Err("missing --sign or --sig".into());
    }
    let signers = root.join(&snap.config.telemetry.allowed_signers);
    ports
        .signer
        .verify_signature(&signers, sig_path, unit_id.as_bytes())
        .map_err(|e| format!("{e:?}"))
}

#[allow(clippy::too_many_arguments)]
pub fn execute_promote(
    root: &Path,
    lock_path: &Path,
    unit: &UnitState,
    target: &PhaseId,
    opts: &PromoteOpts,
    sign_requested: bool,
    sig_path: Option<&Path>,
    lifecycle: &dyn LifecyclePlugin,
    graph: &DomainGraph,
    snap: &WorkspaceSnapshot,
    ports: &ContainmentPorts<'_>,
    telemetry: Option<&dyn TelemetrySink>,
    sync: Option<&dyn SyncPlugin>,
) -> Result<PromoteOutcome, ContainmentError> {
    let plan = lifecycle
        .plan_promote(unit, target, opts, graph, snap)
        .map_err(|b| ContainmentError::PromoteGateBlocked {
            plan: Box::new(b.plan),
            blockers: b.blockers,
            exit_code: b.exit_code,
        })?;
    let mut signer = None;
    if plan.requires_signature && !opts.dry_run {
        let principal = verify_sig_or_deny(root, sign_requested, sig_path, &unit.manifest.id.0, snap, ports)
            .map_err(|reason| ContainmentError::PromoteSignatureDenied {
                plan: Box::new(plan.clone()),
                reason,
            })?;
        signer = Some(principal);
    }
    if !opts.dry_run {
        commit_promote(root, lock_path, unit, target, &plan, lifecycle, snap, ports, telemetry, sync)?;
    }
    Ok(PromoteOutcome { plan, signer })
}

#[allow(clippy::too_many_arguments)]
pub fn execute_promote_wave(
    root: &Path,
    lock_path: &Path,
    target: &PhaseId,
    opts: &PromoteOpts,
    sign_requested: bool,
    sig_path: Option<&Path>,
    lifecycle: &dyn LifecyclePlugin,
    graph: &DomainGraph,
    snap: &WorkspaceSnapshot,
    ports: &ContainmentPorts<'_>,
    telemetry: Option<&dyn TelemetrySink>,
    sync: Option<&dyn SyncPlugin>,
) -> Result<Vec<PromoteOutcome>, ContainmentError> {
    let mut planned = Vec::new();
    let mut outcomes = Vec::new();
    for unit in snap.units.values() {
        if &unit.manifest.phase == target { continue; }
        let plan = lifecycle.plan_promote(unit, target, opts, graph, snap).map_err(|b| ContainmentError::PromoteGateBlocked {
            plan: Box::new(b.plan), blockers: b.blockers, exit_code: b.exit_code,
        })?;
        let signer = if plan.requires_signature && !opts.dry_run {
            Some(verify_sig_or_deny(root, sign_requested, sig_path, &unit.manifest.id.0, snap, ports)
                .map_err(|reason| ContainmentError::PromoteSignatureDenied { plan: Box::new(plan.clone()), reason })?)
        } else { None };
        outcomes.push(PromoteOutcome { plan: plan.clone(), signer });
        planned.push((unit, plan));
    }
    if !opts.dry_run && !planned.is_empty() {
        commit_promote_wave(root, lock_path, target, &planned, lifecycle, snap, ports, telemetry, sync)?;
    }
    Ok(outcomes)
}

#[allow(clippy::too_many_arguments)]
fn commit_promote_wave(
    root: &Path, lock_path: &Path, target: &PhaseId, planned: &[(&UnitState, TransitionPlan)],
    lifecycle: &dyn LifecyclePlugin, snap: &WorkspaceSnapshot, ports: &ContainmentPorts<'_>,
    telemetry: Option<&dyn TelemetrySink>, sync: Option<&dyn SyncPlugin>,
) -> Result<(), ContainmentError> {
    ports.worktree.acquire_lock(lock_path)?;
    let sha = ports.worktree.head_sha(root).inspect_err(|_| { let _ = ports.worktree.release_lock(lock_path); })?;
    let updates: Vec<_> = planned.iter().flat_map(|(u, _)| lifecycle.build_transition_manifests(u, target, &sha, &[], false, snap)).collect();
    ports.signer.write_manifests_batch(&updates).inspect_err(|_| { let _ = ports.worktree.release_lock(lock_path); })?;
    if let Some(sp) = sync {
        if let Err(e) = sync_repo_harnesses(root, snap, None, sp, ports.worktree) {
            let _ = ports.worktree.release_lock(lock_path);
            return Err(e);
        }
    }
    let _ = ports.worktree.release_lock(lock_path);
    for (unit, plan) in planned {
        emit_transition_audit(telemetry, TransitionKind::Promote, unit, &plan.from_phase, &plan.to_phase, Vec::new(), None, None, None, false, None);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn commit_promote(
    root: &Path,
    lock_path: &Path,
    unit: &UnitState,
    target: &PhaseId,
    plan: &TransitionPlan,
    lifecycle: &dyn LifecyclePlugin,
    snap: &WorkspaceSnapshot,
    ports: &ContainmentPorts<'_>,
    telemetry: Option<&dyn TelemetrySink>,
    sync: Option<&dyn SyncPlugin>,
) -> Result<(), ContainmentError> {
    ports.worktree.acquire_lock(lock_path)?;
    let sha = ports.worktree.head_sha(root).inspect_err(|_| { let _ = ports.worktree.release_lock(lock_path); })?;
    let updates = lifecycle.build_transition_manifests(unit, target, &sha, &[], false, snap);
    ports.signer.write_manifests_batch(&updates).inspect_err(|_| { let _ = ports.worktree.release_lock(lock_path); })?;
    if let Err(err) = finish_promote_post_write(root, snap, unit, target, plan, &sha, lifecycle, ports.worktree, sync) {
        let rollback: Vec<_> = updates.iter().filter_map(|(p, _)| snap.units.values().find(|u| u.root_dir.join("manifest.yaml") == *p).map(|u| (p.clone(), u.manifest.clone()))).collect();
        let _ = ports.signer.write_manifests_batch(&rollback);
        let _ = ports.worktree.release_lock(lock_path);
        return Err(err);
    }
    let _ = ports.worktree.release_lock(lock_path);
    emit_transition_audit(telemetry, TransitionKind::Promote, unit, &plan.from_phase, &plan.to_phase, Vec::new(), None, None, None, false, None);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn finish_promote_post_write(
    root: &Path,
    snap: &WorkspaceSnapshot,
    unit: &UnitState,
    target: &PhaseId,
    plan: &TransitionPlan,
    sha: &str,
    lifecycle: &dyn LifecyclePlugin,
    worktree: &dyn WorktreePort,
    sync: Option<&dyn SyncPlugin>,
) -> Result<(), ContainmentError> {
    if let Some(sp) = sync {
        sync_repo_harnesses(root, snap, Some((&unit.manifest.id, target)), sp, worktree)?;
    }
    lifecycle
        .on_transitioned(TransitionEvent {
            unit: plan.unit.clone(),
            from_phase: plan.from_phase.clone(),
            to_phase: plan.to_phase.clone(),
            anchor_sha: sha.into(),
        })
        .map_err(|e| ContainmentError::GitFault(e.message))
}

#[allow(clippy::too_many_arguments)]
pub fn execute_demote(
    root: &Path,
    lock_path: &Path,
    unit: &UnitState,
    target: &PhaseId,
    opts: &DemoteOpts,
    current_approval: ApprovalPolicy,
    target_approval: ApprovalPolicy,
    sign_requested: bool,
    sig_path: Option<&Path>,
    lifecycle: &dyn LifecyclePlugin,
    graph: &DomainGraph,
    snap: &WorkspaceSnapshot,
    ports: &ContainmentPorts<'_>,
    telemetry: Option<&dyn TelemetrySink>,
    sync: Option<&dyn SyncPlugin>,
) -> Result<DemotionPlan, ContainmentError> {
    let plan = lifecycle
        .plan_demote(unit, target, opts, graph, snap)
        .map_err(|b| ContainmentError::DemoteGateBlocked {
            plan: Box::new(b.plan),
            blockers: b.blockers,
            exit_code: b.exit_code,
        })?;
    let needs_sig = plan.requires_signature
        || required_demote_approval(current_approval, target_approval) == ApprovalPolicy::Signed;
    let signer = if needs_sig {
        Some(verify_sig_or_deny(root, sign_requested, sig_path, &unit.manifest.id.0, snap, ports)
            .map_err(|reason| ContainmentError::DemoteSignatureDenied {
                plan: Box::new(plan.clone()),
                reason,
            })?)
    } else {
        None
    };
    ports.worktree.acquire_lock(lock_path)?;
    let (kind, pre_hash, cascade) = match run_demote_locked(root, lock_path, unit, target, opts, &plan, lifecycle, snap, ports, sync) {
        Ok(res) => res,
        Err(e) => {
            let _ = ports.worktree.release_lock(lock_path);
            return Err(e);
        }
    };
    let _ = ports.worktree.release_lock(lock_path);
    emit_transition_audit(
        telemetry, kind, unit, &plan.from_phase, &plan.to_phase, plan.cascaded_domains.clone(),
        plan.restore_anchor_sha.clone(), pre_hash, Some(opts.reason.clone()), opts.forced, signer,
    );
    Ok(plan)
}

#[allow(clippy::too_many_arguments)]
fn run_demote_locked(
    root: &Path,
    lock_path: &Path,
    unit: &UnitState,
    target: &PhaseId,
    opts: &DemoteOpts,
    plan: &DemotionPlan,
    lifecycle: &dyn LifecyclePlugin,
    snap: &WorkspaceSnapshot,
    ports: &ContainmentPorts<'_>,
    sync: Option<&dyn SyncPlugin>,
) -> Result<(TransitionKind, Option<[u8; 32]>, bool), ContainmentError> {
    let (kind, pre_hash, cascade) = match opts.mode {
        DemoteMode::Restore => {
            let hash = execute_restore_checkout(root, unit, opts, plan, ports.worktree, lock_path)?;
            (TransitionKind::DemoteRestore, hash, false)
        }
        DemoteMode::Soft { cascade } => (TransitionKind::DemoteSoft, None, cascade),
    };
    let sha = ports.worktree.head_sha(root)?;
    let updates = lifecycle.build_transition_manifests(unit, target, &sha, &plan.cascaded_domains, cascade, snap);
    ports.signer.write_manifests_batch(&updates)?;
    if let Some(sp) = sync {
        sync_repo_harnesses(root, snap, Some((&unit.manifest.id, target)), sp, ports.worktree)?;
    }
    lifecycle.on_transitioned(TransitionEvent {
        unit: plan.unit.clone(),
        from_phase: plan.from_phase.clone(),
        to_phase: plan.to_phase.clone(),
        anchor_sha: sha,
    })
    .map_err(|e| ContainmentError::GitFault(e.message))?;
    Ok((kind, pre_hash, cascade))
}

fn sync_repo_harnesses(
    root: &Path,
    snap: &WorkspaceSnapshot,
    override_unit: Option<(&kernel_ir::idl::workspace::DomainId, &PhaseId)>,
    sync: &dyn SyncPlugin,
    worktree: &dyn WorktreePort,
) -> Result<(), ContainmentError> {
    let entries = snap
        .units
        .values()
        .map(|u| {
            let phase = match override_unit {
                Some((id, next)) if id == &u.manifest.id => next.clone(),
                _ => u.manifest.phase.clone(),
            };
            RepoMapUnitEntry {
                unit: UnitId(u.manifest.id.0.clone()),
                phase,
                depends_on: u.manifest.depends_on.iter().map(|d| d.contract_id.clone()).collect(),
            }
        })
        .collect();
    let body = sync.render_fence(&RepoMapSummary { units: entries, config: snap.config.clone() });
    let updates: Vec<(PathBuf, String)> = sync.target_files(root).into_iter().map(|p| (p, body.clone())).collect();
    Ok(worktree.sync_harnesses_batch(&updates)?)
}

fn execute_restore_checkout(
    root: &Path,
    unit: &UnitState,
    opts: &DemoteOpts,
    plan: &DemotionPlan,
    worktree: &dyn WorktreePort,
    lock: &Path,
) -> Result<Option<[u8; 32]>, ContainmentError> {
    if !opts.forced && !worktree.is_clean(root)? {
        worktree.release_lock(lock)?;
        return Err(ContainmentError::DirtyTreeRequiresForce);
    }
    let Some(sha) = &plan.restore_anchor_sha else {
        return Ok(None);
    };
    let hash = worktree.hash_diff(root, sha)?;
    worktree.checkout_restore(root, sha, &unit.root_dir)?;
    Ok(Some(hash))
}

#[allow(clippy::too_many_arguments)]
fn emit_transition_audit(
    telemetry: Option<&dyn TelemetrySink>,
    kind: TransitionKind,
    unit: &UnitState,
    from_phase: &PhaseId,
    to_phase: &PhaseId,
    cascaded_domains: Vec<kernel_ir::idl::workspace::DomainId>,
    restored_from_sha: Option<String>,
    pre_restore_diff_hash: Option<[u8; 32]>,
    reason: Option<String>,
    forced: bool,
    signer: Option<String>,
) {
    let Some(sink) = telemetry else { return };
    let artifacts = pre_restore_diff_hash
        .map(|h| vec![ArtifactRef { path: unit.root_dir.clone(), pre_blake3: Some(h), post_blake3: None }])
        .unwrap_or_default();
    sink.record_audit(AuditEvent {
        event_id: [0u8; 16],
        timestamp_utc_ns: 0,
        trace_id: [0u8; 16],
        span_id: [0u8; 8],
        actor: ActorIdentity { key_fingerprint: signer },
        repo_state: RepoContext { repo_id: String::new(), branch: String::new(), head_sha: String::new(), worktree: String::new(), lock_hash: [0u8; 32] },
        category: AuditCategory::LifecycleTransition(kind),
        outcome: AuditOutcome::Allow,
        exit_code: 0,
        forced,
        reason,
        target_domain: Some(unit.manifest.id.clone()),
        transition: Some(TransitionAuditDetail {
            from_phase: from_phase.clone(),
            to_phase: to_phase.clone(),
            cascaded_domains,
            quarantined_paths: Vec::new(),
            restored_from_sha,
            pre_restore_diff_hash,
        }),
        supply_chain: None,
        artifacts,
    });
}
