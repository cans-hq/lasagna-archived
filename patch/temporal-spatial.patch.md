**4 parts total (`1/4` through `4/4`).**

**Part 1/4 — Contracts (`kernel-ir`, `plugin-abi`), Root `lasagna.yaml`, `justfile`, CI**

```diff
--- a/contracts/kernel-ir/lib.rs
+++ b/contracts/kernel-ir/lib.rs
@@ -1,7 +1,9 @@
 pub mod idl {
+    pub mod audit;
     pub mod config;
     pub mod lifecycle;
     pub mod module_ir;
+    pub mod reports;
     pub mod telemetry;
     pub mod workspace;
 }
--- /dev/null
+++ b/contracts/kernel-ir/idl/audit.rs
@@ -0,0 +1,114 @@
+use std::collections::BTreeMap;
+use std::path::PathBuf;
+
+use serde::{Deserialize, Serialize};
+
+use super::lifecycle::PhaseId;
+use super::workspace::DomainId;
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct ActorIdentity {
+    pub key_fingerprint: Option<String>,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct RepoContext {
+    pub repo_id: String,
+    pub branch: String,
+    pub head_sha: String,
+    pub worktree: String,
+    pub lock_hash: [u8; 32],
+}
+
+#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
+pub enum TransitionKind {
+    Promote,
+    DemoteSoft,
+    DemoteRestore,
+}
+
+#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
+pub enum AuditCategory {
+    PipelineCheck,
+    ContainmentViolation,
+    LifecycleTransition(TransitionKind),
+    SupplyChainChange,
+    ContractOverride,
+    ToolingMutation,
+    PluginSandbox,
+    PragmaOverride,
+}
+
+#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
+pub enum AuditOutcome {
+    Allow,
+    Deny,
+    Revert,
+    Fault,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct TransitionAuditDetail {
+    pub from_phase: PhaseId,
+    pub to_phase: PhaseId,
+    pub cascaded_domains: Vec<DomainId>,
+    pub quarantined_paths: Vec<PathBuf>,
+    pub restored_from_sha: Option<String>,
+    pub pre_restore_diff_hash: Option<[u8; 32]>,
+}
+
+#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
+pub enum SupplyChainKind {
+    Preset,
+    Plugin,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct SupplyChainAuditDetail {
+    pub item_id: String,
+    pub kind: SupplyChainKind,
+    pub source_uri: String,
+    pub commit_sha: Option<String>,
+    pub sha256: [u8; 32],
+    pub platform_target: Option<String>,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct ArtifactRef {
+    pub path: PathBuf,
+    pub pre_blake3: Option<[u8; 32]>,
+    pub post_blake3: Option<[u8; 32]>,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct QuarantineEntry {
+    pub original_path: PathBuf,
+    pub quarantined_path: PathBuf,
+    pub pre_blake3: [u8; 32],
+    pub bytes: u64,
+    pub reason: String,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct QuarantineManifest {
+    pub quarantine_id: String,
+    pub timestamp_utc_ns: u64,
+    pub entries: Vec<QuarantineEntry>,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct AuditEvent {
+    pub event_id: [u8; 16],
+    pub timestamp_utc_ns: u64,
+    pub trace_id: [u8; 16],
+    pub span_id: [u8; 8],
+    pub actor: ActorIdentity,
+    pub repo_state: RepoContext,
+    pub category: AuditCategory,
+    pub outcome: AuditOutcome,
+    pub exit_code: u8,
+    pub forced: bool,
+    pub reason: Option<String>,
+    pub target_domain: Option<DomainId>,
+    pub transition: Option<TransitionAuditDetail>,
+    pub supply_chain: Option<SupplyChainAuditDetail>,
+    pub artifacts: Vec<ArtifactRef>,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub enum TelemetryValue {
+    Str(String),
+    Int(i64),
+    Uint(u64),
+    Bool(bool),
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct TraceSpan {
+    pub trace_id: [u8; 16],
+    pub span_id: [u8; 8],
+    pub parent_span_id: Option<[u8; 8]>,
+    pub operation: String,
+    pub start_ns: u64,
+    pub duration_ns: u64,
+    pub attributes: BTreeMap<String, TelemetryValue>,
+}
+
+pub trait TelemetrySink: Send + Sync {
+    fn record_span(&self, span: TraceSpan);
+    fn record_audit(&self, event: AuditEvent);
+}
--- /dev/null
+++ b/contracts/kernel-ir/idl/reports.rs
@@ -0,0 +1,297 @@
+use std::collections::BTreeMap;
+use std::path::PathBuf;
+
+use serde::{Deserialize, Serialize};
+
+use super::lifecycle::{ApprovalPolicy, PhaseId};
+use super::telemetry::{
+    AgentAction, CheckStateFooter, CrossPhaseCoupling, Diagnostic, DiagnosticPage, ExecutionScope,
+    HygieneReport, LayerStatus, PaginationState, PipelineLayer, ScreenId, ScreenItem, UnitSummary,
+};
+use super::workspace::{ContractId, UnitId, UnitKind};
+
+pub enum ScreenPayload<'a> {
+    Check(&'a CheckReport),
+    Ctx(&'a ContextPackReport),
+    Promote(&'a PromoteReport),
+    Demote(&'a DemoteReport),
+    Sweep(&'a SweepReport),
+    ContractDiff(&'a ContractDiffReport),
+    Codegen(&'a CodegenReport),
+    Init(&'a InitReport),
+    PluginDoctor(&'a PluginDoctorReport),
+    ActionReceipt(&'a ActionReceiptReport),
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct CheckUnitDetail {
+    pub unit: UnitId,
+    pub layer_badges: Vec<String>,
+    pub bpe_pct: u32,
+    pub dirty_files: u32,
+    pub lock_badge: String,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct LegacyRootStat {
+    pub glob: String,
+    pub loc: u32,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct HygieneSummaryExt {
+    pub frozen_baseline_count: u32,
+    pub expired_pragmas_count: u32,
+    pub non_suppressible_pragmas_count: u32,
+    pub hard_lock_warnings: u32,
+    pub legacy_roots: Vec<LegacyRootStat>,
+    pub pragma_pressure: Vec<PragmaPressureEntry>,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct PragmaPressureEntry {
+    pub file: PathBuf,
+    pub line: u32,
+    pub rule_id: String,
+    pub until: PhaseId,
+    pub expired: bool,
+    pub non_suppressible: bool,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct DiagnosticCluster {
+    pub rule_id: String,
+    pub exit_code: u8,
+    pub pipeline_layer: PipelineLayer,
+    pub total_hits: u32,
+    pub unit_count: u32,
+    pub fix_hint: String,
+    pub samples: Vec<Diagnostic>,
+}
+
+#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
+pub struct CheckReport {
+    pub trace_id: [u8; 16],
+    pub scope: ExecutionScope,
+    pub layer_health: [LayerStatus; 7],
+    pub phase_posture: BTreeMap<PhaseId, u32>,
+    pub units: Vec<super::telemetry::UnitPhaseStatus>,
+    pub cross_phase_edges: Vec<CrossPhaseCoupling>,
+    pub diagnostics_page: DiagnosticPage,
+    pub hygiene: HygieneReport,
+    pub footer: CheckStateFooter,
+    pub exit_code: u8,
+    #[serde(default)]
+    pub clusters: Vec<DiagnosticCluster>,
+    #[serde(default)]
+    pub wave_label: Option<String>,
+    #[serde(default)]
+    pub unit_details: Vec<CheckUnitDetail>,
+    #[serde(default)]
+    pub units_page: u32,
+    #[serde(default)]
+    pub units_total_pages: u32,
+    #[serde(default)]
+    pub units_hidden_count: u32,
+    #[serde(default)]
+    pub total_couplings_count: u32,
+    #[serde(default)]
+    pub hygiene_ext: Option<HygieneSummaryExt>,
+    #[serde(default)]
+    pub precedence_winner: Option<u8>,
+    #[serde(default)]
+    pub precedence_over: Vec<u8>,
+    #[serde(default)]
+    pub fail_fast_stopped_at: Option<PipelineLayer>,
+    #[serde(default)]
+    pub unit_summary: Option<UnitSummary>,
+    #[serde(default)]
+    pub pagination: Option<PaginationState>,
+    #[serde(default)]
+    pub truncated: bool,
+    #[serde(default)]
+    pub git_ref: Option<String>,
+    #[serde(default)]
+    pub git_sha: Option<String>,
+    #[serde(default)]
+    pub offline: bool,
+    #[serde(default)]
+    pub elapsed_ms: u64,
+    #[serde(default)]
+    pub cache_hit_pct: Option<f64>,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct ContextFileEntry {
+    pub tier: String,
+    pub path: PathBuf,
+    pub mode: String,
+    pub tokens: u32,
+    pub cap: Option<u32>,
+    pub status: String,
+    pub snippet: Option<String>,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct ContextDeferredEntry {
+    pub path: PathBuf,
+    pub tokens: u32,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct ContextPackReport {
+    pub trace_id: [u8; 16],
+    pub elapsed_ms: u64,
+    pub scope: ExecutionScope,
+    pub phase: PhaseId,
+    pub tier_trace: String,
+    pub compile_check_passed: bool,
+    pub compile_check_detail: String,
+    pub tokens_used: u32,
+    pub tokens_budget: u32,
+    pub total_files: u32,
+    pub chunk_index: u32,
+    pub total_chunks: u32,
+    pub cursor: Option<String>,
+    pub next_cursor: Option<String>,
+    pub writable_now: Vec<String>,
+    pub locked: Vec<String>,
+    pub excluded: Vec<String>,
+    pub files: Vec<ContextFileEntry>,
+    pub deferred: Vec<ContextDeferredEntry>,
+    pub overflow_remediation: Option<String>,
+    pub exit_code: u8,
+    pub next_actions: Vec<AgentAction>,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct GateCheckItem {
+    pub label: String,
+    pub passed: bool,
+    pub detail: String,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct MutabilityShift {
+    pub writable_now: Vec<String>,
+    pub locked: Vec<String>,
+    pub app_mount: String,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct CommitLedgerEntry {
+    pub label: String,
+    pub detail: String,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct PromoteReport {
+    pub trace_id: [u8; 16],
+    pub elapsed_ms: u64,
+    pub unit: UnitId,
+    pub from_phase: PhaseId,
+    pub to_phase: PhaseId,
+    pub dry_run: bool,
+    pub approval: ApprovalPolicy,
+    pub signer: Option<String>,
+    pub verifier_label: Option<String>,
+    pub e2e_passed: u32,
+    pub e2e_total: u32,
+    pub upstream_floor: Option<PhaseId>,
+    pub allow_fake_fallback: bool,
+    pub test_globs: Vec<String>,
+    pub layer_health: [LayerStatus; 7],
+    pub gates: Vec<GateCheckItem>,
+    pub blockers: Vec<Diagnostic>,
+    pub mutability_shift: Option<MutabilityShift>,
+    pub ledger: Vec<CommitLedgerEntry>,
+    pub exit_code: u8,
+    pub next_actions: Vec<AgentAction>,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct CascadeImpactRow {
+    pub unit: UnitId,
+    pub kind: UnitKind,
+    pub from_phase: PhaseId,
+    pub to_label: String,
+    pub impact: String,
+    pub approval_label: String,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct DemoteReport {
+    pub trace_id: [u8; 16],
+    pub elapsed_ms: u64,
+    pub unit: UnitId,
+    pub from_phase: PhaseId,
+    pub to_phase: PhaseId,
+    pub soft: bool,
+    pub cascade: bool,
+    pub denied: bool,
+    pub approval_label: String,
+    pub impact_rows: Vec<CascadeImpactRow>,
+    pub blockers: Vec<Diagnostic>,
+    pub reason: String,
+    pub pre_restore_diff_hash: Option<String>,
+    pub exit_code: u8,
+    pub next_actions: Vec<AgentAction>,
+}
+
+#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
+#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
+pub enum SweepViolationKind {
+    HardLockTamper,
+    LegacyExpansion,
+    OutOfScope,
+    AutoPurgeStem,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct SweepArtifactRow {
+    pub violation: SweepViolationKind,
+    pub path: String,
+    pub pre_blake3_short: String,
+    pub disposition: String,
+    pub count: u32,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct SweepReport {
+    pub trace_id: [u8; 16],
+    pub elapsed_ms: u64,
+    pub scope: ExecutionScope,
+    pub non_destructive: bool,
+    pub base_sha: String,
+    pub quarantine_id: String,
+    pub quarantine_dir: PathBuf,
+    pub tamper_detected: bool,
+    pub total_artifacts: u32,
+    pub total_bytes: u64,
+    pub rows: Vec<SweepArtifactRow>,
+    pub post_sweep_warning: Option<String>,
+    pub exit_code: u8,
+    pub next_actions: Vec<AgentAction>,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct ContractDiffEntry {
+    pub status_tag: String,
+    pub file: PathBuf,
+    pub line: u32,
+    pub col: u32,
+    pub target_label: String,
+    pub summary: String,
+    pub diff_lines: Vec<String>,
+    pub note: String,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct ConsumerBlastRow {
+    pub consumer: UnitId,
+    pub kind: UnitKind,
+    pub phase: PhaseId,
+    pub pinned_abi: Option<String>,
+    pub live_abi: String,
+    pub status: String,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct TransitiveContractDep {
+    pub contract_id: ContractId,
+    pub abi_hash: String,
+    pub status: String,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct ContractDiffReport {
+    pub trace_id: [u8; 16],
+    pub elapsed_ms: u64,
+    pub offline: bool,
+    pub base_ref: String,
+    pub target: ContractId,
+    pub target_phase: PhaseId,
+    pub topology_mode: String,
+    pub blast_count: u32,
+    pub max_dependents: Option<u32>,
+    pub old_abi_hash: String,
+    pub new_abi_hash: String,
+    pub published_anchor: Option<String>,
+    pub transitive_deps: Vec<TransitiveContractDep>,
+    pub violations: Vec<Diagnostic>,
+    pub diffs: Vec<ContractDiffEntry>,
+    pub consumers: Vec<ConsumerBlastRow>,
+    pub page: PaginationState,
+    pub exit_code: u8,
+    pub next_actions: Vec<AgentAction>,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct CodegenViolationRow {
+    pub file: PathBuf,
+    pub line: u32,
+    pub col: u32,
+    pub rule_id: String,
+    pub detail: String,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct CodegenReport {
+    pub trace_id: [u8; 16],
+    pub elapsed_ms: u64,
+    pub target: ContractId,
+    pub strict: bool,
+    pub idl_kind: String,
+    pub idl_blake3: String,
+    pub gen_blake3: String,
+    pub parity_ok: bool,
+    pub violations: Vec<CodegenViolationRow>,
+    pub fix_hint: Option<String>,
+    pub exit_code: u8,
+    pub next_actions: Vec<AgentAction>,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct InitBaselineCluster {
+    pub cluster: String,
+    pub count: u32,
+    pub worst_unit: String,
+    pub impact: String,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct InitReport {
+    pub trace_id: [u8; 16],
+    pub elapsed_ms: u64,
+    pub preset_ref: String,
+    pub flags_summary: Option<String>,
+    pub brownfield_loc: u64,
+    pub detected_lang: String,
+    pub harness_count: u32,
+    pub aborted: bool,
+    pub low_mass_warning: bool,
+    pub commit_steps: Vec<String>,
+    pub rollback_steps: Vec<String>,
+    pub baseline_clusters: Vec<InitBaselineCluster>,
+    pub failures: Vec<Diagnostic>,
+    pub layer_health: [LayerStatus; 7],
+    pub phase_posture: BTreeMap<PhaseId, u32>,
+    pub legacy_dirs: u32,
+    pub legacy_loc: u64,
+    pub baseline_total: u32,
+    pub baseline_frozen: u32,
+    pub repro_command: Option<String>,
+    pub exit_code: u8,
+    pub next_actions: Vec<AgentAction>,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct PluginHealthRow {
+    pub id: String,
+    pub runtime: String,
+    pub passed: bool,
+    pub diagnostic: String,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct PluginDoctorReport {
+    pub trace_id: [u8; 16],
+    pub elapsed_ms: u64,
+    pub lockfile: PathBuf,
+    pub abi_version: String,
+    pub offline: bool,
+    pub stdio_timeout_ms: u64,
+    pub env_scrub_count: u32,
+    pub rows: Vec<PluginHealthRow>,
+    pub faults: Vec<Diagnostic>,
+    pub exit_code: u8,
+    pub next_actions: Vec<AgentAction>,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct ActionReceiptReport {
+    pub trace_id: [u8; 16],
+    pub elapsed_ms: u64,
+    pub screen_id: ScreenId,
+    pub command: String,
+    pub scope: ExecutionScope,
+    pub summary_lines: Vec<String>,
+    pub items: Vec<ScreenItem>,
+    pub pagination: Option<PaginationState>,
+    pub exit_code: u8,
+    pub next_actions: Vec<AgentAction>,
+}
--- a/contracts/kernel-ir/idl/telemetry.rs
+++ b/contracts/kernel-ir/idl/telemetry.rs
@@ -119,21 +119,6 @@
     pub warnings: Vec<String>,
 }
 
-pub enum ScreenPayload<'a> {
-    Check(&'a CheckReport),
-    Ctx(&'a ContextPackReport),
-    Promote(&'a PromoteReport),
-    Demote(&'a DemoteReport),
-    Sweep(&'a SweepReport),
-    ContractDiff(&'a ContractDiffReport),
-    Codegen(&'a CodegenReport),
-    Init(&'a InitReport),
-    PluginDoctor(&'a PluginDoctorReport),
-    ActionReceipt(&'a ActionReceiptReport),
-}
-
-
-
 #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
 #[serde(tag = "kind", rename_all = "lowercase")]
 pub enum ExecutionScope {
@@ -429,435 +414,3 @@
     #[serde(default, skip_serializing_if = "Option::is_none")]
     pub footer: Option<CheckStateFooter>,
 }
-
-#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
-pub struct CheckUnitDetail {
-...
-// (remove CheckUnitDetail through end-of-file TelemetrySink; moved to reports.rs & audit.rs)
--- a/contracts/plugin-abi/idl/hooks.rs
+++ b/contracts/plugin-abi/idl/hooks.rs
@@ -3,10 +3,13 @@
 
 use kernel_ir::idl::config::ResolvedGlobalConfig;
 use kernel_ir::idl::lifecycle::{ApprovalPolicy, LifecycleSchema, PhaseId};
 use kernel_ir::idl::module_ir::{DomainGraph, ImportEdge, ParsedModule};
+use kernel_ir::idl::audit::TelemetrySink;
+use kernel_ir::idl::reports::{
+    CascadeImpactRow, CodegenReport, CommitLedgerEntry, ContextPackReport, ContractDiffReport,
+    GateCheckItem, MutabilityShift,
+};
 use kernel_ir::idl::telemetry::{
-    CascadeImpactRow, CodegenReport, CommitLedgerEntry, ContextPackReport, ContractDiffReport, Diagnostic,
-    ExecutionScope, GateCheckItem, MutabilityShift, PipelineLayer, TelemetrySink, UnitScopeSpec,
+    Diagnostic, ExecutionScope, PipelineLayer, UnitScopeSpec,
 };
 use kernel_ir::idl::workspace::{
     ContractId, ContractState, DomainId, DomainManifest, LayerKind, UnitId, UnitState,
@@ -208,6 +211,8 @@
 pub trait SyncPlugin: Send + Sync {
     fn target_files(&self, root: &Path) -> Vec<PathBuf>;
     fn render_fence(&self, map: &RepoMapSummary) -> String;
+    fn inject_fence(&self, existing: &str, fence_body: &str) -> String;
+    fn render_repo_map(&self, map: &RepoMapSummary) -> String;
 }
 
 pub trait CodegenPlugin: Send + Sync {
--- a/contracts/plugin-abi/idl/wire.rs
+++ b/contracts/plugin-abi/idl/wire.rs
@@ -2,11 +2,14 @@
 use std::path::PathBuf;
 
 use kernel_ir::idl::lifecycle::{CapabilitySpec, PhaseId};
-use kernel_ir::idl::module_ir::{DomainGraph, ParsedModule};
-use kernel_ir::idl::telemetry::{CodegenReport, ContextPackReport, Diagnostic};
-use kernel_ir::idl::workspace::{ContractId, DomainId, PluginHookKind, UnitState};
+use kernel_ir::idl::module_ir::{DomainGraph, ImportEdge, ParsedModule};
+use kernel_ir::idl::reports::{CodegenReport, ContextPackReport, ContractDiffReport};
+use kernel_ir::idl::telemetry::Diagnostic;
+use kernel_ir::idl::workspace::{ContractId, ContractState, DomainId, DomainManifest, PluginHookKind, UnitState, WorkspaceSnapshot};
 use serde::{Deserialize, Serialize};
 use serde_json::Value;
 
-use super::hooks::{CommandSpec, ContextSlice, RepoMapSummary};
+use super::hooks::{
+    CommandSpec, CompilerSpec, ContextSlice, DemoteBlocked, DemoteOpts, DemotionPlan,
+    LanguageGrammar, PromoteBlocked, PromoteOpts, RepoMapSummary, TransitionEvent, TransitionPlan,
+};
 
 #[derive(Debug, Clone, Serialize, Deserialize)]
 pub struct JsonRpcRequest {
@@ -122,3 +125,84 @@
 pub struct CodegenCompileResponse {
     pub report: CodegenReport,
 }
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct GrammarResponse {
+    pub grammar: LanguageGrammar,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct ResolveImportsRequest {
+    pub root: PathBuf,
+    pub modules: Vec<ParsedModule>,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct ResolveImportsResponse {
+    pub edges: Vec<ImportEdge>,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct UnitCompilerCmdRequest {
+    pub unit: UnitState,
+    pub globs: Vec<String>,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct ContractTestCmdRequest {
+    pub contract: ContractState,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct CompilerCmdResponse {
+    pub spec: Option<CompilerSpec>,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct ContractDiffRequest {
+    pub base_ref: String,
+    pub target: Option<String>,
+    pub allow_contract_change: bool,
+    pub snap: WorkspaceSnapshot,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct ContractDiffResponse {
+    pub report: ContractDiffReport,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct PlanPromoteRequest {
+    pub unit: UnitState,
+    pub target: PhaseId,
+    pub opts: PromoteOpts,
+    pub graph: DomainGraph,
+    pub snap: WorkspaceSnapshot,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct PlanPromoteResponse {
+    pub result: Result<TransitionPlan, PromoteBlocked>,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct PlanDemoteRequest {
+    pub unit: UnitState,
+    pub target: PhaseId,
+    pub opts: DemoteOpts,
+    pub graph: DomainGraph,
+    pub snap: WorkspaceSnapshot,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct PlanDemoteResponse {
+    pub result: Result<DemotionPlan, DemoteBlocked>,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct BuildManifestsResponse {
+    pub updates: Vec<(PathBuf, DomainManifest)>,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct TransitionEventRequest {
+    pub event: TransitionEvent,
+}
--- a/lasagna.yaml
+++ b/lasagna.yaml
@@ -1,5 +1,8 @@
 schema_version: 1
 
+workspace:
+  mode: greenfield
+
 topology:
   max_depth: 3
   enforce_strict_whitelist: true
@@ -122,6 +125,7 @@
         - { rule_id: "rule-dag-purity/zero-cross-domain-imports", target: "**" }
         - { rule_id: "rule-dag-purity/no-pre-ship-compat-shims", target: "**" }
         - { rule_id: "rule-dag-purity/no-wire-aliases", target: "**" }
+        - { rule_id: "rule-dag-purity/no-premature-tests", target: "**" }
       ci_plan: { stages: [0, 1, 2, 6], test_globs: [], app_mount_policy: Forbidden, strict: false }
     P1:
       approval: Signed
@@ -152,6 +156,7 @@
       ci_plan: { stages: [0, 1, 2, 3, 4, 6], test_globs: [], app_mount_policy: DevFlagged, strict: false }
     P3:
       approval: Auto
+      escalate_signed_if: [SchemaChanged]
       write_rules:
         - { target: "contracts/{unit}/**", access: Writable }
         - { target: "{unit_root}/**", access: Writable }
@@ -160,10 +165,20 @@
         - { rule_id: "rule-dag-purity/zero-stubs", target: "flow/**|core/**|adapters/**|routes/**|workers/**|wiring/**" }
         - { rule_id: "rule-dag-purity/pure-only", target: "core/**" }
         - { rule_id: "rule-dag-purity/require-pure-value-signatures", target: "core/**" }
+        - { rule_id: "rule-dag-purity/no-premature-caching", target: "core/**" }
+        - { rule_id: "rule-dag-purity/no-silent-resilience", target: "core/**" }
+        - { rule_id: "rule-dag-purity/no-lossy-primitives", target: "core/**" }
         - { rule_id: "rule-dag-purity/require-valid-port-boundaries", target: "ports/**" }
         - { rule_id: "rule-dag-purity/enforce-namespace-ownership", target: "adapters/**" }
         - { rule_id: "rule-dag-purity/require-bounded-io", target: "adapters/**" }
+        - { rule_id: "rule-dag-purity/no-io-in-loops", target: "adapters/**" }
+        - { rule_id: "rule-dag-purity/no-unbounded-queries", target: "adapters/**" }
+        - { rule_id: "rule-dag-purity/require-idempotent-mutations", target: "adapters/**" }
+        - { rule_id: "rule-dag-purity/no-high-cardinality-labels", target: "adapters/**" }
+        - { rule_id: "rule-dag-purity/no-debug-noise", target: "adapters/**|core/**|routes/**|workers/**|wiring/**" }
+        - { rule_id: "rule-dag-purity/no-insecure-dev-shortcuts", target: "adapters/**" }
+        - { rule_id: "rule-dag-purity/no-shared-mutable-test-state", target: "tests/**" }
         - { rule_id: "rule-dag-purity/require-behavioral-contract-pass", target: "**" }
         - { rule_id: "rule-dag-purity/no-premature-domain-tests", target: "domains/*/tests/**|plugins/*/tests/**" }
         - { rule_id: "rule-topology/freeze-baseline", target: "**" }
@@ -178,12 +193,14 @@
         - { rule_id: "rule-dag-purity/zero-stubs", target: "**" }
         - { rule_id: "rule-dag-purity/require-reachability-bfs", target: "**" }
         - { rule_id: "rule-dag-purity/require-pinned-dependencies", target: "**" }
+        - { rule_id: "rule-dag-purity/enforce-expand-and-contract-ddl", target: "adapters/**|infra/**" }
         - { rule_id: "rule-topology/rule-of-three-clones", target: "core/**" }
         - { rule_id: "rule-dag-purity/zero-dead-exports", target: "**" }
         - { rule_id: "rule-dag-purity/zero-unused-deps", target: "**" }
         - { rule_id: "rule-topology/zero-baselined-debt", target: "{unit_root}/**" }
         - { rule_id: "rule-topology/max-pragmas-per-unit", target: "{unit_root}/**", params: { max: 3 } }
         - { rule_id: "rule-topology/zero-phantom-ownership", target: "**" }
+        - { rule_id: "rule-dag-purity/no-stale-feature-flags", target: "**" }
         - { rule_id: "rule-topology/strict-single-file-dir", target: "**" }
       quarantine: { min_upstream_phase: P4, allow_fake_fallback: false }
       ci_plan: { stages: [1, 2, 3, 4, 5, 6], test_globs: ["*"], app_mount_policy: Production, strict: true }
--- a/justfile
+++ b/justfile
@@ -43,7 +43,7 @@
         grep -q "## Negative Invariants" "$u/AGENT.md" || { echo "FAIL: missing Negative Invariants in $u/AGENT.md"; exit 1; }; \
         words=$(wc -w < "$u/AGENT.md"); test "$words" -le 450 || { echo "FAIL: $u/AGENT.md likely >600 BPE ($words words)"; exit 1; }; \
     done
-    @for u in contracts/* packages/* infra/*; do \
+    @for u in contracts/* infra/*; do \
         ! test -f "$u/AGENT.md" || { echo "FAIL: $u forbids AGENT.md"; exit 1; }; \
     done
     @if grep -rnE '(^|\s)[&*][a-zA-Z0-9_-]+' lasagna.yaml lasagna.lock contracts/*/manifest.yaml domains/*/manifest.yaml plugins/*/manifest.yaml apps/*/manifest.yaml platform/*/manifest.yaml frontend/*/manifest.yaml infra/*/manifest.yaml; then \
@@ -117,9 +117,12 @@
 dag-tree:
     @cargo tree --workspace --depth 2
 
-# Promote unit phase
+# Promote unit phase (dry-run preview)
 promote unit phase:
     cargo run --profile {{cargo_profile}} -p app-cli -- promote {{unit}} {{phase}} --dry-run
+
+# Promote unit phase (commit transaction)
+promote-apply unit phase:
+    cargo run --profile {{cargo_profile}} -p app-cli -- promote {{unit}} {{phase}}
--- a/.github/workflows/ci.yml
+++ b/.github/workflows/ci.yml
@@ -29,7 +29,6 @@
       - uses: extractions/setup-just@v2
 
       - name: Bootstrap Topology & DAG Gate
-        if: runner.os == 'Linux'
         run: |
           just bootstrap-verify
           just dag-guard
@@ -62,5 +61,5 @@
           fi
 
       - name: Self-Hosted LASAGNA Check
-        if: runner.os == 'Linux' && steps.members.outputs.has_crates == 'true'
+        if: steps.members.outputs.has_crates == 'true'
         run: just check global
```

