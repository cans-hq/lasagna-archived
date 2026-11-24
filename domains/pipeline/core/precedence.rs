use kernel_ir::idl::telemetry::{Diagnostic, FooterStatus, Severity};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PipelineError {
    NotImplemented,
    SnapshotFault(String),
    LockTamper(String),
    DelegateFault(String),
}

/// Precedence ladder: 7 > 6 > 3 > 2 > 1 > 5 > 4 > 0
pub fn exit_priority(code: u8) -> u8 {
    match code {
        7 => 8,
        6 => 7,
        3 => 6,
        2 => 5,
        1 => 4,
        5 => 3,
        4 => 2,
        0 => 1,
        _ => 8,
    }
}

pub fn pick_higher_exit(a: u8, b: u8) -> u8 {
    if exit_priority(b) > exit_priority(a) {
        b
    } else {
        a
    }
}

pub fn exit_code_for_rule(_rule_id: &str) -> u8 {
    todo!("map rule_id taxonomy to deterministic exit code 1..=7") // stub-until: P3
}

pub fn highest_exit_code(diags: &[Diagnostic]) -> u8 {
    let mut best = 0u8;
    for d in diags {
        if d.severity == Severity::Error {
            best = pick_higher_exit(best, 1);
        }
    }
    best
}

pub fn footer_status_for_exit(code: u8) -> FooterStatus {
    match code {
        0 => FooterStatus::Pass,
        2 => FooterStatus::BreakingContractDrift,
        4 => FooterStatus::TokenCapBreached,
        5 => FooterStatus::CompilerFault,
        6 => FooterStatus::ScopeViolation,
        7 => FooterStatus::InternalFault,
        _ => FooterStatus::GateBlocked,
    }
}
