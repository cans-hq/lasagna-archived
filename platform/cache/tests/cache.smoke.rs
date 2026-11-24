use platform_cache::adapters::fs_store::{compute_module_key, CacheError, CacheKeyInputs, FsCacheStore, ModuleCacheStore};
use platform_cache::adapters::memory_store::MemoryCacheStore;
use std::path::PathBuf;

#[test]
fn cache_key_is_deterministic_and_fs_stub_is_loud() {
    let zero = [0u8; 32];
    let inputs = CacheKeyInputs {
        file_bytes: b"fn main() {}",
        domain_config_hash: &zero,
        preset_sha256: &zero,
        lang_profile_hash: &zero,
        resolver_configs_hash: &zero,
        external_contracts_hash: &zero,
        plugin_abi_hash: &zero,
        baseline_hash: &zero,
    };
    assert_eq!(compute_module_key(&inputs), compute_module_key(&inputs));

    let fs = FsCacheStore::new(PathBuf::from(".lasagna/cache"));
    assert_eq!(
        fs.get_module(&compute_module_key(&inputs)).err(),
        Some(CacheError::NotImplemented)
    );

    let mem = MemoryCacheStore::default();
    assert!(mem.get_module(&compute_module_key(&inputs)).is_ok());
}
