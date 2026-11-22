use std::collections::BTreeMap;
use std::sync::Mutex;

use kernel_ir::idl::lifecycle::LifecycleSchema;
use kernel_ir::idl::module_ir::ParsedModule;

use super::fs_store::ModuleCacheStore;
use crate::core::cache_key::ModuleCacheKey;
use crate::core::codec::CacheError;

#[derive(Default)]
pub struct MemoryCacheStore {
    modules: Mutex<BTreeMap<[u8; 32], ParsedModule>>,
    lifecycles: Mutex<BTreeMap<[u8; 32], LifecycleSchema>>,
}

impl ModuleCacheStore for MemoryCacheStore {
    fn get_module(&self, _key: &ModuleCacheKey) -> Result<Option<ParsedModule>, CacheError> {
        todo!("read cached ParsedModule from memory map")
    }

    fn put_module(&self, _key: &ModuleCacheKey, _module: &ParsedModule) -> Result<(), CacheError> {
        todo!("write ParsedModule into memory map")
    }

    fn get_lifecycle(&self, _key: &[u8; 32]) -> Result<Option<LifecycleSchema>, CacheError> {
        todo!("read cached LifecycleSchema from memory map")
    }

    fn put_lifecycle(&self, _key: &[u8; 32], _schema: &LifecycleSchema) -> Result<(), CacheError> {
        todo!("write LifecycleSchema into memory map")
    }
}
