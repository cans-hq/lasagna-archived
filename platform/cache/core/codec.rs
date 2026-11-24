use kernel_ir::idl::lifecycle::LifecycleSchema;
use kernel_ir::idl::module_ir::ParsedModule;

pub const MAX_CACHE_RECORD_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CacheError {
    NotImplemented,
    PayloadTooLarge { bytes: usize, limit: usize },
    CodecFault(String),
    IoFault(String),
}

pub fn encode_module(_module: &ParsedModule) -> Result<Vec<u8>, CacheError> {
    todo!("bincode encode ParsedModule with size bound") // stub-until: P3
}

pub fn decode_module(_bytes: &[u8]) -> Result<ParsedModule, CacheError> {
    todo!("bincode decode ParsedModule with size bound") // stub-until: P3
}

pub fn encode_lifecycle(_schema: &LifecycleSchema) -> Result<Vec<u8>, CacheError> {
    todo!("bincode encode LifecycleSchema") // stub-until: P3
}

pub fn decode_lifecycle(_bytes: &[u8]) -> Result<LifecycleSchema, CacheError> {
    todo!("bincode decode LifecycleSchema") // stub-until: P3
}
