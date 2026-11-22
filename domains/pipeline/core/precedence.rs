use kernel_ir::idl::telemetry::{Diagnostic, FooterStatus};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PipelineError {
    NotImplemented,
    SnapshotFault(String),
    LockTamper(String),
    DelegateFault(String),
}

/// Precedence ladder: 7 > 6 > 3 > 2 > 1 > 5 > 4 > 0
pub fn exit_priority(_code: u8) -> u8 {
    todo!("map exit code to precedence rank 7>6>3>2>1>5>4>0")
}

pub fn pick_higher_exit(_a: u8, _b: u8) -> u8 {
    todo!("pick exit code with higher precedence")
}

pub fn exit_code_for_rule(_rule_id: &str) -> u8 {
    todo!("map rule_id to canonical exit code")
}

pub fn highest_exit_code(_diags: &[Diagnostic]) -> u8 {
    todo!("compute highest-priority exit code across error diagnostics")
}

pub fn footer_status_for_exit(_code: u8) -> FooterStatus {
    todo!("map exit code to FooterStatus")
}
