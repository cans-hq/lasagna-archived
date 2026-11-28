use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use kernel_ir::idl::config::ResolvedGlobalConfig;
use kernel_ir::idl::lifecycle::{ApprovalPolicy, LifecycleSchema, PhaseId};
use kernel_ir::idl::module_ir::{
    DomainGraph, ImportEdge, InlinePragma, ParsedModule, SymbolKind,
};
use kernel_ir::idl::audit::TelemetrySink;
use kernel_ir::idl::reports::{
    CascadeImpactRow, CommitLedgerEntry, ContextPackReport, ContractDiffReport,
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

pub const CANONICAL_QUERY_KEYS: [&str; 13] = [
    "exports", "imports", "stubs", "sql_tables", "tests", "purity",
    "flow_math", "loop_io", "primitives", "slop", "stems", "erasure", "mods",
];

pub const SCM_SECTION_PREFIX: &str = "; @lasagna-query ";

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

pub fn glob_match(pattern: &str, path: &str) -> bool {
    globset::GlobBuilder::new(pattern)
        .literal_separator(true)
        .build()
        .map(|glob| glob.compile_matcher().is_match(path))
        .unwrap_or(false)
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
    /// The workspace lifecycle schema: the only rank authority for
    /// `target_phase` — delegates never parse the phase id.
    pub lifecycle_schema: &'a LifecycleSchema,
    pub published_contracts: &'a BTreeSet<ContractId>,
    pub package_manifests: &'a [(String, String)],
}

use super::workspace_index::WorkspaceIndex;

pub trait LanguagePlugin: Send + Sync {
    /// Canonical language id (matches `LanguageGrammar::language_id`).
    fn language_id(&self) -> &'static str;
    /// File extensions this language owns, without the leading dot.
    fn file_extensions(&self) -> &'static [&'static str];
    /// The linked tree-sitter grammar for BuiltIn sources; `None` when the
    /// plugin resolves its grammar dynamically.
    fn builtin_grammar(&self) -> Option<tree_sitter::Language> {
        None
    }
    /// Map a declaration statement to its exported-symbol kind. Each
    /// language owns its declaration grammar locally (no shared default in
    /// `plugin-abi`).
    fn symbol_kind_of_decl(&self, decl: &str) -> SymbolKind;
    /// Normalize an import statement down to its specifier text. Each
    /// language owns its import grammar locally.
    fn import_specifier_of(&self, statement: &str) -> String;
    /// Extract the imported symbol names from a normalized specifier. Each
    /// language owns its import grammar locally.
    fn imported_symbols_of(&self, specifier: &str) -> Vec<String>;
    /// Extract inline `lasagna-ignore` / `stub-until` pragmas from source
    /// text. The plugin owns its language's comment syntax; malformed
    /// pragmas surface as `pipeline/invalid-pragma` entries whose `until`
    /// is the given fallback horizon (the schema's initial phase).
    fn extract_inline_pragmas(
        &self,
        source: &str,
        fallback_until: &PhaseId,
    ) -> Vec<InlinePragma>;
    fn grammar(&self) -> LanguageGrammar;
    /// Resolve imports against the pipeline's pre-indexed workspace
    /// metadata: `index` (unit/contract/external dirs, built once per
    /// check from the snapshot) plus the already-read manifest texts.
    /// The plugin performs no filesystem walk of its own.
    fn resolve_imports(
        &self,
        index: &WorkspaceIndex,
        manifests: &[(PathBuf, String)],
        modules: &[ParsedModule],
    ) -> Vec<ImportEdge>;
    fn package_manifest_names(&self) -> &'static [&'static str] {
        &["Cargo.toml"]
    }
    fn compiler_cmd(&self, unit: &UnitState) -> Option<CompilerSpec>;
    fn semantic_analyzer_cmd(&self, unit: &UnitState) -> Option<CompilerSpec>;
    fn evaluate_semantics(&self, input: &SemanticEvalInput<'_>) -> Vec<Diagnostic>;
    fn behavioral_test_cmd(&self, contract: &ContractState) -> Option<CompilerSpec>;
    fn unit_test_cmd(&self, unit: &UnitState, globs: &[String]) -> Option<CompilerSpec>;
}

/// Typed rule-evaluation input: the snapshot, the domain graph, and the
/// cross-unit import edges the pipeline already resolved. Rule plugins read
/// these directly instead of walking a serialized JSON config.
pub struct RuleEvalInput<'a> {
    pub snapshot: &'a WorkspaceSnapshot,
    pub graph: &'a DomainGraph,
    pub import_edges: &'a [ImportEdge],
}

pub trait RulePlugin: Send + Sync {
    fn target_layer(&self) -> PipelineLayer;
    fn evaluate(&self, batch: &[ParsedModule], input: &RuleEvalInput<'_>) -> Vec<Diagnostic>;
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
    /// Destructive code restore to the `phase_anchors.<target>` SHA
    /// (`forced` skips the clean-tree gate).
    Restore { forced: bool },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DemoteOpts {
    pub mode: DemoteMode,
    pub reason: String,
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
    /// Evaluate lifecycle gate diagnostics for one unit against its target
    /// entry phase (the promotion-side counterpart of `evaluate_domain`).
    fn evaluate_target_phase_entry(
        &self,
        input: &LifecycleEvalInput<'_>,
        target: &PhaseId,
    ) -> Vec<Diagnostic>;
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
    /// Repo root for resolving relative module paths when the flow layer
    /// loads real source content (Full/Used tiers). Additive ABI field.
    #[serde(default)]
    pub root: PathBuf,
    /// Resolved lifecycle schema (preset phases by rank) so context packs can
    /// render write boundaries against the real phase ids. Additive ABI field.
    #[serde(default)]
    pub lifecycle_schema: LifecycleSchema,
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
    /// Whether `root` is the repository's main worktree (not a linked
    /// worktree): the root `REPO_MAP.md` is written only in the main
    /// worktree. Callers must not probe `.git` metadata themselves.
    fn is_main_worktree(&self, root: &Path) -> bool;
}
