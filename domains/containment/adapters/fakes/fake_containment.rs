// lasagna-ignore: ctx-bpe/token-budget (reason: test fake mirrors the full WorktreePort trait surface in one file; split rides the P4 fakes reorg, until: P4, approved_by: p3-remediation)

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use kernel_ir::idl::audit::{QuarantineEntry, QuarantineManifest};
use kernel_ir::idl::workspace::DomainManifest;

use crate::core::quarantine::classify_quarantine_reason;
use crate::ports::git_containment::{
    ContainmentFault, DirtyState, SignerVerifyPort, WorktreePort,
};

fn poison<T>(_: T) -> ContainmentFault {
    ContainmentFault::GitFault("fake lock poisoned".into())
}

#[derive(Default)]
pub struct FakeWorktreeAdapter {
    pub head_sha: String,
    pub dirty: Vec<PathBuf>,
    pub restored: Mutex<Vec<String>>,
    pub lock: Mutex<Option<PathBuf>>,
    pub quarantine: Mutex<Vec<QuarantineManifest>>,
    pub harness_writes: Mutex<Vec<(PathBuf, String)>>,
    pub repo_map: Mutex<Option<String>>,
    pub repo_map_stamp: Mutex<Option<String>>,
    /// In-memory hard-lock digest ledger + fence stamp: the fake mirrors
    /// the gix adapter's on-disk ledger/stamp files so L0 ledger and
    /// fence-stamp logic is exercisable without a git repo (WO Agent 2).
    pub hard_lock_ledger: Mutex<Vec<crate::ports::git_containment::HardLockLedgerEntry>>,
    pub sync_fence_stamp: Mutex<Option<String>>,
    /// Paths rewound (`checkout_paths_at`) and deleted
    /// (`remove_from_disk_and_index`) by restore-path tests: the fake has
    /// no git index, so the recorded paths ARE its observable restore
    /// surface (`dirty` is a plain snapshot Vec, not mutable state).
    pub rewound: Mutex<Vec<PathBuf>>,
    /// In-memory file overlay for `read_worktree_blob` / `read_head_blob`:
    /// L0 tests supply the control plane, the fenced harness and the stamp
    /// bytes without any git repository.
    pub blobs: Mutex<Vec<(PathBuf, Vec<u8>)>>,
}

impl FakeWorktreeAdapter {
    fn overlay(&self, path: &Path) -> Option<Vec<u8>> {
        self.blobs
            .lock()
            .ok()?
            .iter()
            .find(|(blob_path, _)| blob_path == path)
            .map(|(_, bytes)| bytes.clone())
    }
}

impl WorktreePort for FakeWorktreeAdapter {
    fn acquire_lock(&self, lock_path: &Path) -> Result<(), ContainmentFault> {
        let mut lock = self
            .lock
            .lock()
            .map_err(|_| ContainmentFault::GitFault("fake lock poisoned".into()))?;
        if lock.is_some() {
            return Err(ContainmentFault::LockBusy);
        }
        *lock = Some(lock_path.to_path_buf());
        Ok(())
    }

    fn release_lock(&self, lock_path: &Path) -> Result<(), ContainmentFault> {
        let mut lock = self
            .lock
            .lock()
            .map_err(|_| ContainmentFault::GitFault("fake lock poisoned".into()))?;
        if lock.as_deref() == Some(lock_path) {
            *lock = None;
        }
        Ok(())
    }

    fn head_sha(&self, _root: &Path) -> Result<String, ContainmentFault> {
        Ok(self.head_sha.clone())
    }

    fn head_branch(&self, _root: &Path) -> Result<String, ContainmentFault> {
        Ok(String::new())
    }

    fn dirty_state(&self, _root: &Path) -> Result<DirtyState, ContainmentFault> {
        Ok(DirtyState { dirty: self.dirty.clone(), added: Vec::new() })
    }

    fn dirty_files(&self, _root: &Path) -> Result<Vec<PathBuf>, ContainmentFault> {
        Ok(self.dirty.clone())
    }

    
    
