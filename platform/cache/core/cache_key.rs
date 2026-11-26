use kernel_ir::idl::module_ir::{CacheKeyInputs, ModuleCacheKey};

/// Deterministic module cache key.
///
/// Hash input layout: `file_bytes || domain_config_hash || preset_sha256 ||
/// lang_profile_hash || resolver_configs_hash || external_contracts_hash ||
/// plugin_abi_hash || baseline_hash` — the free-length file bytes first, then
/// every 32-byte configuration hash in `CacheKeyInputs` declaration order.
/// All trailing fields are fixed-width, so the concatenation is unambiguous
/// and stable across runs.
pub fn compute_module_key(inputs: &CacheKeyInputs<'_>) -> ModuleCacheKey {
    let mut hasher = blake3::Hasher::new();
    hasher.update(inputs.file_bytes);
    hasher.update(inputs.domain_config_hash);
    hasher.update(inputs.preset_sha256);
    hasher.update(inputs.lang_profile_hash);
    hasher.update(inputs.resolver_configs_hash);
    hasher.update(inputs.external_contracts_hash);
    hasher.update(inputs.plugin_abi_hash);
    hasher.update(inputs.baseline_hash);
    ModuleCacheKey(*hasher.finalize().as_bytes())
}

/// Deterministic compiled-lifecycle cache key: `preset_sha256 || overrides_bytes`.
pub fn compute_lifecycle_key(preset_sha256: &[u8; 32], overrides_bytes: &[u8]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(preset_sha256);
    hasher.update(overrides_bytes);
    *hasher.finalize().as_bytes()
}
