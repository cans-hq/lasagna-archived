//! Deterministic exit-code precedence (ARCH §9.3).
//!
//! Under `--no-fail-fast` the process exits with the highest-priority exit
//! code according to the ladder `7 > 6 > 3 > 2 > 1 > 5 > 4 > 0`. Lower rank
//! value == higher precedence (rank `0` is the top of the ladder).

use kernel_ir::idl::telemetry::{Diagnostic, FooterStatus};

/// Ladder order, highest precedence first.
const LADDER: [u8; 8] = [7, 6, 3, 2, 1, 5, 4, 0];

/// Map an exit code to its precedence rank (`0` = highest). Codes outside the
/// ladder rank last (defensive: unknown codes never beat a real violation).
pub fn exit_priority(code: u8) -> u8 {
    match LADDER.iter().position(|&c| c == code) {
        Some(rank) => rank as u8,
        None => LADDER.len() as u8,
    }
}

/// Pick the exit code with higher precedence between `a` and `b`.
pub fn pick_higher_exit(a: u8, b: u8) -> u8 {
    if exit_priority(a) <= exit_priority(b) {
        a
    } else {
        b
    }
}

/// Fold `Diagnostic.exit_code` over the precedence ladder; `0` when the batch
/// is clean, every diagnostic carries exit `0`, or only warnings remain —
/// warning-tier diagnostics inform the footer posture but never fail the
/// process (§9.3: non-zero exits belong to Error-severity evidence).
pub fn highest_exit_code(diags: &[Diagnostic]) -> u8 {
    diags
        .iter()
        .filter(|diag| diag.severity == kernel_ir::idl::telemetry::Severity::Error)
        .map(|diag| diag.exit_code)
        .fold(0u8, pick_higher_exit)
}

/// Deterministic exit-code -> `FooterStatus` mapping, pinned by the pipeline
/// test plan (`docs/test-plan/scenarios/pipeline.json`) and the §9.3 table:
/// `1`/`2`/`3` gate the run, `4` token caps, `5` compiler/test faults,
/// `6` containment, `7` plugin/lockfile/disk faults.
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

/// Distinct non-zero exit codes present in a batch, ordered by precedence
/// (highest first). Drives `CheckReport::precedence_winner` / `precedence_over`.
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
