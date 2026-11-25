use kernel_ir::idl::telemetry::{Diagnostic, FooterStatus};

/// Precedence ladder: 7 > 6 > 3 > 2 > 1 > 5 > 4 > 0
pub fn exit_priority(_code: u8) -> u8 {
    todo!("map exit code to precedence rank 7>6>3>2>1>5>4>0")
}

pub fn pick_higher_exit(_a: u8, _b: u8) -> u8 {
    todo!("pick exit code with higher precedence")
}

pub fn highest_exit_code(_diags: &[Diagnostic]) -> u8 {
    todo!("compute highest-priority exit code from Diagnostic.exit_code")
}

pub fn footer_status_for_exit(_code: u8) -> FooterStatus {
    todo!("map exit code to FooterStatus")
}
