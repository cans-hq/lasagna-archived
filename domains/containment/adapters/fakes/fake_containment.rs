
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use kernel_ir::idl::audit::{QuarantineEntry, QuarantineManifest};
use kernel_ir::idl::workspace::DomainManifest;

use crate::core::quarantine::classify_quarantine_reason;
use crate::ports::git_containment::{ContainmentFault, DirtyState, SignerVerifyPort, WorktreePort};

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

    fn is_clean(&self, _root: &Path) -> Result<bool, ContainmentFault> {
        Ok(self.dirty.is_empty())
    }

    fn hash_diff(&self, _root: &Path, anchor_sha: &str) -> Result<[u8; 32], ContainmentFault> {
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"fake-hash-diff-v1\n");
        hasher.update(anchor_sha.as_bytes());
        hasher.update(b"\n");
        for path in &self.dirty {
            hasher.update(path.to_string_lossy().as_bytes());
            hasher.update(b"\n");
        }
        Ok(*hasher.finalize().as_bytes())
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

    fn checkout_restore(
        &self,
        _root: &Path,
        anchor_sha: &str,
        unit_root: &Path,
    ) -> Result<(), ContainmentFault> {
        let mut restored = self
            .restored
            .lock()
            .map_err(|_| ContainmentFault::GitFault("fake restored ledger poisoned".into()))?;
        restored.push(format!("{anchor_sha}:{}", unit_root.display()));
        Ok(())
    }

    fn read_head_blob(&self, _root: &Path, path: &Path) -> Result<Vec<u8>, ContainmentFault> {
        let _ = path;
        Ok(Vec::new())
    }

    fn read_worktree_blob(&self, _root: &Path, path: &Path) -> Result<Vec<u8>, ContainmentFault> {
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

    fn sync_harnesses_batch(
        &self,
        updates: &[(PathBuf, String)],
        _fence_begin: &str,
        _fence_end: &str,
    ) -> Result<(), ContainmentFault> {
        let mut writes = self
            .harness_writes
            .lock()
            .map_err(|_| ContainmentFault::GitFault("fake harness ledger poisoned".into()))?;
        for (path, body) in updates {
            writes.push((path.clone(), body.clone()));
        }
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
