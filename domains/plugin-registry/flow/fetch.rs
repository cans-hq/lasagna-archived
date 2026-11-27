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

pub fn resolve_locked_fetch_uris(manifest: &LockfileManifest) -> Result<Vec<SourceUri>, RegistryError> {
    let mut uris = Vec::new();
    for entry in manifest.presets.values() {
        let uri = parse_immutable_uri(&entry.source)?;
        validate_source_uri(&uri)?;
        if !matches!(uri, SourceUri::Local { .. }) {
            uris.push(uri);
        }
    }
    for entry in manifest.plugins.values() {
        let uri = parse_immutable_uri(&entry.source)?;
        validate_source_uri(&uri)?;
        if !matches!(uri, SourceUri::Local { .. }) {
            uris.push(uri);
        }
    }
    Ok(uris)
}

/// One lockfile entry's digest check against fetched bytes: entries whose
/// source is not the fetched URI, local entries, and entries whose pinned
/// hash matches are all fine; anything else is a digest mismatch.
fn verify_entry_digest(
    uri: &SourceUri,
    digest: &[u8; 32],
    id: &str,
    source: &str,
    sha256: &str,
) -> Result<(), RegistryError> {
    let Ok(parsed) = parse_immutable_uri(source) else {
        return Ok(());
    };
    if &parsed == uri
        && !matches!(parsed, SourceUri::Local { .. })
        && !verify_digest_hex(digest, sha256)
    {
        return Err(RegistryError::DigestMismatch { plugin_id: id.to_string() });
    }
    Ok(())
}

fn verify_uri_digest(
    uri: &SourceUri,
    digest: &[u8; 32],
    manifest: &LockfileManifest,
) -> Result<(), RegistryError> {
    if let SourceUri::Https { sha256, .. } = uri {
        if digest != sha256 {
            return Err(RegistryError::DigestMismatch { plugin_id: "https".into() });
        }
    }
    for (id, entry) in &manifest.plugins {
        verify_entry_digest(uri, digest, id, &entry.source, &entry.sha256)?;
    }
    for (id, entry) in &manifest.presets {
        verify_entry_digest(uri, digest, id, &entry.source, &entry.sha256)?;
    }
    Ok(())
}

pub fn fetch_locked_batch(
    lockfile_path: &Path,
    download_dir: &Path,
    uris: &[SourceUri],
    ports: &RegistryPorts<'_>,
) -> Result<LockfileManifest, RegistryError> {
    // Arch §7.3: `plugin fetch` (and `preset add|update`) are the ONLY commands
    // with a network window; `plugins.remote.enforce_offline_runtime` governs
    // runtime verification commands, not the fetch itself. Verification of the
    // fetched bytes stays offline (digests checked against the lockfile pins).
    let fetcher = ports.fetcher.ok_or(RegistryError::OfflineNetworkForbidden)?;
    let remote_uris: Vec<SourceUri> = uris.iter().filter(|u| !matches!(u, SourceUri::Local { .. })).cloned().collect();
    for uri in uris {
        validate_source_uri(uri)?;
    }
    let manifest = ports.store.read_lockfile(lockfile_path)?;
    let digests = fetcher.fetch_batch(&remote_uris, download_dir, false)?;
    for (uri, digest) in remote_uris.iter().zip(digests.iter()) {
        verify_uri_digest(uri, digest, &manifest)?;
    }
    Ok(manifest)
}
