use std::path::PathBuf;

use kernel_ir::idl::module_ir::{DomainGraph, ParsedModule};
use kernel_ir::idl::reports::ContractDiffReport;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use serde_json::Value;

pub fn has_domain_cycles(_graph: &DomainGraph) -> bool {
    todo!("run tarjan_scc on DomainGraph")
}

pub fn evaluate_batch(_batch: &[ParsedModule], _cfg: &Value) -> Vec<Diagnostic> {
    todo!("evaluate DAG and purity rules across ParsedModule batch")
}

pub fn compute_contract_diff(
    _base_ref: &str,
    _target: Option<&str>,
    _allow_contract_change: bool,
    _snap: &WorkspaceSnapshot,
    _base_blobs: Result<Vec<(PathBuf, Vec<u8>)>, String>,
) -> ContractDiffReport {
    todo!("compute semantic AST diff and consumer blast radius") // stub-until: P3
}
