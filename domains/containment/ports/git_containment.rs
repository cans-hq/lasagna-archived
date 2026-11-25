use std::path::{Path, PathBuf};

use kernel_ir::idl::audit::QuarantineManifest;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::DomainManifest;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ContainmentFault {
    NotImplemented,
    HardLockTamper(PathBuf),
    ScopeViolation(PathBuf),
    DirtyTreeRequiresForce,
    GateBlocked(Vec<Diagnostic>),
    SignatureRequired,
    SignatureInvalid(String),
    GitFault(String),
    LockBusy,
}

pub trait WorktreePort: Send + Sync {
    fn acquire_lock(&self, lock_path: &Path) -> Result<(), ContainmentFault>;
    fn release_lock(&self, lock_path: &Path) -> Result<(), ContainmentFault>;
    fn head_sha(&self, root: &Path) -> Result<String, ContainmentFault>;
    fn dirty_files(&self, root: &Path) -> Result<Vec<PathBuf>, ContainmentFault>;
    fn is_clean(&self, root: &Path) -> Result<bool, ContainmentFault>;
    fn hash_diff(&self, root: &Path, anchor_sha: &str) -> Result<[u8; 32], ContainmentFault>;
    fn move_to_quarantine(
        &self,
        root: &Path,
        paths: &[PathBuf],
        quarantine_dir: &Path,
    ) -> Result<QuarantineManifest, ContainmentFault>;
    fn restore_from_quarantine(
        &self,
        root: &Path,
        quarantine_dir: &Path,
        quarantine_id: &str,
    ) -> Result<QuarantineManifest, ContainmentFault>;
    fn checkout_restore(
        &self,
        root: &Path,
        anchor_sha: &str,
        unit_root: &Path,
    ) -> Result<(), ContainmentFault>;
    fn sync_harnesses_batch(&self, updates: &[(PathBuf, String)]) -> Result<(), ContainmentFault>;
    fn write_repo_map_atomic(&self, path: &Path, content: &str) -> Result<(), ContainmentFault>;
}

pub trait SignerVerifyPort: Send + Sync {
    fn verify_signature(
        &self,
        allowed_signers: &Path,
        sig_path: Option<&Path>,
        payload: &[u8],
    ) -> Result<String, ContainmentFault>;
    fn write_manifest_atomic(
        &self,
        manifest_path: &Path,
        manifest: &DomainManifest,
    ) -> Result<(), ContainmentFault>;
    fn write_manifests_batch(
        &self,
        updates: &[(PathBuf, DomainManifest)],
    ) -> Result<(), ContainmentFault>;
}
