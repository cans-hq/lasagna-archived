use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PhaseId(pub String);

impl PhaseId {
    /// Strict rank parse (`P0..P9` → `Some(0..9)`); anything else is `None`.
    /// Canonical single source (§4 dedup) — callers decide their own fallback.
    pub fn rank(&self) -> Option<u8> {
        let digits = self.0.strip_prefix('P')?;
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        digits.parse::<u8>().ok()
    }

    /// Lenient rank (`unwrap_or(0)`) for ordering fallbacks on unknown ids.
    pub fn rank_or_zero(&self) -> u8 {
        self.rank().unwrap_or(0)
    }
}

/// Strict rank parse for bare phase strings (`"P3"` → `Some(3)`); anything
/// else is `None`. Canonical single source (§4 dedup) for callers holding a
/// `&str` instead of a `PhaseId`.
pub fn phase_rank_of(phase: &str) -> Option<u8> {
    let digits = phase.strip_prefix('P')?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse::<u8>().ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ApprovalEscalationTrigger {
    ContractsChanged,
    SchemaChanged,
    PublicApiChanged,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuarantineSpec {
    #[serde(default)]
    pub min_upstream_phase: Option<PhaseId>,
    pub allow_fake_fallback: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum MountPolicy {
    Forbidden,
    DevFlagged,
    Staging,
    Production,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LifecycleSchema {
    pub plugin_id: String,
    pub initial_phase: PhaseId,
    pub phases: Vec<PhaseSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhaseSpec {
    pub id: PhaseId,
    pub rank: u32,
    pub allowed_next: Vec<PhaseId>,
    pub approval: ApprovalPolicy,
    pub escalate_signed_if: Vec<ApprovalEscalationTrigger>,
    pub write_rules: Vec<WriteRule>,
    pub rules: Vec<ConfiguredRule>,
    pub lexical_bans: Vec<(LayerGlob, Vec<String>)>,
    pub quarantine: QuarantineSpec,
    pub ci_plan: CiPhasePlan,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfiguredRule {
    pub rule_id: RuleId,
    pub target: String,
    #[serde(default)]
    pub exclude: Option<String>,
    #[serde(default)]
    pub non_inheritable: bool,
    #[serde(default)]
    pub params: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RuleId(pub String);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CiPhasePlan {
    pub stages: Vec<u8>,
    pub test_globs: Vec<String>,
    pub app_mount_policy: MountPolicy,
    pub strict: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ApprovalPolicy {
    Auto,
    Signed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum WriteAccess {
    Writable,
    AdditiveContractOnly,
    Locked,
    Forbidden,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WriteRule {
    pub target: String,
    pub access: WriteAccess,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct LayerGlob(pub String);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapabilitySpec {
    pub fs_read: Vec<String>,
    pub fs_write: Vec<String>,
    pub exec: Vec<String>,
    pub net: bool,
}
