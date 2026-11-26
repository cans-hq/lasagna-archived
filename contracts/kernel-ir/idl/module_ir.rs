use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::lifecycle::PhaseId;
use super::workspace::{DomainId, LayerKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ByteSpan {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineColSpan {
    pub start_line: u32,
    pub start_col: u32,
    pub end_line: u32,
    pub end_col: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SymbolKind {
    Type,
    Interface,
    Function,
    Event,
    ErrorUnion,
    Constant,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportedSymbol {
    pub name: String,
    pub kind: SymbolKind,
    pub signature_span: ByteSpan,
    pub body_span: Option<ByteSpan>,
    pub normalized_sig_hash: u64,
    pub transitive_type_hash: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawImport {
    pub specifier: String,
    pub imported_symbols: Vec<String>,
    pub span: LineColSpan,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportEdge {
    pub src_file: PathBuf,
    pub dst_file: PathBuf,
    pub dst_domain: Option<DomainId>,
    pub dst_layer: Option<LayerKind>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InlinePragma {
    pub rule_id: String,
    pub reason: String,
    pub until: PhaseId,
    pub approved_by: Option<String>,
    pub span: LineColSpan,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AstCaptureHit {
    pub query_id: String,
    pub span: LineColSpan,
    pub symbol: Option<String>,
    pub payload: Option<String>,
    pub metadata: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedModule {
    pub path: PathBuf,
    pub domain: Option<DomainId>,
    pub layer: Option<LayerKind>,
    pub blake3_hash: [u8; 32],
    pub bpe_tokens: u32,
    pub has_impl_bodies: bool,
    pub is_fake_adapter: bool,
    pub exports: Vec<ExportedSymbol>,
    pub raw_imports: Vec<RawImport>,
    pub pragmas: Vec<InlinePragma>,
    pub captures: BTreeMap<String, Vec<AstCaptureHit>>,
    /// §6.3 eight-input cache key (zero until the CST pool computes it);
    /// older cache records deserialize with the zero default.
    #[serde(default)]
    pub cache_key: [u8; 32],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainGraphEdge {
    pub from: DomainId,
    pub to: DomainId,
    pub via_files: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainGraph {
    pub nodes: Vec<DomainId>,
    pub edges: Vec<DomainGraphEdge>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleReachability {
    pub nodes: Vec<PathBuf>,
    pub edges: Vec<(PathBuf, PathBuf)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ModuleCacheKey(pub [u8; 32]);

pub struct CacheKeyInputs<'a> {
    pub file_bytes: &'a [u8],
    pub domain_config_hash: &'a [u8; 32],
    pub preset_sha256: &'a [u8; 32],
    pub lang_profile_hash: &'a [u8; 32],
    pub resolver_configs_hash: &'a [u8; 32],
    pub external_contracts_hash: &'a [u8; 32],
    pub plugin_abi_hash: &'a [u8; 32],
    pub baseline_hash: &'a [u8; 32],
}

/// Canonical lowercase hex encoder (§4 dedup: one implementation in the
/// shared contract surface instead of per-crate copies). Every producer of
/// hex-text hashes/digests must go through this so byte order and case stay
/// uniform across the workspace.
pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX_DIGITS[(byte >> 4) as usize] as char);
        out.push(HEX_DIGITS[(byte & 0x0f) as usize] as char);
    }
    out
}

/// Deterministic module cache key (§6.3 formula, shared single source:
/// contracts host it so `domains/*`, `platform/*` and plugins all agree).
/// Layout: `file_bytes || domain_config_hash || preset_sha256 ||
/// lang_profile_hash || resolver_configs_hash || external_contracts_hash ||
/// plugin_abi_hash || baseline_hash`.
pub fn compute_module_key(inputs: &CacheKeyInputs<'_>) -> ModuleCacheKey {
    let mut hasher = blake3::Hasher::new();
    hasher.update(inputs.file_bytes);
    hasher.update(inputs.domain_config_hash);
    hasher.update(inputs.preset_sha256);
    hasher.update(inputs.lang_profile_hash);
    hasher.update(inputs.resolver_configs_hash);
    hasher.update(inputs.external_contracts_hash);
    hasher.update(inputs.plugin_abi_hash);
    hasher.update(inputs.baseline_hash);
    ModuleCacheKey(*hasher.finalize().as_bytes())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CacheError {
    NotImplemented,
    PayloadTooLarge { bytes: usize, limit: usize },
    CodecFault(String),
    IoFault(String),
}

pub trait ModuleCacheHook: Send + Sync {
    fn cached_modules_batch(
        &self,
        keys: &[(Option<DomainId>, [u8; 32])],
    ) -> Vec<Option<ParsedModule>>;
    fn store_modules_batch(&self, modules: &[ParsedModule]) -> Result<(), CacheError>;
}
