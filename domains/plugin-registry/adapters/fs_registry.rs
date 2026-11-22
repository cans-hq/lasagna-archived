use std::path::{Path, PathBuf};

use kernel_ir::idl::workspace::{LockfileManifest, PluginIndex, SourceUri};

pub use crate::core::uri_guard::RegistryError;
pub use crate::ports::registry_io::{LockfileStorePort, RemoteFetchPort};

#[derive(Debug, Default)]
pub struct FsRegistryStore;

impl LockfileStorePort for FsRegistryStore {
    fn read_lockfile(&self, _path: &Path) -> Result<LockfileManifest, RegistryError> {
        Err(RegistryError::NotImplemented)
    }

    fn read_index(&self, _path: &Path) -> Result<PluginIndex, RegistryError> {
        Err(RegistryError::NotImplemented)
    }

    fn write_index(&self, _path: &Path, _index: &PluginIndex) -> Result<(), RegistryError> {
        Err(RegistryError::NotImplemented)
    }

    fn verify_artifact_sha256(&self, _path: &Path, _expected_hex: &str) -> Result<bool, RegistryError> {
        Err(RegistryError::NotImplemented)
    }

    fn verify_artifacts_batch(
        &self,
        _items: &[(String, PathBuf, String)],
    ) -> Result<Vec<(String, bool, String)>, RegistryError> {
        Err(RegistryError::NotImplemented)
    }
}

#[derive(Debug, Default)]
pub struct OfflineBlockedFetcher;

impl RemoteFetchPort for OfflineBlockedFetcher {
    fn fetch_batch(
        &self,
        _uris: &[SourceUri],
        _download_dir: &Path,
        offline_enforced: bool,
    ) -> Result<Vec<[u8; 32]>, RegistryError> {
        let _ = offline_enforced;
        todo!("fetch plugin sources batch (offline-aware)")
    }
}
