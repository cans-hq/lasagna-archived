use kernel_ir::idl::lifecycle::LifecycleSchema;
use kernel_ir::idl::module_ir::{CacheError, ParsedModule};

/// Hard upper bound for a single serialized cache record (8 MiB), enforced on
/// encode output and decode input alike.
pub const MAX_CACHE_RECORD_BYTES: usize = 8 * 1024 * 1024;

fn enforce_size_bound(bytes: usize) -> Result<(), CacheError> {
    if bytes > MAX_CACHE_RECORD_BYTES {
        Err(CacheError::PayloadTooLarge { bytes, limit: MAX_CACHE_RECORD_BYTES })
    } else {
        Ok(())
    }
}

/// Bincode-encode a `ParsedModule`, rejecting payloads above
/// `MAX_CACHE_RECORD_BYTES`.
pub fn encode_module(module: &ParsedModule) -> Result<Vec<u8>, CacheError> {
    let payload = bincode::serialize(module)
        .map_err(|err| CacheError::CodecFault(err.to_string()))?;
    enforce_size_bound(payload.len())?;
    Ok(payload)
}

/// Bincode-decode a `ParsedModule`; oversized or corrupt input is rejected.
pub fn decode_module(bytes: &[u8]) -> Result<ParsedModule, CacheError> {
    enforce_size_bound(bytes.len())?;
    bincode::deserialize(bytes).map_err(|err| CacheError::CodecFault(err.to_string()))
}

/// Bincode-encode a `LifecycleSchema`, rejecting payloads above
/// `MAX_CACHE_RECORD_BYTES`.
pub fn encode_lifecycle(schema: &LifecycleSchema) -> Result<Vec<u8>, CacheError> {
    let payload = bincode::serialize(schema)
        .map_err(|err| CacheError::CodecFault(err.to_string()))?;
    enforce_size_bound(payload.len())?;
    Ok(payload)
}

/// Bincode-decode a `LifecycleSchema`; oversized or corrupt input is rejected.
pub fn decode_lifecycle(bytes: &[u8]) -> Result<LifecycleSchema, CacheError> {
    enforce_size_bound(bytes.len())?;
    bincode::deserialize(bytes).map_err(|err| CacheError::CodecFault(err.to_string()))
}