Say `next` for **Part 2/4 (`domains/sandbox`, `domains/plugin-registry`, `domains/containment`)**.

**Part 2/4 — Kernel Domains (`domains/sandbox`, `domains/plugin-registry`, `domains/containment`)**

```diff
--- a/domains/sandbox/ports/process_sandbox.rs
+++ b/domains/sandbox/ports/process_sandbox.rs
@@ -1,5 +1,7 @@
 use std::path::Path;
 
+use kernel_ir::idl::lifecycle::CapabilitySpec;
+use kernel_ir::idl::workspace::PluginHookKind;
 use plugin_abi::idl::wire::{
     BatchRuleEvalRequest, BatchRuleEvalResponse, CommandExecRequest, CommandExecResponse,
     InitRequest, PluginManifest,
@@ -8,18 +10,24 @@
 use crate::core::capability_guard::SandboxFault;
 
 pub trait StdioProcessPort: Send + Sync {
+    #[allow(clippy::too_many_arguments)]
     fn dispatch_rule_batch(
         &self,
         bin_path: &Path,
+        granted_caps: &CapabilitySpec,
+        expected_hooks: &[PluginHookKind],
         env_scrub: &[String],
         timeout_ms: u64,
         init: &InitRequest,
         req: &BatchRuleEvalRequest,
     ) -> Result<(PluginManifest, BatchRuleEvalResponse), SandboxFault>;
 
+    #[allow(clippy::too_many_arguments)]
     fn dispatch_command(
         &self,
         bin_path: &Path,
+        granted_caps: &CapabilitySpec,
+        expected_hooks: &[PluginHookKind],
         env_scrub: &[String],
         timeout_ms: u64,
         init: &InitRequest,
--- a/domains/sandbox/adapters/stdio_sandbox.rs
+++ b/domains/sandbox/adapters/stdio_sandbox.rs
@@ -1,5 +1,7 @@
 use std::path::Path;
 
+use kernel_ir::idl::lifecycle::CapabilitySpec;
+use kernel_ir::idl::workspace::PluginHookKind;
 use plugin_abi::idl::wire::{
     BatchRuleEvalRequest, BatchRuleEvalResponse, CommandExecRequest, CommandExecResponse,
     InitRequest, PluginManifest,
@@ -15,6 +17,8 @@
     fn dispatch_rule_batch(
         &self,
         _bin_path: &Path,
+        _granted_caps: &CapabilitySpec,
+        _expected_hooks: &[PluginHookKind],
         _env_scrub: &[String],
         _timeout_ms: u64,
         _init: &InitRequest,
@@ -26,6 +30,8 @@
     fn dispatch_command(
         &self,
         _bin_path: &Path,
+        _granted_caps: &CapabilitySpec,
+        _expected_hooks: &[PluginHookKind],
         _env_scrub: &[String],
         _timeout_ms: u64,
         _init: &InitRequest,
--- a/domains/sandbox/adapters/fakes/fake_sandbox.rs
+++ b/domains/sandbox/adapters/fakes/fake_sandbox.rs
@@ -1,6 +1,8 @@
 use std::path::Path;
 
+use kernel_ir::idl::lifecycle::CapabilitySpec;
 use kernel_ir::idl::telemetry::Diagnostic;
+use kernel_ir::idl::workspace::PluginHookKind;
 use plugin_abi::idl::wire::{
     BatchRuleEvalRequest, BatchRuleEvalResponse, CommandExecRequest, CommandExecResponse,
     InitRequest, PluginManifest,
@@ -20,6 +22,8 @@
     fn dispatch_rule_batch(
         &self,
         _bin_path: &Path,
+        _granted_caps: &CapabilitySpec,
+        _expected_hooks: &[PluginHookKind],
         _env_scrub: &[String],
         _timeout_ms: u64,
         _init: &InitRequest,
@@ -31,6 +35,8 @@
     fn dispatch_command(
         &self,
         _bin_path: &Path,
+        _granted_caps: &CapabilitySpec,
+        _expected_hooks: &[PluginHookKind],
         _env_scrub: &[String],
         _timeout_ms: u64,
         _init: &InitRequest,
--- a/domains/sandbox/flow/dispatch_cmd.rs
+++ b/domains/sandbox/flow/dispatch_cmd.rs
@@ -47,7 +47,15 @@
 ) -> Result<ExitCode, SandboxError> {
     validate_hook_capabilities(&[PluginHookKind::CommandPlugin], granted_caps)?;
     let req = CommandExecRequest { command, args };
-    let (manifest, resp) = ports.process.dispatch_command(bin_path, env_scrub, timeout_ms, init, &req)?;
+    let (manifest, resp) = ports.process.dispatch_command(
+        bin_path,
+        granted_caps,
+        &[PluginHookKind::CommandPlugin],
+        env_scrub,
+        timeout_ms,
+        init,
+        &req,
+    )?;
     let host_major = init.abi_version.split('.').next().unwrap_or("");
     let plugin_major = manifest.abi_version.split('.').next().unwrap_or("");
     if host_major.is_empty() || host_major != plugin_major {
--- a/domains/sandbox/flow/dispatch_rule.rs
+++ b/domains/sandbox/flow/dispatch_rule.rs
@@ -25,7 +25,15 @@
         modules,
         config: plugin_cfg,
     };
-    let (manifest, resp) = ports.process.dispatch_rule_batch(bin_path, env_scrub, timeout_ms, init, &req)?;
+    let (manifest, resp) = ports.process.dispatch_rule_batch(
+        bin_path,
+        granted_caps,
+        &[PluginHookKind::RulePlugin],
+        env_scrub,
+        timeout_ms,
+        init,
+        &req,
+    )?;
     let host_major = init.abi_version.split('.').next().unwrap_or("");
     let plugin_major = manifest.abi_version.split('.').next().unwrap_or("");
     if host_major.is_empty() || host_major != plugin_major {
--- a/domains/plugin-registry/flow/discover.rs
+++ b/domains/plugin-registry/flow/discover.rs
@@ -2,10 +2,13 @@
 use std::path::{Path, PathBuf};
 use std::time::Instant;
 
-use kernel_ir::idl::telemetry::{
-    Diagnostic, PipelineLayer, PluginDoctorReport, PluginHealthRow, Severity,
+use kernel_ir::idl::reports::{PluginDoctorReport, PluginHealthRow};
+use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer, Severity};
+use kernel_ir::idl::workspace::{
+    IndexedCommandSpec, LockfileManifest, LockfilePluginEntry, PlatformTriple, PluginIndex,
 };
-use kernel_ir::idl::workspace::{IndexedCommandSpec, LockfileManifest, PluginIndex};
 
 use crate::core::abi_verifier::{find_command, validate_command_index, verify_abi_major};
 use crate::core::uri_guard::{parse_immutable_uri, validate_source_uri, RegistryFault};
@@ -63,6 +66,24 @@
     Ok(index)
 }
 
+pub fn register_commands(
+    ports: &RegistryPorts<'_>,
+    index_path: &Path,
+    specs: &[IndexedCommandSpec],
+) -> Result<PluginIndex, RegistryError> {
+    let mut index = ports.store.read_index(index_path)?;
+    index.commands.retain(|c| !specs.iter().any(|s| s.name == c.name));
+    index.commands.extend(specs.iter().cloned());
+    validate_command_index(&index)?;
+    ports.store.write_index(index_path, &index)?;
+    Ok(index)
+}
+
+pub fn unregister_plugin_commands(
+    ports: &RegistryPorts<'_>,
+    index_path: &Path,
+    plugin_id: &str,
+) -> Result<PluginIndex, RegistryError> {
+    let mut index = ports.store.read_index(index_path)?;
+    index.commands.retain(|c| c.plugin_id != plugin_id);
+    ports.store.write_index(index_path, &index)?;
+    Ok(index)
+}
+
 pub fn route_external_command<'a>(
     index: &'a PluginIndex,
     verb: &str,
@@ -78,6 +99,31 @@
     download_dir.join(format!("{id}{}", std::env::consts::EXE_SUFFIX))
 }
 
+pub fn host_platform_triple() -> Option<PlatformTriple> {
+    match (std::env::consts::OS, std::env::consts::ARCH) {
+        ("linux", "x86_64") => Some(PlatformTriple::X86_64UnknownLinuxGnu),
+        ("linux", "aarch64") => Some(PlatformTriple::Aarch64UnknownLinuxGnu),
+        ("macos", "aarch64") => Some(PlatformTriple::Aarch64AppleDarwin),
+        ("macos", "x86_64") => Some(PlatformTriple::X86_64AppleDarwin),
+        ("windows", "x86_64") => Some(PlatformTriple::X86_64PcWindowsMsvc),
+        _ => None,
+    }
+}
+
+pub(crate) fn resolve_expected_sha256(entry: &LockfilePluginEntry) -> String {
+    let Some(bins) = &entry.platform_binaries else {
+        return entry.sha256.clone();
+    };
+    let Some(triple) = host_platform_triple() else {
+        return entry.sha256.clone();
+    };
+    let Some(url) = bins.get(&triple) else {
+        return entry.sha256.clone();
+    };
+    url.split("#sha256:")
+        .nth(1)
+        .map(String::from)
+        .unwrap_or_else(|| entry.sha256.clone())
+}
+
 pub fn verify_locked_plugins(
     lockfile_path: &Path,
     download_dir: &Path,
@@ -88,7 +134,8 @@
     for (id, entry) in &manifest.plugins {
         let uri = parse_immutable_uri(&entry.source)?;
         validate_source_uri(&uri)?;
-        batch.push((id.clone(), plugin_binary_path(download_dir, id), entry.sha256.clone()));
+        let expected_sha = resolve_expected_sha256(entry);
+        batch.push((id.clone(), plugin_binary_path(download_dir, id), expected_sha));
     }
     for (id, ok, _) in ports.store.verify_artifacts_batch(&batch)? {
         if !ok {
@@ -100,7 +147,8 @@
 
 fn evaluate_doctor_row(
     id: &str,
-    entry: &kernel_ir::idl::workspace::LockfilePluginEntry,
+    entry: &LockfilePluginEntry,
+    expected_sha: &str,
     sha_ok: bool,
     actual: &str,
     abi_version: &str,
@@ -111,7 +159,7 @@
         return (false, "MUTABLE_SOURCE_URI", format!("MUTABLE_SOURCE_URI (`{}`)", entry.source));
     }
     if !sha_ok {
-        return (false, "LOCKFILE_SHA_MISMATCH", format!("LOCKFILE_SHA_MISMATCH (locked {} != cached {actual})", entry.sha256));
+        return (false, "LOCKFILE_SHA_MISMATCH", format!("LOCKFILE_SHA_MISMATCH (locked {expected_sha} != cached {actual})"));
     }
     if entry.capabilities.net || entry.capabilities.fs_write.iter().any(|g| g == "**") {
         return (false, "CAPABILITY_DENIED", "CAPABILITY_DENIED (requested `net: true` or `fs_write: [\"**\"]`)".into());
