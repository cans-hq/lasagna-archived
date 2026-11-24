use std::collections::BTreeMap;

use kernel_ir::idl::telemetry::{
    CheckReport, CheckStateFooter, Diagnostic, DiagnosticPage, ExecutionScope, HygieneReport,
    LayerStatus,
};
use kernel_ir::idl::workspace::WorkspaceSnapshot;

use super::precedence::{footer_status_for_exit, highest_exit_code};

#[derive(Debug, Clone)]
pub struct CheckOptions {
    pub scope: ExecutionScope,
    pub fail_fast: bool,
    pub strict: bool,
    pub base_ref: Option<String>,
    pub page: u32,
    pub limit: u32,
}

pub fn compute_affected_units(_snap: &WorkspaceSnapshot, _dirty: &[String]) -> Vec<String> {
    todo!("reverse topological closure on DomainGraph") // stub-until: P3
}

pub fn paginate_diagnostics(diags: &[Diagnostic], page: u32, limit: u32) -> DiagnosticPage {
    let total = diags.len() as u32;
    let safe_limit = limit.max(1);
    let total_pages = total.div_ceil(safe_limit).max(1);
    let start = ((page.saturating_sub(1)) * safe_limit) as usize;
    let items = if start < diags.len() {
        let end = (start + safe_limit as usize).min(diags.len());
        diags[start..end].to_vec()
    } else {
        Vec::new()
    };
    DiagnosticPage {
        page,
        total_pages,
        total_diagnostics: total,
        items,
        next_cursor: None,
    }
}

pub fn build_check_report(
    opts: &CheckOptions,
    layer_health: [LayerStatus; 7],
    diags: &[Diagnostic],
) -> CheckReport {
    let exit_code = highest_exit_code(diags);
    let page = paginate_diagnostics(diags, opts.page, opts.limit);
    CheckReport {
        trace_id: [0u8; 16],
        scope: opts.scope.clone(),
        layer_health,
        phase_posture: BTreeMap::new(),
        units: Vec::new(),
        cross_phase_edges: Vec::new(),
        diagnostics_page: page,
        hygiene: HygieneReport {
            token_warn_files: Vec::new(),
            active_pragmas: Vec::new(),
            baseline_debt_count: 0,
            is_baseline_frozen: false,
            dirty_files_count: 0,
            hard_lock_violations: 0,
            zero_loc_violations: 0,
            scope_violations: 0,
        },
        footer: CheckStateFooter {
            exit_code,
            status: footer_status_for_exit(exit_code),
            token_count: 0,
            next_actions: Vec::new(),
        },
        exit_code,
        unit_summary: None,
        pagination: None,
        truncated: false,
        git_ref: None,
        git_sha: None,
        offline: true,
        elapsed_ms: 0,
        cache_hit_pct: None,
    }
}
