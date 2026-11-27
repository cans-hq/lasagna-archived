use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use kernel_ir::idl::workspace::{
    IndexedCommandSpec, LockfileManifest, LockfilePluginEntry, LockfilePresetEntry, PluginHookKind,
    PluginIndex, SourceUri,
};
use crate::core::abi_verifier::sha256_digest;
use crate::core::uri_guard::{canonical_uri_text, RegistryFault};
use crate::ports::registry_io::{LockfileStorePort, RemoteFetchPort};
const PRESET_COMMIT_SHA: &str = "7f8c91a0d4e27b55c9120e4a1f882c01b3d9e0f4";
const PRESET_SHA256: &str = "b4c5d6e7f8a9b0c1d2e3f4a5b6c7d8e9f0a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5";
const SQL_LINT_COMMIT_SHA: &str = "d670112da68c1f83c0613d0584a9d686f9076057";
const SQL_LINT_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
const OPENAPI_SOURCE_SHA256: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
fn fixture_lockfile() -> LockfileManifest {
    let mut presets: BTreeMap<String, LockfilePresetEntry> = BTreeMap::new();
    presets.insert(
        "sdd-5".to_string(),
        LockfilePresetEntry {
            source: format!("github:acme-corp/lasagna-presets//sdd-5#{PRESET_COMMIT_SHA}"),
            sha256: PRESET_SHA256.to_string(),
            commit_sha: Some(PRESET_COMMIT_SHA.to_string()),
        },
    );
    let mut plugins: BTreeMap<String, LockfilePluginEntry> = BTreeMap::new();
    plugins.insert(
        "rule-sql-lint".to_string(),
        LockfilePluginEntry {
            source: format!("github:lasagna-plugins/sql-lint//rules#{SQL_LINT_COMMIT_SHA}"),
            runtime: Some("builtin".to_string()),
            sha256: SQL_LINT_SHA256.to_string(),
            commit_sha: Some(SQL_LINT_COMMIT_SHA.to_string()),
            hooks: vec![PluginHookKind::RulePlugin],
            abi: Some("1.0.0".to_string()),
        },
    );
    plugins.insert(
        "cmd-openapi-gen".to_string(),
        LockfilePluginEntry {
            source: format!("https://internal.acme.com/releases/openapi-gen/v1.2.0.json#sha256:{OPENAPI_SOURCE_SHA256}"),
            runtime: Some("builtin".to_string()),
            sha256: OPENAPI_SOURCE_SHA256.to_string(),
            commit_sha: None,
            hooks: vec![PluginHookKind::CommandPlugin],
            abi: Some("1.0.0".to_string()),
        },
    );
    LockfileManifest {
        schema_version: 1,
        presets,
        plugins,
    }
}
fn fixture_index() -> PluginIndex {
    PluginIndex {
        schema_version: 1,
        commands: vec![IndexedCommandSpec {
            name: "openapi".to_string(),
            about: "Generate OpenAPI specs from IDL contracts".to_string(),
            plugin_id: "cmd-openapi-gen".to_string(),
            supports_report: true,
            supports_scope: false,
        }],
    }
}
pub struct FakeRegistryStore {
    pub lockfile: LockfileManifest,
    pub index: Mutex<PluginIndex>,
}
impl FakeRegistryStore {
    pub fn fixture() -> Self {
        Self {
            lockfile: fixture_lockfile(),
            index: Mutex::new(fixture_index()),
        }
    }
    fn lock_index(&self) -> Result<MutexGuard<'_, PluginIndex>, RegistryFault> {
        self.index
            .lock()
            .map_err(|_| RegistryFault::IoFault(String::from("fake registry index mutex poisoned")))
    }
    fn fixture_pin(&self, id: &str) -> Option<String> {
        if let Some(entry) = self.lockfile.plugins.get(id) {
            return Some(entry.sha256.clone());
        }
        self.lockfile.presets.get(id).map(|entry| entry.sha256.clone())
    }
}
impl LockfileStorePort for FakeRegistryStore {
    fn read_lockfile(&self, _path: &Path) -> Result<LockfileManifest, RegistryFault> {
        Ok(self.lockfile.clone())
    }
    fn read_index(&self, _path: &Path) -> Result<PluginIndex, RegistryFault> {
        Ok(self.lock_index()?.clone())
    }
    fn write_index(&self, _path: &Path, index: &PluginIndex) -> Result<(), RegistryFault> {
        *self.lock_index()? = index.clone();
        Ok(())
    }
    fn verify_artifact_sha256(&self, path: &Path, expected_hex: &str) -> Result<bool, RegistryFault> {
        let Some(id) = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()) else {
            return Ok(false);
        };
        match self.fixture_pin(&id) {
            Some(pin) => Ok(pin.eq_ignore_ascii_case(expected_hex)),
            None => Ok(false),
        }
    }
    fn verify_artifacts_batch(
        &self,
        items: &[(String, PathBuf, String)],
    ) -> Result<Vec<(String, bool, String)>, RegistryFault> {
        let mut results = Vec::with_capacity(items.len());
        for (id, _path, expected_hex) in items {
            let (ok, actual) = match self.fixture_pin(id) {
                Some(pin) => (pin.eq_ignore_ascii_case(expected_hex), pin),
                None => (false, String::from("missing")),
            };
            results.push((id.clone(), ok, actual));
        }
        Ok(results)
    }
}
#[derive(Default)]
pub struct FakeRemoteFetcher;
impl FakeRemoteFetcher {
    pub fn fixture_digest(uri: &SourceUri) -> [u8; 32] {
        match uri {
            SourceUri::Https { sha256, .. } => *sha256,
            other => sha256_digest(canonical_uri_text(other).as_bytes()),
        }
    }
}
impl RemoteFetchPort for FakeRemoteFetcher {
    fn fetch_batch(
        &self,
        uris: &[SourceUri],
        _download_dir: &Path,
        offline_enforced: bool,
    ) -> Result<Vec<[u8; 32]>, RegistryFault> {
        if offline_enforced {
            return Err(RegistryFault::OfflineNetworkForbidden);
        }
        Ok(uris.iter().map(FakeRemoteFetcher::fixture_digest).collect())
    }
}
