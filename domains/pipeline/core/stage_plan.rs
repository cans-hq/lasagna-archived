use std::collections::BTreeSet;

use kernel_ir::idl::lifecycle::{PhaseId, PhaseSpec};
use kernel_ir::idl::module_ir::{DomainGraph, ImportEdge, ParsedModule};
use kernel_ir::idl::telemetry::{
    CheckReport, Diagnostic, DiagnosticPage, ExecutionScope, LayerStatus, UnitScopeSpec,
};
use kernel_ir::idl::workspace::{BaselineFile, UnitId, UnitState, WorkspaceSnapshot};

#[derive(Debug, Clone)]
pub struct CheckOptions {
    pub scope: ExecutionScope,
    pub fail_fast: bool,
    pub strict: bool,
    pub base_ref: Option<String>,
    pub page: u32,
    pub limit: u32,
    pub tokens: bool,
    pub all: bool,
    pub units_page: u32,
    pub bypass_pagination: bool,
    pub no_sync: bool,
    pub frozen: bool,
    pub trace_id: [u8; 16],
    pub prune_baseline: bool,
    pub prune_reason: Option<String>,
}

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

pub fn apply_baseline_ratchet(
    _diags: Vec<Diagnostic>,
    _baseline: &BaselineFile,
    _snap: &WorkspaceSnapshot,
) -> (Vec<Diagnostic>, u32, bool) {
    todo!("filter baselined diagnostics for non-frozen units")
}

pub fn paginate_diagnostics(_diags: &[Diagnostic], _page: u32, _limit: u32, _bypass: bool) -> DiagnosticPage {
    todo!("paginate diagnostics into DiagnosticPage")
}

pub fn split_l1_l2_l3_health(_diags: &[Diagnostic]) -> [LayerStatus; 3] {
    todo!("compute L1, L2, L3 LayerStatus summary")
}

#[allow(clippy::too_many_arguments)]
pub fn build_check_report(
    _trace_id: [u8; 16],
    _opts: &CheckOptions,
    _snap: Option<&WorkspaceSnapshot>,
    _layer_health: [LayerStatus; 7],
    _diags: &[Diagnostic],
    _git_ref: Option<String>,
    _git_sha: Option<String>,
    _elapsed_ms: u64,
    _cache_hit_pct: Option<f64>,
    _baseline_debt_count: u32,
    _is_baseline_frozen: bool,
) -> CheckReport {
    todo!("assemble CheckReport and CheckStateFooter")
}

pub fn unit_phase<'a>(_snap: &'a WorkspaceSnapshot, _unit: &'a UnitState) -> &'a PhaseId {
    todo!("resolve unit active PhaseId")
}
