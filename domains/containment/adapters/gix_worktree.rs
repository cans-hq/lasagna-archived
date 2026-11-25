use std::path::{Path, PathBuf};

use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, QuarantineManifest, UnitScopeSpec};
use kernel_ir::idl::workspace::DomainManifest;
use plugin_abi::idl::hooks::{PluginErr, ScopeVerifyHook};

use crate::flow::guard_scope::{
    read_dirty_paths, read_head_sha, verify_l0_hard_locks, verify_l6_scope_and_locks_batch,
    ContainmentError, ContainmentPorts,
};
use crate::ports::git_containment::{ContainmentFault, SignerVerifyPort, WorktreePort};

#[derive(Debug, Default)]
pub struct GixWorktreeAdapter;

impl WorktreePort for GixWorktreeAdapter {
    fn acquire_lock(&self, _lock_path: &Path) -> Result<(), ContainmentFault> {
        Err(ContainmentFault::NotImplemented)
    }

    fn release_lock(&self, _lock_path: &Path) -> Result<(), ContainmentFault> {
        Err(ContainmentFault::NotImplemented)
    }

    fn head_sha(&self, _root: &Path) -> Result<String, ContainmentFault> {
        Err(ContainmentFault::NotImplemented)
    }

    fn dirty_files(&self, _root: &Path) -> Result<Vec<PathBuf>, ContainmentFault> {
        Err(ContainmentFault::NotImplemented)
    }

    fn is_clean(&self, _root: &Path) -> Result<bool, ContainmentFault> {
        Err(ContainmentFault::NotImplemented)
    }

    fn hash_diff(&self, _root: &Path, _anchor_sha: &str) -> Result<[u8; 32], ContainmentFault> {
        Err(ContainmentFault::NotImplemented)
    }

    fn move_to_quarantine(
        &self,
        _root: &Path,
        _paths: &[PathBuf],
        _quarantine_dir: &Path,
    ) -> Result<QuarantineManifest, ContainmentFault> {
        Err(ContainmentFault::NotImplemented)
    }

    fn restore_from_quarantine(
        &self,
        _root: &Path,
        _quarantine_dir: &Path,
        _quarantine_id: &str,
    ) -> Result<QuarantineManifest, ContainmentFault> {
        Err(ContainmentFault::NotImplemented)
    }

    fn checkout_restore(
        &self,
        _root: &Path,
        _anchor_sha: &str,
        _unit_root: &Path,
    ) -> Result<(), ContainmentFault> {
        Err(ContainmentFault::NotImplemented)
    }

    fn sync_harnesses_batch(&self, _updates: &[(PathBuf, String)]) -> Result<(), ContainmentFault> {
        Err(ContainmentFault::NotImplemented)
    }
}

#[derive(Debug, Default)]
pub struct SshSignerAdapter;

impl SignerVerifyPort for SshSignerAdapter {
    fn verify_signature(
        &self,
        _allowed_signers: &Path,
        _sig_path: Option<&Path>,
        _payload: &[u8],
    ) -> Result<String, ContainmentFault> {
        Err(ContainmentFault::NotImplemented)
    }

    fn write_manifest_atomic(
        &self,
        _manifest_path: &Path,
        _manifest: &DomainManifest,
    ) -> Result<(), ContainmentFault> {
        Err(ContainmentFault::NotImplemented)
    }

    fn write_manifests_batch(
        &self,
        _updates: &[(PathBuf, DomainManifest)],
    ) -> Result<(), ContainmentFault> {
        Err(ContainmentFault::NotImplemented)
    }
}

#[derive(Debug, Default)]
pub struct GixScopeHook;

impl ScopeVerifyHook for GixScopeHook {
    fn verify_l0_hard_locks(&self, root: &Path, hard_locks: &[String]) -> Result<Vec<Diagnostic>, PluginErr> {
        let ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
        verify_l0_hard_locks(root, hard_locks, &ports).map_err(err_to_plugin)
    }

    fn verify_l6_scope_batch(
        &self,
        root: &Path,
        scope: &ExecutionScope,
        units: &[UnitScopeSpec],
        legacy_paths: &[PathBuf],
    ) -> Result<Vec<Diagnostic>, PluginErr> {
        let ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
        verify_l6_scope_and_locks_batch(root, scope, units, legacy_paths, &ports).map_err(err_to_plugin)
    }

    fn dirty_paths(&self, root: &Path, _base_ref: Option<&str>) -> Result<Vec<String>, PluginErr> {
        let ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
        read_dirty_paths(root, &ports).map_err(err_to_plugin)
    }

    fn head_metadata(&self, root: &Path) -> Result<(String, String), PluginErr> {
        let ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
        let sha = read_head_sha(root, &ports).map_err(err_to_plugin)?;
        Ok(("HEAD".into(), sha))
    }
}

fn err_to_plugin(e: ContainmentError) -> PluginErr {
    PluginErr { code: "CONTAINMENT_FAULT".into(), message: format!("{e:?}") }
}

pub fn gix_containment_ports<'a>(
    worktree: &'a GixWorktreeAdapter,
    signer: &'a SshSignerAdapter,
) -> ContainmentPorts<'a> {
    ContainmentPorts { worktree, signer }
}
