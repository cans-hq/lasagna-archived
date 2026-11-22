mod core;

use kernel_ir::idl::lifecycle::{LifecycleSchema, PhaseId};
use kernel_ir::idl::module_ir::DomainGraph;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{UnitState, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{
    DemoteOpts, DemotionPlan, LifecycleEvalInput, LifecyclePlugin, PluginErr, PromoteOpts,
    TransitionEvent, TransitionPlan,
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
    ) -> Result<TransitionPlan, Vec<Diagnostic>> {
        todo!("plan transactional promotion")
    }

    fn plan_demote(
        &self,
        _unit: &UnitState,
        _target: &PhaseId,
        _opts: &DemoteOpts,
        _graph: &DomainGraph,
        _snap: &WorkspaceSnapshot,
    ) -> Result<DemotionPlan, Vec<Diagnostic>> {
        todo!("plan transactional demotion")
    }

    fn on_transitioned(&self, _event: TransitionEvent) -> Result<(), PluginErr> {
        todo!("handle transitioned anchor event")
    }
}
