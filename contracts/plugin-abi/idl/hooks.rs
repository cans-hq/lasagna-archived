use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use kernel_ir::idl::config::ResolvedGlobalConfig;
use kernel_ir::idl::lifecycle::{ApprovalPolicy, LifecycleSchema, PhaseId};
use kernel_ir::idl::module_ir::{DomainGraph, ImportEdge, ParsedModule};
use kernel_ir::idl::audit::TelemetrySink;
use kernel_ir::idl::reports::{
    CascadeImpactRow, CodegenReport, CommitLedgerEntry, ContextPackReport, ContractDiffReport,
    GateCheckItem, MutabilityShift,
};
use kernel_ir::idl::telemetry::{
    Diagnostic, ExecutionScope, PipelineLayer, UnitScopeSpec,
};
use kernel_ir::idl::workspace::{
    ContractId, ContractState, DomainId, DomainManifest, LayerKind, UnitId, UnitState,
    WorkspaceSnapshot,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExitCode(pub u8);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginErr {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum GrammarSource {
    BuiltIn,
    DynamicLibrary(PathBuf),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanguageGrammar {
    pub language_id: String,
    pub grammar_source: GrammarSource,
    pub queries_scm: BTreeMap<String, String>,
}

/// The 11 canonical `.scm` query keys every language grammar must section
/// (ARCH §7.2/§8.4). Cross-unit ABI constant (ARCH §2.2): every `lang-*`
/// plugin and the pipeline pool resolve keys through this single table.
pub const CANONICAL_QUERY_KEYS: [&str; 11] = [
    "exports", "imports", "stubs", "sql_tables", "tests", "purity",
    "flow_math", "loop_io", "primitives", "slop", "stems",
];

/// Section marker opening a canonical query block inside a `.scm` asset:
/// `; @lasagna-query <key>` — the block runs until the next marker or EOF.
pub const SCM_SECTION_PREFIX: &str = "; @lasagna-query ";

/// Split a `.scm` asset into its canonical per-key query blocks. Unknown
/// section keys and blocks outside any section are ignored; missing keys map
/// to empty strings (an empty query compiles to zero matches).
pub fn split_scm_sections(scm: &str) -> BTreeMap<String, String> {
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in scm.lines() {
        let trimmed = line.trim_start();
        if let Some(key) = trimmed.strip_prefix(SCM_SECTION_PREFIX) {
            let key = key.trim();
            current = Some(key.to_string());
            out.entry(key.to_string()).or_insert_with(String::new);
            continue;
        }
        if let Some(key) = &current {
            if let Some(bucket) = out.get_mut(key) {
                bucket.push_str(line);
                bucket.push('\n');
            }
        }
    }
    out
}

/// Simple `**`-aware glob match over `/`-separated paths (canonical §4
/// single source for rule plugins; segment-level `*`/`?` wildcards, `**`
/// spans any number of segments, empty segments are ignored). Pure and
/// dependency-free so both contract-bound rule plugins share one matcher.
pub fn glob_match(pattern: &str, path: &str) -> bool {
    let pat: Vec<&str> = pattern.split('/').filter(|s| !s.is_empty()).collect();
    let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    seg_match(&pat, &segs)
}

fn seg_match(pat: &[&str], segs: &[&str]) -> bool {
    match pat.first() {
        None => segs.is_empty(),
        // A trailing `**` consumes everything; otherwise it spans zero or
        // more segments and the rest must match what remains.
        Some(&"**") => pat.len() == 1 || (0..=segs.len()).any(|skip| seg_match(&pat[1..], &segs[skip..])),
        Some(p) => match segs.first() {
            Some(s) if seg_lit_match(p, s) => seg_match(&pat[1..], &segs[1..]),
            _ => false,
        },
    }
}

fn seg_lit_match(pat: &str, text: &str) -> bool {
    let p: Vec<char> = pat.chars().collect();
    let t: Vec<char> = text.chars().collect();
    lit_go(&p, &t)
}

fn lit_go(p: &[char], t: &[char]) -> bool {
    match p.first() {
        None => t.is_empty(),
        Some('*') => (0..=t.len()).any(|skip| lit_go(&p[1..], &t[skip..])),
        Some('?') => !t.is_empty() && lit_go(&p[1..], &t[1..]),
        Some(c) => !t.is_empty() && t[0] == *c && lit_go(&p[1..], &t[1..]),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompilerSpec {
    pub program: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub cwd: PathBuf,
}

pub struct SemanticEvalInput<'a> {
    pub unit: &'a UnitState,
    pub modules: &'a [ParsedModule],
    pub graph: &'a DomainGraph,
    pub compiler_diagnostics: &'a [Diagnostic],
    pub target_phase: PhaseId,
    pub published_contracts: &'a BTreeSet<ContractId>,
    /// Package-manifest `(file name, content)` pairs for the unit (e.g.
    /// `Cargo.toml`, `package.json`, `go.mod`, `pyproject.toml`) — the L4
    /// surface for dependency-pinning / feature-flag / unused-dep semantics.
    pub package_manifests: &'a [(String, String)],
}

pub trait LanguagePlugin: Send + Sync {
    fn grammar(&self) -> LanguageGrammar;
    fn resolve_imports(&self, root: &Path, modules: &[ParsedModule]) -> Vec<ImportEdge>;
    /// Package-manifest file names this language pins dependencies in
    /// (read from the unit root for `SemanticEvalInput::package_manifests`).
    fn package_manifest_names(&self) -> &'static [&'static str] {
        &["Cargo.toml"]
    }
    fn compiler_cmd(&self, unit: &UnitState) -> Option<CompilerSpec>;
    fn semantic_analyzer_cmd(&self, unit: &UnitState) -> Option<CompilerSpec>;
    fn evaluate_semantics(&self, input: &SemanticEvalInput<'_>) -> Vec<Diagnostic>;
    fn behavioral_test_cmd(&self, contract: &ContractState) -> Option<CompilerSpec>;
    fn unit_test_cmd(&self, unit: &UnitState, globs: &[String]) -> Option<CompilerSpec>;
}

pub trait RulePlugin: Send + Sync {
    fn target_layer(&self) -> PipelineLayer;
    fn evaluate(&self, batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic>;
}

pub trait ContractDiffHook: Send + Sync {
    fn diff_contracts(
        &self,
        base_ref: &str,
        target: Option<&str>,
        allow_contract_change: bool,
        snap: &WorkspaceSnapshot,
    ) -> ContractDiffReport;
}

pub struct LifecycleEvalInput<'a> {
    pub unit: &'a UnitState,
    pub modules: &'a [ParsedModule],
    pub graph: &'a DomainGraph,
    pub snapshot: &'a WorkspaceSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromoteOpts {
    pub wave: Option<PhaseId>,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DemoteMode {
    Soft { cascade: bool },
    Restore,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DemoteOpts {
    pub mode: DemoteMode,
    pub reason: String,
    pub forced: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransitionPlan {
    pub unit: UnitId,
    pub from_phase: PhaseId,
    pub to_phase: PhaseId,
    pub approval: ApprovalPolicy,
    pub stages: Vec<u8>,
    pub test_globs: Vec<String>,
    pub requires_signature: bool,
    pub gate_checks: Vec<GateCheckItem>,
    pub e2e_passed: u32,
    pub e2e_total: u32,
    pub upstream_floor: Option<PhaseId>,
    pub allow_fake_fallback: bool,
    pub mutability_shift: Option<MutabilityShift>,
    pub ledger: Vec<CommitLedgerEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromoteBlocked {
    pub plan: TransitionPlan,
    pub blockers: Vec<Diagnostic>,
    pub exit_code: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DemotionPlan {
    pub unit: UnitId,
    pub from_phase: PhaseId,
    pub to_phase: PhaseId,
    pub approval_label: String,
    pub cascaded_domains: Vec<DomainId>,
    pub restore_anchor_sha: Option<String>,
    pub requires_signature: bool,
    pub impact_rows: Vec<CascadeImpactRow>,
    pub pre_restore_diff_hash: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DemoteBlocked {
    pub plan: DemotionPlan,
    pub blockers: Vec<Diagnostic>,
    pub exit_code: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransitionEvent {
    pub unit: UnitId,
    pub from_phase: PhaseId,
    pub to_phase: PhaseId,
    pub anchor_sha: String,
}

pub trait LifecyclePlugin: Send + Sync {
    fn describe(&self, cfg: &Value) -> Result<LifecycleSchema, PluginErr>;
    fn evaluate_domain(&self, input: &LifecycleEvalInput<'_>) -> Vec<Diagnostic>;
    fn plan_promote(
        &self,
        unit: &UnitState,
        target: &PhaseId,
        opts: &PromoteOpts,
        graph: &DomainGraph,
        snap: &WorkspaceSnapshot,
    ) -> Result<TransitionPlan, PromoteBlocked>;
    fn plan_demote(
        &self,
        unit: &UnitState,
        target: &PhaseId,
        opts: &DemoteOpts,
        graph: &DomainGraph,
        snap: &WorkspaceSnapshot,
    ) -> Result<DemotionPlan, DemoteBlocked>;
    fn build_transition_manifests(
        &self,
        unit: &UnitState,
        target: &PhaseId,
        anchor_sha: &str,
        cascaded_domains: &[DomainId],
        cascade: bool,
        snap: &WorkspaceSnapshot,
    ) -> Vec<(PathBuf, DomainManifest)>;
    fn on_transitioned(&self, event: TransitionEvent) -> Result<(), PluginErr>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ContextTier {
    Auto,
    Full,
    Sigs,
    Used,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextSlice {
    pub trace_id: [u8; 16],
    pub target_domain: Option<DomainId>,
    pub layer: Option<LayerKind>,
    pub tier: ContextTier,
    pub budget_only: bool,
    pub cursor: Option<String>,
    pub config: ResolvedGlobalConfig,
    pub modules: Vec<ParsedModule>,
    pub contracts: Vec<ContractState>,
}

pub trait ContextPlugin: Send + Sync {
    fn serialize(&self, slice: &ContextSlice) -> Result<ContextPackReport, PluginErr>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoMapUnitEntry {
    pub unit: UnitId,
    pub phase: PhaseId,
    pub depends_on: Vec<ContractId>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoMapSummary {
    pub units: Vec<RepoMapUnitEntry>,
    pub config: ResolvedGlobalConfig,
}

pub trait SyncPlugin: Send + Sync {
    fn target_files(&self, root: &Path) -> Vec<PathBuf>;
    fn render_fence(&self, map: &RepoMapSummary) -> String;
    fn inject_fence(&self, existing: &str, fence_body: &str) -> String;
    fn render_repo_map(&self, map: &RepoMapSummary) -> String;
}

pub trait CodegenPlugin: Send + Sync {
    fn compile_idl(
        &self,
        idl_path: &Path,
        out_dir: &Path,
        strict: bool,
    ) -> Result<CodegenReport, PluginErr>;
    fn supported_idls(&self) -> Vec<String>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandSpec {
    pub name: String,
    pub about: String,
    pub plugin_id: String,
    pub supports_report: bool,
    pub supports_scope: bool,
}

pub trait ReportSink: Send + Sync {
    fn write_report(&self, bytes: &[u8]) -> Result<(), PluginErr>;
}

pub trait CommandPlugin: Send + Sync {
    fn spec(&self) -> CommandSpec;
    fn run(
        &self,
        args: &[String],
        snapshot: Option<&WorkspaceSnapshot>,
        scope: Option<ExecutionScope>,
        report_sink: Option<&dyn ReportSink>,
    ) -> ExitCode;
}

pub struct HookBundle<'a> {
    pub languages: &'a [&'a dyn LanguagePlugin],
    pub rules: &'a [&'a dyn RulePlugin],
    pub lifecycle: Option<&'a dyn LifecyclePlugin>,
    pub telemetry: Option<&'a dyn TelemetrySink>,
    pub sync: Option<&'a dyn SyncPlugin>,
    pub contract_diff: Option<&'a dyn ContractDiffHook>,
}

pub trait ScopeVerifyHook: Send + Sync {
    fn verify_l0_hard_locks(
        &self,
        root: &Path,
        hard_locks: &[String],
    ) -> Result<Vec<Diagnostic>, PluginErr>;
    fn verify_l6_scope_batch(
        &self,
        root: &Path,
        scope: &ExecutionScope,
        units: &[UnitScopeSpec],
        legacy_paths: &[PathBuf],
    ) -> Result<Vec<Diagnostic>, PluginErr>;
    fn dirty_paths(&self, root: &Path, base_ref: Option<&str>) -> Result<Vec<String>, PluginErr>;
    fn head_metadata(&self, root: &Path) -> Result<(String, String), PluginErr>;
}
