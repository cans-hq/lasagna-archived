use std::path::{Path, PathBuf};
use std::sync::Mutex;

use kernel_ir::idl::audit::QuarantineManifest;
use kernel_ir::idl::workspace::DomainManifest;

use crate::ports::git_containment::{ContainmentFault, SignerVerifyPort, WorktreePort};

#[derive(Default)]
pub struct FakeWorktreeAdapter {
    pub head_sha: String,
    pub dirty: Vec<PathBuf>,
    pub restored: Mutex<Vec<String>>,
}

impl WorktreePort for FakeWorktreeAdapter {
    fn acquire_lock(&self, _lock_path: &Path) -> Result<(), ContainmentFault> {
        todo!("fake acquire OS-kernel worktree lock")
    }

    fn release_lock(&self, _lock_path: &Path) -> Result<(), ContainmentFault> {
        todo!("fake release worktree lock")
    }

    fn head_sha(&self, _root: &Path) -> Result<String, ContainmentFault> {
        todo!("fake resolve HEAD sha")
    }

    fn dirty_files(&self, _root: &Path) -> Result<Vec<PathBuf>, ContainmentFault> {
        todo!("fake list dirty worktree files")
    }

    fn is_clean(&self, _root: &Path) -> Result<bool, ContainmentFault> {
        todo!("fake report worktree cleanliness")
    }

    fn hash_diff(&self, _root: &Path, _anchor_sha: &str) -> Result<[u8; 32], ContainmentFault> {
        todo!("fake compute blake3 diff hash against anchor")
    }

    fn move_to_quarantine(
        &self,
        _root: &Path,
        _paths: &[PathBuf],
        _quarantine_dir: &Path,
    ) -> Result<QuarantineManifest, ContainmentFault> {
        todo!("fake classify paths into quarantine manifest")
    }

    fn restore_from_quarantine(
        &self,
        _root: &Path,
        _quarantine_dir: &Path,
        _quarantine_id: &str,
    ) -> Result<QuarantineManifest, ContainmentFault> {
        todo!("fake restore quarantined manifest")
    }

    fn checkout_restore(
        &self,
        _root: &Path,
        _anchor_sha: &str,
        _unit_root: &Path,
    ) -> Result<(), ContainmentFault> {
        todo!("fake checkout-restore to anchor sha")
    }

    fn sync_harnesses_batch(&self, _updates: &[(PathBuf, String)]) -> Result<(), ContainmentFault> {
        todo!("fake sync harness fences batch")
    }

    fn write_repo_map_atomic(&self, _path: &Path, _content: &str) -> Result<(), ContainmentFault> {
        todo!("fake write REPO_MAP.md atomically")
    }
}

#[derive(Default)]
pub struct FakeSignerAdapter {
    pub allow_signature: bool,
    pub written: Mutex<Vec<DomainManifest>>,
}

impl SignerVerifyPort for FakeSignerAdapter {
    fn verify_signature(
        &self,
        _allowed_signers: &Path,
        _sig_path: Option<&Path>,
        _payload: &[u8],
    ) -> Result<String, ContainmentFault> {
        todo!("fake verify detached signature")
    }

    fn write_manifest_atomic(
        &self,
        _manifest_path: &Path,
        _manifest: &DomainManifest,
    ) -> Result<(), ContainmentFault> {
        todo!("fake write manifest atomically")
    }

    fn write_manifests_batch(
        &self,
        _updates: &[(PathBuf, DomainManifest)],
    ) -> Result<(), ContainmentFault> {
        todo!("fake write manifests batch")
    }
}
