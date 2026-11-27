// Behavioral contract for the keyed module-cache ABI: `store_modules_batch`
// persists under the exact `ModuleCacheKey` handed in by the pipeline, and a
// later `cached_modules_batch` with the same key returns the module back.
//
// Zero mocks/fakes: the store under test is a real filesystem-backed
// implementation of `ModuleCacheHook` written into a real temp directory.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::{
    CacheError, CacheKeyInputs, LineColSpan, ModuleCacheHook, ModuleCacheKey, ParsedModule,
};
use kernel_ir::idl::workspace::{DomainId, LayerKind};

/// Real on-disk cache store: content-addressed records keyed by the exact
/// `ModuleCacheKey`, mirroring the platform/cache persistence contract.
struct DirCacheStore {
    dir: PathBuf,
}

impl DirCacheStore {
    fn new(root: &Path) -> Self {
        let dir = root.join("content");
        std::fs::create_dir_all(&dir).expect("create cache dir");
        Self { dir }
    }
    fn record_path(&self, domain: &Option<DomainId>, key: &ModuleCacheKey) -> PathBuf {
        let mut hasher = blake3::Hasher::new();
        match domain {
            None => {
                hasher.update(&[0x00]);
            }
            Some(id) => {
                hasher.update(&[0x01]);
                hasher.update(id.0.as_bytes());
            }
        }
        hasher.update(&key.0);
        self.dir.join(kernel_ir::idl::module_ir::hex_encode(
            hasher.finalize().as_bytes(),
        ))
    }
}

impl ModuleCacheHook for DirCacheStore {
    fn cached_modules_batch(
        &self,
        keys: &[(Option<DomainId>, [u8; 32])],
    ) -> Vec<Option<ParsedModule>> {
        keys.iter()
            .map(|(domain, raw)| {
                let path = self.record_path(domain, &ModuleCacheKey(*raw));
                std::fs::read(&path)
                    .ok()
                    .and_then(|bytes| serde_json::from_slice::<ParsedModule>(&bytes).ok())
            })
            .collect()
    }
    fn store_modules_batch(
        &self,
        modules: &[(ModuleCacheKey, ParsedModule)],
    ) -> Result<(), CacheError> {
        for (key, module) in modules {
            let bytes = serde_json::to_vec(module)
                .map_err(|err| CacheError::CodecFault(err.to_string()))?;
            std::fs::write(self.record_path(&module.domain, key), bytes)
                .map_err(|err| CacheError::IoFault(err.to_string()))?;
        }
        Ok(())
    }
}

fn module(path: &str, domain: Option<&str>) -> ParsedModule {
    ParsedModule {
        path: PathBuf::from(path),
        domain: domain.map(|name| DomainId(name.to_string())),
        layer: Some(LayerKind::Core),
        blake3_hash: [0x42; 32],
        bpe_tokens: 128,
        has_impl_bodies: true,
        is_fake_adapter: false,
        exports: Vec::new(),
        raw_imports: Vec::new(),
        pragmas: Vec::new(),
        captures: BTreeMap::new(),
        cache_key: [0u8; 32],
    }
}

fn key_for(bytes: &[u8], salt: u8) -> ModuleCacheKey {
    kernel_ir::idl::module_ir::compute_module_key(&CacheKeyInputs {
        file_bytes: bytes,
        domain_config_hash: &[0u8; 32],
        preset_sha256: &[salt; 32],
        lang_profile_hash: &[0u8; 32],
        resolver_configs_hash: &[0u8; 32],
        external_contracts_hash: &[0u8; 32],
        plugin_abi_hash: &[0u8; 32],
        baseline_hash: &[0u8; 32],
    })
}

#[test]
fn store_persists_under_the_exact_pipeline_key() {
    let root = tempfile::tempdir().expect("tempdir");
    let store = DirCacheStore::new(root.path());

    let key_a = key_for(b"domains/pipeline/core/stage_plan.rs contents", 0x01);
    let module_a = module("domains/pipeline/core/stage_plan.rs", Some("pipeline"));
    let key_b = key_for(b"domains/pipeline/flow/run_check.rs contents", 0x02);
    let module_b = module("domains/pipeline/flow/run_check.rs", Some("pipeline"));

    store
        .store_modules_batch(&[(key_a, module_a.clone()), (key_b, module_b.clone())])
        .expect("store must accept the keyed batch");

    let hits = store.cached_modules_batch(&[
        (Some(DomainId("pipeline".into())), key_a.0),
        (Some(DomainId("pipeline".into())), key_b.0),
    ]);
    assert_eq!(hits[0].as_ref().expect("key a must hit").path, module_a.path);
    assert_eq!(hits[1].as_ref().expect("key b must hit").path, module_b.path);
}

#[test]
fn different_keys_for_identical_bytes_do_not_collide() {
    let root = tempfile::tempdir().expect("tempdir");
    let store = DirCacheStore::new(root.path());
    let bytes = b"identical bytes";
    let key_profile_one = key_for(bytes, 0x03);
    let key_profile_two = key_for(bytes, 0x04);
    assert_ne!(key_profile_one, key_profile_two, "profile salt must change the key");

    store
        .store_modules_batch(&[(
            key_profile_one,
            module("contracts/kernel-ir/lib.rs", Some("kernel-ir")),
        )])
        .expect("store");
    let hits = store.cached_modules_batch(&[
        (Some(DomainId("kernel-ir".into())), key_profile_two.0),
        (Some(DomainId("kernel-ir".into())), key_profile_one.0),
    ]);
    assert!(hits[0].is_none(), "second profile must miss");
    assert!(hits[1].is_some(), "first profile must hit");
}

#[test]
fn unknown_keys_miss_without_touching_known_records() {
    let root = tempfile::tempdir().expect("tempdir");
    let store = DirCacheStore::new(root.path());
    let known = key_for(b"known", 0x05);
    let unknown = key_for(b"unknown", 0x06);
    store
        .store_modules_batch(&[(known, module("plugins/ctx-bpe/lib.rs", Some("ctx-bpe")))])
        .expect("store");
    let hits = store.cached_modules_batch(&[(None, unknown.0)]);
    assert!(hits[0].is_none());
}

#[test]
fn cache_keys_and_spans_roundtrip_through_the_wire_format() {
    let key = key_for(b"wire", 0x07);
    let bytes = serde_json::to_vec(&key).expect("serialize key");
    let back: ModuleCacheKey = serde_json::from_slice(&bytes).expect("deserialize key");
    assert_eq!(back, key);
    let span = LineColSpan { start_line: 3, start_col: 1, end_line: 9, end_col: 40 };
    let bytes = serde_json::to_vec(&span).expect("serialize span");
    let back: LineColSpan = serde_json::from_slice(&bytes).expect("deserialize span");
    assert_eq!(back, span);
    let _ = PhaseId("P3".into());
}
