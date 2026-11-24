use std::path::Path;

use kernel_ir::idl::workspace::{LockfileManifest, SourceUri};

use crate::core::uri_guard::{validate_source_uri, RegistryError};
use crate::ports::registry_io::{LockfileStorePort, RemoteFetchPort};

pub fn fetch_locked_batch(
    lockfile_path: &Path,
    download_dir: &Path,
    offline_runtime: bool,
    uris: &[SourceUri],
    store: &dyn LockfileStorePort,
    fetcher: &dyn RemoteFetchPort,
) -> Result<LockfileManifest, RegistryError> {
    if offline_runtime {
        return Err(RegistryError::OfflineNetworkForbidden);
    }
    for uri in uris {
        validate_source_uri(uri)?;
    }
    let manifest = store.read_lockfile(lockfile_path)?;
    let _digests = fetcher.fetch_batch(uris, download_dir, offline_runtime)?;
    Ok(manifest)
}
