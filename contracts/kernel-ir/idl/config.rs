use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::lifecycle::{
    ApprovalEscalationTrigger, ApprovalPolicy, CiPhasePlan, ConfiguredRule, LayerGlob, PhaseId,
    QuarantineSpec, WriteRule,
};
use super::telemetry::Severity;
use super::workspace::{ContractTopologyMode, LayerKind, LayoutOverride, UnitKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkspaceMode {
    Greenfield,
    Brownfield,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceModeConfig {
    pub mode: WorkspaceMode,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolvedGlobalConfig {
    pub schema_version: u32,
    #[serde(default)]
    pub workspace: Option<WorkspaceModeConfig>,
    pub topology: TopologyConfig,
    pub contracts: ContractsGlobalConfig,
    pub namespaces: NamespacesConfig,
    pub reachability: ReachabilityConfig,
    pub token_budget: TokenBudgetConfig,
    pub lifecycle: LifecycleConfig,
    pub containment: ContainmentConfig,
    pub plugins: PluginsConfig,
    pub pipeline: PipelineConfig,
    pub platform: PlatformConfig,
    pub telemetry: TelemetryConfig,
    pub reporting: ReportingConfig,
    #[serde(rename = "plugins_config")]
    pub plugin_configs: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitRootRule {
    #[serde(default)]
    pub kind: Option<UnitKind>,
    #[serde(default)]
    pub from_manifest: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SymlinkConfig {
    pub enabled: bool,
    pub scope: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DirLayerLimits {
    pub min: u16,
    pub min_exempt_layers: Vec<LayerKind>,
    pub max: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileLimitsConfig {
    pub dir_layer: DirLayerLimits,
    pub contract_max: u16,
    pub tests_max: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamingConfig {
    pub flat_pattern: String,
    pub fakes_dir: String,
    pub test_tiers: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitDefaultConfig {
    pub allowed_layers: Vec<LayerKind>,
    #[serde(default)]
    pub max_depth: Option<u32>,
    pub layout: LayoutOverride,
    #[serde(default)]
    pub enforce_flat_pattern: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct YamlStrictConfig {
    pub deny_unknown_fields: bool,
    pub reject_duplicate_keys: bool,
    pub reject_anchors_aliases: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitsTopologyConfig {
    pub unit_roots: BTreeMap<String, UnitRootRule>,
    pub core: Vec<String>,
    #[serde(default)]
    pub extensions: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CodegenExemptionConfig {
    pub paths: Vec<String>,
    pub bypass_depth: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExemptionsConfig {
    pub codegen: Option<CodegenExemptionConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TopologyConfig {
    pub max_depth: u32,
    pub enforce_strict_whitelist: bool,
    pub reject_zero_loc_files: bool,
    pub banned_filenames: Vec<String>,
    pub reject_symlinks_and_hardlinks: SymlinkConfig,
    pub case_insensitive_collision_check: bool,
    pub barrel_policy: String,
    pub root_allowlist: Vec<String>,
    pub legacy_paths: Vec<String>,
    pub flat_max_loc: u32,
    pub dir_required_loc: u32,
    pub max_loc_per_unit: u32,
    pub yaml_strict: YamlStrictConfig,
    pub file_limits: FileLimitsConfig,
    pub units: UnitsTopologyConfig,
    pub naming: NamingConfig,
    pub defaults: BTreeMap<String, UnitDefaultConfig>,
    pub banned_stems: Vec<String>,
    pub banned_patterns: Vec<String>,
    #[serde(default)]
    pub exemptions: Option<ExemptionsConfig>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UnlimitedKeyword {
    Unlimited,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MaxDependents {
    Count(u32),
    Unlimited(UnlimitedKeyword),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContractModePolicy {
    #[serde(default)]
    pub max_dependents: Option<MaxDependents>,
    #[serde(default)]
    pub require_additive_only: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContractsGlobalConfig {
    pub default_mode: ContractTopologyMode,
    pub default_max_dependents: u32,
    pub enforce_consumer_parity: bool,
    pub modes: BTreeMap<String, ContractModePolicy>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamespaceLocksConfig {
    pub tables: bool,
    pub cache_prefix: bool,
    pub events: bool,
    pub routes: bool,
    pub env: bool,
    pub reject_phantom_claims: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ForbiddenTargetRule {
    pub source: String,
    pub pattern: String,
    #[serde(default)]
    pub except: Vec<String>,
    pub severity: Severity,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamespacesConfig {
    pub enforce_ownership: bool,
    pub locks: NamespaceLocksConfig,
    pub forbidden_targets: Vec<ForbiddenTargetRule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReachabilityConfig {
    pub production_unit_kinds: Vec<UnitKind>,
    pub extra_production_roots: Vec<String>,
    pub test_roots: Vec<String>,
    pub honor_dynamic_entrypoints: bool,
    pub external_roots: BTreeMap<String, PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TokenCapsConfig {
    pub per_file: u32,
    pub agent_spec: u32,
    pub agent_spec_slim: u32,
    pub task_pack: u32,
    pub state_footer: u32,
    pub sync_fence: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContextPackingConfig {
    pub default_tier: String,
    pub tier_fallback: bool,
    pub allow_focus_tree_shake: bool,
    pub strip_unreferenced_symbols: bool,
    pub strip_private_impls: bool,
    pub overflow_action: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TokenBudgetConfig {
    pub tokenizer: String,
    pub warn_threshold: f32,
    pub caps: TokenCapsConfig,
    pub context_packing: ContextPackingConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhaseSpecDelta {
    #[serde(default)]
    pub approval: Option<ApprovalPolicy>,
    #[serde(default)]
    pub escalate_signed_if: Option<Vec<ApprovalEscalationTrigger>>,
    #[serde(default)]
    pub write_rules: Option<Vec<WriteRule>>,
    #[serde(default)]
    pub rules: Option<Vec<ConfiguredRule>>,
    #[serde(default)]
    pub lexical_bans: Option<Vec<(LayerGlob, Vec<String>)>>,
    #[serde(default)]
    pub quarantine: Option<QuarantineSpec>,
    #[serde(default)]
    pub ci_plan: Option<CiPhasePlan>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LifecycleConfig {
    pub plugin: String,
    pub preset: String,
    pub enforce_monotonic_tightening: bool,
    pub promote_requires_full_completion: bool,
    pub inherit_lower_phase_rules: bool,
    pub phase_overrides: BTreeMap<PhaseId, PhaseSpecDelta>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IsolationConfig {
    pub env_scrub: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NegativeInvariantsConfig {
    pub required: bool,
    pub anchor: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyncTarget {
    pub file: PathBuf,
    pub strategy: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyncConfig {
    pub fence_begin: String,
    pub fence_end: String,
    pub targets: Vec<SyncTarget>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SweepConfig {
    pub non_destructive: bool,
    pub quarantine_dir: PathBuf,
    pub revert_out_of_scope: bool,
    #[serde(default)]
    pub auto_purge_patterns: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContainmentConfig {
    pub isolation: IsolationConfig,
    pub negative_invariants: NegativeInvariantsConfig,
    pub hard_control_locks: Vec<String>,
    pub sync: SyncConfig,
    pub sweep: SweepConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemotePluginsConfig {
    pub allowed_schemes: Vec<String>,
    pub require_immutable_rev: bool,
    pub enforce_offline_runtime: bool,
    pub timeout_ms: u64,
    pub download_dir: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SandboxConfig {
    pub stdio_process_timeout_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExternalPluginConfig {
    pub id: String,
    pub runtime: String,
    pub hooks: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PluginsConfig {
    pub lockfile: PathBuf,
    pub index_cache: PathBuf,
    pub remote: RemotePluginsConfig,
    pub sandbox: SandboxConfig,
    #[serde(default)]
    pub builtin_enabled: Vec<String>,
    #[serde(default)]
    pub external_enabled: Vec<ExternalPluginConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PipelineConfig {
    pub fail_fast: bool,
    pub l4_l5_max_workers: String,
    pub affected_pruning: bool,
    pub baseline_ratchet: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlatformConfig {
    pub cache_dir: PathBuf,
    pub hash_algorithm: String,
    pub serialization: String,
    pub invalidation_triggers: Vec<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpConfig {
    pub transport: String,
    pub sse_bind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TelemetryConfig {
    pub default_format: ReportFormat,
    pub sarif_taxonomies: Vec<String>,
    pub mcp: McpConfig,
    pub audit_log: PathBuf,
    pub allowed_signers: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaginationConfig {
    pub default_page_size: u32,
    pub max_page_size: u32,
    pub bypass_on_file_output: bool,
    pub bypass_for_sarif: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReportFormat {
    Tty,
    AgentJson,
    Sarif,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StateFooterSink {
    Auto,
    Stdout,
    Stderr,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportingConfig {
    #[serde(default)]
    pub output: Option<String>,
    pub output_dir: PathBuf,
    pub filename_template: String,
    pub atomic_write: bool,
    pub create_parent_dirs: bool,
    pub max_bytes: u64,
    pub allow_out_of_scope: bool,
    pub pagination: PaginationConfig,
    pub state_footer: StateFooterSink,
}
