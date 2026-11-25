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
