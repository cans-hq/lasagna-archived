use std::collections::BTreeSet;

use kernel_ir::idl::lifecycle::{PhaseId, PhaseSpec};
use kernel_ir::idl::module_ir::{DomainGraph, ImportEdge, ParsedModule};
use kernel_ir::idl::telemetry::{ExecutionScope, UnitScopeSpec};
use kernel_ir::idl::workspace::{ContractId, UnitId, UnitState, WorkspaceSnapshot};

pub fn compute_affected_units(_snap: &WorkspaceSnapshot, _dirty: &[String]) -> Vec<String> {
    todo!("reverse topological closure on DomainGraph") // stub-until: P3
}

pub fn scoped_unit_ids(_snap: &WorkspaceSnapshot, _scope: &ExecutionScope) -> BTreeSet<UnitId> {
    todo!("filter WorkspaceSnapshot units matching ExecutionScope")
}

pub fn filter_modules_by_units(
    _modules: &[ParsedModule],
    _units: &BTreeSet<UnitId>,
) -> Vec<ParsedModule> {
    todo!("filter ParsedModules belonging to scoped UnitIds")
}

pub fn build_domain_graph(_snap: &WorkspaceSnapshot, _edges: &[ImportEdge]) -> DomainGraph {
    todo!("construct DomainGraph from resolved ImportEdges")
}

pub fn effective_phase_spec(_snap: &WorkspaceSnapshot, _phase: &PhaseId) -> Option<PhaseSpec> {
    todo!("resolve PhaseSpec with inheritable lower-phase rules")
}

pub fn unit_stage_enabled(_snap: &WorkspaceSnapshot, _unit: &UnitState, _stage: u8) -> bool {
    todo!("check ci_plan.stages for unit phase")
}

pub fn unit_scope_specs(_snap: &WorkspaceSnapshot) -> Vec<UnitScopeSpec> {
    todo!("collect UnitScopeSpecs for L6 containment")
}

pub fn phase_rule_config(_snap: &WorkspaceSnapshot, _graph: &DomainGraph, _phase: &PhaseId) -> serde_json::Value {
    todo!("serialize phase-scoped rule evaluation config")
}

pub fn global_rule_config(_snap: &WorkspaceSnapshot, _graph: &DomainGraph) -> serde_json::Value {
    todo!("serialize workspace snapshot, per-unit phase rules, and graph for single-batch rule eval")
}

pub fn resolve_max_workers(_spec: &str) -> usize {
    todo!("parse l4_l5_max_workers (integer or num_cpus/2) bounded >= 1")
}

pub fn extract_published_contracts(_snap: &WorkspaceSnapshot) -> BTreeSet<ContractId> {
    todo!("collect ContractIds where published_anchor is Some")
}

pub fn unit_test_globs(_snap: &WorkspaceSnapshot, _unit: &UnitState) -> Vec<String> {
    todo!("resolve active PhaseSpec.ci_plan.test_globs for unit")
}

pub fn unit_phase<'a>(_snap: &'a WorkspaceSnapshot, _unit: &'a UnitState) -> &'a PhaseId {
    todo!("resolve unit active PhaseId")
}
