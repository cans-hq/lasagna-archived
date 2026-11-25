use std::path::Path;

use kernel_ir::idl::workspace::{LockfileManifest, PlatformTriple, SourceUri};

use crate::core::abi_verifier::verify_digest_hex;
use crate::core::uri_guard::{
    expected_plugin_sha256, host_platform_triple, parse_immutable_uri, resolve_plugin_binary_uri,
    validate_source_uri,
};
use crate::flow::discover::{resolve_expected_sha256, RegistryError, RegistryPorts};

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
    let triple = host_platform_triple();
    let mut uris = Vec::new();
    for entry in manifest.presets.values() {
        let uri = parse_immutable_uri(&entry.source)?;
        validate_source_uri(&uri)?;
        if !matches!(uri, SourceUri::Local { .. }) {
            uris.push(uri);
        }
    }
    for (id, entry) in &manifest.plugins {
        let bin_uri = resolve_plugin_binary_uri(id, entry, triple)?;
        validate_source_uri(&bin_uri)?;
        uris.push(bin_uri);
    }
    Ok(uris)
}

fn verify_uri_digest(
    uri: &SourceUri,
    digest: &[u8; 32],
    manifest: &LockfileManifest,
    triple: PlatformTriple,
) -> Result<(), RegistryError> {
    if let SourceUri::Https { sha256, .. } = uri {
        if digest != sha256 {
            return Err(RegistryError::DigestMismatch { plugin_id: "https".into() });
        }
    }
    for (id, entry) in &manifest.plugins {
        let src_match = parse_immutable_uri(&entry.source).is_ok_and(|u| &u == uri);
        let bin_match = resolve_plugin_binary_uri(id, entry, triple).is_ok_and(|u| &u == uri);
        if (src_match || bin_match) && !verify_digest_hex(digest, &expected_plugin_sha256(entry, triple)) {
            return Err(RegistryError::DigestMismatch { plugin_id: id.clone() });
        }
    }
    for (id, entry) in &manifest.presets {
        let Ok(parsed) = parse_immutable_uri(&entry.source) else { continue };
        if &parsed == uri && !matches!(parsed, SourceUri::Local { .. }) && !verify_digest_hex(digest, &entry.sha256) {
            return Err(RegistryError::DigestMismatch { plugin_id: id.clone() });
        }
    }
    Ok(())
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
    let remote_uris: Vec<SourceUri> = uris.iter().filter(|u| !matches!(u, SourceUri::Local { .. })).cloned().collect();
    for uri in uris {
        validate_source_uri(uri)?;
    }
    let manifest = ports.store.read_lockfile(lockfile_path)?;
    let digests = fetcher.fetch_batch(&remote_uris, download_dir, offline_runtime)?;
    let triple = host_platform_triple();
    for (uri, digest) in remote_uris.iter().zip(digests.iter()) {
        verify_uri_digest(uri, digest, &manifest, triple)?;
    }
    Ok(manifest)
}
