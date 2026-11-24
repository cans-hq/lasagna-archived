use std::path::Path;

use kernel_ir::idl::lifecycle::{ApprovalPolicy, PhaseId};
use kernel_ir::idl::module_ir::DomainGraph;
use kernel_ir::idl::workspace::{UnitState, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{
    DemoteMode, DemoteOpts, DemotionPlan, LifecyclePlugin, PromoteOpts, TransitionPlan,
};

use crate::core::quarantine::required_demote_approval;
use crate::core::scope_guard::ContainmentError;
use crate::ports::git_containment::{SignerVerifyPort, WorktreePort};

pub fn execute_promote(
    root: &Path,
    unit: &UnitState,
    target: &PhaseId,
    opts: &PromoteOpts,
    sig_path: Option<&Path>,
    lifecycle: &dyn LifecyclePlugin,
    graph: &DomainGraph,
    snap: &WorkspaceSnapshot,
    worktree: &dyn WorktreePort,
    signer: &dyn SignerVerifyPort,
) -> Result<TransitionPlan, ContainmentError> {
    let plan = lifecycle
        .plan_promote(unit, target, opts, graph, snap)
        .map_err(|_| ContainmentError::GitFault("promote gate blocked".into()))?;
    if plan.requires_signature && !opts.dry_run {
        let signers = root.join(&snap.config.telemetry.allowed_signers);
        signer.verify_signature(&signers, sig_path, unit.manifest.id.0.as_bytes())?;
    }
    if !opts.dry_run {
        let mut updated = unit.manifest.clone();
        let sha = worktree.head_sha(root)?;
        updated.phase_anchors.insert(unit.manifest.phase.clone(), sha);
        updated.phase = target.clone();
        signer.write_manifest_atomic(&unit.root_dir.join("manifest.yaml"), &updated)?;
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
    sig_path: Option<&Path>,
    lifecycle: &dyn LifecyclePlugin,
    graph: &DomainGraph,
    snap: &WorkspaceSnapshot,
    worktree: &dyn WorktreePort,
    signer: &dyn SignerVerifyPort,
) -> Result<DemotionPlan, ContainmentError> {
    let plan = lifecycle
        .plan_demote(unit, target, opts, graph, snap)
        .map_err(|_| ContainmentError::GitFault("demote gate blocked".into()))?;
    if required_demote_approval(current_approval, target_approval) == ApprovalPolicy::Signed {
        let signers = root.join(&snap.config.telemetry.allowed_signers);
        signer.verify_signature(&signers, sig_path, unit.manifest.id.0.as_bytes())?;
    }
    if opts.mode == DemoteMode::Restore {
        if let Some(sha) = &plan.restore_anchor_sha {
            worktree.checkout_restore(root, sha, &unit.root_dir)?;
        }
    }
    let mut updated = unit.manifest.clone();
    updated.phase = target.clone();
    signer.write_manifest_atomic(&unit.root_dir.join("manifest.yaml"), &updated)?;
    Ok(plan)
}
