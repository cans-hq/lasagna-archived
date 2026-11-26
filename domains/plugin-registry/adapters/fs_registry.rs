//! FS-backed `LockfileStorePort` + offline-blocked `RemoteFetchPort`.
//!
//! Adapters own live IO at P3 while `core/` stays pure. The store reads
//! `lasagna.lock` (YAML), reads/writes the `.lasagna/plugins.idx` JSON cache
//! atomically, and verifies cached artifacts byte-for-byte with the pure core
//! SHA-256. The fetcher enforces the offline mandate.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use kernel_ir::idl::workspace::{LockfileManifest, PluginIndex, SourceUri};

use crate::core::abi_verifier::{hex_encode, sha256_digest, verify_digest_hex};
use crate::core::uri_guard::RegistryFault;
use crate::ports::registry_io::{LockfileStorePort, RemoteFetchPort};

/// Hard cap on one serialized plugin index (bounded-IO guard).
const MAX_INDEX_BYTES: usize = 1 << 20;
/// Hard cap on cached artifact bytes read back for digest verification.
const MAX_ARTIFACT_BYTES: u64 = 256 << 20;

/// Outcome of a bounded artifact read: present bytes, or provably absent.
enum ArtifactRead {
    Missing,
    Bytes(Vec<u8>),
}

fn read_artifact(path: &Path) -> Result<ArtifactRead, RegistryFault> {
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(ArtifactRead::Missing),
        Err(err) => {
            return Err(RegistryFault::IoFault(format!(
                "stat artifact {}: {err}",
                path.display()
            )))
        }
    };
    if metadata.len() > MAX_ARTIFACT_BYTES {
        return Err(RegistryFault::IoFault(format!(
            "artifact {} exceeds {MAX_ARTIFACT_BYTES} byte cap",
            path.display()
        )));
    }
    match fs::read(path) {
        Ok(bytes) => Ok(ArtifactRead::Bytes(bytes)),
        // Lost a race with a concurrent remove: the artifact is simply gone.
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(ArtifactRead::Missing),
        Err(err) => Err(RegistryFault::IoFault(format!(
            "read artifact {}: {err}",
            path.display()
        ))),
    }
}

#[derive(Debug, Default)]
pub struct FsRegistryStore;

impl LockfileStorePort for FsRegistryStore {
    /// The lockfile is an authoritative governance lock: missing or malformed
    /// is a hard `IoFault`, never a silent default.
    fn read_lockfile(&self, path: &Path) -> Result<LockfileManifest, RegistryFault> {
        let raw = fs::read_to_string(path)
            .map_err(|err| RegistryFault::IoFault(format!("read lockfile {}: {err}", path.display())))?;
        serde_yml::from_str(&raw)
            .map_err(|err| RegistryFault::IoFault(format!("parse lockfile {}: {err}", path.display())))
    }

    /// The index is a cache under `.lasagna/**`: a cold cache is an empty
    /// index (materialized by the first `plugin add`), while corrupt JSON is
    /// still a hard `IoFault`.
    fn read_index(&self, path: &Path) -> Result<PluginIndex, RegistryFault> {
        let raw = match fs::read_to_string(path) {
            Ok(raw) => raw,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Ok(PluginIndex {
                    schema_version: 1,
                    commands: Vec::new(),
                })
            }
            Err(err) => {
                return Err(RegistryFault::IoFault(format!(
                    "read index {}: {err}",
                    path.display()
                )))
            }
        };
        serde_json::from_str(&raw)
            .map_err(|err| RegistryFault::IoFault(format!("parse index {}: {err}", path.display())))
    }

    /// Atomic index swap (ARCH atomic-write recipe): serialize, bound-check,
    /// create parent dirs, write `.<pid>.tmp`, fsync, rename into place.
    fn write_index(&self, path: &Path, index: &PluginIndex) -> Result<(), RegistryFault> {
        let body = serde_json::to_string(index)
            .map_err(|err| RegistryFault::IoFault(format!("serialize index: {err}")))?;
        if body.len() > MAX_INDEX_BYTES {
            return Err(RegistryFault::IoFault(format!(
                "serialized index {} exceeds {MAX_INDEX_BYTES} byte cap",
                path.display()
            )));
        }
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|err| {
                    RegistryFault::IoFault(format!(
                        "create index dir {}: {err}",
                        parent.display()
                    ))
                })?;
            }
        }
        let tmp = PathBuf::from(format!("{}.{}.tmp", path.display(), std::process::id()));
        let write = || -> std::io::Result<()> {
            let mut file = File::create(&tmp)?;
            file.write_all(body.as_bytes())?;
            file.sync_all()?;
            drop(file);
            fs::rename(&tmp, path)
        };
        if let Err(err) = write() {
            // Best-effort cleanup of the failed temp file.
            let _ = fs::remove_file(&tmp);
            return Err(RegistryFault::IoFault(format!(
                "write index {}: {err}",
                path.display()
            )));
        }
        Ok(())
    }

    /// SHA-256 verification of one cached artifact against its lockfile pin.
    /// A missing artifact fails verification (`Ok(false)`); only real IO
    /// faults (permissions, oversize) escalate to `IoFault`.
    fn verify_artifact_sha256(&self, path: &Path, expected_hex: &str) -> Result<bool, RegistryFault> {
        match read_artifact(path)? {
            ArtifactRead::Missing => Ok(false),
            ArtifactRead::Bytes(bytes) => Ok(verify_digest_hex(&sha256_digest(&bytes), expected_hex)),
        }
    }

    /// Batch variant used by `verify_locked_plugins` / `plugin doctor`:
    /// `(id, ok, actual_hex)` per item — `actual_hex` is the recomputed
    /// digest (or `missing`), so reports can show `locked X != cached Y`.
    fn verify_artifacts_batch(
        &self,
        items: &[(String, PathBuf, String)],
    ) -> Result<Vec<(String, bool, String)>, RegistryFault> {
        let mut results = Vec::with_capacity(items.len());
        for (id, path, expected_hex) in items {
            let (ok, actual) = match read_artifact(path)? {
                ArtifactRead::Missing => (false, String::from("missing")),
                ArtifactRead::Bytes(bytes) => {
                    let digest = sha256_digest(&bytes);
                    (verify_digest_hex(&digest, expected_hex), hex_encode(&digest))
                }
            };
            results.push((id.clone(), ok, actual));
        }
        Ok(results)
    }
}

/// Offline-blocked `RemoteFetchPort`.
///
/// P3 sandbox policy (ARCH §7.3 "Offline Runtime Mandate"): verification
/// pipelines run strictly offline and this crate links no HTTP or git
/// client, so every fetch request is refused with `OfflineNetworkForbidden`
/// — the documented policy return for this adapter, not a stub. Live egress
/// is introduced with the P4 fetch adapter behind `plugin add|fetch` and
/// `preset add|update` only.
#[derive(Debug, Default)]
pub struct OfflineBlockedFetcher;

impl RemoteFetchPort for OfflineBlockedFetcher {
    fn fetch_batch(
        &self,
        _uris: &[SourceUri],
        _download_dir: &Path,
        _offline_enforced: bool,
    ) -> Result<Vec<[u8; 32]>, RegistryFault> {
        Err(RegistryFault::OfflineNetworkForbidden)
    }
}
