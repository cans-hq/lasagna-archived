use std::path::PathBuf;

use kernel_ir::idl::lifecycle::LifecycleSchema;
use kernel_ir::idl::module_ir::ParsedModule;

pub use crate::core::cache_key::{
    compute_lifecycle_key, compute_module_key, CacheKeyInputs, ModuleCacheKey,
};
pub use crate::core::codec::{decode_lifecycle, decode_module, encode_lifecycle, encode_module, CacheError};

pub trait ModuleCacheStore: Send + Sync {
    fn get_module(&self, key: &ModuleCacheKey) -> Result<Option<ParsedModule>, CacheError>;
    fn put_module(&self, key: &ModuleCacheKey, module: &ParsedModule) -> Result<(), CacheError>;
    fn get_lifecycle(&self, key: &[u8; 32]) -> Result<Option<LifecycleSchema>, CacheError>;
    fn put_lifecycle(&self, key: &[u8; 32], schema: &LifecycleSchema) -> Result<(), CacheError>;
}

#[derive(Debug, Clone)]
pub struct FsCacheStore {
    pub cache_dir: PathBuf,
}

impl FsCacheStore {
    pub fn new(cache_dir: PathBuf) -> Self {
        Self { cache_dir }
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
