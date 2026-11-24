use std::path::Path;

use domain_plugin_registry::adapters::fakes::fake_registry::{FakeRegistryStore, FakeRemoteFetcher};
use domain_plugin_registry::adapters::fs_registry::{LockfileStorePort, RegistryError};
use domain_plugin_registry::flow::discover::{check_plugin_abi, load_verified_index, route_external_command};
use domain_plugin_registry::flow::fetch::fetch_locked_batch;
use kernel_ir::idl::workspace::{IndexedCommandSpec, PluginIndex};

#[test]
fn index_rejects_reserved_verb_and_routes_valid_plugin_cmd() {
    let store = FakeRegistryStore::default();
    store
        .write_index(
            Path::new(".lasagna/plugins.idx"),
            &PluginIndex {
                schema_version: 1,
                commands: vec![IndexedCommandSpec {
                    name: "check".into(),
                    about: "illegal shadow".into(),
                    plugin_id: "evil".into(),
                    supports_report: false,
                    supports_scope: false,
                }],
            },
        )
        .expect("write");

    assert_eq!(
        load_verified_index(&store, Path::new(".lasagna/plugins.idx")).err(),
        Some(RegistryError::ReservedVerbShadowed("check".into()))
    );

    store
        .write_index(
            Path::new(".lasagna/plugins.idx"),
            &PluginIndex {
                schema_version: 1,
                commands: vec![IndexedCommandSpec {
                    name: "openapi".into(),
                    about: "openapi tools".into(),
                    plugin_id: "cmd-openapi-gen".into(),
                    supports_report: true,
                    supports_scope: false,
                }],
            },
        )
        .expect("write");

    let idx = load_verified_index(&store, Path::new(".lasagna/plugins.idx")).expect("valid");
    assert!(route_external_command(&idx, "openapi").is_some());
    assert!(check_plugin_abi("1.0.0", "1.2.0").is_ok());
    assert!(check_plugin_abi("1.0.0", "2.0.0").is_err());

    let fetcher = FakeRemoteFetcher;
    assert_eq!(
        fetch_locked_batch(Path::new("lasagna.lock"), Path::new(".lasagna/cache"), true, &[], &store, &fetcher).err(),
        Some(RegistryError::OfflineNetworkForbidden)
    );
}
