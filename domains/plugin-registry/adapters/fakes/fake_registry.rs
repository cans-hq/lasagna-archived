//! Deterministic in-memory registry fakes mirroring the documented lockfile
//! fixture (`docs/examples/lasagna.lock`): one pinned preset, one `rule-*`
//! plugin with per-platform binaries, one `cmd-*` plugin, plus a matching
//! `.lasagna/plugins.idx` command. Zero filesystem IO — `quarantined_fakes`
//! material for P4 harnesses.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::workspace::{
    IndexedCommandSpec, LockfileManifest, LockfilePluginEntry, LockfilePresetEntry, PlatformTriple,
    PluginHookKind, PluginIndex, SourceUri,
};

use crate::core::abi_verifier::sha256_digest;
use crate::core::uri_guard::{
    canonical_uri_text, expected_plugin_sha256, host_platform_triple, RegistryFault,
};
use crate::ports::registry_io::{LockfileStorePort, RemoteFetchPort};

const PRESET_COMMIT_SHA: &str = "7f8c91a0d4e27b55c9120e4a1f882c01b3d9e0f4";
const PRESET_SHA256: &str = "b4c5d6e7f8a9b0c1d2e3f4a5b6c7d8e9f0a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5";
const SQL_LINT_COMMIT_SHA: &str = "d670112da68c1f83c0613d0584a9d686f9076057";
const SQL_LINT_LINUX_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
const SQL_LINT_DARWIN_SHA256: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
const SQL_LINT_WINDOWS_SHA256: &str = "2c26b46b68ffc68ff99b453c1d30413413422d706483bfa0f98a5e886266e7ae";
const OPENAPI_SOURCE_SHA256: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
const OPENAPI_LINUX_SHA256: &str = "3a41c1fe6e03657fc0e27f0535e5d1656c07a044d03e94cd811a216c5cc85f67";
const OPENAPI_DARWIN_SHA256: &str = "7b1e45e998a68b55695627f42621415259cf57cb0e768ec03ebcdbe107293a38";
const OPENAPI_WINDOWS_SHA256: &str = "4a44dc15364204a80fe80e9039455cc1608281820fe2b24f1e5233ade6af1dd5";

fn sql_lint_binaries() -> BTreeMap<PlatformTriple, String> {
    let mut bins = BTreeMap::new();
    bins.insert(
        PlatformTriple::X86_64UnknownLinuxGnu,
        format!(
            "https://github.com/lasagna-plugins/sql-lint/releases/download/d670112/sql-lint-linux-x64#sha256:{SQL_LINT_LINUX_SHA256}"
        ),
    );
    bins.insert(
        PlatformTriple::Aarch64AppleDarwin,
        format!(
            "https://github.com/lasagna-plugins/sql-lint/releases/download/d670112/sql-lint-darwin-arm64#sha256:{SQL_LINT_DARWIN_SHA256}"
        ),
    );
    bins.insert(
        PlatformTriple::X86_64PcWindowsMsvc,
        format!(
            "https://github.com/lasagna-plugins/sql-lint/releases/download/d670112/sql-lint-win-x64.exe#sha256:{SQL_LINT_WINDOWS_SHA256}"
        ),
    );
    bins
}

fn openapi_binaries() -> BTreeMap<PlatformTriple, String> {
    let mut bins = BTreeMap::new();
    bins.insert(
        PlatformTriple::X86_64UnknownLinuxGnu,
        format!(
            "https://internal.acme.com/releases/openapi-gen/linux-x64#sha256:{OPENAPI_LINUX_SHA256}"
        ),
    );
    bins.insert(
        PlatformTriple::Aarch64AppleDarwin,
        format!(
            "https://internal.acme.com/releases/openapi-gen/darwin-arm64#sha256:{OPENAPI_DARWIN_SHA256}"
        ),
    );
    bins.insert(
        PlatformTriple::X86_64PcWindowsMsvc,
        format!(
            "https://internal.acme.com/releases/openapi-gen/win-x64.exe#sha256:{OPENAPI_WINDOWS_SHA256}"
        ),
    );
    bins
}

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
            runtime: Some("stdio".to_string()),
            sha256: SQL_LINT_LINUX_SHA256.to_string(),
            commit_sha: Some(SQL_LINT_COMMIT_SHA.to_string()),
            hooks: vec![PluginHookKind::RulePlugin],
            capabilities: CapabilitySpec {
                fs_read: vec!["domains/**/adapters/**".to_string()],
                fs_write: Vec::new(),
                exec: Vec::new(),
                net: false,
            },
            platform_binaries: Some(sql_lint_binaries()),
        },
    );
    plugins.insert(
        "cmd-openapi-gen".to_string(),
        LockfilePluginEntry {
            source: format!("https://internal.acme.com/releases/openapi-gen/v1.2.0.json#sha256:{OPENAPI_SOURCE_SHA256}"),
            runtime: Some("stdio".to_string()),
            sha256: OPENAPI_SOURCE_SHA256.to_string(),
            commit_sha: None,
            hooks: vec![PluginHookKind::CommandPlugin],
            capabilities: CapabilitySpec {
                fs_read: vec!["contracts/**".to_string()],
                fs_write: vec!["contracts/**/idl/**".to_string()],
                exec: vec!["spectral".to_string()],
                net: false,
            },
            platform_binaries: Some(openapi_binaries()),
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
    /// Fixture store mirroring `docs/examples/lasagna.lock`.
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

    /// Digest the fake's warm cache holds for `id`: the plugin pin resolved
    /// for the compile-time host triple, the preset pin verbatim, or `None`
    /// when the artifact id is unknown to the fixture.
    fn fixture_pin(&self, id: &str) -> Option<String> {
        if let Some(entry) = self.lockfile.plugins.get(id) {
            return Some(expected_plugin_sha256(entry, host_platform_triple()));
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

    /// Emulates a warm, byte-perfect cache: the fake "holds" exactly the
    /// fixture pin for the artifact id derived from the path, so a caller
    /// presenting the lockfile pin verifies cleanly and anything else fails.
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

/// Deterministic `RemoteFetchPort` fake.
///
/// A "download" materializes the canonical URI text itself as the artifact
/// bytes, so the fixture digest of a `GitHub`/`GitHttps` source is
/// `sha256(canonical_uri)` — P4 harnesses pin that hex into their lockfile
/// fixture via [`FakeRemoteFetcher::fixture_digest`] — while `Https` sources
/// "download" exactly the digest already carried in their `#sha256:` pin.
/// The offline mandate is honored: `offline_enforced` refuses the batch.
#[derive(Default)]
pub struct FakeRemoteFetcher;

impl FakeRemoteFetcher {
    /// Digest of the fixture bytes this fake serves for `uri`.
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
