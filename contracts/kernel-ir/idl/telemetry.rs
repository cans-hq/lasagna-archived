use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::lifecycle::PhaseId;
use super::module_ir::LineColSpan;
use super::workspace::{ContractId, DomainId, LayerKind, UnitId, UnitKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentAction {
    pub command: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckStateFooter {
    pub exit_code: u8,
    pub status: FooterStatus,
    pub token_count: u32,
    pub next_actions: Vec<AgentAction>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ExecutionScope {
    Global,
    Wave(PhaseId),
    Domain(DomainId),
    App(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayerStatus {
    Pass,
    Warn,
    Fail,
    Skip,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PhaseStatus {
    Complete,
    Incomplete { errors: u32, warnings: u32 },
    DriftWarn(u32),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayerHealth {
    Complete,
    Stubbed { count: u32 },
    Blocked { errors: u32 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitPhaseStatus {
    pub unit: UnitId,
    pub kind: UnitKind,
    pub current_phase: PhaseId,
    pub phase_status: PhaseStatus,
    pub layer_health: BTreeMap<LayerKind, LayerHealth>,
    pub boundary_locks: Vec<String>,
    pub stubs: (u32, u32),
    pub max_tokens: (u32, u32),
    pub dirty_files: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PragmaStatus {
    pub file: PathBuf,
    pub line: u32,
    pub until: PhaseId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PinStatus {
    Nominal,
    Mismatch { pinned: String, live: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrossPhaseCoupling {
    pub consumer: UnitId,
    pub consumer_phase: PhaseId,
    pub dependency: ContractId,
    pub dependency_phase: PhaseId,
    pub pin_status: PinStatus,
    pub fake_adapter: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosticPage {
    pub page: u32,
    pub total_pages: u32,
    pub total_diagnostics: u32,
    pub items: Vec<Diagnostic>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HygieneReport {
    pub token_warn_files: Vec<(PathBuf, u32, u32)>,
    pub active_pragmas: Vec<PragmaStatus>,
    pub baseline_debt_count: u32,
    pub is_baseline_frozen: bool,
    pub dirty_files: Vec<PathBuf>,
    pub hard_lock_violations: u32,
    pub zero_loc_violations: u32,
    pub scope_violations: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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
