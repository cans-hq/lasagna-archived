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
        Ok(core::schema::default_sdd_5_schema())
    }

    fn evaluate_domain(&self, input: &LifecycleEvalInput<'_>) -> Vec<Diagnostic> {
        if input.modules.is_empty() {
            return Vec::new();
        }
        core::planner::evaluate_unit_lifecycle(input)
    }

    fn plan_promote(
        &self,
        unit: &UnitState,
        target: &PhaseId,
        opts: &PromoteOpts,
        graph: &DomainGraph,
        snap: &WorkspaceSnapshot,
    ) -> Result<TransitionPlan, Vec<Diagnostic>> {
        core::planner::plan_promote_unit(unit, target, opts, graph, snap)
    }

    fn plan_demote(
        &self,
        unit: &UnitState,
        target: &PhaseId,
        opts: &DemoteOpts,
        graph: &DomainGraph,
        snap: &WorkspaceSnapshot,
    ) -> Result<DemotionPlan, Vec<Diagnostic>> {
        core::planner::plan_demote_unit(unit, target, opts, graph, snap)
    }

    fn on_transitioned(&self, _event: TransitionEvent) -> Result<(), PluginErr> {
        Err(PluginErr {
            code: "NOT_IMPLEMENTED".into(),
            message: "transition hook pending P3".into(),
        })
    }
}
