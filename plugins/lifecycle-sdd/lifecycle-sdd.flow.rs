use std::path::PathBuf;

use kernel_ir::idl::lifecycle::{LifecycleSchema, PhaseId};
use kernel_ir::idl::module_ir::DomainGraph;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{DomainId, DomainManifest, UnitState, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{
    DemoteBlocked, DemoteOpts, DemotionPlan, LifecycleEvalInput, PluginErr, PromoteBlocked,
    PromoteOpts, TransitionEvent, TransitionPlan,
};
use serde_json::Value;

use crate::core::{planner, schema};

pub fn describe_schema(cfg: &Value) -> Result<LifecycleSchema, PluginErr> {
    schema::merge_sdd_5_schema(cfg).map_err(|message| PluginErr { code: "SCHEMA_ERR".into(), message })
}

pub fn evaluate_domain(input: &LifecycleEvalInput<'_>) -> Vec<Diagnostic> {
    planner::evaluate_unit_lifecycle(input)
}

pub fn evaluate_target_entry(input: &LifecycleEvalInput<'_>, target: &PhaseId) -> Vec<Diagnostic> {
    planner::evaluate_target_phase_entry(input, target)
}

pub fn plan_promote(
    unit: &UnitState,
    target: &PhaseId,
    opts: &PromoteOpts,
    graph: &DomainGraph,
    snap: &WorkspaceSnapshot,
) -> Result<TransitionPlan, PromoteBlocked> {
    planner::plan_promote_unit(unit, target, opts, graph, snap)
}

pub fn plan_demote(
    unit: &UnitState,
    target: &PhaseId,
    opts: &DemoteOpts,
    graph: &DomainGraph,
    snap: &WorkspaceSnapshot,
) -> Result<DemotionPlan, DemoteBlocked> {
    planner::plan_demote_unit(unit, target, opts, graph, snap)
}

pub fn restore_anchor_missing(unit: &UnitState, target: &PhaseId) -> Diagnostic {
    planner::restore_anchor_missing_diag(unit, target)
}

pub fn build_manifests(
    unit: &UnitState, target: &PhaseId, anchor_sha: &str, cascaded: &[DomainId], cascade: bool, snap: &WorkspaceSnapshot,
) -> Vec<(PathBuf, DomainManifest)> {
    planner::build_manifest_updates(unit, target, anchor_sha, cascaded, cascade, snap)
}

pub fn on_transitioned(event: TransitionEvent) -> Result<(), PluginErr> {
    planner::handle_transition_event(event)
}
