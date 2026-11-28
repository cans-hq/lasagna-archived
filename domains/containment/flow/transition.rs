// lasagna-ignore: ctx-bpe/token-budget (reason: transition flows; split promote/demote waves at P4, until: P4, approved_by: p3-boot-slice)
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use kernel_ir::idl::audit::{
    ActorIdentity, ArtifactRef, AuditCategory, AuditEvent, AuditOutcome, RepoContext,
    TelemetrySink, TransitionAuditDetail, TransitionKind,
};
use kernel_ir::idl::lifecycle::{ApprovalPolicy, PhaseId};
use kernel_ir::idl::module_ir::DomainGraph;
use kernel_ir::idl::workspace::{LayerKind, UnitId, UnitKind, UnitState, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{
    DemoteMode, DemoteOpts, DemotionPlan, LifecyclePlugin, PromoteOpts, RepoMapSummary,
    RepoMapUnitEntry, SyncPlugin, TransitionEvent, TransitionPlan,
};
use crate::core::quarantine::required_demote_approval;
use crate::core::scope_guard::{
    build_sign_payload, build_wave_sign_payload, has_signed_escalation, normalize_lexical,
    path_starts_with_os, resolve_unit_contract_dir, EscalationInputs,
};
use crate::flow::guard_scope::{ContainmentError, ContainmentPorts};
use crate::ports::git_containment::WorktreePort;
#[derive(Debug, Clone)]
pub struct PromoteOutcome {
    pub plan: TransitionPlan,
    pub signer: Option<String>,
}
fn phase_rank(snap: &WorkspaceSnapshot, id: &PhaseId) -> Option<u32> {
    snap.lifecycle_schema.phase_rank(id)
}
fn phase_approval(snap: &WorkspaceSnapshot, id: &PhaseId) -> ApprovalPolicy {
    snap.lifecycle_schema.phases.iter().find(|p| &p.id == id)
        .map(|p| p.approval)
        .unwrap_or(ApprovalPolicy::Signed)
}
/// Layer dirs of a unit, derived from its snapshot `layers` file lists: the
/// dir is `root_dir` + the first path segment of any file in that layer.
/// No layer name is hardcoded — the names come from the snapshot metadata.
fn layer_dirs(unit: &UnitState, kind: LayerKind) -> Vec<PathBuf> {
    let Some(files) = unit.layers.get(&kind) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = Vec::new();
    for file in files {
        let Ok(rel) = file.strip_prefix(&unit.root_dir) else {
            continue;
        };
        if let Some(first) = rel.components().next() {
            let dir = unit.root_dir.join(first.as_os_str());
            if !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
    }
    dirs
}

/// Idl-layer dirs plus Infra-kind unit roots, deduplicated, in unit order.
fn collect_schema_dirs(units: &[UnitState]) -> Vec<PathBuf> {
    let mut schema_dirs: Vec<PathBuf> = Vec::new();
    for candidate in units {
        push_layer_dirs(&mut schema_dirs, candidate, LayerKind::Idl);
        push_infra_root(&mut schema_dirs, candidate);
    }
    schema_dirs
}

fn push_layer_dirs(dirs: &mut Vec<PathBuf>, candidate: &UnitState, kind: LayerKind) {
    for dir in layer_dirs(candidate, kind) {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
}

fn push_infra_root(dirs: &mut Vec<PathBuf>, candidate: &UnitState) {
    if matches!(candidate.manifest.kind, Some(UnitKind::Infra))
        && !dirs.contains(&candidate.root_dir)
    {
        dirs.push(candidate.root_dir.clone());
    }
}

/// Escalation inputs for `has_signed_escalation`, built from snapshot unit
/// metadata. `manifest.yaml` is the repo's manifest filename convention and
/// lives here (flow), where `rollback_manifests` already uses it — core
/// receives only the resolved manifest paths.
fn escalation_inputs(unit: &UnitState, snap: &WorkspaceSnapshot, units: &[UnitState]) -> EscalationInputs {
    let mut contract_roots: Vec<PathBuf> = units
        .iter()
        .filter(|candidate| matches!(candidate.manifest.kind, Some(UnitKind::Contract)))
        .map(|candidate| candidate.root_dir.clone())
        .collect();
    if let Some(dir) = resolve_unit_contract_dir(unit, &snap.contracts, units) {
        if !contract_roots.contains(&dir) {
            contract_roots.push(dir);
        }
    }
    let schema_dirs = collect_schema_dirs(units);
    let manifest_paths: Vec<PathBuf> = units
        .iter()
        .flat_map(|candidate| candidate.root_files.iter().cloned())
        .filter(|file| {
            file.file_name().map(|name| name == "manifest.yaml").unwrap_or(false)
        })
        .collect();
    EscalationInputs {
        contract_roots,
        schema_dirs,
        manifest_paths,
        public_api_dirs: layer_dirs(unit, LayerKind::Ports),
    }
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
    let units: Vec<UnitState> = snap.units.values().cloned().collect();
    Ok(has_signed_escalation(
        &spec.escalate_signed_if,
        &dirty,
        &unit.root_dir,
        &escalation_inputs(unit, snap, &units),
    ))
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
fn verify_wave_sig_or_deny(
    root: &Path,
    sign_requested: bool,
    sig_path: Option<&Path>,
    signed: &[&TransitionPlan],
    snap: &WorkspaceSnapshot,
    ports: &ContainmentPorts<'_>,
) -> Result<String, String> {
    if !sign_requested && sig_path.is_none() {
        return Err("missing --sign or --sig".into());
    }
    let head_sha = ports.worktree.head_sha(root).map_err(|e| format!("{e:?}"))?;
    let units: Vec<(&str, &PhaseId, &PhaseId)> = signed
        .iter()
        .map(|plan| (plan.unit.0.as_str(), &plan.from_phase, &plan.to_phase))
        .collect();
    let payload = build_wave_sign_payload(&units, &head_sha);
    let signers = root.join(&snap.config.telemetry.allowed_signers);
    ports
        .signer
        .verify_signature(&signers, sig_path, &payload)
        .map_err(|e| format!("{e:?}"))
}
/// Plans whose signature requirement comes from a per-unit escalation
/// re-check (not from the plan itself).
fn collect_escalated<'a>(
    root: &Path,
    target: &PhaseId,
    planned: &'a [(&'a UnitState, TransitionPlan)],
    snap: &WorkspaceSnapshot,
    ports: &ContainmentPorts<'_>,
) -> Result<Vec<&'a TransitionPlan>, ContainmentError> {
    let mut escalated: Vec<&TransitionPlan> = Vec::new();
    for (unit, plan) in planned {
        if !plan.requires_signature
            && phase_escalates_signed(root, unit, target, snap, ports)?
        {
            escalated.push(plan);
        }
    }
    Ok(escalated)
}

