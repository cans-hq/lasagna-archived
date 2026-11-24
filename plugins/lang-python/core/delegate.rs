use std::collections::BTreeMap;

use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{CompilerSpec, SemanticEvalInput};

pub fn mypy_spec(unit: &UnitState) -> Option<CompilerSpec> {
    if unit.manifest.language != "python" {
        return None;
    }
    Some(CompilerSpec {
        program: "mypy".into(),
        args: vec!["--strict".into(), ".".into()],
        env: BTreeMap::new(),
        cwd: unit.root_dir.clone(),
    })
}

pub fn pytest_contract_spec(_contract: &ContractState) -> Option<CompilerSpec> {
    todo!("build pytest contract suite spec") // stub-until: P3
}

pub fn eval_python_semantics(_input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
    todo!("evaluate Python semantic diagnostics") // stub-until: P3
}
