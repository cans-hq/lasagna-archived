use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::lifecycle::{ApprovalPolicy, PhaseId};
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
    #[serde(default)]
    pub label: Option<String>,
    pub safe_auto: bool,
    #[serde(default)]
    pub requires_approval: Option<ApprovalPolicy>,
    #[serde(default)]
    pub argv: Vec<String>,
    #[serde(default)]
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
    pub errors: Option<u32>,
    pub warnings: Option<u32>,
    pub layer_health: BTreeMap<LayerKind, LayerHealth>,
    pub boundary_locks: Vec<String>,
    pub stubs_allowed: Option<u32>,
    pub stubs_illegal: Option<u32>,
    pub drill_down: Option<AgentAction>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PragmaStatus {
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
    pub pinned_abi_hash: Option<String>,
    pub live_abi_hash: Option<String>,
    pub fake_adapter: Option<PathBuf>,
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
        #[serde(default)]
        bypass_reason: Option<BypassReason>,
        #[serde(default)]
        next_argv: Option<Vec<String>>,
    },
    Cursor {
        #[serde(default)]
        cursor: Option<String>,
        #[serde(default)]
        next_cursor: Option<String>,
        has_more: bool,
        #[serde(default)]
        tokens_used: Option<u32>,
        #[serde(default)]
        tokens_budget: Option<u32>,
        #[serde(default)]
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
    #[serde(default)]
    pub line: Option<u32>,
    #[serde(default)]
    pub col: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenOccurrence {
    pub file: String,
    pub line: u32,
    pub col: u32,
    #[serde(default)]
    pub symbol: Option<String>,
    #[serde(default)]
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
    #[serde(default)]
    pub rule_id: Option<String>,
    #[serde(default)]
    pub severity: Option<Severity>,
    #[serde(default)]
    pub exit_code: Option<u8>,
    #[serde(default)]
    pub pipeline_layer: Option<PipelineLayer>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub phase: Option<String>,
    #[serde(default)]
    pub next_phase: Option<String>,
    #[serde(default)]
    pub location: Option<ScreenLocation>,
    #[serde(default)]
    pub boundary_locks: Option<Vec<String>>,
    #[serde(default)]
    pub tokens: Option<u32>,
    #[serde(default)]
    pub hash_before: Option<String>,
    #[serde(default)]
    pub hash_after: Option<String>,
    pub summary: String,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub evidence: Option<serde_json::Value>,
    #[serde(default)]
    pub actions: Vec<AgentAction>,
    #[serde(default)]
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
    #[serde(default)]
    pub git_ref: Option<String>,
    #[serde(default)]
    pub git_sha: Option<String>,
    #[serde(default)]
    pub offline: Option<bool>,
    #[serde(default)]
    pub elapsed_ms: Option<u64>,
    #[serde(default)]
    pub cache_hit_pct: Option<f64>,
    pub scope: ExecutionScope,
    pub exit_code: u8,
    #[serde(default)]
    pub layer_health: Option<[LayerStatus; 7]>,
    #[serde(default)]
    pub phase_posture: Option<BTreeMap<PhaseId, u32>>,
    #[serde(default)]
    pub units: Option<Vec<UnitPhaseStatus>>,
    #[serde(default)]
    pub unit_summary: Option<UnitSummary>,
    #[serde(default)]
    pub cross_phase_edges: Option<Vec<CrossPhaseCoupling>>,
    #[serde(default)]
    pub hygiene: Option<HygieneReport>,
    #[serde(default)]
    pub pagination: Option<PaginationState>,
    #[serde(default)]
    pub truncated: Option<bool>,
    #[serde(default)]
    pub items: Vec<ScreenItem>,
    #[serde(default)]
    pub footer: Option<CheckStateFooter>,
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
