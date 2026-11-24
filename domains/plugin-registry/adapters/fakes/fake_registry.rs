use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

use kernel_ir::idl::workspace::{LockfileManifest, PluginIndex, SourceUri};

use crate::core::uri_guard::RegistryError;
use crate::ports::registry_io::{LockfileStorePort, RemoteFetchPort};

pub struct FakeRegistryStore {
    pub lockfile: LockfileManifest,
    pub index: Mutex<PluginIndex>,
}

impl Default for FakeRegistryStore {
    fn default() -> Self {
        Self {
            lockfile: LockfileManifest {
                schema_version: 1,
                presets: BTreeMap::new(),
                plugins: BTreeMap::new(),
            },
            index: Mutex::new(PluginIndex {
                schema_version: 1,
                commands: Vec::new(),
            }),
        }
    }
}

impl LockfileStorePort for FakeRegistryStore {
    fn read_lockfile(&self, _path: &Path) -> Result<LockfileManifest, RegistryError> {
        Ok(self.lockfile.clone())
    }

    fn read_index(&self, _path: &Path) -> Result<PluginIndex, RegistryError> {
        let g = self.index.lock().map_err(|e| RegistryError::IoFault(e.to_string()))?;
        Ok(g.clone())
    }

    fn write_index(&self, _path: &Path, index: &PluginIndex) -> Result<(), RegistryError> {
        let mut g = self.index.lock().map_err(|e| RegistryError::IoFault(e.to_string()))?;
        *g = index.clone();
        Ok(())
    }

    fn verify_artifact_sha256(&self, _path: &Path, _expected_hex: &str) -> Result<bool, RegistryError> {
        Ok(true)
    }
}

#[derive(Default)]
pub struct FakeRemoteFetcher;

impl RemoteFetchPort for FakeRemoteFetcher {
    fn fetch_batch(
        &self,
        uris: &[SourceUri],
        _download_dir: &Path,
        offline_enforced: bool,
    ) -> Result<Vec<[u8; 32]>, RegistryError> {
        if offline_enforced {
            return Err(RegistryError::OfflineNetworkForbidden);
        }
        Ok(vec![[0u8; 32]; uris.len()])
    }
}
