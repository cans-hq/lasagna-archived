use std::fs;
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
        let parent = match path.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
            _ => PathBuf::from("."),
        };
        const ATTEMPTS: usize = 5;
        let mut delay_ms = 10u64;
        let mut written = false;
        for attempt in 0..ATTEMPTS {
            let staged = (|| -> std::io::Result<()> {
                let mut tmp = tempfile::NamedTempFile::new_in(&parent)?;
                tmp.write_all(body.as_bytes())?;
                tmp.flush()?;
                tmp.as_file().sync_all()?;
                tmp.persist(path).map_err(|err| err.error)?;
                Ok(())
            })();
            match staged {
                Ok(()) => {
                    written = true;
                    break;
                }
                Err(err) => {
                    let retryable = cfg!(windows) && attempt + 1 < ATTEMPTS;
                    if !retryable {
                        return Err(RegistryFault::IoFault(format!(
                            "write index {}: {err}",
                            path.display()
                        )));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(delay_ms));
                    delay_ms = delay_ms.saturating_mul(2);
                }
            }
        }
        if !written {
            return Err(RegistryFault::IoFault(format!(
                "write index {}: atomic rename retry exhausted",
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
