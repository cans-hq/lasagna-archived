use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{CompilerSpec, SemanticEvalInput};

pub fn go_vet_spec(_unit: &UnitState) -> Option<CompilerSpec> {
    todo!("build go vet CompilerSpec")
}

pub fn golangci_lint_spec(_unit: &UnitState) -> Option<CompilerSpec> {
    todo!("build golangci-lint CompilerSpec")
}

pub fn go_test_contract_spec(_contract: &ContractState) -> Option<CompilerSpec> {
    todo!("build go test contract suite spec") // stub-until: P3
}

pub fn eval_go_semantics(_input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
    todo!("evaluate Go semantic diagnostics") // stub-until: P3
}

pub fn go_unit_test_spec(_unit: &UnitState, _globs: &[String]) -> Option<CompilerSpec> {
    todo!("build go test spec for unit/app smoke and tiered tests")
}