    fn move_to_quarantine(
        &self,
        _root: &Path,
        paths: &[PathBuf],
        quarantine_dir: &Path,
        legacy_paths: &[PathBuf],
        auto_purge_patterns: &[String],
        hard_control_locks: &[String],
    ) -> Result<QuarantineManifest, ContainmentFault> {
        let mut quarantine = self
            .quarantine
            .lock()
            .map_err(|_| ContainmentFault::GitFault("fake quarantine poisoned".into()))?;
        let quarantine_id = format!("q_fake_{}", quarantine.len());
        let entries: Vec<QuarantineEntry> = paths
            .iter()
            .filter(|path| !path.as_os_str().is_empty())
            .map(|path| {
                let path_bytes = path.to_string_lossy().into_owned().into_bytes();
                let mut hasher = blake3::Hasher::new();
                hasher.update(&path_bytes);
                QuarantineEntry {
                    original_path: path.clone(),
                    quarantined_path: quarantine_dir
                        .join(&quarantine_id)
                        .join(path),
                    pre_blake3: *hasher.finalize().as_bytes(),
                    bytes: path_bytes.len() as u64,
                    reason: classify_quarantine_reason(path, legacy_paths, auto_purge_patterns, hard_control_locks).to_string(),
                }
            })
            .collect();
        let manifest = QuarantineManifest {
            quarantine_id,
            timestamp_utc_ns: entries.len() as u64,
            entries,
        };
        quarantine.push(manifest.clone());
        Ok(manifest)
    }

    fn restore_from_quarantine(
        &self,
        _root: &Path,
        _quarantine_dir: &Path,
        quarantine_id: &str,
    ) -> Result<QuarantineManifest, ContainmentFault> {
        let quarantine = self
            .quarantine
            .lock()
            .map_err(|_| ContainmentFault::GitFault("fake quarantine poisoned".into()))?;
        let manifest = quarantine
            .iter()
            .find(|manifest| manifest.quarantine_id == quarantine_id)
            .cloned()
            .ok_or_else(|| {
                ContainmentFault::GitFault(format!("unknown quarantine id `{quarantine_id}`"))
            })?;
        let mut restored = self
            .restored
            .lock()
            .map_err(|_| ContainmentFault::GitFault("fake restored ledger poisoned".into()))?;
        for entry in &manifest.entries {
            restored.push(entry.original_path.to_string_lossy().into_owned());
        }
        Ok(manifest)
    }

    
    fn read_head_blob(&self, _root: &Path, path: &Path) -> Result<Vec<u8>, ContainmentFault> {
        match self.overlay(path) {
            Some(bytes) => Ok(bytes),
            None => Ok(Vec::new()),
        }
    }

    fn read_worktree_blob(&self, _root: &Path, path: &Path) -> Result<Vec<u8>, ContainmentFault> {
        if let Some(bytes) = self.overlay(path) {
            return Ok(bytes);
        }
        if path == Path::new("REPO_MAP.md") {
            if let Ok(repo_map) = self.repo_map.lock() {
                if let Some(content) = repo_map.as_ref() {
                    return Ok(content.clone().into_bytes());
                }
            }
        }
        Ok(Vec::new())
    }

    fn tracked_files(&self, _root: &Path) -> Result<Vec<PathBuf>, ContainmentFault> {
        Ok(Vec::new())
    }

    fn diff_names(&self, _root: &Path, _base_ref: &str) -> Result<Vec<String>, ContainmentFault> {
        Ok(Vec::new())
    }

    // WO Agent 2 (fake blind spot): the restore-path port methods default to
    // `Err(ContainmentFault::NotImplemented)` on the trait, so a fake used
    // by `run_demote_restore` tests faulted on every call. They are pure
    // ledger-shaped fakes now — no FS touched, everything recorded.
    fn anchor_unit_paths(
        &self,
        _root: &Path,
        _anchor_sha: &str,
        unit_root: &Path,
        keep: &[PathBuf],
    ) -> Result<Vec<PathBuf>, ContainmentFault> {
        let base = unit_root.to_path_buf();
        Ok(self
            .dirty
            .iter()
            .filter(|path| path.starts_with(&base) && !keep.contains(path))
            .cloned()
            .collect())
    }

