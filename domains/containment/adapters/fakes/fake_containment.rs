use std::path::{Path, PathBuf};
use std::sync::Mutex;

use kernel_ir::idl::telemetry::QuarantineManifest;
use kernel_ir::idl::workspace::DomainManifest;

use crate::core::scope_guard::ContainmentError;
use crate::ports::git_containment::{SignerVerifyPort, WorktreePort};

pub struct FakeWorktreeAdapter {
    pub head_sha: String,
    pub dirty: Vec<PathBuf>,
    pub restored: Mutex<Vec<String>>,
}

impl Default for FakeWorktreeAdapter {
    fn default() -> Self {
        Self {
            head_sha: String::new(),
            dirty: Vec::new(),
            restored: Mutex::new(Vec::new()),
        }
    }
}

impl WorktreePort for FakeWorktreeAdapter {
    fn acquire_lock(&self, _lock_path: &Path) -> Result<(), ContainmentError> {
        todo!("fake acquire OS-kernel worktree lock")
    }

    fn release_lock(&self, _lock_path: &Path) -> Result<(), ContainmentError> {
        todo!("fake release worktree lock")
    }

    fn head_sha(&self, _root: &Path) -> Result<String, ContainmentError> {
        todo!("fake resolve HEAD sha")
    }

    fn dirty_files(&self, _root: &Path) -> Result<Vec<PathBuf>, ContainmentError> {
        todo!("fake list dirty worktree files")
    }

    fn is_clean(&self, _root: &Path) -> Result<bool, ContainmentError> {
        todo!("fake report worktree cleanliness")
    }

    fn hash_diff(&self, _root: &Path, _anchor_sha: &str) -> Result<[u8; 32], ContainmentError> {
        todo!("fake compute blake3 diff hash against anchor")
    }

    fn move_to_quarantine(
        &self,
        _root: &Path,
        _paths: &[PathBuf],
        _quarantine_dir: &Path,
    ) -> Result<QuarantineManifest, ContainmentError> {
        todo!("fake classify paths into quarantine manifest")
    }

    fn restore_from_quarantine(
        &self,
        _root: &Path,
        _quarantine_dir: &Path,
        _quarantine_id: &str,
    ) -> Result<QuarantineManifest, ContainmentError> {
        todo!("fake restore quarantined manifest")
    }

    fn checkout_restore(
        &self,
        _root: &Path,
        _anchor_sha: &str,
        _unit_root: &Path,
    ) -> Result<(), ContainmentError> {
        todo!("fake checkout-restore to anchor sha")
    }

    fn sync_harnesses_batch(&self, _updates: &[(PathBuf, String)]) -> Result<(), ContainmentError> {
        todo!("fake sync harness fences batch")
    }
}

pub struct FakeSignerAdapter {
    pub allow_signature: bool,
    pub written: Mutex<Vec<DomainManifest>>,
}

impl Default for FakeSignerAdapter {
    fn default() -> Self {
        Self {
            allow_signature: false,
            written: Mutex::new(Vec::new()),
        }
    }
}

impl SignerVerifyPort for FakeSignerAdapter {
    fn verify_signature(
        &self,
        _allowed_signers: &Path,
        _sig_path: Option<&Path>,
        _payload: &[u8],
    ) -> Result<String, ContainmentError> {
        let _ = self.allow_signature;
        todo!("fake verify detached signature")
    }

    fn write_manifest_atomic(
        &self,
        _manifest_path: &Path,
        _manifest: &DomainManifest,
    ) -> Result<(), ContainmentError> {
        todo!("fake write manifest atomically")
    }

    fn write_manifests_batch(
        &self,
        _updates: &[(PathBuf, DomainManifest)],
    ) -> Result<(), ContainmentError> {
        todo!("fake write manifests batch")
    }
}
