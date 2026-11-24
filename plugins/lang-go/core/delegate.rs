use std::collections::BTreeMap;

use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{CompilerSpec, SemanticEvalInput};

pub fn go_vet_spec(unit: &UnitState) -> Option<CompilerSpec> {
    if unit.manifest.language != "go" {
        return None;
    }
    Some(CompilerSpec {
        program: "go".into(),
        args: vec!["vet".into(), "./...".into()],
        env: BTreeMap::new(),
        cwd: unit.root_dir.clone(),
    })
}

pub fn go_test_contract_spec(_contract: &ContractState) -> Option<CompilerSpec> {
    todo!("build go test contract suite spec") // stub-until: P3
}

pub fn eval_go_semantics(_input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
    todo!("evaluate Go semantic diagnostics") // stub-until: P3
}
