use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::lifecycle::{ApprovalPolicy, PhaseId, PhaseSpec};
use super::module_ir::LineColSpan;
use super::workspace::{ContractId, DomainId, LayerKind, UnitId, UnitKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub rule_id: String,
    pub severity: Severity,
    pub domain: Option<DomainId>,
    pub file: PathBuf,
    pub span: Option<LineColSpan>,
    pub message: String,
    pub agent_fix_hint: String,
    pub exit_code: u8,
    pub pipeline_layer: PipelineLayer,
    pub unit: Option<String>,
    pub phase: Option<PhaseId>,
    pub symbol: Option<String>,
    pub snippet: Option<String>,
    pub actions: Vec<AgentAction>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FooterStatus {
    Pass,
    PhaseIncomplete,
    GateBlocked,
    ScopeViolation,
    ContainmentFault,
    InternalFault,
    TokenCapBreached,
    CompilerFault,
    BreakingContractDrift,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentActionKind {
    Inspect,
    Context,
    Remediate,
    Promote,
    Demote,
    Sweep,
    Paginate,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpActionRef {
    pub tool: String,
    pub args: serde_json::Value,
}

/// Screen-facing remediation action (`AgentAction` in
/// `docs/examples/screens/screen-envelope.schema.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentAction {
    pub id: String,
    pub kind: AgentActionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub safe_auto: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requires_approval: Option<ApprovalPolicy>,
    #[serde(default)]
    pub argv: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp: Option<McpActionRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckStateFooter {
    pub exit_code: u8,
    pub status: FooterStatus,
    pub token_count: u32,
    #[serde(default)]
    pub next_actions: Vec<AgentAction>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckOptions {
    pub scope: ExecutionScope,
    pub fail_fast: bool,
    pub strict: bool,
    pub base_ref: Option<String>,
    pub page: u32,
    pub limit: u32,
    pub tokens: bool,
    pub all: bool,
    pub units_page: u32,
    pub bypass_pagination: bool,
    pub no_sync: bool,
    pub frozen: bool,
    pub trace_id: [u8; 16],
    pub prune_baseline: bool,
    pub prune_reason: Option<String>,
    pub hard_control_locks: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TelemetryError {
    NotImplemented,
    SerializationFault(String),
    IoFault(String),
    SizeLimitExceeded(u64),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaginationResolution {
    pub page: u32,
    pub effective_limit: u32,
    pub total_pages: u32,
    pub total_items: u32,
    pub bypassed: bool,
    pub bypass_reason: Option<BypassReason>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_argv: Option<Vec<String>>,
    pub warnings: Vec<String>,
}

pub enum ScreenPayload<'a> {
    Check(&'a CheckReport),
    Ctx(&'a ContextPackReport),
    Promote(&'a PromoteReport),
    Demote(&'a DemoteReport),
    Sweep(&'a SweepReport),
    ContractDiff(&'a ContractDiffReport),
    Codegen(&'a CodegenReport),
    Init(&'a InitReport),
    PluginDoctor(&'a PluginDoctorReport),
    ActionReceipt(&'a ActionReceiptReport),
}

/// `ExecutionScope` def in `screen-envelope.schema.json`:
/// `{"kind": "global"|"wave"|"domain"|"app", "target": "..."}`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ExecutionScope {
    Global,
    Wave { target: String },
    Domain { target: String },
    App { target: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LayerStatus {
    Pass,
    Warn,
    Fail,
    Skip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhaseStatus {
    Complete,
    Incomplete,
    DriftWarn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerHealth {
    Complete,
    Stubbed,
    Blocked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitPhaseStatus {
    pub unit: UnitId,
    pub kind: UnitKind,
    pub current_phase: PhaseId,
    pub phase_status: PhaseStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub errors: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warnings: Option<u32>,
    pub layer_health: BTreeMap<LayerKind, LayerHealth>,
    pub boundary_locks: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stubs_allowed: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stubs_illegal: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drill_down: Option<AgentAction>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitScopeSpec {
    pub unit: UnitId,
    pub root_dir: PathBuf,
    pub phase: PhaseSpec,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PragmaStatus {
    pub rule_id: String,
    pub file: PathBuf,
    pub line: u32,
    pub until: PhaseId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PinStatus {
    Nominal,
    Mismatch,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrossPhaseCoupling {
    pub consumer: UnitId,
    pub consumer_phase: PhaseId,
    pub dependency: ContractId,
    pub dependency_phase: PhaseId,
    pub pin_status: PinStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned_abi_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live_abi_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fake_adapter: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fake_drops_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticPage {
    pub page: u32,
    pub total_pages: u32,
    pub total_diagnostics: u32,
    pub items: Vec<Diagnostic>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenWarnEntry {
    pub file: PathBuf,
    pub tokens: u32,
    pub cap: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HygieneReport {
    pub token_warn_files: Vec<TokenWarnEntry>,
    pub active_pragmas: Vec<PragmaStatus>,
    pub baseline_debt_count: u32,
    pub is_baseline_frozen: bool,
    pub dirty_files_count: u32,
    pub hard_lock_violations: u32,
    pub zero_loc_violations: u32,
    pub scope_violations: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitSummary {
    pub total: u32,
    pub failing: u32,
    pub drifting: u32,
    pub nominal_hidden: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BypassReason {
    FileOutput,
    Sarif,
}

/// `PaginationState` def in `screen-envelope.schema.json` (tagged by `mode`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum PaginationState {
    PageLimit {
        page: u32,
        limit: u32,
        total_pages: u32,
        total_items: u32,
        bypassed: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bypass_reason: Option<BypassReason>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        next_argv: Option<Vec<String>>,
    },
    Cursor {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cursor: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        next_cursor: Option<String>,
        has_more: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tokens_used: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tokens_budget: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        next_argv: Option<Vec<String>>,
    },
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PipelineLayer {
    L0,
    L1,
    L2,
    L3,
    L4,
    L5,
    L6,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenLocation {
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub col: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenOccurrence {
    pub file: String,
    pub line: u32,
    pub col: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snippet: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenItemKind {
    Diagnostic,
    CtxChunk,
    ContractDiff,
    TransitionStep,
    ArtifactMutation,
    PluginStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenItem {
    pub item_id: String,
    pub kind: ScreenItemKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub severity: Option<Severity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pipeline_layer: Option<PipelineLayer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_phase: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<ScreenLocation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boundary_locks: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash_before: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash_after: Option<String>,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<AgentAction>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub occurrences: Vec<ScreenOccurrence>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ScreenId {
    #[serde(rename = "init.receipt")]
    InitReceipt,
    #[serde(rename = "preset.list")]
    PresetList,
    #[serde(rename = "preset.receipt")]
    PresetReceipt,
    #[serde(rename = "domain.add.receipt")]
    DomainAddReceipt,
    #[serde(rename = "contract.add.receipt")]
    ContractAddReceipt,
    #[serde(rename = "contract.extract.receipt")]
    ContractExtractReceipt,
    #[serde(rename = "contract.codegen.report")]
    ContractCodegenReport,
    #[serde(rename = "contract.diff.report")]
    ContractDiffReport,
    #[serde(rename = "contract.pin.receipt")]
    ContractPinReceipt,
    #[serde(rename = "check.global")]
    CheckGlobal,
    #[serde(rename = "check.scoped")]
    CheckScoped,
    #[serde(rename = "ctx.pack")]
    CtxPack,
    #[serde(rename = "sweep.receipt")]
    SweepReceipt,
    #[serde(rename = "demote.plan")]
    DemotePlan,
    #[serde(rename = "promote.plan")]
    PromotePlan,
    #[serde(rename = "promote.receipt")]
    PromoteReceipt,
    #[serde(rename = "plugin.list_doctor")]
    PluginListDoctor,
    #[serde(rename = "plugin.receipt")]
    PluginReceipt,
    #[serde(rename = "plugin.dynamic_cmd")]
    PluginDynamicCmd,
}

/// `LasagnaAgentScreenEnvelope` from `docs/examples/screens/screen-envelope.schema.json`,
/// the uniform agent-json output contract for all report/diagnostic/context/mutation screens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LasagnaAgentScreenEnvelope {
    pub schema_version: String,
    pub screen_id: ScreenId,
    pub command: String,
    pub trace_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_sha: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offline: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elapsed_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_hit_pct: Option<f64>,
    pub scope: ExecutionScope,
    pub exit_code: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_health: Option<[LayerStatus; 7]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase_posture: Option<BTreeMap<PhaseId, u32>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub units: Option<Vec<UnitPhaseStatus>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_summary: Option<UnitSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cross_phase_edges: Option<Vec<CrossPhaseCoupling>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hygiene: Option<HygieneReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pagination: Option<PaginationState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub truncated: Option<bool>,
    #[serde(default)]
    pub items: Vec<ScreenItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub footer: Option<CheckStateFooter>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckUnitDetail {
    pub unit: UnitId,
    pub layer_badges: Vec<String>,
    pub bpe_pct: u32,
    pub dirty_files: u32,
    pub lock_badge: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegacyRootStat {
    pub glob: String,
    pub loc: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HygieneSummaryExt {
    pub frozen_baseline_count: u32,
    pub expired_pragmas_count: u32,
    pub non_suppressible_pragmas_count: u32,
    pub hard_lock_warnings: u32,
    pub legacy_roots: Vec<LegacyRootStat>,
    pub pragma_pressure: Vec<PragmaPressureEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PragmaPressureEntry {
    pub file: PathBuf,
    pub line: u32,
    pub rule_id: String,
    pub until: PhaseId,
    pub expired: bool,
    pub non_suppressible: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticCluster {
    pub rule_id: String,
    pub exit_code: u8,
    pub pipeline_layer: PipelineLayer,
    pub total_hits: u32,
    pub unit_count: u32,
    pub fix_hint: String,
    pub samples: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CheckReport {
    pub trace_id: [u8; 16],
    pub scope: ExecutionScope,
    pub layer_health: [LayerStatus; 7],
    pub phase_posture: BTreeMap<PhaseId, u32>,
    pub units: Vec<UnitPhaseStatus>,
    pub cross_phase_edges: Vec<CrossPhaseCoupling>,
    pub diagnostics_page: DiagnosticPage,
    pub hygiene: HygieneReport,
    pub footer: CheckStateFooter,
    pub exit_code: u8,
    #[serde(default)]
    pub clusters: Vec<DiagnosticCluster>,
    #[serde(default)]
    pub wave_label: Option<String>,
    #[serde(default)]
    pub unit_details: Vec<CheckUnitDetail>,
    #[serde(default)]
    pub units_page: u32,
    #[serde(default)]
    pub units_total_pages: u32,
    #[serde(default)]
    pub units_hidden_count: u32,
    #[serde(default)]
    pub total_couplings_count: u32,
    #[serde(default)]
    pub hygiene_ext: Option<HygieneSummaryExt>,
    #[serde(default)]
    pub precedence_winner: Option<u8>,
    #[serde(default)]
    pub precedence_over: Vec<u8>,
    #[serde(default)]
    pub fail_fast_stopped_at: Option<PipelineLayer>,
    #[serde(default)]
    pub unit_summary: Option<UnitSummary>,
    #[serde(default)]
    pub pagination: Option<PaginationState>,
    #[serde(default)]
    pub truncated: bool,
    #[serde(default)]
    pub git_ref: Option<String>,
    #[serde(default)]
    pub git_sha: Option<String>,
    #[serde(default)]
    pub offline: bool,
    #[serde(default)]
    pub elapsed_ms: u64,
    #[serde(default)]
    pub cache_hit_pct: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextFileEntry {
    pub tier: String,
    pub path: PathBuf,
    pub mode: String,
    pub tokens: u32,
    pub cap: Option<u32>,
    pub status: String,
    pub snippet: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextDeferredEntry {
    pub path: PathBuf,
    pub tokens: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextPackReport {
    pub trace_id: [u8; 16],
    pub elapsed_ms: u64,
    pub scope: ExecutionScope,
    pub phase: PhaseId,
    pub tier_trace: String,
    pub compile_check_passed: bool,
    pub compile_check_detail: String,
    pub tokens_used: u32,
    pub tokens_budget: u32,
    pub total_files: u32,
    pub chunk_index: u32,
    pub total_chunks: u32,
    pub cursor: Option<String>,
    pub next_cursor: Option<String>,
    pub writable_now: Vec<String>,
    pub locked: Vec<String>,
    pub excluded: Vec<String>,
    pub files: Vec<ContextFileEntry>,
    pub deferred: Vec<ContextDeferredEntry>,
    pub overflow_remediation: Option<String>,
    pub exit_code: u8,
    pub next_actions: Vec<AgentAction>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateCheckItem {
    pub label: String,
    pub passed: bool,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MutabilityShift {
    pub writable_now: Vec<String>,
    pub locked: Vec<String>,
    pub app_mount: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitLedgerEntry {
    pub label: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromoteReport {
    pub trace_id: [u8; 16],
    pub elapsed_ms: u64,
    pub unit: UnitId,
    pub from_phase: PhaseId,
    pub to_phase: PhaseId,
    pub dry_run: bool,
    pub approval: ApprovalPolicy,
    pub signer: Option<String>,
    pub verifier_label: Option<String>,
    pub e2e_passed: u32,
    pub e2e_total: u32,
    pub upstream_floor: Option<PhaseId>,
    pub allow_fake_fallback: bool,
    pub test_globs: Vec<String>,
    pub layer_health: [LayerStatus; 7],
    pub gates: Vec<GateCheckItem>,
    pub blockers: Vec<Diagnostic>,
    pub mutability_shift: Option<MutabilityShift>,
    pub ledger: Vec<CommitLedgerEntry>,
    pub exit_code: u8,
    pub next_actions: Vec<AgentAction>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CascadeImpactRow {
    pub unit: UnitId,
    pub kind: UnitKind,
    pub from_phase: PhaseId,
    pub to_label: String,
    pub impact: String,
    pub approval_label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemoteReport {
    pub trace_id: [u8; 16],
    pub elapsed_ms: u64,
    pub unit: UnitId,
    pub from_phase: PhaseId,
    pub to_phase: PhaseId,
    pub soft: bool,
    pub cascade: bool,
    pub denied: bool,
    pub approval_label: String,
    pub impact_rows: Vec<CascadeImpactRow>,
    pub blockers: Vec<Diagnostic>,
    pub reason: String,
    pub pre_restore_diff_hash: Option<String>,
    pub exit_code: u8,
    pub next_actions: Vec<AgentAction>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SweepViolationKind {
    HardLockTamper,
    LegacyExpansion,
    OutOfScope,
    AutoPurgeStem,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SweepArtifactRow {
    pub violation: SweepViolationKind,
    pub path: String,
    pub pre_blake3_short: String,
    pub disposition: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SweepReport {
    pub trace_id: [u8; 16],
    pub elapsed_ms: u64,
    pub scope: ExecutionScope,
    pub non_destructive: bool,
    pub base_sha: String,
    pub quarantine_id: String,
    pub quarantine_dir: PathBuf,
    pub tamper_detected: bool,
    pub total_artifacts: u32,
    pub total_bytes: u64,
    pub rows: Vec<SweepArtifactRow>,
    pub post_sweep_warning: Option<String>,
    pub exit_code: u8,
    pub next_actions: Vec<AgentAction>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractDiffEntry {
    pub status_tag: String,
    pub file: PathBuf,
    pub line: u32,
    pub col: u32,
    pub target_label: String,
    pub summary: String,
    pub diff_lines: Vec<String>,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsumerBlastRow {
    pub consumer: UnitId,
    pub kind: UnitKind,
    pub phase: PhaseId,
    pub pinned_abi: Option<String>,
    pub live_abi: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransitiveContractDep {
    pub contract_id: ContractId,
    pub abi_hash: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractDiffReport {
    pub trace_id: [u8; 16],
    pub elapsed_ms: u64,
    pub offline: bool,
    pub base_ref: String,
    pub target: ContractId,
    pub target_phase: PhaseId,
    pub topology_mode: String,
    pub blast_count: u32,
    pub max_dependents: Option<u32>,
    pub old_abi_hash: String,
    pub new_abi_hash: String,
    pub published_anchor: Option<String>,
    pub transitive_deps: Vec<TransitiveContractDep>,
    pub violations: Vec<Diagnostic>,
    pub diffs: Vec<ContractDiffEntry>,
    pub consumers: Vec<ConsumerBlastRow>,
    pub page: PaginationState,
    pub exit_code: u8,
    pub next_actions: Vec<AgentAction>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodegenViolationRow {
    pub file: PathBuf,
    pub line: u32,
    pub col: u32,
    pub rule_id: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodegenReport {
    pub trace_id: [u8; 16],
    pub elapsed_ms: u64,
    pub target: ContractId,
    pub strict: bool,
    pub idl_kind: String,
    pub idl_blake3: String,
    pub gen_blake3: String,
    pub parity_ok: bool,
    pub violations: Vec<CodegenViolationRow>,
    pub fix_hint: Option<String>,
    pub exit_code: u8,
    pub next_actions: Vec<AgentAction>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InitBaselineCluster {
    pub cluster: String,
    pub count: u32,
    pub worst_unit: String,
    pub impact: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InitReport {
    pub trace_id: [u8; 16],
    pub elapsed_ms: u64,
    pub preset_ref: String,
    pub flags_summary: Option<String>,
    pub brownfield_loc: u64,
    pub detected_lang: String,
    pub harness_count: u32,
    pub aborted: bool,
    pub low_mass_warning: bool,
    pub commit_steps: Vec<String>,
    pub rollback_steps: Vec<String>,
    pub baseline_clusters: Vec<InitBaselineCluster>,
    pub failures: Vec<Diagnostic>,
    pub layer_health: [LayerStatus; 7],
    pub phase_posture: BTreeMap<PhaseId, u32>,
    pub legacy_dirs: u32,
    pub legacy_loc: u64,
    pub baseline_total: u32,
    pub baseline_frozen: u32,
    pub repro_command: Option<String>,
    pub exit_code: u8,
    pub next_actions: Vec<AgentAction>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginHealthRow {
    pub id: String,
    pub runtime: String,
    pub passed: bool,
    pub diagnostic: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginDoctorReport {
    pub trace_id: [u8; 16],
    pub elapsed_ms: u64,
    pub lockfile: PathBuf,
    pub abi_version: String,
    pub offline: bool,
    pub stdio_timeout_ms: u64,
    pub env_scrub_count: u32,
    pub rows: Vec<PluginHealthRow>,
    pub faults: Vec<Diagnostic>,
    pub exit_code: u8,
    pub next_actions: Vec<AgentAction>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionReceiptReport {
    pub trace_id: [u8; 16],
    pub elapsed_ms: u64,
    pub screen_id: ScreenId,
    pub command: String,
    pub scope: ExecutionScope,
    pub summary_lines: Vec<String>,
    pub items: Vec<ScreenItem>,
    pub pagination: Option<PaginationState>,
    pub exit_code: u8,
    pub next_actions: Vec<AgentAction>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActorIdentity {
    pub key_fingerprint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoContext {
    pub repo_id: String,
    pub branch: String,
    pub head_sha: String,
    pub worktree: String,
    pub lock_hash: [u8; 32],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransitionKind {
    Promote,
    DemoteSoft,
    DemoteRestore,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuditCategory {
    PipelineCheck,
    ContainmentViolation,
    LifecycleTransition(TransitionKind),
    SupplyChainChange,
    ContractOverride,
    ToolingMutation,
    PluginSandbox,
    PragmaOverride,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuditOutcome {
    Allow,
    Deny,
    Revert,
    Fault,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransitionAuditDetail {
    pub from_phase: PhaseId,
    pub to_phase: PhaseId,
    pub cascaded_domains: Vec<DomainId>,
    pub quarantined_paths: Vec<PathBuf>,
    pub restored_from_sha: Option<String>,
    pub pre_restore_diff_hash: Option<[u8; 32]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SupplyChainKind {
    Preset,
    Plugin,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupplyChainAuditDetail {
    pub item_id: String,
    pub kind: SupplyChainKind,
    pub source_uri: String,
    pub commit_sha: Option<String>,
    pub sha256: [u8; 32],
    pub platform_target: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtifactRef {
    pub path: PathBuf,
    pub pre_blake3: Option<[u8; 32]>,
    pub post_blake3: Option<[u8; 32]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuarantineEntry {
    pub original_path: PathBuf,
    pub quarantined_path: PathBuf,
    pub pre_blake3: [u8; 32],
    pub bytes: u64,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuarantineManifest {
    pub quarantine_id: String,
    pub timestamp_utc_ns: u64,
    pub entries: Vec<QuarantineEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEvent {
    pub event_id: [u8; 16],
    pub timestamp_utc_ns: u64,
    pub trace_id: [u8; 16],
    pub span_id: [u8; 8],
    pub actor: ActorIdentity,
    pub repo_state: RepoContext,
    pub category: AuditCategory,
    pub outcome: AuditOutcome,
    pub exit_code: u8,
    pub forced: bool,
    pub reason: Option<String>,
    pub target_domain: Option<DomainId>,
    pub transition: Option<TransitionAuditDetail>,
    pub supply_chain: Option<SupplyChainAuditDetail>,
    pub artifacts: Vec<ArtifactRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum TelemetryValue {
    Str(String),
    Int(i64),
    Uint(u64),
    Bool(bool),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceSpan {
    pub trace_id: [u8; 16],
    pub span_id: [u8; 8],
    pub parent_span_id: Option<[u8; 8]>,
    pub operation: String,
    pub start_ns: u64,
    pub duration_ns: u64,
    pub attributes: BTreeMap<String, TelemetryValue>,
}

pub trait TelemetrySink: Send + Sync {
    fn record_span(&self, span: TraceSpan);
    fn record_audit(&self, event: AuditEvent);
}
