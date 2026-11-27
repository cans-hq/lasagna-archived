use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PhaseId(pub String);

impl PhaseId {
    /// Rank of this phase inside a `LifecycleSchema`: the schema is the
    /// only rank authority — phase ids carry no ordering by spelling.
    pub fn rank_in(&self, schema: &LifecycleSchema) -> Option<u32> {
        schema.rank_of(self)
    }
}

/// Rank of a phase id inside a serialized `LifecycleSchema` value
/// (`cfg.lifecycle_schema.phases`: `[{id, rank, ...}]`, as produced by
/// `global_rule_config`). Rule plugins that only see the JSON config
/// look the rank up here instead of parsing the phase id.
pub fn schema_phase_rank(cfg: &serde_json::Value, id: &str) -> Option<u8> {
    let phases = cfg
        .get("lifecycle_schema")
        .and_then(|s| s.get("phases"))
        .or_else(|| {
            cfg.get("snapshot")
                .and_then(|s| s.get("lifecycle_schema"))
                .and_then(|s| s.get("phases"))
        })?;
    phases.as_array()?.iter().find_map(|phase| {
        if phase.get("id").and_then(serde_json::Value::as_str) == Some(id) {
            phase
                .get("rank")
                .and_then(serde_json::Value::as_u64)
                .map(|rank| rank as u8)
        } else {
            None
        }
    })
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

impl Default for LifecycleSchema {
    fn default() -> Self {
        Self {
            plugin_id: String::new(),
            initial_phase: PhaseId(String::new()),
            phases: Vec::new(),
        }
    }
}

impl LifecycleSchema {
    /// Rank of a phase by id, from this schema's own `PhaseSpec` list.
    /// `None` when the phase is not in the schema.
    pub fn rank_of(&self, id: &PhaseId) -> Option<u32> {
        self.phases.iter().find(|spec| &spec.id == id).map(|spec| spec.rank)
    }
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

