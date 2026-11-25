use kernel_ir::idl::reports::CheckReport;
use kernel_ir::idl::telemetry::{
    CheckOptions, Diagnostic, DiagnosticPage, LayerStatus, PipelineLayer,
};
use kernel_ir::idl::workspace::{BaselineFile, WorkspaceSnapshot};

pub fn build_repo_map_markdown(_snap: &WorkspaceSnapshot) -> String {
    todo!("render deterministic REPO_MAP.md from WorkspaceSnapshot")
}

pub fn prune_resolved_baseline(_baseline: &BaselineFile, _diags: &[Diagnostic]) -> BaselineFile {
    todo!("prune baseline entries no longer matching active diagnostics")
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
    _fail_fast_stopped_at: Option<PipelineLayer>,
) -> CheckReport {
    todo!("assemble CheckReport and CheckStateFooter")
}
