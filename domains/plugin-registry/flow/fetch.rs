use std::path::Path;

use kernel_ir::idl::workspace::{LockfileManifest, SourceUri};

use crate::core::abi_verifier::verify_digest_hex;
use crate::core::uri_guard::{parse_immutable_uri, validate_source_uri};
use crate::flow::discover::{RegistryError, RegistryPorts};

pub fn parse_and_validate_uris(raw: &[String]) -> Result<Vec<SourceUri>, RegistryError> {
    raw.iter()
        .map(|s| {
            let uri = parse_immutable_uri(s)?;
            validate_source_uri(&uri)?;
            Ok(uri)
        })
        .collect()
}

pub fn fetch_locked_batch(
    lockfile_path: &Path,
    download_dir: &Path,
    offline_runtime: bool,
    uris: &[SourceUri],
    ports: &RegistryPorts<'_>,
) -> Result<LockfileManifest, RegistryError> {
    if offline_runtime {
        return Err(RegistryError::OfflineNetworkForbidden);
    }
    let fetcher = ports.fetcher.ok_or(RegistryError::OfflineNetworkForbidden)?;
    for uri in uris {
        validate_source_uri(uri)?;
    }
    let manifest = ports.store.read_lockfile(lockfile_path)?;
    let digests = fetcher.fetch_batch(uris, download_dir, offline_runtime)?;
    for (uri, digest) in uris.iter().zip(digests.iter()) {
        for (id, entry) in &manifest.plugins {
            if parse_immutable_uri(&entry.source).is_ok_and(|u| &u == uri)
                && !verify_digest_hex(digest, &entry.sha256)
            {
                return Err(RegistryError::DigestMismatch { plugin_id: id.clone() });
            }
        }
        for (id, entry) in &manifest.presets {
            if parse_immutable_uri(&entry.source).is_ok_and(|u| &u == uri)
                && !verify_digest_hex(digest, &entry.sha256)
            {
                return Err(RegistryError::DigestMismatch { plugin_id: id.clone() });
            }
        }
    }
    Ok(manifest)
}
