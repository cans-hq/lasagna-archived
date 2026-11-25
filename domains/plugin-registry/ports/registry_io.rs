use std::path::{Path, PathBuf};

use kernel_ir::idl::workspace::{LockfileManifest, PluginIndex, SourceUri};

use crate::core::uri_guard::RegistryFault;

pub trait LockfileStorePort: Send + Sync {
    fn read_lockfile(&self, path: &Path) -> Result<LockfileManifest, RegistryFault>;
    fn read_index(&self, path: &Path) -> Result<PluginIndex, RegistryFault>;
    fn write_index(&self, path: &Path, index: &PluginIndex) -> Result<(), RegistryFault>;
    fn verify_artifact_sha256(&self, path: &Path, expected_hex: &str) -> Result<bool, RegistryFault>;
    fn verify_artifacts_batch(
        &self,
        items: &[(String, PathBuf, String)],
    ) -> Result<Vec<(String, bool, String)>, RegistryFault>;
}

pub trait RemoteFetchPort: Send + Sync {
    fn fetch_batch(
        &self,
        uris: &[SourceUri],
        download_dir: &Path,
        offline_enforced: bool,
    ) -> Result<Vec<[u8; 32]>, RegistryFault>;
}
