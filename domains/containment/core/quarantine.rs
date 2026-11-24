use std::path::PathBuf;

use kernel_ir::idl::lifecycle::ApprovalPolicy;
use kernel_ir::idl::telemetry::ExecutionScope;

#[derive(Debug, Clone)]
pub struct SweepPlan {
    pub quarantine_targets: Vec<PathBuf>,
}

pub fn required_demote_approval(current: ApprovalPolicy, target: ApprovalPolicy) -> ApprovalPolicy {
    match (current, target) {
        (ApprovalPolicy::Signed, _) | (_, ApprovalPolicy::Signed) => ApprovalPolicy::Signed,
        _ => ApprovalPolicy::Auto,
    }
}

pub fn plan_sweep_targets(
    dirty: &[PathBuf],
    _scope: &ExecutionScope,
    _auto_purge_patterns: &[String],
) -> SweepPlan {
    let _ = dirty;
    todo!("classify dirty/untracked paths into quarantine_targets") // stub-until: P3
}
