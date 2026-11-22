use std::path::{Path, PathBuf};

use kernel_ir::idl::lifecycle::PhaseSpec;
use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, UnitScopeSpec};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContainmentError {
    NotImplemented,
    HardLockTamper(PathBuf),
    ScopeViolation(PathBuf),
    DirtyTreeRequiresForce,
    GateBlocked(Vec<Diagnostic>),
    SignatureRequired,
    SignatureInvalid(String),
    GitFault(String),
    LockBusy,
}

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
    todo!("evaluate write_rules across units with {{unit_root}}/{{unit}} expansion, legacy_paths, and --scope") // stub-until: P3
}
