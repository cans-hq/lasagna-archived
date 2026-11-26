use std::io::Read;
use std::path::{Path, PathBuf};

use kernel_ir::idl::lifecycle::LifecycleSchema;
use kernel_ir::idl::module_ir::{CacheError, ModuleCacheHook, ModuleCacheKey, ParsedModule};
use kernel_ir::idl::workspace::DomainId;

use crate::core::codec::{
    decode_lifecycle, decode_module, encode_lifecycle, encode_module, MAX_CACHE_RECORD_BYTES,
};

/// On-disk cache access by full input-derived key.
///
/// Layout: one bincode record per key, filename = 64 lowercase hex chars,
/// parent directories created on write:
/// - `<cache_dir>/modules/<hex(ModuleCacheKey)>` — records filed under the
///   complete cache key (file content + configuration hashes).
/// - `<cache_dir>/content/<hex(blake3(domain_tag || domain || content_hash))>`
///   — parse-cache records filed by `(domain, blake3 content hash)` for the
///   `ModuleCacheHook` batch API.
/// - `<cache_dir>/lifecycles/<hex(lifecycle_key)>` — compiled lifecycle schemas.
pub trait ModuleCacheStore: Send + Sync {
    fn get_module(&self, key: &ModuleCacheKey) -> Result<Option<ParsedModule>, CacheError>;
    fn put_module(&self, key: &ModuleCacheKey, module: &ParsedModule) -> Result<(), CacheError>;
    fn get_lifecycle(&self, key: &[u8; 32]) -> Result<Option<LifecycleSchema>, CacheError>;
    fn put_lifecycle(&self, key: &[u8; 32], schema: &LifecycleSchema) -> Result<(), CacheError>;
}

#[derive(Debug, Clone)]
pub struct FsCacheStore {
    pub cache_dir: PathBuf,
    /// `CacheKeyInputs` hash components. Zeroed at construction until wiring
    /// supplies the resolved workspace values; they are `pub` so callers can
    /// populate them before computing module keys.
    pub domain_config_hash: [u8; 32],
    pub preset_sha256: [u8; 32],
    pub lang_profile_hash: [u8; 32],
    pub resolver_configs_hash: [u8; 32],
    pub external_contracts_hash: [u8; 32],
    pub plugin_abi_hash: [u8; 32],
    pub baseline_hash: [u8; 32],
}

impl FsCacheStore {
    /// Construct a store rooted at `cache_dir`. Record files (and their
    /// directories) are created lazily on first write.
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

    fn module_key_dir(&self) -> PathBuf {
        self.cache_dir.join("modules")
    }

    fn module_content_dir(&self) -> PathBuf {
        self.cache_dir.join("content")
    }

    fn lifecycle_dir(&self) -> PathBuf {
        self.cache_dir.join("lifecycles")
    }
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

/// Stable 32-byte file key for the `(domain, content hash)` namespace.
/// `0x00` tags `None`; `0x01 || domain bytes` tags `Some`. The fixed-width
/// 32-byte content hash at the tail keeps the encoding unambiguous.
fn module_content_file_key(domain: &Option<DomainId>, content_hash: &[u8; 32]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    match domain {
        None => {
            hasher.update(&[0x00]);
        }
        Some(domain_id) => {
            hasher.update(&[0x01]);
            hasher.update(domain_id.0.as_bytes());
        }
    }
    hasher.update(content_hash);
    *hasher.finalize().as_bytes()
}

fn record_path(dir: &Path, key: &[u8; 32]) -> PathBuf {
    dir.join(hex_encode(key))
}

/// Read one record. A missing file (or missing parent directory) is a cache
/// miss. The on-disk size is checked before reading so oversized records are
/// rejected without buffering them.
fn read_record(path: &Path) -> Result<Option<Vec<u8>>, CacheError> {
    let mut file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => {
            return Err(CacheError::IoFault(format!(
                "cache open {}: {err}",
                path.display()
            )))
        }
    };
    let len = file
        .metadata()
        .map_err(|err| CacheError::IoFault(format!("cache stat {}: {err}", path.display())))?
        .len();
    if len > MAX_CACHE_RECORD_BYTES as u64 {
        return Err(CacheError::PayloadTooLarge { bytes: len as usize, limit: MAX_CACHE_RECORD_BYTES });
    }
    let mut bytes = Vec::with_capacity(len as usize);
    file.read_to_end(&mut bytes)
        .map_err(|err| CacheError::IoFault(format!("cache read {}: {err}", path.display())))?;
    Ok(Some(bytes))
}

/// Write one record, creating parent directories as needed.
fn write_record(path: &Path, bytes: &[u8]) -> Result<(), CacheError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| {
            CacheError::IoFault(format!("cache mkdir {}: {err}", parent.display()))
        })?;
    }
    std::fs::write(path, bytes).map_err(|err| {
        CacheError::IoFault(format!("cache write {}: {err}", path.display()))
    })
}

impl ModuleCacheStore for FsCacheStore {
    fn get_module(&self, key: &ModuleCacheKey) -> Result<Option<ParsedModule>, CacheError> {
        let path = record_path(&self.module_key_dir(), &key.0);
        match read_record(&path)? {
            Some(bytes) => decode_module(&bytes).map(Some),
            None => Ok(None),
        }
    }

    fn put_module(&self, key: &ModuleCacheKey, module: &ParsedModule) -> Result<(), CacheError> {
        let payload = encode_module(module)?;
        write_record(&record_path(&self.module_key_dir(), &key.0), &payload)?;
        let content_key = module_content_file_key(&module.domain, &module.blake3_hash);
        write_record(&record_path(&self.module_content_dir(), &content_key), &payload)?;
        Ok(())
    }

    fn get_lifecycle(&self, key: &[u8; 32]) -> Result<Option<LifecycleSchema>, CacheError> {
        let path = record_path(&self.lifecycle_dir(), key);
        match read_record(&path)? {
            Some(bytes) => decode_lifecycle(&bytes).map(Some),
            None => Ok(None),
        }
    }

    fn put_lifecycle(&self, key: &[u8; 32], schema: &LifecycleSchema) -> Result<(), CacheError> {
        let payload = encode_lifecycle(schema)?;
        write_record(&record_path(&self.lifecycle_dir(), key), &payload)
    }
}

impl ModuleCacheHook for FsCacheStore {
    /// Batch read by content identity. Missing records, unreadable records,
    /// and records that fail to decode all degrade to `None` (cache miss):
    /// the hook has no error channel, and a miss only costs a re-parse.
    fn cached_modules_batch(
        &self,
        keys: &[(Option<DomainId>, [u8; 32])],
    ) -> Vec<Option<ParsedModule>> {
        let dir = self.module_content_dir();
        keys.iter()
            .map(|(domain, content_hash)| {
                let file_key = module_content_file_key(domain, content_hash);
                match read_record(&record_path(&dir, &file_key)) {
                    Ok(Some(bytes)) => decode_module(&bytes).ok(),
                    _ => None,
                }
            })
            .collect()
    }

    /// Encode and persist every module under its own
    /// `(domain, blake3_hash)`-derived file key.
    fn store_modules_batch(&self, modules: &[ParsedModule]) -> Result<(), CacheError> {
        let dir = self.module_content_dir();
        for module in modules {
            let payload = encode_module(module)?;
            let file_key = module_content_file_key(&module.domain, &module.blake3_hash);
            write_record(&record_path(&dir, &file_key), &payload)?;
        }
        Ok(())
    }
}
