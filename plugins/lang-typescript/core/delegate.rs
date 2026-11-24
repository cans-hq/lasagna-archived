use std::collections::BTreeMap;

use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{CompilerSpec, SemanticEvalInput};

pub fn tsc_spec(unit: &UnitState) -> Option<CompilerSpec> {
    if unit.manifest.language != "typescript" {
        return None;
    }
    Some(CompilerSpec {
        program: "tsc".into(),
        args: vec!["--noEmit".into()],
        env: BTreeMap::new(),
        cwd: unit.root_dir.clone(),
    })
}

pub fn vitest_contract_spec(_contract: &ContractState) -> Option<CompilerSpec> {
    todo!("build vitest contract suite spec") // stub-until: P3
}

pub fn eval_ts_semantics(_input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
    todo!("evaluate TS semantic diagnostics") // stub-until: P3
}
