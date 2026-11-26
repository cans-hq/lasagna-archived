use std::io::Read;
use std::path::{Path, PathBuf};
use kernel_ir::idl::lifecycle::LifecycleSchema;
use kernel_ir::idl::module_ir::{hex_encode, CacheError, ModuleCacheHook, ModuleCacheKey, ParsedModule};
use kernel_ir::idl::workspace::DomainId;
use crate::core::codec::{
    decode_lifecycle, decode_module, encode_lifecycle, encode_module, MAX_CACHE_RECORD_BYTES,
};
use crate::core::epoch::{epoch_from_trigger_bytes, mix_epoch, ZERO_EPOCH};
pub trait ModuleCacheStore: Send + Sync {
    fn get_module(&self, key: &ModuleCacheKey) -> Result<Option<ParsedModule>, CacheError>;
    fn put_module(&self, key: &ModuleCacheKey, module: &ParsedModule) -> Result<(), CacheError>;
    fn get_lifecycle(&self, key: &[u8; 32]) -> Result<Option<LifecycleSchema>, CacheError>;
    fn put_lifecycle(&self, key: &[u8; 32], schema: &LifecycleSchema) -> Result<(), CacheError>;
}
#[derive(Debug, Clone)]
pub struct FsCacheStore {
    pub cache_dir: PathBuf,
    pub domain_config_hash: [u8; 32],
    pub preset_sha256: [u8; 32],
    pub lang_profile_hash: [u8; 32],
    pub resolver_configs_hash: [u8; 32],
    pub external_contracts_hash: [u8; 32],
    pub plugin_abi_hash: [u8; 32],
    pub baseline_hash: [u8; 32],
    pub invalidation_epoch: [u8; 32],
}
impl FsCacheStore {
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
            invalidation_epoch: ZERO_EPOCH,
        }
    }
    pub fn with_invalidation_triggers(mut self, repo_root: &Path, triggers: &[PathBuf]) -> Self {
        let mut parts: Vec<Vec<u8>> = Vec::new();
        for trigger in triggers {
            if let Ok(bytes) = std::fs::read(repo_root.join(trigger)) {
                parts.push(bytes);
            }
        }
        let borrowed: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
        self.invalidation_epoch = epoch_from_trigger_bytes(&borrowed);
        self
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
    fn module_record_key(&self, key: &[u8; 32]) -> [u8; 32] {
        mix_epoch(key, &self.invalidation_epoch)
    }
}

fn module_content_file_key(
    domain: &Option<DomainId>,
    content_hash: &[u8; 32],
    epoch: &[u8; 32],
) -> [u8; 32] {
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
    if *epoch != ZERO_EPOCH {
        hasher.update(epoch);
    }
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
        let path = record_path(&self.module_key_dir(), &self.module_record_key(&key.0));
        match read_record(&path)? {
            Some(bytes) => decode_module(&bytes).map(Some),
            None => Ok(None),
        }
    }
    fn put_module(&self, key: &ModuleCacheKey, module: &ParsedModule) -> Result<(), CacheError> {
        let payload = encode_module(module)?;
        write_record(&record_path(&self.module_key_dir(), &self.module_record_key(&key.0)), &payload)?;
        let content_key =
            module_content_file_key(&module.domain, &module.blake3_hash, &self.invalidation_epoch);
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
            .map(|(domain, content_hash)| {
                let file_key =
                    module_content_file_key(domain, content_hash, &self.invalidation_epoch);
                match read_record(&record_path(&dir, &file_key)) {
                    Ok(Some(bytes)) => decode_module(&bytes).ok(),
                    _ => None,
                }
            })
            .collect()
    }
    fn store_modules_batch(&self, modules: &[ParsedModule]) -> Result<(), CacheError> {
        let dir = self.module_content_dir();
        for module in modules {
            let payload = encode_module(module)?;
            let effective = if module.cache_key == [0u8; 32] {
                module.blake3_hash
            } else {
                module.cache_key
            };
            let file_key =
                module_content_file_key(&module.domain, &effective, &self.invalidation_epoch);
            write_record(&record_path(&dir, &file_key), &payload)?;
        }
        Ok(())
    }
}
