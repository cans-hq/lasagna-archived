use std::path::{Path, PathBuf};
use kernel_ir::idl::audit::QuarantineManifest;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::DomainManifest;
/// BLAKE3 stamp of the last kernel-written repo map, written by
/// `write_repo_map_atomic` next to the map itself. A working-tree repo map
/// whose digest matches this stamp is kernel-produced; anything else is a
/// hand edit and trips `REPO_MAP_TAMPER` (Exit 6) at L6.
pub const REPO_MAP_STAMP_REL: &str = ".lasagna/cache/repo_map.blake3";
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContainmentFault {
    #[allow(dead_code)]
    NotImplemented,
    #[allow(dead_code)]
    HardLockTamper(PathBuf),
    #[allow(dead_code)]
    ScopeViolation(PathBuf),
    #[allow(dead_code)]
    DirtyTreeRequiresForce,
    #[allow(dead_code)]
    GateBlocked(Vec<Diagnostic>),
    SignatureRequired(String),
    SignatureInvalid(String),
    GitFault(String),
    LockBusy,
}
#[derive(Debug, Clone, Default)]
pub struct DirtyState {
    pub dirty: Vec<PathBuf>,
    pub added: Vec<PathBuf>,
}
pub trait WorktreePort: Send + Sync {
    fn acquire_lock(&self, lock_path: &Path) -> Result<(), ContainmentFault>;
    fn release_lock(&self, lock_path: &Path) -> Result<(), ContainmentFault>;
    fn head_sha(&self, root: &Path) -> Result<String, ContainmentFault>;
    fn head_branch(&self, root: &Path) -> Result<String, ContainmentFault>;
    fn dirty_state(&self, root: &Path) -> Result<DirtyState, ContainmentFault>;
    fn dirty_files(&self, root: &Path) -> Result<Vec<PathBuf>, ContainmentFault> {
        let state = self.dirty_state(root)?;
        let mut all = state.dirty;
        all.extend(state.added);
        all.sort();
        all.dedup();
        Ok(all)
    }
    fn is_clean(&self, root: &Path) -> Result<bool, ContainmentFault>;
    fn hash_diff(&self, root: &Path, anchor_sha: &str) -> Result<[u8; 32], ContainmentFault>;
    fn move_to_quarantine(
        &self,
        root: &Path,
        paths: &[PathBuf],
        quarantine_dir: &Path,
        legacy_paths: &[PathBuf],
        auto_purge_patterns: &[String],
        hard_control_locks: &[String],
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
    fn read_head_blob(&self, root: &Path, path: &Path) -> Result<Vec<u8>, ContainmentFault>;
    /// Read a file from the working tree (bounded); lets `flow/` compare the
    /// HEAD and on-disk versions of control files without touching `std::fs`.
    fn read_worktree_blob(&self, root: &Path, path: &Path) -> Result<Vec<u8>, ContainmentFault>;
    /// BLAKE3 hex stamp of the last kernel-written repo map, if one exists.
    /// Default: read `REPO_MAP_STAMP_REL` through `read_worktree_blob`;
    /// a missing or unreadable stamp is `Ok(None)` (fail closed — the map
    /// is then never exempt). Adapters with in-memory state override this.
    fn repo_map_stamp(&self, root: &Path) -> Result<Option<String>, ContainmentFault> {
        match self.read_worktree_blob(root, Path::new(REPO_MAP_STAMP_REL)) {
            Ok(bytes) => Ok(String::from_utf8(bytes)
                .ok()
                .map(|text| text.trim().to_string())
                .filter(|text| !text.is_empty())),
            Err(_) => Ok(None),
        }
    }
    fn tracked_files(&self, root: &Path) -> Result<Vec<PathBuf>, ContainmentFault>;
    fn diff_names(&self, root: &Path, base_ref: &str) -> Result<Vec<String>, ContainmentFault>;
    fn sync_harnesses_batch(
        &self,
        updates: &[(PathBuf, String)],
        fence_begin: &str,
        fence_end: &str,
    ) -> Result<(), ContainmentFault>;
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
