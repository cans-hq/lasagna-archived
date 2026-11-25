use std::path::PathBuf;

use kernel_ir::idl::lifecycle::LifecycleSchema;
use kernel_ir::idl::module_ir::{CacheError, CacheKeyInputs, ModuleCacheHook, ModuleCacheKey, ParsedModule};
use kernel_ir::idl::workspace::DomainId;

use crate::core::cache_key::compute_module_key;

pub trait ModuleCacheStore: Send + Sync {
    fn get_module(&self, key: &ModuleCacheKey) -> Result<Option<ParsedModule>, CacheError>;
    fn put_module(&self, key: &ModuleCacheKey, module: &ParsedModule) -> Result<(), CacheError>;
    fn get_lifecycle(&self, key: &[u8; 32]) -> Result<Option<LifecycleSchema>, CacheError>;
    fn put_lifecycle(&self, key: &[u8; 32], schema: &LifecycleSchema) -> Result<(), CacheError>;
}

#[derive(Debug, Clone)]
pub struct FsCacheStore {
    pub cache_dir: PathBuf,
    pub domain_config_hash: [u8; 32],
    pub preset_sha256: [u8; 32],
    pub lang_profile_hash: [u8; 32],
    pub resolver_configs_hash: [u8; 32],
    pub external_contracts_hash: [u8; 32],
    pub plugin_abi_hash: [u8; 32],
    pub baseline_hash: [u8; 32],
}

impl FsCacheStore {
    pub fn new(cache_dir: PathBuf) -> Self {
        Self {
            cache_dir,
            domain_config_hash: [0u8; 32],
            preset_sha256: [0u8; 32],
            lang_profile_hash: [0u8; 32],
            resolver_configs_hash: [0u8; 32],
            external_contracts_hash: [0u8; 32],
            plugin_abi_hash: [0u8; 32],
            baseline_hash: [0u8; 32],
        }
    }
}

impl ModuleCacheStore for FsCacheStore {
    fn get_module(&self, _key: &ModuleCacheKey) -> Result<Option<ParsedModule>, CacheError> {
        Err(CacheError::NotImplemented)
    }

    fn put_module(&self, _key: &ModuleCacheKey, _module: &ParsedModule) -> Result<(), CacheError> {
        Err(CacheError::NotImplemented)
    }

    fn get_lifecycle(&self, _key: &[u8; 32]) -> Result<Option<LifecycleSchema>, CacheError> {
        Err(CacheError::NotImplemented)
    }

    fn put_lifecycle(&self, _key: &[u8; 32], _schema: &LifecycleSchema) -> Result<(), CacheError> {
        Err(CacheError::NotImplemented)
    }
}

impl ModuleCacheHook for FsCacheStore {
    fn cached_modules_batch(&self, keys: &[(Option<DomainId>, [u8; 32])]) -> Vec<Option<ParsedModule>> {
        keys.iter()
            .map(|(_, blake3)| {
                let key = compute_module_key(&CacheKeyInputs {
                    file_bytes: blake3,
                    domain_config_hash: &self.domain_config_hash,
                    preset_sha256: &self.preset_sha256,
                    lang_profile_hash: &self.lang_profile_hash,
                    resolver_configs_hash: &self.resolver_configs_hash,
                    external_contracts_hash: &self.external_contracts_hash,
                    plugin_abi_hash: &self.plugin_abi_hash,
                    baseline_hash: &self.baseline_hash,
                });
                self.get_module(&key).ok().flatten()
            })
            .collect()
    }

    fn store_modules_batch(&self, _modules: &[ParsedModule]) -> Result<(), CacheError> {
        Err(CacheError::NotImplemented)
    }
}