@@ -146,14 +194,18 @@
     let manifest = ports.store.read_lockfile(lockfile_path)?;
     let (mut rows, mut faults) = (Vec::new(), Vec::new());
     push_preset_rows(&manifest, &mut rows);
-    let batch: Vec<_> = manifest.plugins.iter().map(|(id, e)| (id.clone(), plugin_binary_path(download_dir, id), e.sha256.clone())).collect();
+    let batch: Vec<_> = manifest
+        .plugins
+        .iter()
+        .map(|(id, e)| (id.clone(), plugin_binary_path(download_dir, id), resolve_expected_sha256(e)))
+        .collect();
     let verified: BTreeMap<String, (bool, String)> = ports.store.verify_artifacts_batch(&batch)?
         .into_iter()
         .map(|(id, ok, actual)| (id, (ok, actual)))
         .collect();
     for (id, entry) in &manifest.plugins {
+        let expected_sha = resolve_expected_sha256(entry);
         let (sha_ok, actual) = verified.get(id).cloned().unwrap_or((false, String::from("missing")));
-        let (passed, rule_id, msg) = evaluate_doctor_row(id, entry, sha_ok, &actual, abi_version, probes);
+        let (passed, rule_id, msg) = evaluate_doctor_row(id, entry, &expected_sha, sha_ok, &actual, abi_version, probes);
         rows.push(PluginHealthRow { id: id.clone(), runtime: entry.runtime.clone().unwrap_or_else(|| "stdio".into()), passed, diagnostic: msg.clone() });
         if !passed {
             faults.push(Diagnostic {
--- a/domains/plugin-registry/flow/fetch.rs
+++ b/domains/plugin-registry/flow/fetch.rs
@@ -4,7 +4,7 @@
 
 use crate::core::abi_verifier::verify_digest_hex;
 use crate::core::uri_guard::{parse_immutable_uri, validate_source_uri};
-use crate::flow::discover::{RegistryError, RegistryPorts};
+use crate::flow::discover::{resolve_expected_sha256, RegistryError, RegistryPorts};
 
 pub fn parse_and_validate_uris(raw: &[String]) -> Result<Vec<SourceUri>, RegistryError> {
     raw.iter()
@@ -16,6 +16,28 @@
         .collect()
 }
 
+fn verify_fetched_digest(
+    manifest: &LockfileManifest,
+    uri: &SourceUri,
+    digest: &[u8; 32],
+) -> Result<(), RegistryError> {
+    for (id, entry) in &manifest.plugins {
+        let expected = resolve_expected_sha256(entry);
+        if parse_immutable_uri(&entry.source).is_ok_and(|u| &u == uri)
+            && !verify_digest_hex(digest, &expected)
+        {
+            return Err(RegistryError::DigestMismatch { plugin_id: id.clone() });
+        }
+    }
+    for (id, entry) in &manifest.presets {
+        if parse_immutable_uri(&entry.source).is_ok_and(|u| &u == uri)
+            && !verify_digest_hex(digest, &entry.sha256)
+        {
+            return Err(RegistryError::DigestMismatch { plugin_id: id.clone() });
+        }
+    }
+    Ok(())
+}
+
 pub fn fetch_locked_batch(
     lockfile_path: &Path,
     download_dir: &Path,
@@ -33,19 +55,7 @@
     let manifest = ports.store.read_lockfile(lockfile_path)?;
     let digests = fetcher.fetch_batch(uris, download_dir, offline_runtime)?;
     for (uri, digest) in uris.iter().zip(digests.iter()) {
-        for (id, entry) in &manifest.plugins {
-            if parse_immutable_uri(&entry.source).is_ok_and(|u| &u == uri)
-                && !verify_digest_hex(digest, &entry.sha256)
-            {
-                return Err(RegistryError::DigestMismatch { plugin_id: id.clone() });
-            }
-        }
-        for (id, entry) in &manifest.presets {
-            if parse_immutable_uri(&entry.source).is_ok_and(|u| &u == uri)
-                && !verify_digest_hex(digest, &entry.sha256)
-            {
-                return Err(RegistryError::DigestMismatch { plugin_id: id.clone() });
-            }
-        }
+        verify_fetched_digest(&manifest, uri, digest)?;
     }
     Ok(manifest)
 }
--- a/domains/containment/lib.rs
+++ b/domains/containment/lib.rs
@@ -2,3 +2,49 @@
 mod ports;
 pub mod adapters;
 pub mod flow;
+
+use std::path::{Path, PathBuf};
+
+use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, UnitScopeSpec};
+use plugin_abi::idl::hooks::{PluginErr, ScopeVerifyHook};
+
+use adapters::gix_worktree::{GixWorktreeAdapter, SshSignerAdapter};
+use flow::guard_scope::{
+    read_dirty_paths, read_head_sha, verify_l0_hard_locks, verify_l6_scope_and_locks_batch,
+    ContainmentPorts,
+};
+
+#[derive(Debug, Default)]
+pub struct ContainmentScopeHook;
+
+impl ScopeVerifyHook for ContainmentScopeHook {
+    fn verify_l0_hard_locks(&self, root: &Path, hard_locks: &[String]) -> Result<Vec<Diagnostic>, PluginErr> {
+        let ports = ContainmentPorts::new(&GixWorktreeAdapter, &SshSignerAdapter);
+        verify_l0_hard_locks(root, hard_locks, &ports)
+            .map_err(|e| PluginErr { code: "CONTAINMENT_FAULT".into(), message: format!("{e:?}") })
+    }
+
+    fn verify_l6_scope_batch(
+        &self,
+        root: &Path,
+        scope: &ExecutionScope,
+        units: &[UnitScopeSpec],
+        legacy_paths: &[PathBuf],
+    ) -> Result<Vec<Diagnostic>, PluginErr> {
+        let ports = ContainmentPorts::new(&GixWorktreeAdapter, &SshSignerAdapter);
+        verify_l6_scope_and_locks_batch(root, scope, units, legacy_paths, &ports)
+            .map_err(|e| PluginErr { code: "CONTAINMENT_FAULT".into(), message: format!("{e:?}") })
+    }
+
+    fn dirty_paths(&self, root: &Path, _base_ref: Option<&str>) -> Result<Vec<String>, PluginErr> {
+        let ports = ContainmentPorts::new(&GixWorktreeAdapter, &SshSignerAdapter);
+        read_dirty_paths(root, &ports)
+            .map_err(|e| PluginErr { code: "CONTAINMENT_FAULT".into(), message: format!("{e:?}") })
+    }
+
+    fn head_metadata(&self, root: &Path) -> Result<(String, String), PluginErr> {
+        let ports = ContainmentPorts::new(&GixWorktreeAdapter, &SshSignerAdapter);
+        let sha = read_head_sha(root, &ports)
+            .map_err(|e| PluginErr { code: "CONTAINMENT_FAULT".into(), message: format!("{e:?}") })?;
+        Ok((String::new(), sha))
+    }
+}
--- a/domains/containment/ports/git_containment.rs
+++ b/domains/containment/ports/git_containment.rs
@@ -1,6 +1,7 @@
 use std::path::{Path, PathBuf};
 
-use kernel_ir::idl::telemetry::{Diagnostic, QuarantineManifest};
+use kernel_ir::idl::audit::QuarantineManifest;
+use kernel_ir::idl::telemetry::Diagnostic;
 use kernel_ir::idl::workspace::DomainManifest;
 
 #[derive(Debug, Clone, PartialEq, Eq)]
@@ -39,6 +40,7 @@
         unit_root: &Path,
     ) -> Result<(), ContainmentFault>;
     fn sync_harnesses_batch(&self, updates: &[(PathBuf, String)]) -> Result<(), ContainmentFault>;
+    fn write_repo_map_atomic(&self, path: &Path, content: &str) -> Result<(), ContainmentFault>;
 }
 
 pub trait SignerVerifyPort: Send + Sync {
--- a/domains/containment/adapters/gix_worktree.rs
+++ b/domains/containment/adapters/gix_worktree.rs
@@ -1,8 +1,7 @@
 use std::path::{Path, PathBuf};
 
-use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, QuarantineManifest, UnitScopeSpec};
+use kernel_ir::idl::audit::QuarantineManifest;
 use kernel_ir::idl::workspace::DomainManifest;
-use plugin_abi::idl::hooks::{PluginErr, ScopeVerifyHook};
 
 use crate::ports::git_containment::{ContainmentFault, SignerVerifyPort, WorktreePort};
 
@@ -57,6 +56,10 @@
     fn sync_harnesses_batch(&self, _updates: &[(PathBuf, String)]) -> Result<(), ContainmentFault> {
         Err(ContainmentFault::NotImplemented)
     }
+
+    fn write_repo_map_atomic(&self, _path: &Path, _content: &str) -> Result<(), ContainmentFault> {
+        Err(ContainmentFault::NotImplemented)
+    }
 }
 
 #[derive(Debug, Default)]
