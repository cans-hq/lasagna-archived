use std::path::{Path, PathBuf};

use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, QuarantineManifest, UnitScopeSpec};
use kernel_ir::idl::workspace::DomainManifest;
use plugin_abi::idl::hooks::{PluginErr, ScopeVerifyHook};

use crate::flow::guard_scope::ContainmentPorts;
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
    fn verify_l0_hard_locks(&self, _root: &Path, _hard_locks: &[String]) -> Result<Vec<Diagnostic>, PluginErr> {
        todo!("verify L0 hard locks via gix worktree adapter")
    }

    fn verify_l6_scope_batch(
        &self,
        _root: &Path,
        _scope: &ExecutionScope,
        _units: &[UnitScopeSpec],
        _legacy_paths: &[PathBuf],
    ) -> Result<Vec<Diagnostic>, PluginErr> {
        todo!("verify L6 scope batch via gix worktree adapter")
    }

    fn dirty_paths(&self, _root: &Path, _base_ref: Option<&str>) -> Result<Vec<String>, PluginErr> {
        todo!("read dirty paths via gix worktree adapter")
    }

    fn head_metadata(&self, _root: &Path) -> Result<(String, String), PluginErr> {
        todo!("read HEAD metadata via gix worktree adapter")
    }
}

pub fn gix_containment_ports<'a>(
    worktree: &'a GixWorktreeAdapter,
    signer: &'a SshSignerAdapter,
) -> ContainmentPorts<'a> {
    ContainmentPorts { worktree, signer }
}
