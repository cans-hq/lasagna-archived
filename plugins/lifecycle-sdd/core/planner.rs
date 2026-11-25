use std::path::PathBuf;

use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::DomainGraph;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{DomainId, DomainManifest, UnitState, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{
    DemoteBlocked, DemoteOpts, DemotionPlan, LifecycleEvalInput, PromoteBlocked, PromoteOpts, TransitionPlan,
};

pub fn evaluate_unit_lifecycle(_input: &LifecycleEvalInput<'_>) -> Vec<Diagnostic> {
    todo!("evaluate current-phase LifecycleSchema gates") // stub-until: P3
}

pub fn plan_promote_unit(
    _unit: &UnitState,
    _target: &PhaseId,
    _opts: &PromoteOpts,
    _graph: &DomainGraph,
    _snap: &WorkspaceSnapshot,
) -> Result<TransitionPlan, PromoteBlocked> {
    todo!("verify current completion and target phase entry gates") // stub-until: P3
}

pub fn plan_demote_unit(
    _unit: &UnitState,
    _target: &PhaseId,
    _opts: &DemoteOpts,
    _graph: &DomainGraph,
    _snap: &WorkspaceSnapshot,
) -> Result<DemotionPlan, DemoteBlocked> {
    todo!("compute demotion cascade and restore anchor") // stub-until: P3
}

pub fn build_manifest_updates(
    _unit: &UnitState,
    _target: &PhaseId,
    _anchor_sha: &str,
    _cascaded_domains: &[DomainId],
    _cascade: bool,
    _snap: &WorkspaceSnapshot,
) -> Vec<(PathBuf, DomainManifest)> {
    todo!("build updated DomainManifest batch for promote/demote")
}