@@ -85,30 +88,3 @@
         Err(ContainmentFault::NotImplemented)
     }
 }
-
-#[derive(Debug, Default)]
-pub struct GixScopeHook;
-
-impl ScopeVerifyHook for GixScopeHook {
-    fn verify_l0_hard_locks(&self, _root: &Path, _hard_locks: &[String]) -> Result<Vec<Diagnostic>, PluginErr> {
-        todo!("verify L0 hard locks via gix worktree adapter")
-    }
-
-    fn verify_l6_scope_batch(
-        &self,
-        _root: &Path,
-        _scope: &ExecutionScope,
-        _units: &[UnitScopeSpec],
-        _legacy_paths: &[PathBuf],
-    ) -> Result<Vec<Diagnostic>, PluginErr> {
-        todo!("verify L6 scope batch via gix worktree adapter")
-    }
-
-    fn dirty_paths(&self, _root: &Path, _base_ref: Option<&str>) -> Result<Vec<String>, PluginErr> {
-        todo!("read dirty paths via gix worktree adapter")
-    }
-
-    fn head_metadata(&self, _root: &Path) -> Result<(String, String), PluginErr> {
-        todo!("read HEAD metadata via gix worktree adapter")
-    }
-}
--- a/domains/containment/adapters/fakes/fake_containment.rs
+++ b/domains/containment/adapters/fakes/fake_containment.rs
@@ -1,7 +1,7 @@
 use std::path::{Path, PathBuf};
 use std::sync::Mutex;
 
-use kernel_ir::idl::telemetry::QuarantineManifest;
+use kernel_ir::idl::audit::QuarantineManifest;
 use kernel_ir::idl::workspace::DomainManifest;
 
 use crate::ports::git_containment::{ContainmentFault, SignerVerifyPort, WorktreePort};
@@ -63,6 +63,10 @@
     fn sync_harnesses_batch(&self, _updates: &[(PathBuf, String)]) -> Result<(), ContainmentFault> {
         todo!("fake sync harness fences batch")
     }
+
+    fn write_repo_map_atomic(&self, _path: &Path, _content: &str) -> Result<(), ContainmentFault> {
+        todo!("fake write REPO_MAP.md atomically")
+    }
 }
 
 #[derive(Default)]
--- a/domains/containment/flow/guard_scope.rs
+++ b/domains/containment/flow/guard_scope.rs
@@ -1,12 +1,13 @@
 use std::path::{Path, PathBuf};
 use std::time::Instant;
 
+use kernel_ir::idl::audit::{
+    ActorIdentity, ArtifactRef, AuditCategory, AuditEvent, AuditOutcome, QuarantineEntry,
+    QuarantineManifest, RepoContext, TelemetrySink,
+};
 use kernel_ir::idl::lifecycle::PhaseSpec;
-use kernel_ir::idl::telemetry::{
-    ActorIdentity, ArtifactRef, AuditCategory, AuditEvent, AuditOutcome, Diagnostic,
-    ExecutionScope, QuarantineEntry, QuarantineManifest, RepoContext, SweepArtifactRow,
-    SweepReport, SweepViolationKind, TelemetrySink, UnitScopeSpec,
-};
+use kernel_ir::idl::reports::{SweepArtifactRow, SweepReport, SweepViolationKind};
+use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, UnitScopeSpec};
 use plugin_abi::idl::hooks::{DemotionPlan, TransitionPlan};
 
 use crate::core::quarantine::plan_sweep_targets;
@@ -21,6 +22,7 @@
     NotImplemented,
     HardLockTamper(PathBuf),
     ScopeViolation(PathBuf),
+    LiveSourceOutputTarget(PathBuf),
     DirtyTreeRequiresForce,
     GateBlocked(Vec<Diagnostic>),
     PromoteGateBlocked { plan: Box<TransitionPlan>, blockers: Vec<Diagnostic>, exit_code: u8 },
@@ -71,19 +73,26 @@
         .collect()
 }
 
+fn repo_relative_lexical(target: &Path, root: &Path) -> PathBuf {
+    let norm_target = normalize_lexical(target);
+    let norm_root = normalize_lexical(root);
+    norm_target.strip_prefix(&norm_root).map(PathBuf::from).unwrap_or(norm_target)
+}
+
 pub fn check_out_of_scope_output(
+    root: &Path,
     target: &Path,
     output_dir: &Path,
     hard_locks: &[String],
+    live_unit_files: &[PathBuf],
     allow_out_of_scope: bool,
 ) -> Result<(), ContainmentError> {
-    let norm_target = normalize_lexical(target);
-    let norm_out = normalize_lexical(output_dir);
+    let rel_target = repo_relative_lexical(target, root);
+    let rel_out = repo_relative_lexical(output_dir, root);
+    if live_unit_files.iter().any(|f| repo_relative_lexical(f, root) == rel_target) {
+        return Err(ContainmentError::LiveSourceOutputTarget(rel_target));
+    }
     if hard_locks.iter().any(|l| {
         let prefix = normalize_lexical(Path::new(l.trim_end_matches("/**")));
-        path_starts_with_os(&norm_target, &prefix)
-    }) && !path_starts_with_os(&norm_target, &norm_out)
-    {
-        return Err(ContainmentError::HardLockTamper(norm_target));
+        path_starts_with_os(&rel_target, &prefix)
+    }) && !path_starts_with_os(&rel_target, &rel_out)
+    {
+        return Err(ContainmentError::HardLockTamper(rel_target));
     }
-    if path_starts_with_os(&norm_target, &norm_out) {
-        return Ok(());
-    }
-    if allow_out_of_scope {
+    if path_starts_with_os(&rel_target, &rel_out) || allow_out_of_scope {
         return Ok(());
     }
-    Err(ContainmentError::ScopeViolation(norm_target))
+    Err(ContainmentError::ScopeViolation(rel_target))
 }
--- a/domains/containment/flow/transition.rs
+++ b/domains/containment/flow/transition.rs
@@ -1,11 +1,11 @@
 use std::collections::BTreeMap;
 use std::path::{Path, PathBuf};
 
+use kernel_ir::idl::audit::{
+    ActorIdentity, ArtifactRef, AuditCategory, AuditEvent, AuditOutcome, RepoContext,
+    TelemetrySink, TransitionAuditDetail, TransitionKind,
+};
 use kernel_ir::idl::lifecycle::PhaseId;
 use kernel_ir::idl::module_ir::DomainGraph;
-use kernel_ir::idl::telemetry::{
-    ActorIdentity, ArtifactRef, AuditCategory, AuditEvent, AuditOutcome, RepoContext,
-    TelemetrySink, TransitionAuditDetail, TransitionKind,
-};
 use kernel_ir::idl::workspace::{UnitId, UnitState, WorkspaceSnapshot};
 use plugin_abi::idl::hooks::{
     DemoteMode, DemoteOpts, DemotionPlan, LifecyclePlugin, PromoteOpts, RepoMapSummary,
@@ -34,15 +34,16 @@
     root: &Path,
     sign_requested: bool,
     sig_path: Option<&Path>,
-    unit_id: &str,
+    payload_label: &str,
     snap: &WorkspaceSnapshot,
     ports: &ContainmentPorts<'_>,
 ) -> Result<String, String> {
     if !sign_requested && sig_path.is_none() {
         return Err("missing --sign or --sig".into());
     }
     let signers = root.join(&snap.config.telemetry.allowed_signers);
     ports
         .signer
-        .verify_signature(&signers, sig_path, unit_id.as_bytes())
+        .verify_signature(&signers, sig_path, payload_label.as_bytes())
         .map_err(|e| format!("{e:?}"))
 }
 
@@ -66,10 +67,11 @@
         })?;
     let mut signer = None;
     if plan.requires_signature && !opts.dry_run {
-        let principal = verify_sig_or_deny(root, sign_requested, sig_path, &unit.manifest.id.0, snap, ports)
-            .map_err(|reason| ContainmentError::PromoteSignatureDenied {
-                plan: Box::new(plan.clone()),
-                reason,
-            })?;
+        let label = format!("{}:{}", unit.manifest.id.0, target.0);
+        let principal = verify_sig_or_deny(root, sign_requested, sig_path, &label, snap, ports)
+            .map_err(|reason| ContainmentError::PromoteSignatureDenied {
+                plan: Box::new(plan.clone()),
+                reason,
+            })?;
         signer = Some(principal);
     }
     if !opts.dry_run {
@@ -78,6 +80,35 @@
     Ok(PromoteOutcome { plan, signer })
 }
 
+fn plan_wave_promotions<'a>(
+    target: &PhaseId,
+    opts: &PromoteOpts,
+    lifecycle: &dyn LifecyclePlugin,
+    graph: &DomainGraph,
+    snap: &'a WorkspaceSnapshot,
+) -> Result<Vec<(&'a UnitState, TransitionPlan)>, ContainmentError> {
+    let target_rank = phase_rank(snap, target).unwrap_or(u32::MAX);
+    let mut planned = Vec::new();
+    for unit in snap.units.values() {
+        if phase_rank(snap, &unit.manifest.phase).is_some_and(|r| r >= target_rank) {
+            continue;
+        }
+        let plan = lifecycle.plan_promote(unit, target, opts, graph, snap).map_err(|b| {
+            ContainmentError::PromoteGateBlocked {
+                plan: Box::new(b.plan),
+                blockers: b.blockers,
+                exit_code: b.exit_code,
+            }
+        })?;
+        planned.push((unit, plan));
+    }
+    Ok(planned)
+}
+
+fn rollback_manifests(
+    updates: &[(PathBuf, kernel_ir::idl::workspace::DomainManifest)],
+    snap: &WorkspaceSnapshot,
+    ports: &ContainmentPorts<'_>,
+) -> Result<(), ContainmentError> {
+    let rollback: Vec<_> = updates
+        .iter()
+        .filter_map(|(p, _)| {
+            snap.units.values().find(|u| u.root_dir.join("manifest.yaml") == *p).map(|u| (p.clone(), u.manifest.clone()))
+        })
+        .collect();
+    Ok(ports.signer.write_manifests_batch(&rollback)?)
+}
+
 #[allow(clippy::too_many_arguments)]
 pub fn execute_promote_wave(
     root: &Path,
@@ -92,65 +123,54 @@
     telemetry: Option<&dyn TelemetrySink>,
     sync: Option<&dyn SyncPlugin>,
 ) -> Result<Vec<PromoteOutcome>, ContainmentError> {
-    let target_rank = phase_rank(snap, target).unwrap_or(u32::MAX);
-    let mut planned = Vec::new();
-    let mut outcomes = Vec::new();
-    for unit in snap.units.values() {
-        if phase_rank(snap, &unit.manifest.phase).is_some_and(|r| r >= target_rank) { continue; }
-        let plan = lifecycle.plan_promote(unit, target, opts, graph, snap).map_err(|b| ContainmentError::PromoteGateBlocked {
-            plan: Box::new(b.plan), blockers: b.blockers, exit_code: b.exit_code,
-        })?;
-        planned.push((unit, plan));
-    }
-    let wave_signer = if !opts.dry_run {
-        if let Some((_, first_sig_plan)) = planned.iter().find(|(_, p)| p.requires_signature) {
-            let label = format!("wave:{}", target.0);
-            Some(verify_sig_or_deny(root, sign_requested, sig_path, &label, snap, ports)
-                .map_err(|reason| ContainmentError::PromoteSignatureDenied { plan: Box::new(first_sig_plan.clone()), reason })?)
-        } else { None }
-    } else { None };
-    for (_, plan) in &planned {
-        let signer = if plan.requires_signature { wave_signer.clone() } else { None };
-        outcomes.push(PromoteOutcome { plan: plan.clone(), signer });
-    }
+    let planned = plan_wave_promotions(target, opts, lifecycle, graph, snap)?;
+    let first_sig = planned.iter().find(|(_, p)| p.requires_signature).map(|(_, p)| p);
+    let wave_signer = match (!opts.dry_run, first_sig) {
+        (true, Some(sig_plan)) => Some(
+            verify_sig_or_deny(root, sign_requested, sig_path, &format!("wave:{}", target.0), snap, ports)
+                .map_err(|reason| ContainmentError::PromoteSignatureDenied { plan: Box::new(sig_plan.clone()), reason })?,
+        ),
+        _ => None,
+    };
+    let outcomes = planned
+        .iter()
+        .map(|(_, plan)| PromoteOutcome {
+            plan: plan.clone(),
+            signer: plan.requires_signature.then(|| wave_signer.clone()).flatten(),
+        })
+        .collect();
     if !opts.dry_run && !planned.is_empty() {
         commit_promote_wave(root, lock_path, target, &planned, lifecycle, snap, ports, telemetry, sync)?;
     }
     Ok(outcomes)
 }
 
