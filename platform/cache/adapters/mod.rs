//! Cache adapters: the in-process `MemoryCacheStore` (unchanged, still the
//! zero-config default) and the persistent tiered `DiskCacheStore`
//! (memory + bincode files under `.lasagna/cache/**`).

/// In-memory cache store contract: module + lifecycle-schema caching for a
/// single process invocation; `DiskCacheStore` layers persistent bincode
/// files under `.lasagna/cache/**` on top of the same contract.
pub trait ModuleCacheStore: Send + Sync {
    fn get_module(
        &self,
        key: &kernel_ir::idl::module_ir::ModuleCacheKey,
    ) -> Result<Option<kernel_ir::idl::module_ir::ParsedModule>, kernel_ir::idl::module_ir::CacheError>;
    fn put_module(
        &self,
        key: &kernel_ir::idl::module_ir::ModuleCacheKey,
        module: &kernel_ir::idl::module_ir::ParsedModule,
    ) -> Result<(), kernel_ir::idl::module_ir::CacheError>;
    fn get_lifecycle(
        &self,
        key: &[u8; 32],
    ) -> Result<Option<kernel_ir::idl::lifecycle::LifecycleSchema>, kernel_ir::idl::module_ir::CacheError>;
    fn put_lifecycle(
        &self,
        key: &[u8; 32],
        schema: &kernel_ir::idl::lifecycle::LifecycleSchema,
    ) -> Result<(), kernel_ir::idl::module_ir::CacheError>;
}

pub mod disk_store;
pub mod memory_store;

pub use disk_store::DiskCacheStore;
pub use memory_store::MemoryCacheStore;
