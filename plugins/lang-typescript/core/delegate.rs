use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{CompilerSpec, SemanticEvalInput};

pub fn tsc_spec(_unit: &UnitState) -> Option<CompilerSpec> {
    todo!("build tsc --noEmit CompilerSpec")
}

pub fn eslint_spec(_unit: &UnitState) -> Option<CompilerSpec> {
    todo!("build eslint CompilerSpec")
}

pub fn vitest_contract_spec(_contract: &ContractState) -> Option<CompilerSpec> {
    todo!("build vitest contract suite spec") // stub-until: P3
}

pub fn eval_ts_semantics(_input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
    todo!("evaluate TS semantic diagnostics") // stub-until: P3
}

pub fn vitest_unit_test_spec(_unit: &UnitState, _globs: &[String]) -> Option<CompilerSpec> {
    todo!("build vitest/playwright spec for unit/app smoke and tiered tests")
}
