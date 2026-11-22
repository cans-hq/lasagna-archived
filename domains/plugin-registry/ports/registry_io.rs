use std::path::{Path, PathBuf};

use kernel_ir::idl::workspace::{LockfileManifest, PluginIndex, SourceUri};

use crate::core::uri_guard::RegistryError;

pub trait LockfileStorePort: Send + Sync {
    fn read_lockfile(&self, path: &Path) -> Result<LockfileManifest, RegistryError>;
    fn read_index(&self, path: &Path) -> Result<PluginIndex, RegistryError>;
    fn write_index(&self, path: &Path, index: &PluginIndex) -> Result<(), RegistryError>;
    fn verify_artifact_sha256(&self, path: &Path, expected_hex: &str) -> Result<bool, RegistryError>;
    fn verify_artifacts_batch(
        &self,
        items: &[(String, PathBuf, String)],
    ) -> Result<Vec<(String, bool, String)>, RegistryError>;
}

pub trait RemoteFetchPort: Send + Sync {
    fn fetch_batch(
        &self,
        uris: &[SourceUri],
        download_dir: &Path,
        offline_enforced: bool,
    ) -> Result<Vec<[u8; 32]>, RegistryError>;
}
