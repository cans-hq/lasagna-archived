#[path = "cli.wiring.rs"]
mod wiring;

use std::process::ExitCode;
use kernel_ir::idl::telemetry::ExecutionScope;

pub fn parse_scope(_raw: Option<&str>) -> ExecutionScope {
    todo!("parse --scope into ExecutionScope")
}

fn main() -> ExitCode {
    todo!("parse CLI flags and dispatch cli.wiring")
}
