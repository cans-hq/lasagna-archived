use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::lifecycle::{ApprovalPolicy, PhaseId};
use super::telemetry::{
    AgentAction, CheckStateFooter, CrossPhaseCoupling, Diagnostic, DiagnosticPage, ExecutionScope,
    HygieneReport, LayerStatus, PaginationState, PipelineLayer, ScreenId, ScreenItem, UnitSummary,
};
use super::workspace::{ContractId, UnitId, UnitKind};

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
    /// Hit qualifier after the count (`hits across 6 units`, `ports violate
    /// boundary laws`, …); `None` derives `hits [across N units]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qualifier: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CheckReport {
    pub trace_id: [u8; 16],
    pub scope: ExecutionScope,
    pub layer_health: [LayerStatus; 7],
    pub phase_posture: BTreeMap<PhaseId, u32>,
    pub units: Vec<super::telemetry::UnitPhaseStatus>,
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
    /// Error/warning totals across **all** diagnostics (not just the current
    /// page) — the engine strip and EXIT footer quote these.
    #[serde(default)]
    pub errors_total: u32,
    #[serde(default)]
    pub warnings_total: u32,
    /// `true` when the run continued past failing layers (`--no-fail-fast`).
    #[serde(default)]
    pub no_fail_fast: bool,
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
    /// Strict gate posture (L1–L6 strict + strict e2e suite) for the gate line.
    #[serde(default)]
    pub strict: bool,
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
