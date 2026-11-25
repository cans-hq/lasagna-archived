use std::path::{Path, PathBuf};

use kernel_ir::idl::workspace::{LockfileManifest, PluginIndex, SourceUri};

use crate::core::uri_guard::RegistryFault;
use crate::flow::discover::RegistryPorts;
use crate::ports::registry_io::{LockfileStorePort, RemoteFetchPort};

#[derive(Debug, Default)]
pub struct FsRegistryStore;

impl LockfileStorePort for FsRegistryStore {
    fn read_lockfile(&self, _path: &Path) -> Result<LockfileManifest, RegistryFault> {
        Err(RegistryFault::NotImplemented)
    }

    fn read_index(&self, _path: &Path) -> Result<PluginIndex, RegistryFault> {
        Err(RegistryFault::NotImplemented)
    }

    fn write_index(&self, _path: &Path, _index: &PluginIndex) -> Result<(), RegistryFault> {
        Err(RegistryFault::NotImplemented)
    }

    fn verify_artifact_sha256(&self, _path: &Path, _expected_hex: &str) -> Result<bool, RegistryFault> {
        Err(RegistryFault::NotImplemented)
    }

    fn verify_artifacts_batch(
        &self,
        _items: &[(String, PathBuf, String)],
    ) -> Result<Vec<(String, bool, String)>, RegistryFault> {
        Err(RegistryFault::NotImplemented)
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
    ) -> Result<Vec<[u8; 32]>, RegistryFault> {
        let _ = offline_enforced;
        Err(RegistryFault::OfflineNetworkForbidden)
    }
}

pub fn fs_registry_ports<'a>(
    store: &'a FsRegistryStore,
    fetcher: Option<&'a OfflineBlockedFetcher>,
) -> RegistryPorts<'a> {
    RegistryPorts {
        store,
        fetcher: fetcher.map(|f| f as &dyn RemoteFetchPort),
    }
}
