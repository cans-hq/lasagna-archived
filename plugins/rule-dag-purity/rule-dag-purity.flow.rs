use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::reports::ContractDiffReport;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use plugin_abi::idl::hooks::RuleEvalInput;

use crate::core::{dag, purity};
use crate::ports::ContractDiffGitPort;

pub fn diff_contracts(
    base_ref: &str, target: Option<&str>, allow_contract_change: bool, snap: &WorkspaceSnapshot, port: &dyn ContractDiffGitPort,
) -> ContractDiffReport {
    // Resolve the target contract and scope the blob reads to exactly its
    // own files (explicit target, else the first contract in
    // `snap.contracts`, else an aggregate of every contract unit). Reading
    // base blobs for ALL contract units while hashing live bytes only for
    // the target made every multi-contract repo report false drift on a
    // clean tree: the two ABI hashes summed different file sets.
    let (target_id, contract_paths) = dag::contract_diff_scope(target, snap);
    let root = snap.repo_root.clone();
    let blobs = port.read_base_blobs(&root, base_ref, &contract_paths);
    let live = port.read_live_blobs(&root, &contract_paths);
    dag::compute_contract_diff(
        base_ref,
        &target_id,
        allow_contract_change,
        snap,
        contract_paths,
        blobs,
        live,
    )
}

/// DAG-law rules (cross-domain imports, cycles, legacy contagion, dead
/// exports, reachability, blast radius, consumer parity): the typed
/// `RuleEvalInput` (snapshot / graph / import edges) flows straight into
/// the core — no JSON re-serialization (WO A2 task 1).
pub fn evaluate_dag(batch: &[ParsedModule], input: &RuleEvalInput<'_>) -> Vec<Diagnostic> {
    dag::evaluate_batch(batch, input)
}

/// AST purity rules: same typed input; the `RuleCtx` is built once per
/// batch and reused across every module.
pub fn evaluate_purity(batch: &[ParsedModule], input: &RuleEvalInput<'_>) -> Vec<Diagnostic> {
    let ctx = crate::core::context::RuleCtx::new(input);
    let mut diags = Vec::new();
    for m in batch {
        diags.extend(purity::evaluate_module_purity(&ctx, m));
    }
    diags
}
