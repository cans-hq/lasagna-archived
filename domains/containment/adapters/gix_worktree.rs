use std::path::{Path, PathBuf};

use kernel_ir::idl::telemetry::QuarantineManifest;
use kernel_ir::idl::workspace::DomainManifest;

pub use crate::core::scope_guard::ContainmentError;
pub use crate::ports::git_containment::{SignerVerifyPort, WorktreePort};

#[derive(Debug, Default)]
pub struct GixWorktreeAdapter;

impl WorktreePort for GixWorktreeAdapter {
    fn acquire_lock(&self, _lock_path: &Path) -> Result<(), ContainmentError> {
        Err(ContainmentError::NotImplemented)
    }

    fn release_lock(&self, _lock_path: &Path) -> Result<(), ContainmentError> {
        Err(ContainmentError::NotImplemented)
    }

    fn head_sha(&self, _root: &Path) -> Result<String, ContainmentError> {
        Err(ContainmentError::NotImplemented)
    }

    fn dirty_files(&self, _root: &Path) -> Result<Vec<PathBuf>, ContainmentError> {
        Err(ContainmentError::NotImplemented)
    }

    fn move_to_quarantine(
        &self,
        _root: &Path,
        _paths: &[PathBuf],
        _quarantine_dir: &Path,
    ) -> Result<QuarantineManifest, ContainmentError> {
        Err(ContainmentError::NotImplemented)
    }

    fn checkout_restore(
        &self,
        _root: &Path,
        _anchor_sha: &str,
        _unit_root: &Path,
    ) -> Result<(), ContainmentError> {
        Err(ContainmentError::NotImplemented)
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
    ) -> Result<String, ContainmentError> {
        Err(ContainmentError::NotImplemented)
    }

    fn write_manifest_atomic(
        &self,
        _manifest_path: &Path,
        _manifest: &DomainManifest,
    ) -> Result<(), ContainmentError> {
        Err(ContainmentError::NotImplemented)
    }
}
