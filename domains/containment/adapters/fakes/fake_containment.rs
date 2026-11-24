use std::path::{Path, PathBuf};
use std::sync::Mutex;

use kernel_ir::idl::telemetry::{QuarantineEntry, QuarantineManifest};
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
            head_sha: "deadbeef00000000000000000000000000000000".into(),
            dirty: Vec::new(),
            restored: Mutex::new(Vec::new()),
        }
    }
}

impl WorktreePort for FakeWorktreeAdapter {
    fn acquire_lock(&self, _lock_path: &Path) -> Result<(), ContainmentError> {
        Ok(())
    }

    fn release_lock(&self, _lock_path: &Path) -> Result<(), ContainmentError> {
        Ok(())
    }

    fn head_sha(&self, _root: &Path) -> Result<String, ContainmentError> {
        Ok(self.head_sha.clone())
    }

    fn dirty_files(&self, _root: &Path) -> Result<Vec<PathBuf>, ContainmentError> {
        Ok(self.dirty.clone())
    }

    fn move_to_quarantine(
        &self,
        _root: &Path,
        paths: &[PathBuf],
        quarantine_dir: &Path,
    ) -> Result<QuarantineManifest, ContainmentError> {
        let entries = paths
            .iter()
            .map(|p| QuarantineEntry {
                original_path: p.clone(),
                quarantined_path: quarantine_dir.join(p),
                pre_blake3: [0u8; 32],
                reason: "out_of_scope".into(),
            })
            .collect();
        Ok(QuarantineManifest {
            quarantine_id: "q-fake-1".into(),
            timestamp_utc_ns: 0,
            entries,
        })
    }

    fn checkout_restore(
        &self,
        _root: &Path,
        anchor_sha: &str,
        _unit_root: &Path,
    ) -> Result<(), ContainmentError> {
        if let Ok(mut g) = self.restored.lock() {
            g.push(anchor_sha.to_string());
        }
        Ok(())
    }
}

pub struct FakeSignerAdapter {
    pub allow_signature: bool,
    pub written: Mutex<Vec<DomainManifest>>,
}

impl Default for FakeSignerAdapter {
    fn default() -> Self {
        Self {
            allow_signature: true,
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
        if self.allow_signature {
            Ok("ssh-ed25519:fake-principal".into())
        } else {
            Err(ContainmentError::SignatureInvalid("rejected by fake".into()))
        }
    }

    fn write_manifest_atomic(
        &self,
        _manifest_path: &Path,
        manifest: &DomainManifest,
    ) -> Result<(), ContainmentError> {
        if let Ok(mut g) = self.written.lock() {
            g.push(manifest.clone());
        }
        Ok(())
    }
}