fn plan_is_wave_signed(plan: &TransitionPlan, escalated: &[&TransitionPlan]) -> bool {
    plan.requires_signature || escalated.iter().any(|e| e.unit == plan.unit)
}

fn wave_signer_for(
    root: &Path,
    dry_run: bool,
    sign_requested: bool,
    sig_path: Option<&Path>,
    signed: &[&TransitionPlan],
    snap: &WorkspaceSnapshot,
    ports: &ContainmentPorts<'_>,
) -> Result<Option<String>, ContainmentError> {
    // One combined wave payload covers every signed unit: a single-unit
    // signature must never authorize the rest of the wave.
    if !dry_run && !signed.is_empty() {
        let signer = verify_wave_sig_or_deny(root, sign_requested, sig_path, signed, snap, ports)
            .map_err(|reason| ContainmentError::PromoteSignatureDenied {
                plan: Box::new(signed[0].clone()),
                reason,
            })?;
        return Ok(Some(signer));
    }
    Ok(None)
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
    let escalated = collect_escalated(root, target, &planned, snap, ports)?;
    let signed: Vec<&TransitionPlan> = planned
        .iter()
        .filter(|(_, plan)| plan_is_wave_signed(plan, &escalated))
        .map(|(_, plan)| plan)
        .collect();
    let wave_signer = wave_signer_for(
        root,
        opts.dry_run,
        sign_requested,
        sig_path,
        &signed,
        snap,
        ports,
    )?;
    let outcomes = planned
        .iter()
        .map(|(_, plan)| PromoteOutcome {
            signer: plan_is_wave_signed(plan, &escalated).then_some(wave_signer.clone()).flatten(),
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
    let (kind, _pre_hash, _cascade, restored_from) = res?;
    lock_res?;
    let forced = matches!(opts.mode, DemoteMode::Restore { forced: true });
    emit_transition_audit(
        telemetry, kind, unit, &plan.from_phase, &plan.to_phase, plan.cascaded_domains.clone(),
        restored_from, _pre_hash, Some(opts.reason.clone()), forced, signer,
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
) -> Result<(TransitionKind, Option<[u8; 32]>, bool, Option<String>), ContainmentError> {
    let (kind, pre_hash, cascade, restored_from) = match opts.mode {
        DemoteMode::Soft { cascade } => (TransitionKind::DemoteSoft, None, cascade, None),
        DemoteMode::Restore { forced } => {
            run_demote_restore(root, unit, target, plan, forced, snap, ports)?
        }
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
    Ok((kind, pre_hash, cascade, restored_from))
}

/// `demote --restore` code-wiping path: rewind the unit's file bodies to the
/// `phase_anchors.<target>` SHA via system git (clean-unit check unless
/// forced, pre-restore diff hash + anchor captured before any mutation,
/// `manifest.yaml` excluded from the checkout, zombie files added after the
/// anchor deleted from disk AND the git index with emptied dirs pruned).
/// Linked restore roots (the unit's owned `contracts/<dom>/` dir and every
/// app/frontend unit mounting a contract this unit owns — the DemotionPlan
/// consumer surface) rewind at the same anchor, so the restore cannot leave
/// linked zombie files behind (WO Agent 2).
/// The manifest re-write below stamps `phase_anchors.<from_phase>` with the
/// pre-demote HEAD and preserves the historical `phase_anchors.<target>`.
fn linked_restore_roots(unit: &UnitState, snap: &WorkspaceSnapshot) -> Vec<PathBuf> {
    let units: Vec<UnitState> = snap.units.values().cloned().collect();
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(contract_dir) = resolve_unit_contract_dir(unit, &snap.contracts, &units) {
        roots.push(contract_dir);
    }
    for candidate in snap.units.values() {
        if !matches!(
            candidate.manifest.kind,
            Some(UnitKind::App) | Some(UnitKind::Frontend)
        ) {
            continue;
        }
        let mounts_owned = candidate.manifest.depends_on.iter().any(|pin| {
            snap.contracts
                .get(&pin.contract_id)
                .is_some_and(|contract| contract.owner_domain == unit.manifest.id)
        });
        if mounts_owned && !roots.contains(&candidate.root_dir) {
            roots.push(candidate.root_dir.clone());
        }
    }
    roots
}

#[allow(clippy::too_many_arguments)]
fn run_demote_restore(
    root: &Path,
    unit: &UnitState,
    target: &PhaseId,
    plan: &DemotionPlan,
    forced: bool,
    snap: &WorkspaceSnapshot,
    ports: &ContainmentPorts<'_>,
) -> Result<(TransitionKind, Option<[u8; 32]>, bool, Option<String>), ContainmentError> {
    let state = ports.worktree.dirty_state(root)?;
    let restore_roots: Vec<PathBuf> = {
        let mut roots = vec![unit.root_dir.clone()];
        roots.extend(linked_restore_roots(unit, snap));
        roots
    };
    let linked_dirty = state
        .dirty
        .iter()
        .chain(state.added.iter())
        .any(|path| {
            restore_roots.iter().any(|root_dir| {
                path_starts_with_os(&normalize_lexical(path), &normalize_lexical(root_dir))
            })
        });
    if linked_dirty && !forced {
        return Err(ContainmentError::DirtyTreeRequiresForce);
    }
    // Anchor: the manifest's own `phase_anchors.<target>` SHA (the plan's
    // restore_anchor_sha mirrors it when the lifecycle plugin fills it).
    let anchor = unit
        .manifest
        .phase_anchors
        .get(&plan.to_phase)
        .or_else(|| plan.restore_anchor_sha.as_ref())
        .or_else(|| unit.manifest.phase_anchors.get(target))
        .filter(|sha| !sha.trim().is_empty())
        .ok_or_else(|| {
            ContainmentError::GitFault(format!(
                "unit `{}` has no phase anchor for `{}`; nothing to restore",
                unit.manifest.id.0, plan.to_phase.0
            ))
        })?
        .clone();
    // Pre-restore diff hash across EVERY restore root (unit + linked
    // contract/apps): one BLAKE3 over the per-root change lists, captured
    // before any mutation for the audit trail.
    let mut pre_hasher = blake3::Hasher::new();
    for root_dir in &restore_roots {
        let per_root = ports.worktree.tree_diff_hash(root, &anchor, "HEAD", root_dir)?;
        pre_hasher.update(&per_root);
    }
    let pre_hash = *pre_hasher.finalize().as_bytes();
    for root_dir in &restore_roots {
        let keep = vec![root_dir.join("manifest.yaml")];
        let paths = ports.worktree.anchor_unit_paths(root, &anchor, root_dir, &keep)?;
        ports.worktree.checkout_paths_at(root, &anchor, &paths)?;
        let zombies = ports.worktree.diff_added_paths(root, &anchor, "HEAD", root_dir)?;
        ports.worktree.remove_from_disk_and_index(root, &zombies)?;
    }
    Ok((
        TransitionKind::DemoteRestore,
        Some(pre_hash),
        false,
        Some(anchor),
    ))
}
/// Existing harness text for a sync target: an unreadable or non-UTF-8
/// target starts from an empty body (the fence is then appended), stated
/// explicitly instead of silently discarding the error.
fn existing_harness_text(worktree: &dyn WorktreePort, root: &Path, path: &Path) -> String {
    match worktree.read_worktree_blob(root, path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(_) => String::new(),
    }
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
    // Bodies are fully rendered here (SyncPlugin owns the fence layout):
    // the worktree adapter persists pre-rendered bytes, no fence logic.
    let updates: Vec<(PathBuf, String)> = sync
        .target_files(root)
        .into_iter()
        .map(|path| {
            let existing = existing_harness_text(worktree, root, &path);
            (path, sync.inject_fence(&existing, &body))
        })
        .collect();
    Ok(worktree.sync_harnesses_batch(&updates)?)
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
