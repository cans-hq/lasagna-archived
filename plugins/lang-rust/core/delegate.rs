use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{CompilerSpec, SemanticEvalInput};

pub fn cargo_check_spec(_unit: &UnitState, _package_name: &str) -> Option<CompilerSpec> {
    todo!("build cargo check CompilerSpec")
}

pub fn cargo_clippy_spec(_unit: &UnitState, _package_name: &str) -> Option<CompilerSpec> {
    todo!("build cargo clippy CompilerSpec")
}

pub fn cargo_contract_test_spec(_contract: &ContractState) -> Option<CompilerSpec> {
    todo!("build cargo test spec for contract behavioral suite") // stub-until: P3
}

pub fn eval_rust_semantics(_input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
    todo!("evaluate Rust semantic purity, loop IO, and port boundaries") // stub-until: P3
}

pub fn cargo_unit_test_spec(_unit: &UnitState, _globs: &[String]) -> Option<CompilerSpec> {
    todo!("build cargo test spec for unit/app smoke and tiered tests")
}
