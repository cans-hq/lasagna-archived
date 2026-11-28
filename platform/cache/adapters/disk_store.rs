//! Persistent disk IR cache (WO A1 task 5): a tiered
//! `DiskCacheStore = MemoryCacheStore + bincode files` under
//! `.lasagna/cache/modules/<blake3>.bin` and
//! `.lasagna/cache/lifecycle/<blake3>.bin`. Reads are bounded on BOTH
//! axes — a metadata size gate before any allocation and a bincode
//! deserialization limit — so a corrupted or hostile cache file can never
//! OOM the kernel. `MemoryCacheStore` keeps working unchanged; apps that
//! only want in-process caching keep constructing it directly.

use std::path::{Path, PathBuf};

use kernel_ir::idl::lifecycle::LifecycleSchema;
use kernel_ir::idl::module_ir::{hex_encode, CacheError, ModuleCacheKey, ParsedModule};
use kernel_ir::idl::workspace::DomainId;
use bincode::Options as _;

use crate::adapters::memory_store::MemoryCacheStore;
use crate::adapters::ModuleCacheStore;

/// Per-entry read ceiling: a cache file larger than this is corrupt
/// (rejected before any allocation).
const MAX_ENTRY_BYTES: u64 = 16 * 1024 * 1024;
/// Deserialization allocation limit: bounds the vec/string allocations
/// bincode performs while reading a (possibly corrupt) entry.
const MAX_DECODE_BYTES: u64 = 32 * 1024 * 1024;

fn disk_fault(context: &str, path: &Path, err: impl std::fmt::Display) -> CacheError {
    CacheError::IoFault(format!("disk cache {context} {}: {err}", path.display()))
}

/// Tiered cache: in-memory first hop, `.lasagna/cache/**` second hop.
pub struct DiskCacheStore {
    modules_dir: PathBuf,
    lifecycle_dir: PathBuf,
    memory: MemoryCacheStore,
}

impl DiskCacheStore {
    /// Open (and create) the persistent cache under `cache_dir` — the
    /// composition root passes `.lasagna/cache`. Directory-creation
    /// failures surface immediately so a read-only repo fails loudly on
    /// the first cache write instead of at every read.
    pub fn open(cache_dir: impl Into<PathBuf>) -> Result<Self, CacheError> {
        let root: PathBuf = cache_dir.into();
        let modules_dir = root.join("modules");
        let lifecycle_dir = root.join("lifecycle");
        for dir in [&modules_dir, &lifecycle_dir] {
            std::fs::create_dir_all(dir)
                .map_err(|err| disk_fault("mkdir", dir, err))?;
        }
        Ok(Self {
            modules_dir,
            lifecycle_dir,
            memory: MemoryCacheStore::default(),
        })
    }

    fn module_path(&self, key: &[u8; 32]) -> PathBuf {
        self.modules_dir.join(format!("{}.bin", hex_encode(key)))
    }

    fn lifecycle_path(&self, key: &[u8; 32]) -> PathBuf {
        self.lifecycle_dir.join(format!("{}.bin", hex_encode(key)))
    }

    /// Read one entry with both bounds: the metadata size gate rejects
    /// oversized files before allocating, the bincode `with_limit` bounds
    /// the decode itself. A corrupt/oversized entry is deleted (best
    /// effort) and reported as a miss — the kernel recomputes it.
    fn read_entry<T: serde::de::DeserializeOwned>(
        &self,
        path: &Path,
    ) -> Result<Option<T>, CacheError> {
        let metadata = match std::fs::metadata(path) {
            Ok(metadata) => metadata,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(disk_fault("stat", path, err)),
        };
        if !metadata.is_file() || metadata.len() > MAX_ENTRY_BYTES {
            let _ = std::fs::remove_file(path);
            return Ok(None);
        }
        let bytes = std::fs::read(path).map_err(|err| disk_fault("read", path, err))?;
        let decoded: Result<T, _> = bincode::options()
            .with_limit(MAX_DECODE_BYTES)
            .deserialize::<T>(&bytes);
        match decoded {
            Ok(value) => Ok(Some(value)),
            Err(_) => {
                // Corrupt entry: drop it and fall through as a miss.
                let _ = std::fs::remove_file(path);
                Ok(None)
            }
        }
    }

