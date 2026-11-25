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
    dag::compute_contract_diff(base_ref, target, allow_contract_change, snap, blobs)
}

pub fn evaluate_batch(batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
    let mut diags = dag::evaluate_batch(batch, cfg);
    for m in batch {
        diags.extend(purity::evaluate_core_purity(m, cfg));
    }
    diags
}
