use std::path::{Path, PathBuf};
use kernel_ir::idl::audit::QuarantineManifest;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::DomainManifest;
/// BLAKE3 stamp of the last kernel-written repo map, written by
/// `write_repo_map_atomic` next to the map itself. A working-tree repo map
/// whose digest matches this stamp is kernel-produced; anything else is a
/// hand edit and trips `REPO_MAP_TAMPER` (Exit 6) at L6.
pub const REPO_MAP_STAMP_REL: &str = ".lasagna/cache/repo_map.blake3";
/// Kernel sync-fence metadata (`containment.sync` in `lasagna.yaml`),
/// read through the worktree port. `lib.rs` owns no YAML parsing — the
/// adapter/port layer is the single reader of the raw config bytes.
#[derive(Debug, Clone)]
pub struct SyncFenceConfig {
    pub fence_begin: String,
    pub fence_end: String,
    pub targets: Vec<PathBuf>,
}
impl Default for SyncFenceConfig {
    fn default() -> Self {
        Self {
            fence_begin: crate::core::scope_guard::SYNC_FENCE_BEGIN.to_string(),
            fence_end: crate::core::scope_guard::SYNC_FENCE_END.to_string(),
            targets: Vec::new(),
        }
    }
}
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
    /// Files under `unit_root` as they exist at `anchor_sha` (read-only
    /// in-process walk), minus every `keep` path (e.g. `manifest.yaml`).
    /// Feeds `demote --restore`'s system-git checkout path list.
    fn anchor_unit_paths(
        &self,
        root: &Path,
        anchor_sha: &str,
        unit_root: &Path,
        keep: &[PathBuf],
    ) -> Result<Vec<PathBuf>, ContainmentFault> {
        let _ = (root, anchor_sha, unit_root, keep);
        Err(ContainmentFault::NotImplemented)
    }
    /// System `git checkout <sha> -- <paths>` mutation (binary resolved via
    /// `which`, bounded by `wait-timeout`, zero shell). Batched internally.
    fn checkout_paths_at(
        &self,
        root: &Path,
        sha: &str,
        paths: &[PathBuf],
    ) -> Result<(), ContainmentFault> {
        let _ = (root, sha, paths);
        Err(ContainmentFault::NotImplemented)
    }
    /// Paths under `unit_root` present at `to_ref` but absent at
    /// `from_sha` — the zombie files a restore must delete.
    fn diff_added_paths(
        &self,
        root: &Path,
        from_sha: &str,
        to_ref: &str,
        unit_root: &Path,
    ) -> Result<Vec<PathBuf>, ContainmentFault> {
        let _ = (root, from_sha, to_ref, unit_root);
        Err(ContainmentFault::NotImplemented)
    }
    /// Delete files from both the working tree and the git index
    /// (`git rm -f -- <paths>`), then prune directories the deletions
    /// emptied.
    fn remove_from_disk_and_index(
        &self,
        root: &Path,
        paths: &[PathBuf],
    ) -> Result<(), ContainmentFault> {
        let _ = (root, paths);
        Err(ContainmentFault::NotImplemented)
    }
    /// BLAKE3 over the sorted `<from_sha>..<to_ref>` change list under
    /// `unit_root` (path + blob ids per side): the pre-restore diff hash
    /// captured before any mutation, for the audit trail.
    fn tree_diff_hash(
        &self,
        root: &Path,
        from_sha: &str,
        to_ref: &str,
        unit_root: &Path,
    ) -> Result<[u8; 32], ContainmentFault> {
        let _ = (root, from_sha, to_ref, unit_root);
        Err(ContainmentFault::NotImplemented)
    }
    /// Kernel sync-fence metadata, parsed from the raw `lasagna.yaml` bytes
    /// through `read_worktree_blob` (adapters own all I/O). Any read or
    /// parse fault fails closed to the caller; `lib.rs` never re-parses the
    /// config or hardcodes sync-target fallbacks.
    fn read_sync_fence(&self, root: &Path) -> Result<SyncFenceConfig, ContainmentFault> {
        let bytes = self.read_worktree_blob(root, Path::new("lasagna.yaml"))?;
        let raw = String::from_utf8(bytes).map_err(|err| {
            ContainmentFault::GitFault(format!("lasagna.yaml is not valid UTF-8: {err}"))
        })?;
        let cfg: kernel_ir::idl::config::ResolvedGlobalConfig =
            serde_yml::from_str(&raw).map_err(|err| {
                ContainmentFault::GitFault(format!("lasagna.yaml parse fault: {err}"))
            })?;
        Ok(SyncFenceConfig {
            fence_begin: cfg.containment.sync.fence_begin,
            fence_end: cfg.containment.sync.fence_end,
            targets: cfg
                .containment
                .sync
                .targets
                .into_iter()
                .map(|target| target.file)
                .collect(),
        })
    }
    /// Write fully rendered harness bodies (the SyncPlugin already
    /// injected its fence into the existing content; the adapter only
    /// persists the bytes atomically).
    fn sync_harnesses_batch(
        &self,
        updates: &[(PathBuf, String)],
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
