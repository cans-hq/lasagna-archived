//! CST adapter (p3 workorder Agent 3, D1): the structural contract-ABI
//! comparison bridge. The tree-sitter parsing and the ABI hash stream
//! live in ONE shared home — `plugin_abi::idl::abi_hash`, exposed
//! additively by the Agent 1 lane — so the pipeline snapshot assembler
//! (`ContractState.abi_hash`) and this plugin's `compute_contract_diff`
//! converge on one algorithm and agree on every hash by construction;
//! the pipeline and this crate both consume it, and neither keeps a
//! private copy.
//!
//! What stays local is the per-file drift SUMMARY: naming the symbols
//! whose signature/type hash changed between two structural export
//! sets (the shared helper returns the sets, not the diff narrative).
//!
//! Residual (Agent 1 lane, additive-only file): the shared helper's
//! `decl_signature` still cuts at the first `{` (`text.find('{')`), so
//! Python function bodies (brace-free `def` headers) hash whole; the
//! body-node cut belongs in the shared helper, which this crate may
//! not edit under the p3 parallel file-scope law.

use plugin_abi::idl::abi_hash::AbiExport;

/// Structural signature drift between two export sets: same-name symbols
/// whose signature or type hash changed, plus added/removed symbols.
/// Replaces the retired regex/token-splitting `symbol_signatures` walk
/// (WO A2 task 2).
pub(crate) fn structural_signature_drift(
    old: &[AbiExport],
    new: &[AbiExport],
) -> Vec<String> {
    let mut drifted: Vec<String> = Vec::new();
    for export in new {
        match old
            .iter()
            .find(|candidate| candidate.name == export.name)
        {
            Some(existing) if existing.sig_hash != export.sig_hash || existing.type_hash != export.type_hash => {
                drifted.push(format!("{} (changed)", export.name))
            }
            None => drifted.push(format!("{} (added)", export.name)),
            _ => {}
        }
    }
    for export in old {
        if !new.iter().any(|candidate| candidate.name == export.name) {
            drifted.push(format!("{} (removed)", export.name));
        }
    }
    drifted.sort();
    drifted.dedup();
    drifted.truncate(8);
    drifted
}
