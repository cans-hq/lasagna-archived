use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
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
        todo!("fake read lockfile manifest")
    }

    fn read_index(&self, _path: &Path) -> Result<PluginIndex, RegistryError> {
        todo!("fake read plugin index")
    }

    fn write_index(&self, _path: &Path, _index: &PluginIndex) -> Result<(), RegistryError> {
        todo!("fake write plugin index")
    }

    fn verify_artifact_sha256(&self, _path: &Path, _expected_hex: &str) -> Result<bool, RegistryError> {
        todo!("fake verify artifact sha256")
    }

    fn verify_artifacts_batch(
        &self,
        _items: &[(String, PathBuf, String)],
    ) -> Result<Vec<(String, bool, String)>, RegistryError> {
        todo!("fake verify artifacts batch")
    }
}

#[derive(Default)]
pub struct FakeRemoteFetcher;

impl RemoteFetchPort for FakeRemoteFetcher {
    fn fetch_batch(
        &self,
        _uris: &[SourceUri],
        _download_dir: &Path,
        _offline_enforced: bool,
    ) -> Result<Vec<[u8; 32]>, RegistryError> {
        todo!("fake fetch plugin sources batch")
    }
}
