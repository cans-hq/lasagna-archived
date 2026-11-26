use kernel_ir::idl::telemetry::{Diagnostic, FooterStatus};
const LADDER: [u8; 8] = [7, 6, 3, 2, 1, 5, 4, 0];
pub fn exit_priority(code: u8) -> u8 {
    match LADDER.iter().position(|&c| c == code) {
        Some(rank) => rank as u8,
        None => LADDER.len() as u8,
    }
}
pub fn pick_higher_exit(a: u8, b: u8) -> u8 {
    if exit_priority(a) <= exit_priority(b) {
        a
    } else {
        b
    }
}
pub fn highest_exit_code(diags: &[Diagnostic]) -> u8 {
    diags
        .iter()
        .filter(|diag| diag.severity == kernel_ir::idl::telemetry::Severity::Error)
        .map(|diag| diag.exit_code)
        .fold(0u8, pick_higher_exit)
}
pub fn footer_status_for_exit(code: u8) -> FooterStatus {
    match code {
        0 => FooterStatus::Pass,
        1 | 2 | 3 => FooterStatus::GateBlocked,
        4 => FooterStatus::TokenCapBreached,
        5 => FooterStatus::CompilerFault,
        6 => FooterStatus::ContainmentFault,
        _ => FooterStatus::InternalFault,
    }
}
pub fn precedence_contenders(diags: &[Diagnostic]) -> Vec<u8> {
    let mut codes: Vec<u8> = diags
        .iter()
        .map(|diag| diag.exit_code)
        .filter(|&code| code != 0)
        .collect();
    codes.sort_unstable();
    codes.dedup();
    codes.sort_by_key(|&code| exit_priority(code));
    codes
}
