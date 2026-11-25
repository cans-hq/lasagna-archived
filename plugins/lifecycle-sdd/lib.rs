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
    fn describe(&self, _cfg: &Value) -> Result<LifecycleSchema, PluginErr> {
        todo!("describe merged sdd-5 LifecycleSchema")
    }

    fn evaluate_domain(&self, _input: &LifecycleEvalInput<'_>) -> Vec<Diagnostic> {
        todo!("evaluate unit lifecycle diagnostics")
    }

    fn plan_promote(
        &self,
        _unit: &UnitState,
        _target: &PhaseId,
        _opts: &PromoteOpts,
        _graph: &DomainGraph,
        _snap: &WorkspaceSnapshot,
    ) -> Result<TransitionPlan, PromoteBlocked> {
        todo!("plan transactional promotion")
    }

    fn plan_demote(
        &self,
        _unit: &UnitState,
        _target: &PhaseId,
        _opts: &DemoteOpts,
        _graph: &DomainGraph,
        _snap: &WorkspaceSnapshot,
    ) -> Result<DemotionPlan, DemoteBlocked> {
        todo!("plan transactional demotion")
    }

    fn build_transition_manifests(
        &self,
        unit: &UnitState,
        target: &PhaseId,
        anchor_sha: &str,
        cascaded_domains: &[DomainId],
        cascade: bool,
        snap: &WorkspaceSnapshot,
    ) -> Vec<(PathBuf, DomainManifest)> {
        core::planner::build_manifest_updates(unit, target, anchor_sha, cascaded_domains, cascade, snap)
    }

    fn on_transitioned(&self, _event: TransitionEvent) -> Result<(), PluginErr> {
        todo!("handle transitioned anchor event")
    }
}
