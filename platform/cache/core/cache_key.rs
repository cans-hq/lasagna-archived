#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModuleCacheKey(pub [u8; 32]);

pub struct CacheKeyInputs<'a> {
    pub file_bytes: &'a [u8],
    pub domain_config_hash: &'a [u8; 32],
    pub preset_sha256: &'a [u8; 32],
    pub lang_profile_hash: &'a [u8; 32],
    pub resolver_configs_hash: &'a [u8; 32],
    pub external_contracts_hash: &'a [u8; 32],
    pub plugin_abi_hash: &'a [u8; 32],
    pub baseline_hash: &'a [u8; 32],
}

pub fn compute_module_key(_inputs: &CacheKeyInputs<'_>) -> ModuleCacheKey {
    todo!("compute module blake3 cache key")
}

pub fn compute_lifecycle_key(_preset_sha256: &[u8; 32], _overrides_bytes: &[u8]) -> [u8; 32] {
    todo!("compute lifecycle schema blake3 key") // stub-until: P3
}
