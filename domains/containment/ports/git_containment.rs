use std::path::{Path, PathBuf};

use kernel_ir::idl::telemetry::QuarantineManifest;
use kernel_ir::idl::workspace::DomainManifest;

use crate::core::scope_guard::ContainmentError;

pub trait WorktreePort: Send + Sync {
    fn acquire_lock(&self, lock_path: &Path) -> Result<(), ContainmentError>;
    fn release_lock(&self, lock_path: &Path) -> Result<(), ContainmentError>;
    fn head_sha(&self, root: &Path) -> Result<String, ContainmentError>;
    fn dirty_files(&self, root: &Path) -> Result<Vec<PathBuf>, ContainmentError>;
    fn move_to_quarantine(
        &self,
        root: &Path,
        paths: &[PathBuf],
        quarantine_dir: &Path,
    ) -> Result<QuarantineManifest, ContainmentError>;
    fn checkout_restore(
        &self,
        root: &Path,
        anchor_sha: &str,
        unit_root: &Path,
    ) -> Result<(), ContainmentError>;
}

pub trait SignerVerifyPort: Send + Sync {
    fn verify_signature(
        &self,
        allowed_signers: &Path,
        sig_path: Option<&Path>,
        payload: &[u8],
    ) -> Result<String, ContainmentError>;
    fn write_manifest_atomic(
        &self,
        manifest_path: &Path,
        manifest: &DomainManifest,
    ) -> Result<(), ContainmentError>;
}
