use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::lifecycle::PhaseId;
use super::workspace::DomainId;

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
