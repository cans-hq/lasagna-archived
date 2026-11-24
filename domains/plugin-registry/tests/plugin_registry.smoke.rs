use std::path::Path;

use domain_plugin_registry::adapters::fs_registry::{
    FsRegistryStore, LockfileStorePort, OfflineBlockedFetcher, RegistryError, RemoteFetchPort,
};

#[test]
fn registry_adapters_enforce_offline_and_loud_not_implemented() {
    let store = FsRegistryStore;
    assert_eq!(
        store.read_lockfile(Path::new("lasagna.lock")).err(),
        Some(RegistryError::NotImplemented)
    );

    let fetcher = OfflineBlockedFetcher;
    assert_eq!(
        fetcher.fetch_batch(&[], Path::new(".lasagna/cache/sources"), true),
        Err(RegistryError::OfflineNetworkForbidden)
    );
}
