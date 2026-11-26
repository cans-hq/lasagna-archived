use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::InlinePragma;
pub fn is_pragma_expired(current: &PhaseId, pragma: &InlinePragma) -> bool {
    let rank_of = |p: &PhaseId| -> Option<u8> {
        let digits = p.0.strip_prefix('P')?;
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        digits.parse::<u8>().ok()
    };
    match (rank_of(current), rank_of(&pragma.until)) {
        (Some(cur), Some(until)) => cur >= until,
        _ => false,
    }
}
pub fn validate_monotonic_cap(unit_cap: u32, global_effective_cap: u32) -> bool {
    unit_cap <= global_effective_cap
}
