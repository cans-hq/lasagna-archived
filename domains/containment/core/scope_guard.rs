use std::path::{Path, PathBuf};

use kernel_ir::idl::lifecycle::{ApprovalEscalationTrigger, PhaseId, PhaseSpec};
use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, UnitScopeSpec};
use kernel_ir::idl::workspace::UnitState;

#[derive(Debug, Clone, Default)]
pub struct ScopeEvalResult {
    pub diagnostics: Vec<Diagnostic>,
    pub violating_paths: Vec<PathBuf>,
}

pub fn normalize_lexical(_path: &Path) -> PathBuf {
    todo!("lexically normalize path components")
}

pub fn path_starts_with_os(_path: &Path, _prefix: &Path) -> bool {
    todo!("compare path prefix using host OS case semantics")
}

pub fn evaluate_hard_locks(_dirty: &[PathBuf], _locks: &[String]) -> Vec<Diagnostic> {
    todo!("check hard_control_locks against dirty files") // stub-until: P3
}

pub fn evaluate_scope_and_write_rules(
    _dirty: &[PathBuf],
    _scope: &ExecutionScope,
    _phase: &PhaseSpec,
    _legacy_paths: &[PathBuf],
) -> ScopeEvalResult {
    todo!("evaluate write_rules, legacy_paths, and --scope containment") // stub-until: P3
}

pub fn evaluate_scope_and_write_rules_units(
    _dirty: &[PathBuf],
    _scope: &ExecutionScope,
    _units: &[UnitScopeSpec],
    _legacy_paths: &[PathBuf],
) -> ScopeEvalResult {
    todo!("evaluate pre-expanded unit write_rules, legacy_paths, and --scope") // stub-until: P3
}

pub fn is_live_unit_target(_target: &Path, _unit_roots: &[PathBuf]) -> bool {
    todo!("reject --output targeting a live unit source file (Exit 1)")
}

pub fn validate_filename_template(_template: &str) -> Result<(), String> {
    todo!("validate reporting.filename_template variables against allowed set")
}

pub fn build_sign_payload(
    _unit_id: &str,
    _from_phase: &PhaseId,
    _to_phase: &PhaseId,
    _head_sha: &str,
) -> Vec<u8> {
    todo!("build canonical detached signature payload binding unit, phases, and HEAD sha")
}

pub fn has_signed_escalation(
    _triggers: &[ApprovalEscalationTrigger],
    _dirty: &[PathBuf],
    _unit_root: &Path,
) -> bool {
    todo!("evaluate ContractsChanged, SchemaChanged, PublicApiChanged against dirty worktree paths")
}

pub fn resolve_unit_contract_dir(_unit: &UnitState) -> Option<PathBuf> {
    todo!("resolve owned contracts/<domain> directory for linked restore")
}
