use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{CompilerSpec, SemanticEvalInput};

pub fn mypy_spec(_unit: &UnitState) -> Option<CompilerSpec> {
    todo!("build mypy CompilerSpec")
}

pub fn ruff_spec(_unit: &UnitState) -> Option<CompilerSpec> {
    todo!("build ruff CompilerSpec")
}

pub fn pytest_contract_spec(_contract: &ContractState) -> Option<CompilerSpec> {
    todo!("build pytest contract suite spec") // stub-until: P3
}

pub fn eval_python_semantics(_input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
    todo!("evaluate Python semantic diagnostics") // stub-until: P3
}

pub fn pytest_unit_test_spec(_unit: &UnitState, _globs: &[String]) -> Option<CompilerSpec> {
    todo!("build pytest spec for unit/app smoke and tiered tests")
}
