use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::InlinePragma;

pub fn is_pragma_expired(current: &PhaseId, pragma: &InlinePragma) -> bool {
    current.0 >= pragma.until.0
}

pub fn validate_monotonic_cap(_unit_cap: u32, _global_effective_cap: u32) -> bool {
    todo!("verify manifest token_budget <= global effective cap") // stub-until: P3
}
