use std::io::Read;
use std::path::{Path, PathBuf};
use kernel_ir::idl::lifecycle::LifecycleSchema;
use kernel_ir::idl::module_ir::{hex_encode, CacheError, ModuleCacheHook, ModuleCacheKey, ParsedModule};
use kernel_ir::idl::workspace::DomainId;
use crate::core::codec::{
    decode_lifecycle, decode_module, encode_lifecycle, encode_module, MAX_CACHE_RECORD_BYTES,
};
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

fn module_content_file_key(domain: &Option<DomainId>, module_key: &[u8; 32]) -> [u8; 32] {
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
    hasher.update(module_key);
    *hasher.finalize().as_bytes()
}
fn record_path(dir: &Path, key: &[u8; 32]) -> PathBuf {
    dir.join(hex_encode(key))
}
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
        let content_key = module_content_file_key(&module.domain, &key.0);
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
    fn cached_modules_batch(
        &self,
        keys: &[(Option<DomainId>, [u8; 32])],
    ) -> Vec<Option<ParsedModule>> {
        let dir = self.module_content_dir();
        keys.iter()
            .map(|(domain, module_key)| {
                // The pipeline key already mixes every invalidation trigger
                // (domain config, preset, lang profile, resolvers, external
                // contracts, plugin ABI, baseline), so it is used verbatim —
                // no second epoch hashing of the same trigger bytes.
                let file_key = module_content_file_key(domain, module_key);
                match read_record(&record_path(&dir, &file_key)) {
                    Ok(Some(bytes)) => decode_module(&bytes).ok(),
                    _ => None,
                }
            })
            .collect()
    }
    fn store_modules_batch(
        &self,
        modules: &[(ModuleCacheKey, ParsedModule)],
    ) -> Result<(), CacheError> {
        let dir = self.module_content_dir();
        for (key, module) in modules {
            let payload = encode_module(module)?;
            let file_key = module_content_file_key(&module.domain, &key.0);
            write_record(&record_path(&dir, &file_key), &payload)?;
        }
        Ok(())
    }
}