    fn checkout_paths_at(
        &self,
        _root: &Path,
        _sha: &str,
        paths: &[PathBuf],
    ) -> Result<(), ContainmentFault> {
        // The fake has no git objects: the rewind is recorded, not applied
        // to a worktree (its `dirty` Vec is a read-only snapshot input).
        let mut rewound = self.rewound.lock().map_err(poison)?;
        rewound.extend_from_slice(paths);
        Ok(())
    }

    fn diff_added_paths(
        &self,
        _root: &Path,
        _from_sha: &str,
        _to_ref: &str,
        _unit_root: &Path,
    ) -> Result<Vec<PathBuf>, ContainmentFault> {
        Ok(Vec::new())
    }

    fn remove_from_disk_and_index(
        &self,
        _root: &Path,
        paths: &[PathBuf],
    ) -> Result<(), ContainmentFault> {
        let mut rewound = self.rewound.lock().map_err(poison)?;
        rewound.extend_from_slice(paths);
        Ok(())
    }

    fn tree_diff_hash(
        &self,
        _root: &Path,
        _from_sha: &str,
        _to_ref: &str,
        _unit_root: &Path,
    ) -> Result<[u8; 32], ContainmentFault> {
        let mut hasher = blake3::Hasher::new();
        for path in &self.dirty {
            hasher.update(path.to_string_lossy().as_bytes());
        }
        Ok(*hasher.finalize().as_bytes())
    }

    fn sync_harnesses_batch(
        &self,
        updates: &[(PathBuf, String)],
    ) -> Result<(), ContainmentFault> {
        match self.harness_writes.lock() {
            Ok(mut writes) => writes.extend_from_slice(updates),
            Err(_) => return Err(ContainmentFault::GitFault("fake harness slot poisoned".into())),
        }
        // Mirror the gix adapter: stamp the rendered fence body so the L0
        // inside-fence check is exercisable against the fake too.
        let digest = updates
            .iter()
            .find_map(|(_, body)| {
                crate::core::scope_guard::fence_body(
                    body.as_bytes(),
                    crate::core::scope_guard::SYNC_FENCE_BEGIN,
                    crate::core::scope_guard::SYNC_FENCE_END,
                )
                .map(|fenced| kernel_ir::idl::module_ir::hex_encode(blake3::hash(fenced).as_bytes()))
            })
            .map(|digest| digest.to_string());
        if let Some(digest) = digest {
            let mut stamp = self
                .sync_fence_stamp
                .lock()
                .map_err(|_| ContainmentFault::GitFault("fake fence stamp poisoned".into()))?;
            *stamp = Some(digest);
        }
        Ok(())
    }

    fn sync_fence_stamp(&self, _root: &Path) -> Result<Option<String>, ContainmentFault> {
        Ok(self
            .sync_fence_stamp
            .lock()
            .map_err(|_| ContainmentFault::GitFault("fake fence stamp poisoned".into()))?
            .clone())
    }

    fn inspect_hard_lock_artifacts(
        &self,
        _root: &Path,
        artifacts: &[PathBuf],
    ) -> Result<Vec<crate::ports::git_containment::HardLockArtifactState>, ContainmentFault> {
        // The fake has no FS: an artifact's "bytes" are its path text, so
        // the digest is stable per path. A tamper test pre-loads
        // `hard_lock_ledger` with a different digest for the same path and
        // asserts the L0 verdict flips.
        Ok(artifacts
            .iter()
            .map(|rel| {
                let path_text = rel.to_string_lossy().replace('\\', "/");
                crate::ports::git_containment::HardLockArtifactState {
                    digest: kernel_ir::idl::module_ir::hex_encode(
                        blake3::hash(path_text.as_bytes()).as_bytes(),
                    ),
                    bytes: path_text.len() as u64,
                    path: PathBuf::from(&path_text),
                }
            })
            .collect())
    }

