use std::collections::BTreeMap;
use std::sync::Mutex;

use kernel_ir::idl::lifecycle::LifecycleSchema;
use kernel_ir::idl::module_ir::{CacheError, ModuleCacheHook, ModuleCacheKey, ParsedModule};
use kernel_ir::idl::workspace::DomainId;

use super::fs_store::ModuleCacheStore;

/// Parse-cache content identity of a module: `(domain, blake3 file-content hash)`.
type ModuleContentKey = (Option<DomainId>, [u8; 32]);

fn lock_poisoned(guard: &str) -> CacheError {
    CacheError::IoFault(format!("memory cache mutex poisoned: {guard}"))
}

/// In-process cache store.
///
/// Modules are indexed twice: once under the full `ModuleCacheKey` (content +
/// configuration hashes, served by `ModuleCacheStore`) and once under content
/// identity `(domain, blake3_hash)` (served by the `ModuleCacheHook` batch
/// API). Compiled lifecycles are keyed by their 32-byte lifecycle key.
#[derive(Default)]
pub struct MemoryCacheStore {
    modules_by_key: Mutex<BTreeMap<[u8; 32], ParsedModule>>,
    modules_by_content: Mutex<BTreeMap<ModuleContentKey, ParsedModule>>,
    lifecycles: Mutex<BTreeMap<[u8; 32], LifecycleSchema>>,
}

impl ModuleCacheStore for MemoryCacheStore {
    fn get_module(&self, key: &ModuleCacheKey) -> Result<Option<ParsedModule>, CacheError> {
        let map = self.modules_by_key.lock().map_err(|_| lock_poisoned("modules_by_key"))?;
        Ok(map.get(&key.0).cloned())
    }

    fn put_module(&self, key: &ModuleCacheKey, module: &ParsedModule) -> Result<(), CacheError> {
        let mut by_key =
            self.modules_by_key.lock().map_err(|_| lock_poisoned("modules_by_key"))?;
        let mut by_content =
            self.modules_by_content.lock().map_err(|_| lock_poisoned("modules_by_content"))?;
        by_key.insert(key.0, module.clone());
        by_content.insert((module.domain.clone(), module.blake3_hash), module.clone());
        Ok(())
    }

    fn get_lifecycle(&self, key: &[u8; 32]) -> Result<Option<LifecycleSchema>, CacheError> {
        let map = self.lifecycles.lock().map_err(|_| lock_poisoned("lifecycles"))?;
        Ok(map.get(key).cloned())
    }

    fn put_lifecycle(&self, key: &[u8; 32], schema: &LifecycleSchema) -> Result<(), CacheError> {
        let mut map = self.lifecycles.lock().map_err(|_| lock_poisoned("lifecycles"))?;
        map.insert(*key, schema.clone());
        Ok(())
    }
}

impl ModuleCacheHook for MemoryCacheStore {
    /// Aligned batch lookup by content identity; a missing key yields `None`.
    /// A poisoned lock degrades every entry to a miss (the hook has no error
    /// channel, and a miss only costs a re-parse).
    fn cached_modules_batch(
        &self,
        keys: &[(Option<DomainId>, [u8; 32])],
    ) -> Vec<Option<ParsedModule>> {
        let map = match self.modules_by_content.lock() {
            Ok(map) => map,
            Err(_) => return keys.iter().map(|_| None).collect(),
        };
        keys.iter().map(|key| map.get(key).cloned()).collect()
    }

    /// Insert every module keyed by its own `(domain, blake3_hash)`.
    fn store_modules_batch(&self, modules: &[ParsedModule]) -> Result<(), CacheError> {
        let mut map =
            self.modules_by_content.lock().map_err(|_| lock_poisoned("modules_by_content"))?;
        for module in modules {
            map.insert((module.domain.clone(), module.blake3_hash), module.clone());
        }
        Ok(())
    }
}
