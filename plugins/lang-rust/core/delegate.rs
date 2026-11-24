use std::collections::BTreeMap;

use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{ContractState, UnitState};
use plugin_abi::idl::hooks::{CompilerSpec, SemanticEvalInput};

pub fn cargo_check_spec(unit: &UnitState) -> Option<CompilerSpec> {
    if unit.manifest.language != "rust" {
        return None;
    }
    Some(CompilerSpec {
        program: "cargo".into(),
        args: vec!["check".into(), "--message-format=json".into(), "-p".into(), unit.manifest.id.0.clone()],
        env: BTreeMap::new(),
        cwd: unit.root_dir.clone(),
    })
}

pub fn cargo_clippy_spec(unit: &UnitState) -> Option<CompilerSpec> {
    if unit.manifest.language != "rust" {
        return None;
    }
    Some(CompilerSpec {
        program: "cargo".into(),
        args: vec!["clippy".into(), "--message-format=json".into(), "-p".into(), unit.manifest.id.0.clone()],
        env: BTreeMap::new(),
        cwd: unit.root_dir.clone(),
    })
}

pub fn cargo_contract_test_spec(_contract: &ContractState) -> Option<CompilerSpec> {
    todo!("build cargo test spec for contract behavioral suite") // stub-until: P3
}

pub fn eval_rust_semantics(_input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
    todo!("evaluate Rust semantic purity, loop IO, and port boundaries") // stub-until: P3
}