    /// Atomically persist one entry (tempfile + rename, sync_all): the
    /// same atomic-write semantics as `platform/telemetry`'s
    /// `adapters/atomic_io.rs` (stage next to the target, flush + sync,
    /// `persist` into place, retry with exponential backoff when a
    /// Windows AV/indexer lock races the rename). The two crates each
    /// keep one private copy because a platform -> platform dependency
    /// would be a CROSS_DOMAIN_IMPORT under the workspace DAG law; the
    /// shared hex spelling is the kernel-ir `hex_encode` both use.
    fn write_entry(
        &self,
        path: &Path,
        value: &impl serde::Serialize,
    ) -> Result<(), CacheError> {
        let body: Vec<u8> = bincode::options()
            .with_limit(MAX_DECODE_BYTES)
            .serialize(value)
            .map_err(|err| disk_fault("encode", path, err))?;
        let parent = path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        const MAX_RETRIES: u32 = 6;
        let mut attempt: u32 = 0;
        loop {
            let staged = (|| -> Result<(), std::io::Error> {
                use std::io::Write;
                let mut tmp = tempfile::NamedTempFile::new_in(&parent)?;
                tmp.write_all(&body)?;
                tmp.flush()?;
                tmp.as_file().sync_all()?;
                tmp.persist(path).map_err(|err| err.error)?;
                Ok(())
            })();
            match staged {
                Ok(()) => return Ok(()),
                Err(err) => {
                    attempt += 1;
                    if attempt > MAX_RETRIES || !cfg!(windows) {
                        return Err(disk_fault("persist", path, err));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(
                        1 << (attempt - 1).min(5),
                    ));
                }
            }
        }
    }
}

impl ModuleCacheStore for DiskCacheStore {
    fn get_module(&self, key: &ModuleCacheKey) -> Result<Option<ParsedModule>, CacheError> {
        if let Some(hit) = self.memory.get_module(key)? {
            return Ok(Some(hit));
        }
        self.read_entry(&self.module_path(&key.0))
    }

    fn put_module(&self, key: &ModuleCacheKey, module: &ParsedModule) -> Result<(), CacheError> {
        self.memory.put_module(key, module)?;
        self.write_entry(&self.module_path(&key.0), module)
    }

    fn get_lifecycle(&self, key: &[u8; 32]) -> Result<Option<LifecycleSchema>, CacheError> {
        if let Some(hit) = self.memory.get_lifecycle(key)? {
            return Ok(Some(hit));
        }
        self.read_entry(&self.lifecycle_path(key))
    }

    fn put_lifecycle(&self, key: &[u8; 32], schema: &LifecycleSchema) -> Result<(), CacheError> {
        self.memory.put_lifecycle(key, schema)?;
        self.write_entry(&self.lifecycle_path(key), schema)
    }
}

impl kernel_ir::idl::module_ir::ModuleCacheHook for DiskCacheStore {
    fn cached_modules_batch(
        &self,
        keys: &[(Option<DomainId>, [u8; 32])],
    ) -> Vec<Option<ParsedModule>> {
        let mut hits = self.memory.cached_modules_batch(keys);
        for (idx, (_, key)) in keys.iter().enumerate() {
            if hits[idx].is_some() {
                continue;
            }
            if let Ok(Some(module)) = self.read_entry(&self.module_path(key)) {
                hits[idx] = Some(module);
            }
        }
        hits
    }

    fn store_modules_batch(
        &self,
        modules: &[(ModuleCacheKey, ParsedModule)],
    ) -> Result<(), CacheError> {
        // Memory first (in-process reads keep hitting), then disk.
        self.memory.store_modules_batch(modules)?;
        for (key, module) in modules {
            self.write_entry(&self.module_path(&key.0), module)?;
        }
        Ok(())
    }
}