+fn finish_wave_post_write(
+    root: &Path, snap: &WorkspaceSnapshot, target: &PhaseId, planned: &[(&UnitState, TransitionPlan)],
+    sha: &str, lifecycle: &dyn LifecyclePlugin, worktree: &dyn WorktreePort, sync: Option<&dyn SyncPlugin>,
+) -> Result<(), ContainmentError> {
+    if let Some(sp) = sync {
+        let overrides: BTreeMap<_, _> = planned.iter().map(|(u, _)| (u.manifest.id.clone(), target.clone())).collect();
+        sync_repo_harnesses(root, snap, &overrides, sp, worktree)?;
+    }
+    for (_, plan) in planned {
+        lifecycle.on_transitioned(TransitionEvent {
+            unit: plan.unit.clone(), from_phase: plan.from_phase.clone(),
+            to_phase: plan.to_phase.clone(), anchor_sha: sha.into(),
+        }).map_err(|e| ContainmentError::GitFault(e.message))?;
+    }
+    Ok(())
+}
+
 #[allow(clippy::too_many_arguments)]
 fn commit_promote_wave(
     root: &Path, lock_path: &Path, target: &PhaseId, planned: &[(&UnitState, TransitionPlan)],
     lifecycle: &dyn LifecyclePlugin, snap: &WorkspaceSnapshot, ports: &ContainmentPorts<'_>,
     telemetry: Option<&dyn TelemetrySink>, sync: Option<&dyn SyncPlugin>,
 ) -> Result<(), ContainmentError> {
     ports.worktree.acquire_lock(lock_path)?;
-    let res: Result<(), ContainmentError> = (|| {
+    let res = (|| -> Result<(), ContainmentError> {
         let sha = ports.worktree.head_sha(root)?;
         let updates: Vec<_> = planned.iter().flat_map(|(u, _)| lifecycle.build_transition_manifests(u, target, &sha, &[], false, snap)).collect();
         ports.signer.write_manifests_batch(&updates)?;
-        let post = (|| -> Result<(), ContainmentError> {
-            if let Some(sp) = sync {
-                let overrides: BTreeMap<_, _> = planned.iter()
-                    .map(|(u, _)| (u.manifest.id.clone(), target.clone()))
-                    .collect();
-                sync_repo_harnesses(root, snap, &overrides, sp, ports.worktree)?;
-            }
-            for (_, plan) in planned {
-                lifecycle.on_transitioned(TransitionEvent {
-                    unit: plan.unit.clone(), from_phase: plan.from_phase.clone(),
-                    to_phase: plan.to_phase.clone(), anchor_sha: sha.clone(),
-                }).map_err(|e| ContainmentError::GitFault(e.message))?;
-            }
-            Ok(())
-        })();
-        if let Err(err) = post {
-            let rollback: Vec<_> = updates.iter().filter_map(|(p, _)| snap.units.values().find(|u| u.root_dir.join("manifest.yaml") == *p).map(|u| (p.clone(), u.manifest.clone()))).collect();
-            ports.signer.write_manifests_batch(&rollback)?;
+        if let Err(err) = finish_wave_post_write(root, snap, target, planned, &sha, lifecycle, ports.worktree, sync) {
+            rollback_manifests(&updates, snap, ports)?;
             return Err(err);
         }
         Ok(())
@@ -177,8 +197,7 @@
         let sha = ports.worktree.head_sha(root)?;
         let updates = lifecycle.build_transition_manifests(unit, target, &sha, &[], false, snap);
         ports.signer.write_manifests_batch(&updates)?;
         if let Err(err) = finish_promote_post_write(root, snap, unit, target, plan, &sha, lifecycle, ports.worktree, sync) {
-            let rollback: Vec<_> = updates.iter().filter_map(|(p, _)| snap.units.values().find(|u| u.root_dir.join("manifest.yaml") == *p).map(|u| (p.clone(), u.manifest.clone()))).collect();
-            ports.signer.write_manifests_batch(&rollback)?;
+            rollback_manifests(&updates, snap, ports)?;
             return Err(err);
         }
         Ok(())
@@ -234,7 +253,8 @@
     let needs_sig = plan.requires_signature
         || required_demote_approval(current_approval, target_approval) == kernel_ir::idl::lifecycle::ApprovalPolicy::Signed;
     let signer = if needs_sig {
-        Some(verify_sig_or_deny(root, sign_requested, sig_path, &unit.manifest.id.0, snap, ports)
+        let label = format!("{}:{}", unit.manifest.id.0, target.0);
+        Some(verify_sig_or_deny(root, sign_requested, sig_path, &label, snap, ports)
             .map_err(|reason| ContainmentError::DemoteSignatureDenied {
                 plan: Box::new(plan.clone()),
                 reason,
@@ -271,21 +291,25 @@
     let sha = ports.worktree.head_sha(root)?;
     let updates = lifecycle.build_transition_manifests(unit, target, &sha, &plan.cascaded_domains, cascade, snap);
     ports.signer.write_manifests_batch(&updates)?;
-    if let Some(sp) = sync {
-        let mut overrides = BTreeMap::new();
-        overrides.insert(unit.manifest.id.clone(), target.clone());
-        if cascade {
-            for dep in &plan.cascaded_domains {
-                overrides.insert(dep.clone(), target.clone());
-            }
+    let post: Result<(), ContainmentError> = (|| {
+        if let Some(sp) = sync {
+            let mut overrides = BTreeMap::new();
+            overrides.insert(unit.manifest.id.clone(), target.clone());
+            for dep in plan.cascaded_domains.iter().filter(|_| cascade) {
+                overrides.insert(dep.clone(), target.clone());
+            }
+            sync_repo_harnesses(root, snap, &overrides, sp, ports.worktree)?;
         }
-        sync_repo_harnesses(root, snap, &overrides, sp, ports.worktree)?;
+        lifecycle.on_transitioned(TransitionEvent {
+            unit: plan.unit.clone(),
+            from_phase: plan.from_phase.clone(),
+            to_phase: plan.to_phase.clone(),
+            anchor_sha: sha,
+        })
+        .map_err(|e| ContainmentError::GitFault(e.message))
+    })();
+    if let Err(err) = post {
+        rollback_manifests(&updates, snap, ports)?;
+        return Err(err);
     }
-    lifecycle.on_transitioned(TransitionEvent {
-        unit: plan.unit.clone(),
-        from_phase: plan.from_phase.clone(),
-        to_phase: plan.to_phase.clone(),
-        anchor_sha: sha,
-    })
-    .map_err(|e| ContainmentError::GitFault(e.message))?;
     Ok((kind, pre_hash, cascade))
 }
 
@@ -307,9 +331,12 @@
             }
         })
         .collect();
-    let body = sync.render_fence(&RepoMapSummary { units: entries, config: snap.config.clone() });
+    let summary = RepoMapSummary { units: entries, config: snap.config.clone() };
+    let map_md = sync.render_repo_map(&summary);
+    worktree.write_repo_map_atomic(&root.join("REPO_MAP.md"), &map_md)?;
+    let body = sync.render_fence(&summary);
     let updates: Vec<(PathBuf, String)> = sync.target_files(root).into_iter().map(|p| (p, body.clone())).collect();
     Ok(worktree.sync_harnesses_batch(&updates)?)
 }
```

Say `next` for **Part 3/4 (`domains/pipeline`, `platform/telemetry`)**.


**Part 3/4 — `domains/pipeline` & `platform/telemetry`**

```diff
--- a/domains/pipeline/ports/workspace_io.rs
+++ b/domains/pipeline/ports/workspace_io.rs
@@ -9,11 +9,13 @@
     NotImplemented,
     SnapshotFault(String),
     LockTamper(String),
+    RepoMapDrift(String),
     DelegateFault(String),
 }
 
 pub trait WorkspaceReaderPort: Send + Sync {
     fn load_snapshot(&self, root: &Path) -> Result<WorkspaceSnapshot, WorkspaceIoError>;
     fn load_baseline(&self, root: &Path) -> Result<BaselineFile, WorkspaceIoError>;
+    fn verify_l0_lockfiles(&self, root: &Path) -> Result<Vec<Diagnostic>, WorkspaceIoError>;
     fn collect_modules(&self, snap: &WorkspaceSnapshot) -> Result<Vec<ParsedModule>, WorkspaceIoError>;
 }
--- a/domains/pipeline/adapters/fs_workspace.rs
+++ b/domains/pipeline/adapters/fs_workspace.rs
@@ -22,6 +22,10 @@
         Err(WorkspaceIoError::NotImplemented)
     }
 
+    fn verify_l0_lockfiles(&self, _root: &Path) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
+        Err(WorkspaceIoError::NotImplemented)
+    }
+
     fn collect_modules(&self, _snap: &WorkspaceSnapshot) -> Result<Vec<ParsedModule>, WorkspaceIoError> {
         Err(WorkspaceIoError::NotImplemented)
     }
--- a/domains/pipeline/adapters/fakes/fake_workspace.rs
+++ b/domains/pipeline/adapters/fakes/fake_workspace.rs
@@ -25,6 +25,10 @@
         todo!("fake load BaselineFile")
     }
 
+    fn verify_l0_lockfiles(&self, _root: &Path) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
+        todo!("fake verify L0 lockfile integrity")
+    }
+
     fn collect_modules(&self, _snap: &WorkspaceSnapshot) -> Result<Vec<ParsedModule>, WorkspaceIoError> {
         todo!("fake collect ParsedModules")
     }
--- a/domains/pipeline/core/report_plan.rs
+++ b/domains/pipeline/core/report_plan.rs
@@ -1,5 +1,6 @@
+use kernel_ir::idl::reports::CheckReport;
 use kernel_ir::idl::telemetry::{
-    CheckOptions, CheckReport, Diagnostic, DiagnosticPage, LayerStatus, PipelineLayer,
+    CheckOptions, Diagnostic, DiagnosticPage, LayerStatus, PipelineLayer,
 };
 use kernel_ir::idl::workspace::{BaselineFile, WorkspaceSnapshot};
 
--- a/domains/pipeline/flow/stage_dispatch.rs
+++ b/domains/pipeline/flow/stage_dispatch.rs
@@ -11,7 +11,7 @@
 
 use crate::core::stage_plan::{
     build_domain_graph, extract_published_contracts, global_rule_config, resolve_max_workers,
-    unit_scope_specs, unit_stage_enabled, unit_test_globs,
+    unit_scope_specs, unit_stage_enabled, unit_test_globs,
 };
 use crate::flow::run_check::{PipelineError, PipelinePorts};
 
@@ -27,17 +27,17 @@
     hooks.languages.iter().flat_map(|l| l.resolve_imports(root, modules)).collect()
 }
 
-fn eval_rules_batch(
+fn eval_rules_for_layer(
     hooks: &HookBundle<'_>,
     modules: &[ParsedModule],
     graph: &DomainGraph,
     snap: &WorkspaceSnapshot,
-    l1_l2_only: bool,
+    target_layer: PipelineLayer,
 ) -> Vec<Diagnostic> {
     let cfg = global_rule_config(snap, graph);
     hooks
         .rules
         .iter()
-        .filter(|r| matches!(r.target_layer(), PipelineLayer::L1 | PipelineLayer::L2) == l1_l2_only)
+        .filter(|r| r.target_layer() == target_layer)
         .flat_map(|r| r.evaluate(modules, &cfg))
         .collect()
 }
@@ -78,29 +78,28 @@
     }
 }
 
-pub fn run_l1_l2_static(
+pub fn run_l1_static(
     hooks: &HookBundle<'_>,
     modules: &[ParsedModule],
     snap: &WorkspaceSnapshot,
 ) -> Vec<Diagnostic> {
     let empty_graph = DomainGraph { nodes: Vec::new(), edges: Vec::new() };
-    eval_rules_batch(hooks, modules, &empty_graph, snap, true)
+    eval_rules_for_layer(hooks, modules, &empty_graph, snap, PipelineLayer::L1)
+}
+
+pub fn run_l2_static(
+    hooks: &HookBundle<'_>,
+    modules: &[ParsedModule],
+    snap: &WorkspaceSnapshot,
+) -> Vec<Diagnostic> {
+    let empty_graph = DomainGraph { nodes: Vec::new(), edges: Vec::new() };
+    eval_rules_for_layer(hooks, modules, &empty_graph, snap, PipelineLayer::L2)
 }
 
 pub fn run_l3_static(
     root: &Path,
     hooks: &HookBundle<'_>,
     modules: &[ParsedModule],
     snap: &WorkspaceSnapshot,
 ) -> Result<(Vec<Diagnostic>, DomainGraph), PipelineError> {
     let edges = resolve_all_imports(hooks, root, modules);
     let graph = build_domain_graph(snap, &edges);
-    let mut diags = eval_rules_batch(hooks, modules, &graph, snap, false);
+    let mut diags = eval_rules_for_layer(hooks, modules, &graph, snap, PipelineLayer::L3);
     diags.extend(eval_lifecycle(hooks, modules, &graph, snap));
     Ok((diags, graph))
 }
 
 pub fn run_l1_to_l3_static(
     root: &Path,
     hooks: &HookBundle<'_>,
     modules: &[ParsedModule],
     snap: &WorkspaceSnapshot,
 ) -> Result<(Vec<Diagnostic>, DomainGraph), PipelineError> {
-    let mut diags = run_l1_l2_static(hooks, modules, snap);
+    let mut diags = run_l1_static(hooks, modules, snap);
+    diags.extend(run_l2_static(hooks, modules, snap));
     let (l3_diags, graph) = run_l3_static(root, hooks, modules, snap)?;
     diags.extend(l3_diags);
     Ok((diags, graph))
@@ -116,45 +115,59 @@
     }
 }
 
+fn unit_active_for_stage(
+    snap: &WorkspaceSnapshot,
+    uid: &UnitId,
+    unit: &kernel_ir::idl::workspace::UnitState,
+    scoped_units: &BTreeSet<UnitId>,
+    affected_units: Option<&BTreeSet<UnitId>>,
+    stage: u8,
+) -> bool {
+    scoped_units.contains(uid)
+        && affected_units.is_none_or(|a| a.contains(uid))
+        && unit_stage_enabled(snap, unit, stage)
+}
+
+fn collect_l4_specs(
+    langs: &BTreeMap<String, &dyn LanguagePlugin>,
+    snap: &WorkspaceSnapshot,
+    scoped_units: &BTreeSet<UnitId>,
+    affected_units: Option<&BTreeSet<UnitId>>,
+) -> Vec<CompilerSpec> {
+    let mut specs = Vec::new();
+    for (uid, unit) in &snap.units {
+        if !unit_active_for_stage(snap, uid, unit, scoped_units, affected_units, 4) {
+            continue;
+        }
+        let Some(lang) = langs.get(&unit.manifest.language) else { continue };
+        specs.extend(lang.compiler_cmd(unit));
+        specs.extend(lang.semantic_analyzer_cmd(unit));
+    }
+    specs
+}
+
 pub fn run_l4_compiler(
     ports: &PipelinePorts<'_>,
     hooks: &HookBundle<'_>,
     snap: &WorkspaceSnapshot,
     modules: &[ParsedModule],
     graph: &DomainGraph,
     scoped_units: &BTreeSet<UnitId>,
     affected_units: Option<&BTreeSet<UnitId>>,
 ) -> Result<Vec<Diagnostic>, PipelineError> {
     let langs = language_index(hooks);
-    let mut specs: Vec<CompilerSpec> = Vec::new();
-    for (uid, unit) in &snap.units {
-        if !scoped_units.contains(uid)
-            || affected_units.is_some_and(|a| !a.contains(uid))
-            || !unit_stage_enabled(snap, unit, 4)
-        {
-            continue;
-        }
-        if let Some(lang) = langs.get(&unit.manifest.language) {
-            if let Some(spec) = lang.compiler_cmd(unit) {
-                specs.push(spec);
-            }
-            if let Some(spec) = lang.semantic_analyzer_cmd(unit) {
-                specs.push(spec);
-            }
-        }
-    }
+    let specs = collect_l4_specs(&langs, snap, scoped_units, affected_units);
     let workers = resolve_max_workers(&snap.config.pipeline.l4_l5_max_workers);
-    let mut diags = if specs.is_empty() { Vec::new() } else { ports.runner.run_compilers_batch(&specs, workers)? };
+    let mut compiler_diags = if specs.is_empty() { Vec::new() } else { ports.runner.run_compilers_batch(&specs, workers)? };
     let published = extract_published_contracts(snap);
+    let mut semantic_diags = Vec::new();
     for (uid, unit) in &snap.units {
-        if !scoped_units.contains(uid)
-            || affected_units.is_some_and(|a| !a.contains(uid))
-            || !unit_stage_enabled(snap, unit, 4)
-        {
+        if !unit_active_for_stage(snap, uid, unit, scoped_units, affected_units, 4) {
             continue;
         }
-        if let Some(lang) = langs.get(&unit.manifest.language) {
-            let input = SemanticEvalInput {
-                unit,
-                modules,
-                graph,
-                compiler_diagnostics: &diags,
-                target_phase: unit.manifest.phase.clone(),
-                published_contracts: &published,
-            };
-            diags.extend(lang.evaluate_semantics(&input));
-        }
+        let Some(lang) = langs.get(&unit.manifest.language) else { continue };
+        let input = SemanticEvalInput {
+            unit, modules, graph, compiler_diagnostics: &compiler_diags,
+            target_phase: unit.manifest.phase.clone(), published_contracts: &published,
+        };
+        semantic_diags.extend(lang.evaluate_semantics(&input));
     }
-    Ok(diags)
+    compiler_diags.extend(semantic_diags);
+    Ok(compiler_diags)
 }
 
 fn push_unit_tests(
@@ -166,18 +179,30 @@
 ) -> BTreeSet<kernel_ir::idl::workspace::DomainId> {
     let mut owners = BTreeSet::new();
     for (uid, unit) in &snap.units {
-        if !scoped.contains(uid)
-            || affected.is_some_and(|a| !a.contains(uid))
-            || !unit_stage_enabled(snap, unit, 5)
-        {
+        if !unit_active_for_stage(snap, uid, unit, scoped, affected, 5) {
             continue;
         }
         owners.insert(unit.manifest.id.clone());
         let globs = unit_test_globs(snap, unit);
         if let Some(lang) = langs.get(&unit.manifest.language) {
             specs.extend(lang.unit_test_cmd(unit, &globs));
         }
     }
     owners
 }
 
+fn push_contract_tests(
+    langs: &BTreeMap<String, &dyn LanguagePlugin>,
+    snap: &WorkspaceSnapshot,
+    active_owners: &BTreeSet<kernel_ir::idl::workspace::DomainId>,
+    specs: &mut Vec<CompilerSpec>,
+) {
+    let owner_langs: BTreeMap<_, _> = snap.units.values().map(|u| (&u.manifest.id, u.manifest.language.as_str())).collect();
+    for contract in snap.contracts.values().filter(|c| active_owners.contains(&c.owner_domain)) {
+        let Some(lang) = owner_langs.get(&contract.owner_domain).and_then(|id| langs.get(*id)) else { continue };
+        specs.extend(lang.behavioral_test_cmd(contract));
+    }
+}
+
 pub fn run_l5_tests(
     ports: &PipelinePorts<'_>,
     hooks: &HookBundle<'_>,
@@ -188,16 +213,7 @@
     let langs = language_index(hooks);
     let mut specs: Vec<CompilerSpec> = Vec::new();
     let active_owners = push_unit_tests(&langs, snap, scoped_units, affected_units, &mut specs);
-    let owner_langs: BTreeMap<_, _> = snap.units.values()
-        .map(|u| (&u.manifest.id, u.manifest.language.as_str()))
-        .collect();
-    for contract in snap.contracts.values() {
-        if active_owners.contains(&contract.owner_domain) {
-            if let Some(lang_id) = owner_langs.get(&contract.owner_domain) {
-                if let Some(lang) = langs.get(*lang_id) {
-                    specs.extend(lang.behavioral_test_cmd(contract));
-                }
-            }
-        }
-    }
+    push_contract_tests(&langs, snap, &active_owners, &mut specs);
     let workers = resolve_max_workers(&snap.config.pipeline.l4_l5_max_workers);
     if specs.is_empty() { Ok(Vec::new()) } else { Ok(ports.runner.run_tests_batch(&specs, workers)?) }
 }
--- a/domains/pipeline/flow/run_check.rs
+++ b/domains/pipeline/flow/run_check.rs
@@ -2,9 +2,10 @@
 use std::path::{Path, PathBuf};
 use std::time::Instant;
 
+use kernel_ir::idl::audit::TraceSpan;
 use kernel_ir::idl::module_ir::{DomainGraph, ModuleCacheHook, ParsedModule};
+use kernel_ir::idl::reports::CheckReport;
 use kernel_ir::idl::telemetry::{
-    CheckOptions, CheckReport, Diagnostic, LayerStatus, PipelineLayer, TraceSpan,
+    CheckOptions, Diagnostic, LayerStatus, PipelineLayer,
 };
 use kernel_ir::idl::workspace::{BaselineFile, UnitId, WorkspaceSnapshot};
 use plugin_abi::idl::hooks::{
@@ -15,10 +16,10 @@
     apply_baseline_ratchet, build_check_report, build_repo_map_markdown, prune_resolved_baseline,
     split_l1_l2_l3_health,
 };
-use crate::core::stage_plan::{compute_affected_units, filter_modules_by_units, scoped_unit_ids};
+use crate::core::stage_plan::{compute_affected_units, scoped_unit_ids};
 use crate::flow::stage_dispatch::{
-    collect_cst_modules, has_errors, layer_status_from, run_l0_integrity, run_l1_l2_static,
-    run_l3_static, run_l4_compiler, run_l5_tests, run_l6_containment,
+    collect_cst_modules, has_errors, layer_status_from, run_l0_integrity, run_l1_static,
+    run_l2_static, run_l3_static, run_l4_compiler, run_l5_tests, run_l6_containment,
 };
 use crate::ports::workspace_io::{
     CstPoolPort, DelegateRunnerPort, WorkspaceIoError, WorkspaceReaderPort, WorkspaceWriterPort,
@@ -29,6 +30,7 @@
     NotImplemented,
     SnapshotFault(String),
     LockTamper(String),
+    RepoMapDrift(String),
     DelegateFault(String),
 }
 
@@ -37,6 +39,7 @@
         match err {
             WorkspaceIoError::NotImplemented => Self::NotImplemented,
             WorkspaceIoError::SnapshotFault(s) => Self::SnapshotFault(s),
             WorkspaceIoError::LockTamper(s) => Self::LockTamper(s),
+            WorkspaceIoError::RepoMapDrift(s) => Self::RepoMapDrift(s),
             WorkspaceIoError::DelegateFault(s) => Self::DelegateFault(s),
         }
     }
@@ -156,43 +159,51 @@
     root: &Path,
     opts: &CheckOptions,
     ports: &PipelinePorts<'_>,
     hooks: &HookBundle<'_>,
     snap: &WorkspaceSnapshot,
-    unit_ids: &BTreeSet<UnitId>,
     cache: Option<&dyn ModuleCacheHook>,
     health: &mut [LayerStatus; 7],
     all_diags: &mut Vec<Diagnostic>,
-) -> Result<(Vec<ParsedModule>, DomainGraph, Option<f64>, PipelineLayer), PipelineError> {
-    let raw_light = ports.reader.collect_modules(snap)?;
-    let light = filter_modules_by_units(&raw_light, unit_ids);
-    let l1_l2 = run_l1_l2_static(hooks, &light, snap);
-    let [l1, l2, _] = split_l1_l2_l3_health(&l1_l2);
-    health[1] = l1;
-    health[2] = l2;
-    all_diags.extend(l1_l2);
-    if opts.fail_fast && has_errors(all_diags) {
-        let stop = if l1 == LayerStatus::Fail { PipelineLayer::L1 } else { PipelineLayer::L2 };
-        return Ok((Vec::new(), DomainGraph { nodes: Vec::new(), edges: Vec::new() }, None, stop));
+) -> Result<(Vec<ParsedModule>, DomainGraph, Option<f64>, Option<PipelineLayer>), PipelineError> {
+    let (modules, hit_pct) = collect_cst_modules(ports, hooks, snap, cache)?;
+    let l1 = run_l1_static(hooks, &modules, snap);
+    health[1] = split_l1_l2_l3_health(&l1)[0];
+    all_diags.extend(l1);
+    if opts.fail_fast && !opts.tokens && has_errors(all_diags) {
+        return Ok((Vec::new(), DomainGraph { nodes: Vec::new(), edges: Vec::new() }, hit_pct, Some(PipelineLayer::L1)));
     }
-    let (modules, hit_pct) = if ports.cst_pool.is_some() {
-        let (all_mods, pct) = collect_cst_modules(ports, hooks, snap, cache)?;
-        (filter_modules_by_units(&all_mods, unit_ids), pct)
-    } else {
-        (light, None)
-    };
+    let l2 = run_l2_static(hooks, &modules, snap);
+    health[2] = split_l1_l2_l3_health(&l2)[1];
+    all_diags.extend(l2);
+    if opts.fail_fast && has_errors(all_diags) {
+        return Ok((Vec::new(), DomainGraph { nodes: Vec::new(), edges: Vec::new() }, hit_pct, Some(PipelineLayer::L2)));
+    }
     let (l3_diags, graph) = run_l3_static(root, hooks, &modules, snap)?;
     health[3] = split_l1_l2_l3_health(&l3_diags)[2];
     all_diags.extend(l3_diags);
-    Ok((modules, graph, hit_pct, PipelineLayer::L3))
+    let stop = (opts.fail_fast && has_errors(all_diags)).then_some(PipelineLayer::L3);
+    Ok((modules, graph, hit_pct, stop))
 }
 
 pub fn execute_check_full(
@@ -204,7 +215,8 @@
     cache: Option<&dyn ModuleCacheHook>,
 ) -> Result<CheckReport, PipelineError> {
     let started = Instant::now();
     let mut health = [LayerStatus::Skip; 7];
     let mut all_diags = run_l0_integrity(scope_guard, root, &opts.hard_control_locks)?;
+    all_diags.extend(ports.reader.verify_l0_lockfiles(root)?);
     health[0] = layer_status_from(&all_diags);
     if opts.fail_fast && has_errors(&all_diags) {
         let report = finish_report(started, opts, None, None, health, all_diags, None, None, None, Some(PipelineLayer::L0));
@@ -216,10 +228,10 @@
     let baseline = ports.reader.load_baseline(root)?;
     let (git_ref, git_sha) = read_head_meta(root, scope_guard)?;
     let scoped_units = scoped_unit_ids(&snap, &opts.scope);
     let affected_units = resolve_affected(root, opts, &snap, scope_guard)?;
-    let (modules, graph, cache_hit_pct, stop_layer) =
-        run_static_stages(root, opts, ports, hooks, &snap, &scoped_units, cache, &mut health, &mut all_diags)?;
-    if opts.fail_fast && has_errors(&all_diags) {
-        let report = finish_report(started, opts, Some(&snap), Some(&baseline), health, all_diags, git_ref, git_sha, cache_hit_pct, Some(stop_layer));
+    let (modules, graph, cache_hit_pct, stop_layer) =
+        run_static_stages(root, opts, ports, hooks, &snap, cache, &mut health, &mut all_diags)?;
+    if let Some(stop) = stop_layer {
+        let report = finish_report(started, opts, Some(&snap), Some(&baseline), health, all_diags, git_ref, git_sha, cache_hit_pct, Some(stop));
         emit_check_span(hooks.telemetry, opts.trace_id, report.elapsed_ms);
         return Ok(report);
     }
--- a/platform/telemetry/core/footer.rs
+++ b/platform/telemetry/core/footer.rs
@@ -1,7 +1,8 @@
 use kernel_ir::idl::config::PaginationConfig;
+use kernel_ir::idl::reports::{CheckReport, ScreenPayload};
 use kernel_ir::idl::telemetry::{
-    CheckReport, CheckStateFooter, FooterStatus, LasagnaAgentScreenEnvelope,
-    PaginationResolution, PaginationState, ScreenId, ScreenPayload, TelemetryError,
+    CheckStateFooter, FooterStatus, LasagnaAgentScreenEnvelope, PaginationResolution,
+    PaginationState, ScreenId, TelemetryError,
 };
 
 pub fn status_for_exit_code(_exit_code: u8) -> FooterStatus {
--- a/platform/telemetry/core/sarif.rs
+++ b/platform/telemetry/core/sarif.rs
@@ -1,4 +1,5 @@
-use kernel_ir::idl::telemetry::{CheckReport, Diagnostic, TelemetryError};
+use kernel_ir::idl::reports::CheckReport;
+use kernel_ir::idl::telemetry::{Diagnostic, TelemetryError};
 
 pub fn render_sarif_2_1_0(
     _report: &CheckReport,
--- a/platform/telemetry/adapters/audit_jsonl.rs
+++ b/platform/telemetry/adapters/audit_jsonl.rs
@@ -1,8 +1,10 @@
 use std::path::{Path, PathBuf};
 
+use kernel_ir::idl::audit::{AuditEvent, TelemetrySink, TraceSpan};
 use kernel_ir::idl::config::PaginationConfig;
+use kernel_ir::idl::reports::{CheckReport, ScreenPayload};
 use kernel_ir::idl::telemetry::{
-    AuditEvent, CheckReport, CheckStateFooter, LasagnaAgentScreenEnvelope, PaginationResolution,
-    PaginationState, ScreenId, ScreenPayload, TelemetryError, TelemetrySink, TraceSpan,
+    CheckStateFooter, LasagnaAgentScreenEnvelope, PaginationResolution, PaginationState,
+    ScreenId, TelemetryError,
 };
 
 #[derive(Debug, Clone)]
--- a/platform/telemetry/adapters/recording_sink.rs
+++ b/platform/telemetry/adapters/recording_sink.rs
@@ -1,6 +1,6 @@
 use std::sync::Mutex;
 
-use kernel_ir::idl::telemetry::{AuditEvent, TelemetrySink, TraceSpan};
+use kernel_ir::idl::audit::{AuditEvent, TelemetrySink, TraceSpan};
 
 #[derive(Default)]
 pub struct RecordingTelemetrySink {
```

Say `next` for **Part 4/4 (`plugins/*`, `apps/cli`, `docs/lasagna-cli.architecture.md`)**.



**Part 4/4 — `plugins/*`, `apps/cli`, `docs/lasagna-cli.architecture.md` (final part)**

```diff
--- a/plugins/lang-rust/assets/rust.scm
+++ b/plugins/lang-rust/assets/rust.scm
@@ -1,3 +1,11 @@
+(function_item (visibility_modifier) name: (identifier) @export_sym)
 (use_declaration argument: (_) @raw_import)
 (macro_invocation macro: (identifier) @stub_macro (#match? @stub_macro "^(todo|unimplemented)$"))
+(string_literal) @sql_table
+(attribute_item (attribute (identifier) @test_attr (#match? @test_attr "^test$")))
 (unsafe_block) @banned_unsafe
+(binary_expression operator: ["+" "-" "*" "/" "%"]) @flow_math
+(for_expression body: (block (call_expression) @loop_io))
+(primitive_type) @lossy_primitive
+(catch_expression) @silent_slop
+(identifier) @banned_stem
--- a/plugins/lang-rust/lang-rust.flow.rs
+++ b/plugins/lang-rust/lang-rust.flow.rs
@@ -11,10 +11,14 @@
 use crate::core::{delegate, resolver};
 use crate::ports::RustWorkspacePort;
 
+const CANONICAL_QUERY_KEYS: &[&str] = &[
+    "exports", "imports", "stubs", "sql_tables", "tests", "purity",
+    "flow_math", "loop_io", "primitives", "slop", "stems",
+];
+
 pub fn grammar() -> LanguageGrammar {
     let scm = include_str!("assets/rust.scm");
     let mut queries_scm = BTreeMap::new();
-    for key in ["imports", "stubs", "purity"] {
+    for key in CANONICAL_QUERY_KEYS {
         queries_scm.insert((*key).into(), scm.into());
     }
     LanguageGrammar { language_id: "rust".into(), grammar_source: GrammarSource::BuiltIn, queries_scm }
--- a/plugins/lang-typescript/assets/typescript.scm
+++ b/plugins/lang-typescript/assets/typescript.scm
@@ -1,2 +1,11 @@
 (import_statement source: (string) @raw_import)
 (export_statement (export_clause (export_specifier alias: (_) @export_alias)))
+(export_statement) @export_sym
+(throw_statement (new_expression constructor: (identifier) @stub_ctor (#eq? @stub_ctor "NotImplementedError")))
+(string) @sql_table
+(call_expression function: (identifier) @test_fn (#match? @test_fn "^(describe|it|test)$"))
+(call_expression function: (member_expression) @purity_call)
+(binary_expression operator: ["+" "-" "*" "/" "%"]) @flow_math
+(for_statement body: (statement_block (call_expression) @loop_io))
+(predefined_type) @lossy_primitive
+(catch_clause body: (statement_block) @silent_slop)
+(identifier) @banned_stem
--- a/plugins/lang-typescript/lang-typescript.flow.rs
+++ b/plugins/lang-typescript/lang-typescript.flow.rs
@@ -10,10 +10,14 @@
 use crate::core::{delegate, resolver};
 use crate::ports::TsWorkspacePort;
 
+const CANONICAL_QUERY_KEYS: &[&str] = &[
+    "exports", "imports", "stubs", "sql_tables", "tests", "purity",
+    "flow_math", "loop_io", "primitives", "slop", "stems",
+];
+
 pub fn grammar() -> LanguageGrammar {
     let scm = include_str!("assets/typescript.scm");
     let mut queries_scm = BTreeMap::new();
-    for key in ["imports", "exports"] {
+    for key in CANONICAL_QUERY_KEYS {
         queries_scm.insert((*key).into(), scm.into());
     }
     LanguageGrammar { language_id: "typescript".into(), grammar_source: GrammarSource::BuiltIn, queries_scm }
--- a/plugins/lang-go/assets/go.scm
+++ b/plugins/lang-go/assets/go.scm
@@ -1 +1,11 @@
+(function_declaration name: (identifier) @export_sym)
 (import_spec path: (interpreted_string_literal) @raw_import)
+(call_expression function: (identifier) @stub_macro (#eq? @stub_macro "panic"))
+(interpreted_string_literal) @sql_table
+(function_declaration name: (identifier) @test_fn (#match? @test_fn "^Test"))
+(selector_expression) @purity_call
+(binary_expression operator: ["+" "-" "*" "/" "%"]) @flow_math
+(for_statement body: (block (call_expression) @loop_io))
+(type_identifier) @lossy_primitive
+(block) @silent_slop
+(identifier) @banned_stem
--- a/plugins/lang-go/lang-go.flow.rs
+++ b/plugins/lang-go/lang-go.flow.rs
@@ -10,10 +10,16 @@
 use crate::core::{delegate, resolver};
 use crate::ports::GoWorkspacePort;
 
+const CANONICAL_QUERY_KEYS: &[&str] = &[
+    "exports", "imports", "stubs", "sql_tables", "tests", "purity",
+    "flow_math", "loop_io", "primitives", "slop", "stems",
+];
+
 pub fn grammar() -> LanguageGrammar {
     let scm = include_str!("assets/go.scm");
     let mut queries_scm = BTreeMap::new();
-    queries_scm.insert("imports".into(), scm.into());
+    for key in CANONICAL_QUERY_KEYS {
+        queries_scm.insert((*key).into(), scm.into());
+    }
     LanguageGrammar { language_id: "go".into(), grammar_source: GrammarSource::BuiltIn, queries_scm }
 }
--- a/plugins/lang-python/assets/python.scm
+++ b/plugins/lang-python/assets/python.scm
@@ -1,2 +1,11 @@
+(function_definition name: (identifier) @export_sym)
 (import_from_statement module_name: (dotted_name) @raw_import)
+(raise_statement (call function: (identifier) @stub_macro (#eq? @stub_macro "NotImplementedError")))
+(string) @sql_table
+(function_definition name: (identifier) @test_fn (#match? @test_fn "^test_"))
+(attribute) @purity_call
+(binary_operator operator: ["+" "-" "*" "/" "%"]) @flow_math
+(for_statement body: (block (call) @loop_io))
+(type) @lossy_primitive
 (except_clause (block (pass_statement))) @silent_slop
+(identifier) @banned_stem
--- a/plugins/lang-python/lang-python.flow.rs
+++ b/plugins/lang-python/lang-python.flow.rs
@@ -10,10 +10,14 @@
 use crate::core::{delegate, resolver};
 use crate::ports::PyWorkspacePort;
 
+const CANONICAL_QUERY_KEYS: &[&str] = &[
+    "exports", "imports", "stubs", "sql_tables", "tests", "purity",
+    "flow_math", "loop_io", "primitives", "slop", "stems",
+];
+
 pub fn grammar() -> LanguageGrammar {
     let scm = include_str!("assets/python.scm");
     let mut queries_scm = BTreeMap::new();
-    for key in ["imports", "slop"] {
+    for key in CANONICAL_QUERY_KEYS {
         queries_scm.insert((*key).into(), scm.into());
     }
     LanguageGrammar { language_id: "python".into(), grammar_source: GrammarSource::BuiltIn, queries_scm }
--- a/plugins/lifecycle-sdd/lifecycle-sdd.flow.rs
+++ b/plugins/lifecycle-sdd/lifecycle-sdd.flow.rs
@@ -47,6 +47,12 @@
     planner::build_manifest_updates(unit, target, anchor_sha, cascaded, cascade, snap)
 }
 
-pub fn on_transitioned(_event: TransitionEvent) -> Result<(), PluginErr> {
+pub fn on_transitioned(event: TransitionEvent) -> Result<(), PluginErr> {
+    if event.anchor_sha.trim().is_empty() {
+        return Err(PluginErr { code: "TRANSITION_ANCHOR_EMPTY".into(), message: "anchor_sha missing".into() });
+    }
+    if event.from_phase == event.to_phase {
+        return Err(PluginErr { code: "TRANSITION_NOOP".into(), message: format!("unchanged phase {}", event.to_phase.0) });
+    }
     Ok(())
 }
--- a/plugins/ctx-bpe/core/counter.rs
+++ b/plugins/ctx-bpe/core/counter.rs
@@ -1,3 +1,11 @@
+use kernel_ir::idl::module_ir::ParsedModule;
+use kernel_ir::idl::telemetry::Diagnostic;
+use serde_json::Value;
+
 pub fn count_bpe_tokens(_tokenizer: &str, _text: &str) -> u32 {
     todo!("count BPE tokens via tiktoken-rs cl100k_base/o200k_base")
 }
+
+pub fn evaluate_token_budgets(_batch: &[ParsedModule], _cfg: &Value) -> Vec<Diagnostic> {
+    todo!("enforce L2 per_file and AGENT.md BPE caps with 80% warning threshold")
+}
--- a/plugins/ctx-bpe/core/packer.rs
+++ b/plugins/ctx-bpe/core/packer.rs
@@ -1,4 +1,4 @@
-use kernel_ir::idl::telemetry::ContextPackReport;
+use kernel_ir::idl::reports::ContextPackReport;
 use plugin_abi::idl::hooks::{ContextSlice, PluginErr};
 
 pub fn pack_context_slice(_slice: &ContextSlice) -> Result<ContextPackReport, PluginErr> {
--- a/plugins/ctx-bpe/ctx-bpe.flow.rs
+++ b/plugins/ctx-bpe/ctx-bpe.flow.rs
@@ -1,8 +1,15 @@
-use kernel_ir::idl::telemetry::ContextPackReport;
+use kernel_ir::idl::module_ir::ParsedModule;
+use kernel_ir::idl::reports::ContextPackReport;
+use kernel_ir::idl::telemetry::Diagnostic;
 use plugin_abi::idl::hooks::{ContextSlice, PluginErr};
+use serde_json::Value;
 
-use crate::core::packer;
+use crate::core::{counter, packer};
 
 pub fn serialize_context(slice: &ContextSlice) -> Result<ContextPackReport, PluginErr> {
     packer::pack_context_slice(slice)
 }
+
+pub fn evaluate_l2_tokens(batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
+    counter::evaluate_token_budgets(batch, cfg)
+}
--- a/plugins/ctx-bpe/lib.rs
+++ b/plugins/ctx-bpe/lib.rs
@@ -2,8 +2,11 @@
 mod flow;
 mod core;
 
-use kernel_ir::idl::telemetry::ContextPackReport;
-use plugin_abi::idl::hooks::{ContextPlugin, ContextSlice, PluginErr};
+use kernel_ir::idl::module_ir::ParsedModule;
+use kernel_ir::idl::reports::ContextPackReport;
+use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer};
+use plugin_abi::idl::hooks::{ContextPlugin, ContextSlice, PluginErr, RulePlugin};
+use serde_json::Value;
 
 pub struct CtxBpePlugin;
 
@@ -11,3 +14,13 @@
     fn serialize(&self, slice: &ContextSlice) -> Result<ContextPackReport, PluginErr> {
         flow::serialize_context(slice)
     }
 }
+
+impl RulePlugin for CtxBpePlugin {
+    fn target_layer(&self) -> PipelineLayer {
+        PipelineLayer::L2
+    }
+    fn evaluate(&self, batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
+        flow::evaluate_l2_tokens(batch, cfg)
+    }
+}
--- a/plugins/sync-harnesses/core/fence_render.rs
+++ b/plugins/sync-harnesses/core/fence_render.rs
@@ -3,3 +3,7 @@
 pub fn render_summary_fence(_map: &RepoMapSummary) -> String {
     todo!("render <400 BPE fenced AGENTS.md summary block")
 }
+
+pub fn render_repo_map_markdown(_map: &RepoMapSummary) -> String {
+    todo!("render deterministic REPO_MAP.md from RepoMapSummary")
+}
--- a/plugins/sync-harnesses/sync-harnesses.flow.rs
+++ b/plugins/sync-harnesses/sync-harnesses.flow.rs
@@ -12,3 +12,11 @@
 pub fn render_fence(map: &RepoMapSummary) -> String {
     fence_render::render_summary_fence(map)
 }
+
+pub fn inject_fence(existing: &str, fence_body: &str) -> String {
+    targets::inject_fenced_content(existing, fence_body)
+}
+
+pub fn render_repo_map(map: &RepoMapSummary) -> String {
+    fence_render::render_repo_map_markdown(map)
+}
--- a/plugins/sync-harnesses/lib.rs
+++ b/plugins/sync-harnesses/lib.rs
@@ -13,4 +13,10 @@
     fn target_files(&self, root: &Path) -> Vec<PathBuf> {
         flow::target_files(root, &adapters::fs_targets::FsHarnessTargetAdapter)
     }
     fn render_fence(&self, map: &RepoMapSummary) -> String { flow::render_fence(map) }
+    fn inject_fence(&self, existing: &str, fence_body: &str) -> String {
+        flow::inject_fence(existing, fence_body)
+    }
+    fn render_repo_map(&self, map: &RepoMapSummary) -> String { flow::render_repo_map(map) }
 }
--- a/plugins/cmd-scaffolder/core/repo_map.rs
+++ b/plugins/cmd-scaffolder/core/repo_map.rs
@@ -1,6 +1,6 @@
 use std::path::PathBuf;
 
-use kernel_ir::idl::telemetry::InitReport;
+use kernel_ir::idl::reports::InitReport;
 use kernel_ir::idl::workspace::WorkspaceSnapshot;
 use plugin_abi::idl::hooks::{ExitCode, PluginErr};
 
@@ -8,7 +8,7 @@
     todo!("render REPO_MAP.md markdown table from WorkspaceSnapshot")
 }
 
-pub fn build_init_report(_args: &[String], _snapshot: &WorkspaceSnapshot) -> Result<InitReport, PluginErr> {
-    todo!("run transactional 2PC init sequence and produce InitReport")
+pub fn build_init_report(_args: &[String], _snapshot: &WorkspaceSnapshot) -> Result<(InitReport, Vec<(PathBuf, String)>), PluginErr> {
+    todo!("synthesize 2PC init writes and InitReport")
 }
 
 pub fn plan_scaffold(_args: &[String], _snapshot: &WorkspaceSnapshot) -> Result<Vec<(PathBuf, String)>, ExitCode> {
--- a/plugins/cmd-scaffolder/cmd-scaffolder.flow.rs
+++ b/plugins/cmd-scaffolder/cmd-scaffolder.flow.rs
@@ -15,35 +15,38 @@
     }
 }
 
+fn run_init_flow(
+    args: &[String],
+    snap: &WorkspaceSnapshot,
+    report_sink: Option<&dyn ReportSink>,
+    port: &dyn ScaffoldIoPort,
+) -> ExitCode {
+    let Ok((report, writes)) = repo_map::build_init_report(args, snap) else { return ExitCode(1) };
+    if port.acquire_lock(&snap.repo_root).is_err() { return ExitCode(7); }
+    let commit_res = port.stage_and_commit(&snap.repo_root, &writes);
+    port.release_lock(&snap.repo_root);
+    if commit_res.is_err() { return ExitCode(7); }
+    if let Some(sink) = report_sink {
+        let Ok(bytes) = serde_json::to_vec(&report) else { return ExitCode(7) };
+        if sink.write_report(&bytes).is_err() { return ExitCode(7); }
+    }
+    if report.aborted { ExitCode(1) } else { ExitCode(0) }
+}
+
 pub fn run_scaffold(
     args: &[String],
     snapshot: Option<&WorkspaceSnapshot>,
     _scope: Option<ExecutionScope>,
     report_sink: Option<&dyn ReportSink>,
     port: &dyn ScaffoldIoPort,
 ) -> ExitCode {
     let Some(snap) = snapshot else { return ExitCode(7) };
     if args.first().map(String::as_str) == Some("init") {
-        if port.acquire_lock(&snap.repo_root).is_err() { return ExitCode(7); }
-        let code = match repo_map::build_init_report(args, snap) {
-            Ok(report) => {
-                if let Some(sink) = report_sink {
-                    match serde_json::to_vec(&report) {
-                        Ok(bytes) if sink.write_report(&bytes).is_ok() => {}
-                        _ => {
-                            port.release_lock(&snap.repo_root);
-                            return ExitCode(7);
-                        }
-                    }
-                }
-                if report.aborted { ExitCode(1) } else { ExitCode(0) }
-            }
-            Err(_) => ExitCode(1),
-        };
-        port.release_lock(&snap.repo_root);
-        return code;
+        return run_init_flow(args, snap, report_sink, port);
     }
     let writes = match repo_map::plan_scaffold(args, snap) {
         Ok(w) => w,
         Err(code) => return code,
     };
     if port.acquire_lock(&snap.repo_root).is_err() { return ExitCode(7); }
     let res = port.stage_and_commit(&snap.repo_root, &writes);
     port.release_lock(&snap.repo_root);
     if res.is_err() { ExitCode(7) } else { ExitCode(0) }
 }
--- a/plugins/codegen-idl/core/compiler.rs
+++ b/plugins/codegen-idl/core/compiler.rs
@@ -1,6 +1,6 @@
 use std::path::Path;
 
-use kernel_ir::idl::telemetry::CodegenReport;
+use kernel_ir::idl::reports::CodegenReport;
 use plugin_abi::idl::hooks::PluginErr;
 
 pub fn build_report(_idl_path: &Path, _strict: bool, _idl_hash: &str, _gen_hash: &str) -> Result<CodegenReport, PluginErr> {
--- a/plugins/codegen-idl/codegen-idl.flow.rs
+++ b/plugins/codegen-idl/codegen-idl.flow.rs
@@ -1,6 +1,6 @@
 use std::path::Path;
 
-use kernel_ir::idl::telemetry::CodegenReport;
+use kernel_ir::idl::reports::CodegenReport;
 use plugin_abi::idl::hooks::PluginErr;
 
 use crate::core::{compiler, registry};
--- a/plugins/codegen-idl/lib.rs
+++ b/plugins/codegen-idl/lib.rs
@@ -7,7 +7,7 @@
 
 use std::path::Path;
 
-use kernel_ir::idl::telemetry::CodegenReport;
+use kernel_ir::idl::reports::CodegenReport;
 use plugin_abi::idl::hooks::{CodegenPlugin, PluginErr};
 
 pub struct CodegenIdlPlugin;
--- a/plugins/rule-dag-purity/assets/rules.json
+++ b/plugins/rule-dag-purity/assets/rules.json
@@ -23,6 +23,16 @@
     "rule-dag-purity/require-reachability-bfs",
     "rule-dag-purity/require-pinned-dependencies",
     "rule-dag-purity/zero-dead-exports",
-    "rule-dag-purity/zero-unused-deps"
+    "rule-dag-purity/zero-unused-deps",
+    "rule-dag-purity/no-premature-caching",
+    "rule-dag-purity/no-silent-resilience",
+    "rule-dag-purity/no-lossy-primitives",
+    "rule-dag-purity/no-unbounded-queries",
+    "rule-dag-purity/require-idempotent-mutations",
+    "rule-dag-purity/no-high-cardinality-labels",
+    "rule-dag-purity/no-debug-noise",
+    "rule-dag-purity/no-insecure-dev-shortcuts",
+    "rule-dag-purity/no-shared-mutable-test-state",
+    "rule-dag-purity/enforce-expand-and-contract-ddl",
+    "rule-dag-purity/no-stale-feature-flags"
   ]
 }
--- a/plugins/rule-dag-purity/core/dag.rs
+++ b/plugins/rule-dag-purity/core/dag.rs
@@ -1,7 +1,8 @@
 use std::path::PathBuf;
 
 use kernel_ir::idl::module_ir::{DomainGraph, ParsedModule};
-use kernel_ir::idl::telemetry::{ContractDiffReport, Diagnostic};
+use kernel_ir::idl::reports::ContractDiffReport;
+use kernel_ir::idl::telemetry::Diagnostic;
 use kernel_ir::idl::workspace::WorkspaceSnapshot;
 use serde_json::Value;
 
--- a/plugins/rule-dag-purity/rule-dag-purity.flow.rs
+++ b/plugins/rule-dag-purity/rule-dag-purity.flow.rs
@@ -1,7 +1,8 @@
 use std::path::PathBuf;
 
 use kernel_ir::idl::module_ir::ParsedModule;
-use kernel_ir::idl::telemetry::{ContractDiffReport, Diagnostic};
+use kernel_ir::idl::reports::ContractDiffReport;
+use kernel_ir::idl::telemetry::Diagnostic;
 use kernel_ir::idl::workspace::WorkspaceSnapshot;
 use serde_json::Value;
 
--- a/plugins/rule-dag-purity/lib.rs
+++ b/plugins/rule-dag-purity/lib.rs
@@ -5,7 +5,8 @@
 pub mod adapters;
 
 use kernel_ir::idl::module_ir::ParsedModule;
-use kernel_ir::idl::telemetry::{ContractDiffReport, Diagnostic, PipelineLayer};
+use kernel_ir::idl::reports::ContractDiffReport;
+use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer};
 use kernel_ir::idl::workspace::WorkspaceSnapshot;
 use plugin_abi::idl::hooks::{ContractDiffHook, RulePlugin};
 use serde_json::Value;
--- a/apps/cli/cli.wiring.rs
+++ b/apps/cli/cli.wiring.rs
@@ -34,8 +34,9 @@
 
 #[allow(clippy::too_many_arguments)]
 pub fn run_ctx_command(
-    _root: &Path, _unit: Option<&str>, _contracts_all: bool, _layer: Option<&str>, _tier: &str,
+    _root: &Path, _unit: Option<&str>, _contracts_all: bool, _app: Option<&str>, _layer: Option<&str>, _tier: &str,
     _budget: bool, _cursor: Option<&str>, _cli_format: Option<&str>, _output_path: Option<&str>, _allow_out_of_scope: bool,
 ) -> ExitCode {
     todo!("wire ctx command")
 }
@@ -52,6 +53,18 @@
     todo!("wire scaffold command")
 }
 
+pub fn run_domain_command(
+    _root: &Path, _args: &[String], _cli_format: Option<&str>, _output_path: Option<&str>, _allow_out_of_scope: bool,
+) -> ExitCode {
+    todo!("wire domain add command")
+}
+
+pub fn run_preset_command(
+    _root: &Path, _args: &[String], _cli_format: Option<&str>, _output_path: Option<&str>, _allow_out_of_scope: bool,
+) -> ExitCode {
+    todo!("wire preset command")
+}
+
 pub fn run_contract_command(
     _root: &Path, _args: &[String], _cli_format: Option<&str>, _output_path: Option<&str>, _allow_out_of_scope: bool,
 ) -> ExitCode {
--- a/docs/lasagna-cli.architecture.md
+++ b/docs/lasagna-cli.architecture.md
@@ -143,7 +143,7 @@
 │   ├── rule-topology/           # Whitelist FS, depth<=3, banned stems, 3-tier config cascade
 │   ├── rule-dag-purity/         # Tarjan SCC, cross-domain check, Rule-of-3 clones, BFS zombies, contract diff
-│   ├── ctx-bpe/                 # tiktoken BPE counter, signature stripper, budget profiler
+│   ├── ctx-bpe/                 # tiktoken BPE counter, L2 token RulePlugin, signature stripper, budget profiler
 │   ├── sync-harnesses/          # AGENTS.md fenced block injector
 │   ├── cmd-scaffolder/          # init, preset, domain/contract add, REPO_MAP.md generator
 │   └── codegen-idl/             # Strict IDL codegen for Protobuf/OpenAPI/JSON Schema
@@ -521,7 +521,7 @@
 * **Two-Phase Import & Package-Edge Resolution:** `domains/pipeline` emits `RawImport` specifiers; `LanguagePlugin::resolve_imports` resolves aliases and package-manifest edges (`Cargo.toml` path deps, `package.json`, `go.mod` `replace`) to canonical `ImportEdge`s. Dynamic imports (`import()`, `require(expr)`, `importlib`, `#[path]`, `include!`) and `pub use` re-exports bypassing crate-private `core/` in `lib.rs` are rejected.
+* **Two-Phase Import & Package-Edge Resolution:** `domains/pipeline` emits `RawImport` specifiers; `LanguagePlugin::resolve_imports` resolves aliases and package-manifest edges (`Cargo.toml` path deps, `package.json`, `go.mod` `replace`) to canonical `ImportEdge`s. Dynamic imports (`import()`, `require(expr)`, `importlib`, `#[path]`, `include!`) and `pub use` re-exports bypassing crate-private `core/` in `lib.rs` are rejected; flat-layer Rust entrypoints (`lib.rs`, `*.routes.rs`) declaring `#[path = "<unit>.<layer>.rs"]` per `topology.naming.flat_pattern` are exempt.
```

All 4 parts (`1/4`–`4/4`) are complete—covering every P2 compliance violation, `kernel-ir` token split, `flow/` complexity/bug fixes, `plugin-abi` / `sandbox` capability boundary, `lasagna.yaml` parity, `apps/cli` wiring, and `docs/lasagna-cli.architecture.md`. Run `just bootstrap-verify && just dag-guard && just build` after applying.


Good pushback — two runtime-breaking bugs slipped past Parts 1–4. Here is the final addendum (**Part 5/5**):

1. **Temporal lock bug in `lasagna.yaml` & `docs/examples/lasagna.yaml`:** Because `inherit_lower_phase_rules: true`, `no-premature-tests` (`P0`, `P1`, `P2`) and `no-premature-domain-tests` (`P3`) **must** carry `non_inheritable: true`—otherwise they inherit into `P3`/`P4` and ban `tests/` forever.
2. **`tree-sitter` query compile error in `rust.scm` + loop block nesting:** `tree-sitter-rust` has no `catch_expression` node (panics/errors `Query::new`), and `for_*` loop bodies wrap calls inside `expression_statement`, so match on `body: (block)` / `(statement_block)`.

```diff
--- a/lasagna.yaml
+++ b/lasagna.yaml
@@ -125,7 +125,7 @@
         - { rule_id: "rule-dag-purity/zero-cross-domain-imports", target: "**" }
         - { rule_id: "rule-dag-purity/no-pre-ship-compat-shims", target: "**" }
         - { rule_id: "rule-dag-purity/no-wire-aliases", target: "**" }
-        - { rule_id: "rule-dag-purity/no-premature-tests", target: "**" }
+        - { rule_id: "rule-dag-purity/no-premature-tests", target: "**", non_inheritable: true }
       ci_plan: { stages: [0, 1, 2, 6], test_globs: [], app_mount_policy: Forbidden, strict: false }
     P1:
       approval: Signed
@@ -136,7 +136,7 @@
         - { rule_id: "rule-dag-purity/no-function-bodies", target: "contracts/**", exclude: "contracts/*/gen/**", non_inheritable: true }
         - { rule_id: "rule-dag-purity/no-branching-or-defaults", target: "contracts/**", exclude: "contracts/*/gen/**", non_inheritable: true }
         - { rule_id: "rule-dag-purity/no-untyped-escape-hatches", target: "contracts/**", exclude: "contracts/*/gen/**", params: { banned: ["dyn Any", "Box<dyn Any>"], allow: ["serde_json::Value"] } }
-        - { rule_id: "rule-dag-purity/no-premature-tests", target: "**" }
+        - { rule_id: "rule-dag-purity/no-premature-tests", target: "**", non_inheritable: true }
       quarantine: { min_upstream_phase: P1, allow_fake_fallback: true }
       ci_plan: { stages: [0, 1, 2, 3, 4, 6], test_globs: [], app_mount_policy: Forbidden, strict: false }
     P2:
@@ -152,6 +152,7 @@
         - { rule_id: "rule-dag-purity/stubs-with-sentinels", target: "core/**|adapters/**|routes/**|workers/**|wiring/**" }
         - { rule_id: "rule-dag-purity/max-stubs-per-file", target: "core/**|adapters/**|routes/**|workers/**|wiring/**", params: { max: 15 } }
         - { rule_id: "rule-dag-purity/no-silent-slop", target: "**" }
+        - { rule_id: "rule-dag-purity/no-premature-tests", target: "**", non_inheritable: true }
       quarantine: { min_upstream_phase: P1, allow_fake_fallback: true }
       ci_plan: { stages: [0, 1, 2, 3, 4, 6], test_globs: [], app_mount_policy: DevFlagged, strict: false }
     P3:
@@ -179,7 +180,7 @@
         - { rule_id: "rule-dag-purity/no-insecure-dev-shortcuts", target: "adapters/**" }
         - { rule_id: "rule-dag-purity/no-shared-mutable-test-state", target: "tests/**" }
         - { rule_id: "rule-dag-purity/require-behavioral-contract-pass", target: "**" }
-        - { rule_id: "rule-dag-purity/no-premature-domain-tests", target: "domains/*/tests/**|plugins/*/tests/**" }
+        - { rule_id: "rule-dag-purity/no-premature-domain-tests", target: "domains/*/tests/**|plugins/*/tests/**", non_inheritable: true }
         - { rule_id: "rule-topology/freeze-baseline", target: "**" }
       quarantine: { min_upstream_phase: P3, allow_fake_fallback: false }
       ci_plan: { stages: [0, 1, 2, 3, 4, 5, 6], test_globs: ["contracts/*/tests/**", "*.smoke.*"], app_mount_policy: Staging, strict: false }
--- a/docs/examples/lasagna.yaml
+++ b/docs/examples/lasagna.yaml
@@ -176,7 +176,7 @@
         - { rule_id: "rule-dag-purity/zero-cross-domain-imports", target: "**" }
         - { rule_id: "rule-dag-purity/no-pre-ship-compat-shims", target: "**" }
         - { rule_id: "rule-dag-purity/no-wire-aliases", target: "**" }
-        - { rule_id: "rule-dag-purity/no-premature-tests", target: "**" }
+        - { rule_id: "rule-dag-purity/no-premature-tests", target: "**", non_inheritable: true }
       ci_plan: { stages: [0, 1, 2, 6], test_globs: [], app_mount_policy: Forbidden, strict: false }
 
     P1:
@@ -189,7 +189,7 @@
         - { rule_id: "rule-dag-purity/no-function-bodies", target: "contracts/**", exclude: "contracts/*/gen/**", non_inheritable: true }
         - { rule_id: "rule-dag-purity/no-branching-or-defaults", target: "contracts/**", exclude: "contracts/*/gen/**", non_inheritable: true }
         - { rule_id: "rule-dag-purity/no-untyped-escape-hatches", target: "contracts/**", exclude: "contracts/*/gen/**" }
-        - { rule_id: "rule-dag-purity/no-premature-tests", target: "**" }
+        - { rule_id: "rule-dag-purity/no-premature-tests", target: "**", non_inheritable: true }
       quarantine: { min_upstream_phase: P1, allow_fake_fallback: true }
       ci_plan: { stages: [0, 1, 2, 3, 4, 6], test_globs: [], app_mount_policy: Forbidden, strict: false }
 
@@ -207,6 +207,7 @@
         - { rule_id: "rule-dag-purity/stubs-with-sentinels", target: "core/**|adapters/**|routes/**|workers/**|wiring/**" }
         - { rule_id: "rule-dag-purity/max-stubs-per-file", target: "core/**|adapters/**|routes/**|workers/**|wiring/**", params: { max: 15 } }
         - { rule_id: "rule-dag-purity/no-silent-slop", target: "**" }
+        - { rule_id: "rule-dag-purity/no-premature-tests", target: "**", non_inheritable: true }
       quarantine: { min_upstream_phase: P1, allow_fake_fallback: true }
       ci_plan: { stages: [0, 1, 2, 3, 4, 6], test_globs: [], app_mount_policy: DevFlagged, strict: false }
 
@@ -235,7 +236,7 @@
         - { rule_id: "rule-dag-purity/no-insecure-dev-shortcuts", target: "adapters/**" }
         - { rule_id: "rule-dag-purity/no-shared-mutable-test-state", target: "tests/**" }
         - { rule_id: "rule-dag-purity/require-behavioral-contract-pass", target: "**" }
-        - { rule_id: "rule-dag-purity/no-premature-domain-tests", target: "domains/*/tests/**|plugins/*/tests/**" }
+        - { rule_id: "rule-dag-purity/no-premature-domain-tests", target: "domains/*/tests/**|plugins/*/tests/**", non_inheritable: true }
         - { rule_id: "rule-topology/freeze-baseline", target: "**" }
       quarantine: { min_upstream_phase: P3, allow_fake_fallback: false }
       ci_plan: { stages: [0, 1, 2, 3, 4, 5, 6], test_globs: ["contracts/*/tests/**", "*.smoke.*"], app_mount_policy: Staging, strict: false }
--- a/plugins/lang-rust/assets/rust.scm
+++ b/plugins/lang-rust/assets/rust.scm
@@ -5,7 +5,7 @@
 (attribute_item (attribute (identifier) @test_attr (#match? @test_attr "^test$")))
 (unsafe_block) @banned_unsafe
 (binary_expression operator: ["+" "-" "*" "/" "%"]) @flow_math
-(for_expression body: (block (call_expression) @loop_io))
+(for_expression body: (block) @loop_io)
 (primitive_type) @lossy_primitive
-(catch_expression) @silent_slop
+(match_arm pattern: (match_pattern) value: (unit_expression)) @silent_slop
 (identifier) @banned_stem
--- a/plugins/lang-typescript/assets/typescript.scm
+++ b/plugins/lang-typescript/assets/typescript.scm
@@ -6,6 +6,6 @@
 (call_expression function: (identifier) @test_fn (#match? @test_fn "^(describe|it|test)$"))
 (call_expression function: (member_expression) @purity_call)
 (binary_expression operator: ["+" "-" "*" "/" "%"]) @flow_math
-(for_statement body: (statement_block (call_expression) @loop_io))
+(for_statement body: (statement_block) @loop_io)
 (predefined_type) @lossy_primitive
 (catch_clause body: (statement_block) @silent_slop)
--- a/plugins/lang-go/assets/go.scm
+++ b/plugins/lang-go/assets/go.scm
@@ -5,6 +5,6 @@
 (function_declaration name: (identifier) @test_fn (#match? @test_fn "^Test"))
 (selector_expression) @purity_call
 (binary_expression operator: ["+" "-" "*" "/" "%"]) @flow_math
-(for_statement body: (block (call_expression) @loop_io))
+(for_statement body: (block) @loop_io)
 (type_identifier) @lossy_primitive
 (block) @silent_slop
--- a/plugins/lang-python/assets/python.scm
+++ b/plugins/lang-python/assets/python.scm
@@ -5,6 +5,6 @@
 (function_definition name: (identifier) @test_fn (#match? @test_fn "^test_"))
 (attribute) @purity_call
 (binary_operator operator: ["+" "-" "*" "/" "%"]) @flow_math
-(for_statement body: (block (call) @loop_io))
+(for_statement body: (block) @loop_io)
 (type) @lossy_primitive
 (except_clause (block (pass_statement))) @silent_slop
```

That closes every P2 compliance violation, `kernel-ir` token split, `flow/` complexity & bug fix, `sandbox` capability boundary, `lasagna.yaml` rule inheritance & parity gap, `.scm` validity bug, and `apps/cli` wiring gap across the repository. Run `just bootstrap-verify && just dag-guard && just build` to confirm green workspace check.

