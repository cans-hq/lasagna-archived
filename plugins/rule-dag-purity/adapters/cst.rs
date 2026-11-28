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
