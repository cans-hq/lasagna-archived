use std::path::{Path, PathBuf};

use kernel_ir::idl::audit::QuarantineManifest;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::DomainManifest;

/// Port-level containment fault. Declared `pub` so the (crate-private) port
/// traits can mention it in `pub` adapter method signatures without tripping
/// the `private_interfaces` lint; the `ports` module itself stays
/// crate-private, so the type never escapes the crate boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContainmentFault {
    /// Reserved policy-deferral channel (no P3 adapter defers today).
    #[allow(dead_code)]
    NotImplemented,
    /// Reserved lockfile-tamper channel for ports that detect tamper
    /// directly; flow-level detection constructs the flow error today.
    #[allow(dead_code)]
    HardLockTamper(PathBuf),
    /// Reserved out-of-scope-write channel for ports that enforce scope
    /// directly; flow-level detection constructs the flow error today.
    #[allow(dead_code)]
    ScopeViolation(PathBuf),
    /// Reserved dirty-tree channel for ports that gate restores directly;
    /// flow-level `DirtyTreeRequiresForce` is constructed today.
    #[allow(dead_code)]
    DirtyTreeRequiresForce,
    /// Reserved gate-blocked channel for ports that surface lifecycle gate
    /// diagnostics directly; flow-level `*GateBlocked` errors are constructed
    /// today.
    #[allow(dead_code)]
    GateBlocked(Vec<Diagnostic>),
    SignatureRequired(String),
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
