use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::InlinePragma;

/// A pragma is expired once the unit's current phase rank has reached the
/// waiver's `until` phase (rank comparison, not lexicographic string order —
/// "P10" sorts before "P9" lexically but ranks after it).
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
        // Unparsable phases can never prove expiry; the waiver stays active.
        _ => false,
    }
}

/// A unit-level token budget override must never exceed the global effective
/// cap (enforces `enforce_monotonic_tightening` for budget cascades).
pub fn validate_monotonic_cap(unit_cap: u32, global_effective_cap: u32) -> bool {
    unit_cap <= global_effective_cap
}
