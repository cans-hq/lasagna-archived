use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::InlinePragma;

pub fn is_pragma_expired(_current: &PhaseId, _pragma: &InlinePragma) -> bool {
    todo!("check whether current_phase >= pragma.until")
}

pub fn validate_monotonic_cap(_unit_cap: u32, _global_effective_cap: u32) -> bool {
    todo!("verify manifest token_budget <= global effective cap") // stub-until: P3
}
