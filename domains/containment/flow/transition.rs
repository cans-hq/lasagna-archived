use std::path::{Path, PathBuf};

use kernel_ir::idl::lifecycle::{ApprovalPolicy, PhaseId};
use kernel_ir::idl::module_ir::DomainGraph;
use kernel_ir::idl::telemetry::{
    ActorIdentity, AuditCategory, AuditEvent, AuditOutcome, RepoContext, TelemetrySink,
    TransitionAuditDetail, TransitionKind,
};
use kernel_ir::idl::workspace::{DomainManifest, UnitId, UnitState, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{
    DemoteMode, DemoteOpts, DemotionPlan, LifecyclePlugin, PromoteOpts, TransitionEvent,
    RepoMapSummary, RepoMapUnitEntry, SyncPlugin,
    TransitionPlan,
};

use crate::core::quarantine::required_demote_approval;
use crate::core::scope_guard::ContainmentError;
use crate::ports::git_containment::{SignerVerifyPort, WorktreePort};

pub fn execute_promote(
    root: &Path,
    unit: &UnitState,
    target: &PhaseId,
    opts: &PromoteOpts,
    sign_requested: bool,
    sig_path: Option<&Path>,
    lifecycle: &dyn LifecyclePlugin,
    graph: &DomainGraph,
    snap: &WorkspaceSnapshot,
    worktree: &dyn WorktreePort,
    signer: &dyn SignerVerifyPort,
    telemetry: Option<&dyn TelemetrySink>,
    sync: Option<&dyn SyncPlugin>,
) -> Result<TransitionPlan, ContainmentError> {
    let plan = lifecycle
        .plan_promote(unit, target, opts, graph, snap)
        .map_err(ContainmentError::GateBlocked)?;
    if plan.requires_signature && !opts.dry_run {
        if !sign_requested && sig_path.is_none() {
            return Err(ContainmentError::SignatureRequired);
        }
        let signers = root.join(&snap.config.telemetry.allowed_signers);
        signer.verify_signature(&signers, sig_path, unit.manifest.id.0.as_bytes())?;
    }
    if !opts.dry_run {
        let lock = root.join(".lasagna/.lock");
        worktree.acquire_lock(&lock)?;
        let mut updated = unit.manifest.clone();
        let sha = worktree.head_sha(root)?;
        updated.phase_anchors.insert(unit.manifest.phase.clone(), sha.clone());
        updated.phase = target.clone();
        signer.write_manifest_atomic(&unit.root_dir.join("manifest.yaml"), &updated)?;
        worktree.release_lock(&lock)?;
        if let Some(sp) = sync {
            sync_repo_harnesses(root, snap, Some((&unit.manifest.id, target)), sp, worktree)?;
        }
        lifecycle.on_transitioned(TransitionEvent {
            unit: plan.unit.clone(),
            from_phase: plan.from_phase.clone(),
            to_phase: plan.to_phase.clone(),
            anchor_sha: sha.clone(),
        })
        .map_err(|e| ContainmentError::GitFault(e.message))?;
        emit_transition_audit(
            telemetry,
            TransitionKind::Promote,
            unit,
            &plan.from_phase,
            &plan.to_phase,
            Vec::new(),
            None,
            None,
        );
    }
    Ok(plan)
}

pub fn execute_demote(
    root: &Path,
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
    worktree: &dyn WorktreePort,
    signer: &dyn SignerVerifyPort,
    telemetry: Option<&dyn TelemetrySink>,
    sync: Option<&dyn SyncPlugin>,
) -> Result<DemotionPlan, ContainmentError> {
    let plan = lifecycle
        .plan_demote(unit, target, opts, graph, snap)
        .map_err(ContainmentError::GateBlocked)?;
    if required_demote_approval(current_approval, target_approval) == ApprovalPolicy::Signed {
        if !sign_requested && sig_path.is_none() {
            return Err(ContainmentError::SignatureRequired);
        }
        let signers = root.join(&snap.config.telemetry.allowed_signers);
        signer.verify_signature(&signers, sig_path, unit.manifest.id.0.as_bytes())?;
    }
    let lock = root.join(".lasagna/.lock");
    worktree.acquire_lock(&lock)?;
    let (kind, pre_hash, mut updates) = match opts.mode {
        DemoteMode::Restore => {
            let hash = execute_restore_checkout(root, unit, opts, &plan, worktree, &lock)?;
            (TransitionKind::DemoteRestore, hash, Vec::new())
        }
        DemoteMode::Soft { cascade } => (
            TransitionKind::DemoteSoft,
            None,
            collect_cascade_updates(cascade, target, &plan, snap),
        ),
    };
    let mut updated = unit.manifest.clone();
    updated.phase = target.clone();
    updates.push((unit.root_dir.join("manifest.yaml"), updated));
    signer.write_manifests_batch(&updates)?;
    let sha = worktree.head_sha(root)?;
    worktree.release_lock(&lock)?;
    if let Some(sp) = sync {
        sync_repo_harnesses(root, snap, Some((&unit.manifest.id, target)), sp, worktree)?;
    }
    lifecycle.on_transitioned(TransitionEvent {
        unit: plan.unit.clone(),
        from_phase: plan.from_phase.clone(),
        to_phase: plan.to_phase.clone(),
        anchor_sha: sha,
    })
    .map_err(|e| ContainmentError::GitFault(e.message))?;
    emit_transition_audit(
        telemetry,
        kind,
        unit,
        &plan.from_phase,
        &plan.to_phase,
        plan.cascaded_domains.clone(),
        plan.restore_anchor_sha.clone(),
        pre_hash,
    );
    Ok(plan)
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
    worktree.sync_harnesses_batch(&updates)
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

fn collect_cascade_updates(
    cascade: bool,
    target: &PhaseId,
    plan: &DemotionPlan,
    snap: &WorkspaceSnapshot,
) -> Vec<(PathBuf, DomainManifest)> {
    if !cascade {
        return Vec::new();
    }
    plan.cascaded_domains
        .iter()
        .filter_map(|dep_id| snap.units.values().find(|u| &u.manifest.id == dep_id))
        .map(|dep| {
            let mut m = dep.manifest.clone();
            m.phase = target.clone();
            (dep.root_dir.join("manifest.yaml"), m)
        })
        .collect()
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
) {
    let Some(sink) = telemetry else { return };
    sink.record_audit(AuditEvent {
        event_id: [0u8; 16],
        timestamp_utc_ns: 0,
        trace_id: [0u8; 16],
        span_id: [0u8; 8],
        actor: ActorIdentity { key_fingerprint: None },
        repo_state: RepoContext { repo_id: String::new(), branch: String::new(), head_sha: String::new(), worktree: String::new(), lock_hash: [0u8; 32] },
        category: AuditCategory::LifecycleTransition(kind),
        outcome: AuditOutcome::Allow,
        exit_code: 0,
        forced: false,
        reason: None,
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
        artifacts: Vec::new(),
    });
}
