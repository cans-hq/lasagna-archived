use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use kernel_ir::idl::workspace::{LockfileManifest, PluginIndex, SourceUri};
use crate::core::abi_verifier::{hex_encode, sha256_digest, verify_digest_hex};
use crate::core::uri_guard::RegistryFault;
use crate::ports::registry_io::{LockfileStorePort, RemoteFetchPort};
const MAX_INDEX_BYTES: usize = 1 << 20;
const MAX_ARTIFACT_BYTES: u64 = 256 << 20;
enum ArtifactRead {
    Missing,
    Bytes(Vec<u8>),
}
fn rename_with_backoff(src: &Path, dst: &Path) -> std::io::Result<()> {
    const ATTEMPTS: usize = 5;
    let mut delay_ms = 10u64;
    for attempt in 0..ATTEMPTS {
        match fs::rename(src, dst) {
            Ok(()) => return Ok(()),
            Err(err) => {
                let retryable = cfg!(windows)
                    && err.kind() == std::io::ErrorKind::PermissionDenied
                    && attempt + 1 < ATTEMPTS;
                if !retryable {
                    return Err(err);
                }
                std::thread::sleep(std::time::Duration::from_millis(delay_ms));
                delay_ms = delay_ms.saturating_mul(2);
            }
        }
    }
    Err(std::io::Error::other("atomic rename retry exhausted"))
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
    fn read_lockfile(&self, path: &Path) -> Result<LockfileManifest, RegistryFault> {
        let raw = fs::read_to_string(path)
            .map_err(|err| RegistryFault::IoFault(format!("read lockfile {}: {err}", path.display())))?;
        serde_yml::from_str(&raw)
            .map_err(|err| RegistryFault::IoFault(format!("parse lockfile {}: {err}", path.display())))
    }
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
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|since| since.as_nanos())
            .unwrap_or(0);
        let tmp = PathBuf::from(format!(
            "{}.{}-{}.tmp",
            path.display(),
            std::process::id(),
            nanos
        ));
        let write = || -> std::io::Result<()> {
            let mut file = File::create(&tmp)?;
            file.write_all(body.as_bytes())?;
            file.sync_all()?;
            drop(file);
            rename_with_backoff(&tmp, path)
        };
        if let Err(err) = write() {
            let _ = fs::remove_file(&tmp);
            return Err(RegistryFault::IoFault(format!(
                "write index {}: {err}",
                path.display()
            )));
        }
        Ok(())
    }
    fn verify_artifact_sha256(&self, path: &Path, expected_hex: &str) -> Result<bool, RegistryFault> {
        match read_artifact(path)? {
            ArtifactRead::Missing => Ok(false),
            ArtifactRead::Bytes(bytes) => Ok(verify_digest_hex(&sha256_digest(&bytes), expected_hex)),
        }
    }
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
