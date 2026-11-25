use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use kernel_ir::idl::workspace::{LockfileManifest, PluginIndex, SourceUri};

use crate::core::uri_guard::RegistryFault;
use crate::flow::discover::RegistryPorts;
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
    fn read_lockfile(&self, _path: &Path) -> Result<LockfileManifest, RegistryFault> {
        todo!("fake read lockfile manifest")
    }

    fn read_index(&self, _path: &Path) -> Result<PluginIndex, RegistryFault> {
        todo!("fake read plugin index")
    }

    fn write_index(&self, _path: &Path, _index: &PluginIndex) -> Result<(), RegistryFault> {
        todo!("fake write plugin index")
    }

    fn verify_artifact_sha256(&self, _path: &Path, _expected_hex: &str) -> Result<bool, RegistryFault> {
        todo!("fake verify artifact sha256")
    }

    fn verify_artifacts_batch(
        &self,
        _items: &[(String, PathBuf, String)],
    ) -> Result<Vec<(String, bool, String)>, RegistryFault> {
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
    ) -> Result<Vec<[u8; 32]>, RegistryFault> {
        todo!("fake fetch plugin sources batch")
    }
}

pub fn fake_registry_ports<'a>(
    store: &'a FakeRegistryStore,
    fetcher: Option<&'a FakeRemoteFetcher>,
) -> RegistryPorts<'a> {
    RegistryPorts {
        store,
        fetcher: fetcher.map(|f| f as &dyn RemoteFetchPort),
    }
}
