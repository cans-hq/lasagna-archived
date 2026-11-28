#[path = "lifecycle-sdd.flow.rs"]
mod flow;
mod core;

use std::path::PathBuf;

use kernel_ir::idl::lifecycle::{LifecycleSchema, PhaseId};
use kernel_ir::idl::module_ir::DomainGraph;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{DomainId, DomainManifest, UnitState, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{
    DemoteBlocked, DemoteOpts, DemotionPlan, LifecycleEvalInput, LifecyclePlugin, PluginErr,
    PromoteBlocked, PromoteOpts, TransitionEvent, TransitionPlan,
};
use serde_json::Value;

pub struct LifecycleSddPlugin;

impl LifecyclePlugin for LifecycleSddPlugin {
    fn evaluate_target_phase_entry(
        &self,
        input: &LifecycleEvalInput<'_>,
        target: &PhaseId,
    ) -> Vec<Diagnostic> {
        flow::evaluate_target_entry(input, target)
    }

    fn describe(&self, cfg: &Value) -> Result<LifecycleSchema, PluginErr> {
        flow::describe_schema(cfg)
    }

    fn evaluate_domain(&self, input: &LifecycleEvalInput<'_>) -> Vec<Diagnostic> {
        flow::evaluate_domain(input)
    }

    fn plan_promote(
        &self, unit: &UnitState, target: &PhaseId, opts: &PromoteOpts, graph: &DomainGraph, snap: &WorkspaceSnapshot,
    ) -> Result<TransitionPlan, PromoteBlocked> {
        flow::plan_promote(unit, target, opts, graph, snap)
    }

    fn plan_demote(
        &self, unit: &UnitState, target: &PhaseId, opts: &DemoteOpts, graph: &DomainGraph, snap: &WorkspaceSnapshot,
    ) -> Result<DemotionPlan, DemoteBlocked> {
        flow::plan_demote(unit, target, opts, graph, snap)
    }

    fn build_transition_manifests(
        &self, unit: &UnitState, target: &PhaseId, anchor_sha: &str, cascaded_domains: &[DomainId], cascade: bool, snap: &WorkspaceSnapshot,
    ) -> Vec<(PathBuf, DomainManifest)> {
        flow::build_manifests(unit, target, anchor_sha, cascaded_domains, cascade, snap)
    }

    fn on_transitioned(&self, event: TransitionEvent) -> Result<(), PluginErr> {
        flow::on_transitioned(event)
    }
}

/// p3stab A4-T1: `ANCHOR_MISSING` diagnostic for a `--restore` demote whose
/// target phase carries no recorded anchor (the frozen `DemoteMode` ABI has
/// no `Restore` variant, so restore requests are validated caller-side).
pub fn restore_anchor_missing_diag(
    unit: &UnitState,
    target: &PhaseId,
) -> Diagnostic {
    flow::restore_anchor_missing(unit, target)
}
