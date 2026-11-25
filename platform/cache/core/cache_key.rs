use kernel_ir::idl::module_ir::{CacheKeyInputs, ModuleCacheKey};

pub fn compute_module_key(_inputs: &CacheKeyInputs<'_>) -> ModuleCacheKey {
    todo!("compute module blake3 cache key")
}

pub fn compute_lifecycle_key(_preset_sha256: &[u8; 32], _overrides_bytes: &[u8]) -> [u8; 32] {
    todo!("compute lifecycle schema blake3 key") // stub-until: P3
}
