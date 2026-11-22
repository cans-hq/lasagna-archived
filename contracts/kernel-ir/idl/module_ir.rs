use std::collections::BTreeMap;
use std::path::PathBuf;

use petgraph::graph::DiGraph;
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
    pub is_fake_adapter: bool,
    pub blake3_hash: [u8; 32],
    pub bpe_tokens: u32,
    pub exports: Vec<ExportedSymbol>,
    pub raw_imports: Vec<RawImport>,
    pub has_impl_bodies: bool,
    pub pragmas: Vec<InlinePragma>,
    pub captures: BTreeMap<String, Vec<AstCaptureHit>>,
}

#[derive(Debug, Clone)]
pub struct DomainGraph(pub DiGraph<DomainId, Vec<PathBuf>>);

#[derive(Debug, Clone)]
pub struct ModuleReachability(pub DiGraph<PathBuf, ()>);