    fn read_hard_lock_ledger(
        &self,
        _root: &Path,
    ) -> Result<Vec<crate::ports::git_containment::HardLockLedgerEntry>, ContainmentFault> {
        Ok(self
            .hard_lock_ledger
            .lock()
            .map_err(|_| ContainmentFault::GitFault("fake hard-lock ledger poisoned".into()))?
            .clone())
    }

    fn record_hard_lock_ledger(
        &self,
        _root: &Path,
        entries: &[crate::ports::git_containment::HardLockLedgerEntry],
    ) -> Result<(), ContainmentFault> {
        let mut ledger = self
            .hard_lock_ledger
            .lock()
            .map_err(|_| ContainmentFault::GitFault("fake hard-lock ledger poisoned".into()))?;
        *ledger = entries.to_vec();
        Ok(())
    }

    fn write_repo_map_atomic(&self, _path: &Path, content: &str) -> Result<(), ContainmentFault> {
        let mut repo_map = self
            .repo_map
            .lock()
            .map_err(|_| ContainmentFault::GitFault("fake repo-map slot poisoned".into()))?;
        *repo_map = Some(content.to_string());
        drop(repo_map);
        // Mirror the real adapter: a kernel-written map carries its BLAKE3
        // stamp, so flow-level digest exemption works under the fake too.
        let mut stamp = self
            .repo_map_stamp
            .lock()
            .map_err(|_| ContainmentFault::GitFault("fake repo-map stamp poisoned".into()))?;
        *stamp = Some(kernel_ir::idl::module_ir::hex_encode(
            blake3::hash(content.as_bytes()).as_bytes(),
        ));
        Ok(())
    }

    fn repo_map_stamp(&self, _root: &Path) -> Result<Option<String>, ContainmentFault> {
        Ok(self
            .repo_map_stamp
            .lock()
            .map_err(|_| ContainmentFault::GitFault("fake repo-map stamp poisoned".into()))?
            .clone())
    }
}

#[derive(Default)]
pub struct FakeSignerAdapter {
    pub allow_signature: bool,
    pub written: Mutex<Vec<DomainManifest>>,
    pub verified_payloads: Mutex<Vec<Vec<u8>>>,
}

impl SignerVerifyPort for FakeSignerAdapter {
    fn verify_signature(
        &self,
        _allowed_signers: &Path,
        _sig_path: Option<&Path>,
        payload: &[u8],
    ) -> Result<String, ContainmentFault> {
        let mut verified = self
            .verified_payloads
            .lock()
            .map_err(|_| ContainmentFault::GitFault("fake verifier ledger poisoned".into()))?;
        verified.push(payload.to_vec());
        drop(verified);
        if self.allow_signature {
            Ok("fake-principal@lasagna.test".to_string())
        } else {
            Err(ContainmentFault::SignatureInvalid(
                "fake signer deny (allow_signature = false)".to_string(),
            ))
        }
    }

    fn write_manifest_atomic(
        &self,
        _manifest_path: &Path,
        manifest: &DomainManifest,
    ) -> Result<(), ContainmentFault> {
        let mut written = self
            .written
            .lock()
            .map_err(|_| ContainmentFault::GitFault("fake written ledger poisoned".into()))?;
        written.push(manifest.clone());
        Ok(())
    }

    fn write_manifests_batch(
        &self,
        updates: &[(PathBuf, DomainManifest)],
    ) -> Result<(), ContainmentFault> {
        let mut written = self
            .written
            .lock()
            .map_err(|_| ContainmentFault::GitFault("fake written ledger poisoned".into()))?;
        for (_path, manifest) in updates {
            written.push(manifest.clone());
        }
        Ok(())
    }
}
