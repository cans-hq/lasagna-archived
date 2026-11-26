use std::path::PathBuf;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::reports::ContractDiffReport;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use serde_json::Value;

use crate::core::{dag, purity};
use crate::ports::ContractDiffGitPort;

pub fn diff_contracts(
    base_ref: &str, target: Option<&str>, allow_contract_change: bool, snap: &WorkspaceSnapshot, port: &dyn ContractDiffGitPort,
) -> ContractDiffReport {
    let paths: Vec<PathBuf> = snap.units.values()
        .filter(|u| u.manifest.kind == Some(kernel_ir::idl::workspace::UnitKind::Contract))
        .flat_map(|u| u.layers.values().flatten().cloned())
        .collect();
    let blobs = port.read_base_blobs(base_ref, &paths);
    let root = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let live = port.read_live_blobs(&root, &paths);
    dag::compute_contract_diff(base_ref, target, allow_contract_change, snap, blobs, live)
}

pub fn evaluate_dag(batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
    dag::evaluate_batch(batch, cfg)
}

pub fn evaluate_purity(batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for m in batch {
        diags.extend(purity::evaluate_core_purity(m, cfg));
    }
    diags
}
