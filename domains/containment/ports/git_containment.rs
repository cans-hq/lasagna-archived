// lasagna-ignore: ctx-bpe/token-budget (reason: WorktreePort trait surface: one port declaration per flow consumer; split blocked until the P4 ports reorg, until: P4, approved_by: p3-remediation)
use std::path::{Path, PathBuf};
use kernel_ir::idl::audit::QuarantineManifest;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::DomainManifest;
/// BLAKE3 stamp of the last kernel-written repo map, written by
/// `write_repo_map_atomic` next to the map itself. A working-tree repo map
/// whose digest matches this stamp is kernel-produced; anything else is a
/// hand edit and trips `REPO_MAP_TAMPER` (Exit 6) at L6.
pub const REPO_MAP_STAMP_REL: &str = ".lasagna/cache/repo_map.blake3";
/// BLAKE3 stamp of the last kernel-rendered sync-fence body, written by the
/// worktree adapter whenever it persists harness bodies (mirroring
/// `repo_map.blake3`). L0 verifies BOTH the outside-fence parity AND this
/// inside-fence digest, so a rewrite of the fenced region alone (invisible
/// to the outside-parity check) trips `HARD_LOCK_TAMPER` (Exit 6).
pub const SYNC_FENCE_STAMP_REL: &str = ".lasagna/cache/sync_fence.blake3";
/// Digest ledger for gitignored hard-control artifacts under `.lasagna/**`
/// (baseline ratchet, allowed signers, audit log): one `digest bytes path`
/// line per artifact, recorded after every clean L0/L6 verification. Git
/// status never reports these files (`.lasagna/` is gitignored), so the
/// ledger is the only tamper baseline they have.
pub const HARD_LOCK_LEDGER_REL: &str = ".lasagna/cache/hard_lock_ledger.blake3";
/// On-disk state of one inspected hard-control artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HardLockArtifactState {
    pub path: PathBuf,
    /// BLAKE3 hex of the file bytes as found on disk.
    pub digest: String,
    pub bytes: u64,
}
/// One recorded ledger line for a previously inspected artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HardLockLedgerEntry {
    pub path: PathBuf,
    pub digest: String,
    pub bytes: u64,
}
impl HardLockLedgerEntry {
    /// Parse the ledger body: `digest bytes path` per line, sorted by path.
    /// A malformed line fails closed to a parse fault (the caller then treats
    /// the ledger as unreadable, never as "no artifacts tracked").
    pub fn parse(body: &str) -> Result<Vec<HardLockLedgerEntry>, ContainmentFault> {
        let mut out = Vec::new();
        for line in body.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let mut parts = line.splitn(3, ' ');
            let (Some(digest), Some(bytes), Some(path)) = (parts.next(), parts.next(), parts.next())
            else {
                return Err(ContainmentFault::GitFault(format!(
                    "hard-lock ledger line is malformed: `{line}`"
                )));
            };
            let bytes: u64 = bytes.parse().map_err(|err| {
                ContainmentFault::GitFault(format!(
                    "hard-lock ledger byte count is malformed: `{bytes}` ({err})"
                ))
            })?;
            out.push(HardLockLedgerEntry {
                path: PathBuf::from(path),
                digest: digest.to_string(),
                bytes,
            });
        }
        out.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(out)
    }
    /// Serialize the ledger body from sorted entries (inverse of `parse`).
    pub fn render(entries: &[HardLockLedgerEntry]) -> String {
        let mut sorted: Vec<&HardLockLedgerEntry> = entries.iter().collect();
        sorted.sort_by(|a, b| a.path.cmp(&b.path));
        let mut out = String::new();
        for entry in sorted {
            out.push_str(&format!(
                "{} {} {}\n",
                entry.digest,
                entry.bytes,
                entry.path.to_string_lossy().replace('\\', "/")
            ));
        }
        out
    }
}
/// Config-declared control-artifact paths (`telemetry.baseline_ratchet`,
/// `telemetry.allowed_signers`, `telemetry.audit_log`) that live under the
/// gitignored `.lasagna/**` root: exactly the hard-control files git status
/// cannot see. The port layer parses them from the raw control-plane bytes;
/// core/flow never hardcodes filenames.
#[derive(Debug, Clone, Default)]
pub struct ControlArtifactPaths {
    pub baseline_ratchet: Option<PathBuf>,
    pub allowed_signers: Option<PathBuf>,
    pub audit_log: Option<PathBuf>,
}
impl ControlArtifactPaths {
    /// The declared paths that live under the gitignored `.lasagna/` root,
    /// deduplicated and sorted (repo-relative, `/`-separated).
    pub fn under_lasagna(&self) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = [self.baseline_ratchet.clone(), self.allowed_signers.clone(), self.audit_log.clone()]
            .into_iter()
            .flatten()
            .filter(|path| {
                let text = path.to_string_lossy().replace('\\', "/");
                text == ".lasagna" || text.starts_with(".lasagna/")
            })
            .map(|path| PathBuf::from(path.to_string_lossy().replace('\\', "/")))
            .collect();
        out.sort();
        out.dedup();
        out
    }
}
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
        let bytes = self.read_worktree_blob(root, Path::new(crate::CONTROL_PLANE_REL))?;
        let raw = String::from_utf8(bytes).map_err(|err| {
            ContainmentFault::GitFault(format!("{} is not valid UTF-8: {err}", crate::CONTROL_PLANE_REL))
        })?;
        let cfg: kernel_ir::idl::config::ResolvedGlobalConfig =
            serde_yml::from_str(&raw).map_err(|err| {
                ContainmentFault::GitFault(format!("{} parse fault: {err}", crate::CONTROL_PLANE_REL))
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
    /// Config-declared control-artifact paths under `.lasagna/**`, parsed
    /// from the raw control-plane bytes through `read_worktree_blob`
    /// (same pattern as `read_sync_fence`; adapters own all I/O). Any read
    /// or parse fault fails closed to the caller.
    fn read_control_artifact_paths(&self, root: &Path) -> Result<ControlArtifactPaths, ContainmentFault> {
        let bytes = self.read_worktree_blob(root, Path::new(crate::CONTROL_PLANE_REL))?;
        let raw = String::from_utf8(bytes).map_err(|err| {
            ContainmentFault::GitFault(format!("{} is not valid UTF-8: {err}", crate::CONTROL_PLANE_REL))
        })?;
        let cfg: kernel_ir::idl::config::ResolvedGlobalConfig =
            serde_yml::from_str(&raw).map_err(|err| {
                ContainmentFault::GitFault(format!("{} parse fault: {err}", crate::CONTROL_PLANE_REL))
            })?;
        Ok(ControlArtifactPaths {
            baseline_ratchet: Some(cfg.pipeline.baseline_ratchet),
            allowed_signers: Some(cfg.telemetry.allowed_signers),
            audit_log: Some(cfg.telemetry.audit_log),
        })
    }
    /// Digest the given gitignored hard-control artifacts exactly as they
    /// sit on disk. Adapters own the hashing I/O; default fails closed.
    fn inspect_hard_lock_artifacts(
        &self,
        root: &Path,
        artifacts: &[PathBuf],
    ) -> Result<Vec<HardLockArtifactState>, ContainmentFault> {
        let _ = (root, artifacts);
        Err(ContainmentFault::NotImplemented)
    }
    /// The recorded hard-lock ledger entries (`HARD_LOCK_LEDGER_REL`), or
    /// an empty ledger on a fresh repo (adoption happens at the next
    /// record point). A malformed ledger fails closed to a fault.
    fn read_hard_lock_ledger(&self, root: &Path) -> Result<Vec<HardLockLedgerEntry>, ContainmentFault> {
        match self.read_worktree_blob(root, Path::new(HARD_LOCK_LEDGER_REL)) {
            Ok(bytes) => {
                let body = String::from_utf8(bytes).map_err(|err| {
                    ContainmentFault::GitFault(format!(
                        "hard-lock ledger is not valid UTF-8: {err}"
                    ))
                })?;
                HardLockLedgerEntry::parse(&body)
            }
            Err(_) => Ok(Vec::new()),
        }
    }
    /// Persist the hard-lock ledger after a clean verification (the only
    /// sanctioned record point — see `flow::guard_scope`).
    fn record_hard_lock_ledger(
        &self,
        root: &Path,
        entries: &[HardLockLedgerEntry],
    ) -> Result<(), ContainmentFault> {
        let _ = (root, entries);
        Err(ContainmentFault::NotImplemented)
    }
    /// BLAKE3 hex stamp of the last kernel-rendered sync-fence body
    /// (`SYNC_FENCE_STAMP_REL`), if one exists. A missing or unreadable
    /// stamp is `Ok(None)` — the fence then falls back to outside-parity
    /// only (fresh repos have no stamp yet).
    fn sync_fence_stamp(&self, root: &Path) -> Result<Option<String>, ContainmentFault> {
        match self.read_worktree_blob(root, Path::new(SYNC_FENCE_STAMP_REL)) {
            Ok(bytes) => Ok(String::from_utf8(bytes)
                .ok()
                .map(|text| text.trim().to_string())
                .filter(|text| !text.is_empty())),
            Err(_) => Ok(None),
        }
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
