// lasagna-ignore: ctx-bpe/token-budget (reason: transition flows; split promote/demote waves at P4, until: P4, approved_by: p3-boot-slice)
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use kernel_ir::idl::audit::{
    ActorIdentity, ArtifactRef, AuditCategory, AuditEvent, AuditOutcome, RepoContext,
    TelemetrySink, TransitionAuditDetail, TransitionKind,
};
use kernel_ir::idl::lifecycle::{ApprovalPolicy, PhaseId};
use kernel_ir::idl::module_ir::DomainGraph;
use kernel_ir::idl::workspace::{UnitId, UnitKind, UnitState, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{
    DemoteMode, DemoteOpts, DemotionPlan, LifecyclePlugin, PromoteOpts, RepoMapSummary,
    RepoMapUnitEntry, SyncPlugin, TransitionEvent, TransitionPlan,
};
use crate::core::quarantine::required_demote_approval;
use crate::core::scope_guard::{build_sign_payload, has_signed_escalation, resolve_unit_contract_dir, normalize_lexical, path_starts_with_os};
use crate::flow::guard_scope::{ContainmentError, ContainmentPorts};
use crate::ports::git_containment::WorktreePort;
#[derive(Debug, Clone)]
pub struct PromoteOutcome {
    pub plan: TransitionPlan,
    pub signer: Option<String>,
}
fn phase_rank(snap: &WorkspaceSnapshot, id: &PhaseId) -> Option<u32> {
    snap.lifecycle_schema.phases.iter().find(|p| &p.id == id).map(|p| p.rank)
}
fn phase_approval(snap: &WorkspaceSnapshot, id: &PhaseId) -> ApprovalPolicy {
    snap.lifecycle_schema.phases.iter().find(|p| &p.id == id)
        .map(|p| p.approval)
        .unwrap_or(ApprovalPolicy::Signed)
}
fn phase_escalates_signed(
    root: &Path,
    unit: &UnitState,
    target: &PhaseId,
    snap: &WorkspaceSnapshot,
    ports: &ContainmentPorts<'_>,
) -> Result<bool, ContainmentError> {
    let Some(spec) = snap.lifecycle_schema.phases.iter().find(|p| &p.id == target) else {
        return Ok(false);
    };
    if spec.escalate_signed_if.is_empty() {
        return Ok(false);
    }
    let dirty = ports.worktree.dirty_state(root)?.dirty;
    Ok(has_signed_escalation(&spec.escalate_signed_if, &dirty, &unit.root_dir))
}
fn verify_sig_or_deny(
    root: &Path,
    sign_requested: bool,
    sig_path: Option<&Path>,
    unit_id: &str,
    from_phase: &PhaseId,
    to_phase: &PhaseId,
    snap: &WorkspaceSnapshot,
    ports: &ContainmentPorts<'_>,
) -> Result<String, String> {
    if !sign_requested && sig_path.is_none() {
        return Err("missing --sign or --sig".into());
    }
    let head_sha = ports.worktree.head_sha(root).map_err(|e| format!("{e:?}"))?;
    let payload = build_sign_payload(unit_id, from_phase, to_phase, &head_sha);
    let signers = root.join(&snap.config.telemetry.allowed_signers);
    ports
        .signer
        .verify_signature(&signers, sig_path, &payload)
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
    if !opts.dry_run
        && (plan.requires_signature || phase_escalates_signed(root, unit, target, snap, ports)?)
    {
        let principal = verify_sig_or_deny(
            root,
            sign_requested,
            sig_path,
            &unit.manifest.id.0,
            &plan.from_phase,
            target,
            snap,
            ports,
        )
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
fn plan_wave_promotions<'a>(
    target: &PhaseId,
    opts: &PromoteOpts,
    lifecycle: &dyn LifecyclePlugin,
    graph: &DomainGraph,
    snap: &'a WorkspaceSnapshot,
) -> Result<Vec<(&'a UnitState, TransitionPlan)>, ContainmentError> {
    let target_rank = phase_rank(snap, target).unwrap_or(u32::MAX);
    let mut planned = Vec::new();
    for unit in snap.units.values() {
        if phase_rank(snap, &unit.manifest.phase).is_some_and(|r| r >= target_rank) {
            continue;
        }
        let plan = lifecycle.plan_promote(unit, target, opts, graph, snap).map_err(|b| {
            ContainmentError::PromoteGateBlocked {
                plan: Box::new(b.plan),
                blockers: b.blockers,
                exit_code: b.exit_code,
            }
        })?;
        planned.push((unit, plan));
    }
    Ok(planned)
}
fn rollback_manifests(
    updates: &[(PathBuf, kernel_ir::idl::workspace::DomainManifest)],
    snap: &WorkspaceSnapshot,
    ports: &ContainmentPorts<'_>,
) -> Result<(), ContainmentError> {
    let rollback: Vec<_> = updates
        .iter()
        .filter_map(|(p, _)| {
            snap.units.values().find(|u| u.root_dir.join("manifest.yaml") == *p).map(|u| (p.clone(), u.manifest.clone()))
        })
        .collect();
    Ok(ports.signer.write_manifests_batch(&rollback)?)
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
    let planned = plan_wave_promotions(target, opts, lifecycle, graph, snap)?;
    // Wave escalation gap: a wave promotion must re-check the per-unit
    // SchemaChanged/PublicApi escalation exactly like the single-unit promote
    // path does, otherwise a dirty tree slips through with an unsigned wave.
    let mut escalated: Vec<&TransitionPlan> = Vec::new();
    for (unit, plan) in &planned {
        if !plan.requires_signature
            && phase_escalates_signed(root, unit, target, snap, ports)?
        {
            escalated.push(plan);
        }
    }
    let first_sig = planned
        .iter()
        .find(|(_, p)| p.requires_signature || escalated.iter().any(|e| e.unit == p.unit))
        .map(|(_, p)| p);
    let wave_signer = match (!opts.dry_run, first_sig) {
        (true, Some(sig_plan)) => Some(
            verify_sig_or_deny(
                root,
                sign_requested,
                sig_path,
                &sig_plan.unit.0,
                &sig_plan.from_phase,
                &sig_plan.to_phase,
                snap,
                ports,
            )
            .map_err(|reason| ContainmentError::PromoteSignatureDenied { plan: Box::new(sig_plan.clone()), reason })?,
        ),
        _ => None,
    };
    let outcomes = planned
        .iter()
        .map(|(_, plan)| PromoteOutcome {
            signer: (plan.requires_signature
                || escalated.iter().any(|e| e.unit == plan.unit))
            .then(|| wave_signer.clone())
            .flatten(),
            plan: plan.clone(),
        })
        .collect();
    if !opts.dry_run && !planned.is_empty() {
        commit_promote_wave(root, lock_path, target, &planned, lifecycle, snap, ports, telemetry, sync)?;
    }
    Ok(outcomes)
}
fn finish_wave_post_write(
    root: &Path, snap: &WorkspaceSnapshot, target: &PhaseId, planned: &[(&UnitState, TransitionPlan)],
    sha: &str, lifecycle: &dyn LifecyclePlugin, worktree: &dyn WorktreePort, sync: Option<&dyn SyncPlugin>,
) -> Result<(), ContainmentError> {
    if let Some(sp) = sync {
        let overrides: BTreeMap<_, _> = planned.iter().map(|(u, _)| (u.manifest.id.clone(), target.clone())).collect();
        sync_repo_harnesses(root, snap, &overrides, sp, worktree)?;
    }
    for (_, plan) in planned {
        lifecycle.on_transitioned(TransitionEvent {
            unit: plan.unit.clone(), from_phase: plan.from_phase.clone(),
            to_phase: plan.to_phase.clone(), anchor_sha: sha.into(),
        }).map_err(|e| ContainmentError::GitFault(e.message))?;
    }
    Ok(())
}
#[allow(clippy::too_many_arguments)]
fn commit_promote_wave(
    root: &Path, lock_path: &Path, target: &PhaseId, planned: &[(&UnitState, TransitionPlan)],
    lifecycle: &dyn LifecyclePlugin, snap: &WorkspaceSnapshot, ports: &ContainmentPorts<'_>,
    telemetry: Option<&dyn TelemetrySink>, sync: Option<&dyn SyncPlugin>,
) -> Result<(), ContainmentError> {
    ports.worktree.acquire_lock(lock_path)?;
    let res = (|| -> Result<(), ContainmentError> {
        let sha = ports.worktree.head_sha(root)?;
        let updates: Vec<_> = planned.iter().flat_map(|(u, _)| lifecycle.build_transition_manifests(u, target, &sha, &[], false, snap)).collect();
        ports.signer.write_manifests_batch(&updates)?;
        if let Err(err) = finish_wave_post_write(root, snap, target, planned, &sha, lifecycle, ports.worktree, sync) {
            rollback_manifests(&updates, snap, ports)?;
            return Err(err);
        }
        Ok(())
    })();
    let lock_res = ports.worktree.release_lock(lock_path);
    res?;
    lock_res?;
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
    let res: Result<(), ContainmentError> = (|| {
        let sha = ports.worktree.head_sha(root)?;
        let updates = lifecycle.build_transition_manifests(unit, target, &sha, &[], false, snap);
        ports.signer.write_manifests_batch(&updates)?;
        if let Err(err) = finish_promote_post_write(root, snap, unit, target, plan, &sha, lifecycle, ports.worktree, sync) {
            rollback_manifests(&updates, snap, ports)?;
            return Err(err);
        }
        Ok(())
    })();
    let lock_res = ports.worktree.release_lock(lock_path);
    res?;
    lock_res?;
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
        let mut overrides = BTreeMap::new();
        overrides.insert(unit.manifest.id.clone(), target.clone());
        sync_repo_harnesses(root, snap, &overrides, sp, worktree)?;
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
    let current_approval = phase_approval(snap, &unit.manifest.phase);
    let target_approval = phase_approval(snap, target);
    let needs_sig = plan.requires_signature
        || required_demote_approval(current_approval, target_approval) == ApprovalPolicy::Signed
        || phase_escalates_signed(root, unit, target, snap, ports)?;
    let signer = if needs_sig {
        Some(verify_sig_or_deny(
            root,
            sign_requested,
            sig_path,
            &unit.manifest.id.0,
            &plan.from_phase,
            target,
            snap,
            ports,
        )
        .map_err(|reason| ContainmentError::DemoteSignatureDenied {
            plan: Box::new(plan.clone()),
            reason,
        })?)
    } else {
        None
    };
    ports.worktree.acquire_lock(lock_path)?;
    let res = run_demote_locked(root, unit, target, opts, &plan, lifecycle, snap, ports, sync);
    let lock_res = ports.worktree.release_lock(lock_path);
    let (kind, pre_hash, _cascade) = res?;
    lock_res?;
    emit_transition_audit(
        telemetry, kind, unit, &plan.from_phase, &plan.to_phase, plan.cascaded_domains.clone(),
        plan.restore_anchor_sha.clone(), pre_hash, Some(opts.reason.clone()), opts.forced, signer,
    );
    Ok(plan)
}
#[allow(clippy::too_many_arguments)]
fn run_demote_locked(
    root: &Path,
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
            let hash = execute_restore_checkout(root, unit, opts, plan, snap, ports.worktree)?;
            (TransitionKind::DemoteRestore, hash, false)
        }
        DemoteMode::Soft { cascade } => (TransitionKind::DemoteSoft, None, cascade),
    };
    let sha = ports.worktree.head_sha(root)?;
    let updates = lifecycle.build_transition_manifests(unit, target, &sha, &plan.cascaded_domains, cascade, snap);
    ports.signer.write_manifests_batch(&updates)?;
    let post: Result<(), ContainmentError> = (|| {
        if let Some(sp) = sync {
            let mut overrides = BTreeMap::new();
            overrides.insert(unit.manifest.id.clone(), target.clone());
            for dep in plan.cascaded_domains.iter().filter(|_| cascade) {
                overrides.insert(dep.clone(), target.clone());
            }
            sync_repo_harnesses(root, snap, &overrides, sp, ports.worktree)?;
        }
        lifecycle.on_transitioned(TransitionEvent {
            unit: plan.unit.clone(),
            from_phase: plan.from_phase.clone(),
            to_phase: plan.to_phase.clone(),
            anchor_sha: sha,
        })
        .map_err(|e| ContainmentError::GitFault(e.message))
    })();
    if let Err(err) = post {
        rollback_manifests(&updates, snap, ports)?;
        return Err(err);
    }
    Ok((kind, pre_hash, cascade))
}
fn sync_repo_harnesses(
    root: &Path,
    snap: &WorkspaceSnapshot,
    overrides: &BTreeMap<kernel_ir::idl::workspace::DomainId, PhaseId>,
    sync: &dyn SyncPlugin,
    worktree: &dyn WorktreePort,
) -> Result<(), ContainmentError> {
    let entries = snap
        .units
        .values()
        .map(|u| {
            let phase = overrides.get(&u.manifest.id).cloned().unwrap_or_else(|| u.manifest.phase.clone());
            RepoMapUnitEntry {
                unit: UnitId(u.manifest.id.0.clone()),
                phase,
                depends_on: u.manifest.depends_on.iter().map(|d| d.contract_id.clone()).collect(),
            }
        })
        .collect();
    let summary = RepoMapSummary { units: entries, config: snap.config.clone() };
    let map_md = sync.render_repo_map(&summary);
    let branch = worktree.head_branch(root).unwrap_or_default();
    let repo_map_rel = kernel_ir::repo_map_rel_for_branch(Some(branch.as_str()));
    worktree.write_repo_map_atomic(&root.join(repo_map_rel), &map_md)?;
    let body = sync.render_fence(&summary);
    let updates: Vec<(PathBuf, String)> = sync.target_files(root).into_iter().map(|p| (p, body.clone())).collect();
    Ok(worktree.sync_harnesses_batch(
        &updates,
        &snap.config.containment.sync.fence_begin,
        &snap.config.containment.sync.fence_end,
    )?)
}
fn execute_restore_checkout(
    root: &Path,
    unit: &UnitState,
    opts: &DemoteOpts,
    plan: &DemotionPlan,
    snap: &WorkspaceSnapshot,
    worktree: &dyn WorktreePort,
) -> Result<Option<[u8; 32]>, ContainmentError> {
    if !opts.forced && !worktree.is_clean(root)? {
        return Err(ContainmentError::DirtyTreeRequiresForce);
    }
    let Some(sha) = &plan.restore_anchor_sha else {
        return Ok(None);
    };
    let hash = worktree.hash_diff(root, sha)?;
    worktree.checkout_restore(root, sha, &unit.root_dir)?;
    if let Some(contract_dir) = resolve_unit_contract_dir(unit) {
        worktree.checkout_restore(root, sha, &contract_dir)?;
    }
    let owned_contract = format!("contracts.{}", unit.manifest.id.0);
    for app in snap.units.values() {
        let is_app = app
            .manifest
            .kind
            .is_some_and(|kind| matches!(kind, UnitKind::App | UnitKind::Frontend));
        if !is_app {
            continue;
        }
        let mounts_demoted = app
            .manifest
            .depends_on
            .iter()
            .any(|pin| pin.contract_id.0 == owned_contract);
        if mounts_demoted {
            worktree.checkout_restore(root, sha, &app.root_dir)?;
        }
    }

    let unit_root = normalize_lexical(&unit.root_dir);
    let leftovers: Vec<PathBuf> = worktree
        .dirty_files(root)?
        .into_iter()
        .filter(|p| path_starts_with_os(&normalize_lexical(p), &unit_root))
        .collect();
    if !leftovers.is_empty() {
        let quarantine_dir = root.join(&snap.config.containment.sweep.quarantine_dir);
        worktree.move_to_quarantine(root, &leftovers, &quarantine_dir, &snap.legacy_paths)?;
    }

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
