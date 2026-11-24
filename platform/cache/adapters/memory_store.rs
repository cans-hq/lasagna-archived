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
    fn get_module(&self, key: &ModuleCacheKey) -> Result<Option<ParsedModule>, CacheError> {
        let guard = self.modules.lock().map_err(|e| CacheError::IoFault(e.to_string()))?;
        Ok(guard.get(&key.0).cloned())
    }

    fn put_module(&self, key: &ModuleCacheKey, module: &ParsedModule) -> Result<(), CacheError> {
        let mut guard = self.modules.lock().map_err(|e| CacheError::IoFault(e.to_string()))?;
        guard.insert(key.0, module.clone());
        Ok(())
    }

    fn get_lifecycle(&self, key: &[u8; 32]) -> Result<Option<LifecycleSchema>, CacheError> {
        let guard = self.lifecycles.lock().map_err(|e| CacheError::IoFault(e.to_string()))?;
        Ok(guard.get(key).cloned())
    }

    fn put_lifecycle(&self, key: &[u8; 32], schema: &LifecycleSchema) -> Result<(), CacheError> {
        let mut guard = self.lifecycles.lock().map_err(|e| CacheError::IoFault(e.to_string()))?;
        guard.insert(*key, schema.clone());
        Ok(())
    }
}
