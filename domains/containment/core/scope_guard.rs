use std::path::PathBuf;

use kernel_ir::idl::lifecycle::PhaseSpec;
use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContainmentError {
    NotImplemented,
    HardLockTamper(PathBuf),
    ScopeViolation(PathBuf),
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
