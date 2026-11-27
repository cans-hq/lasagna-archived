/// In-memory cache store contract: module + lifecycle-schema caching for a
/// single process invocation (the disk IR cache is gone until benchmarks
/// justify one).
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

pub mod memory_store;
