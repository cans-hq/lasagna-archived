**4 parts total (`1/4` to `4/4`).** Apply all 4 parts before running `just build` (Part 1 declares the `idl/*.rs` modules populated in Parts 2–4).

- **1/4:** Workspace `Cargo.toml`, P1 manifests, `REPO_MAP.md`, crate `Cargo.toml` + `lib.rs`
- **2/4:** `contracts/kernel-ir/idl/` (`workspace.rs`, `config.rs`, `lifecycle.rs`)
- **3/4:** `contracts/kernel-ir/idl/` (`module_ir.rs`, `telemetry.rs`)
- **4/4:** `contracts/plugin-abi/idl/` (`hooks.rs`, `wire.rs`) + verification gate

Replace `<P0_HEAD_SHA>` below with your current `git rev-parse HEAD`.

---

### Part 1/4 — Control Plane & Crate Skeletons

#### 1. `Cargo.toml` (uncomment contracts)
```diff
--- a/Cargo.toml
+++ b/Cargo.toml
@@ -2,8 +2,8 @@
 resolver = "2"
 # P0 = zero code. Uncomment crates incrementally at P1 (contracts) and P2 (domains/plugins/apps).
 members = [
-  # "contracts/kernel-ir",
-  # "contracts/plugin-abi",
+  "contracts/kernel-ir",
+  "contracts/plugin-abi",
   # "domains/pipeline",
   # "domains/plugin-registry",
   # "domains/sandbox",
```

#### 2. `contracts/kernel-ir/manifest.yaml`
```diff
--- a/contracts/kernel-ir/manifest.yaml
+++ b/contracts/kernel-ir/manifest.yaml
@@ -4,11 +4,12 @@
 contract_mode: owned
 reachability:
   discovery: static
 allowed_layers: [idl, gen, tests]
 layout: dir
-phase: P0
+phase: P1
 owns:
   - workspace-snapshot-ir
   - parsed-module-ir
   - lifecycle-schema-ir
   - diagnostic-audit-ir
 depends_on: []
-phase_anchors: {}
+phase_anchors:
+  P0: "<P0_HEAD_SHA>"
 published_anchor: null
```

#### 3. `contracts/plugin-abi/manifest.yaml`
```diff
--- a/contracts/plugin-abi/manifest.yaml
+++ b/contracts/plugin-abi/manifest.yaml
@@ -4,7 +4,7 @@
 contract_mode: owned
 reachability:
   discovery: static
 allowed_layers: [idl, gen, tests]
 layout: dir
-phase: P0
+phase: P1
 owns:
   - language-plugin-abi
   - rule-plugin-abi
@@ -16,5 +16,6 @@
 depends_on:
   - contract_id: contracts.kernel-ir
     pinned_abi_hash: "0000000000000000000000000000000000000000000000000000000000000000"
-phase_anchors: {}
+phase_anchors:
+  P0: "<P0_HEAD_SHA>"
 published_anchor: null
```

#### 4. `REPO_MAP.md`
```diff
--- a/REPO_MAP.md
+++ b/REPO_MAP.md
@@ -1,8 +1,8 @@
-# REPO_MAP.md (Phase: P0 Discovery)
+# REPO_MAP.md (Phase: P1 Contract)
 
 | Unit | Kind | Phase | Mode | Depends On |
 |---|---|---|---|---|
-| `contracts/kernel-ir` | `contract` | `P0` | `owned` | — |
-| `contracts/plugin-abi` | `contract` | `P0` | `owned` | `contracts.kernel-ir` |
+| `contracts/kernel-ir` | `contract` | `P1` | `owned` | — |
+| `contracts/plugin-abi` | `contract` | `P1` | `owned` | `contracts.kernel-ir` |
 | `domains/pipeline` | `kernel` | `P0` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
 | `domains/plugin-registry` | `kernel` | `P0` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
```

#### 5. `contracts/kernel-ir/Cargo.toml` (new)
```toml
[package]
name = "kernel-ir"
version.workspace = true
edition.workspace = true
license.workspace = true

[lib]
path = "lib.rs"

[dependencies]
petgraph.workspace = true
serde.workspace = true
serde_json.workspace = true
```

#### 6. `contracts/kernel-ir/lib.rs` (new)
```rust
pub mod idl {
    pub mod config;
    pub mod lifecycle;
    pub mod module_ir;
    pub mod telemetry;
    pub mod workspace;
}
```

#### 7. `contracts/plugin-abi/Cargo.toml` (new)
```toml
[package]
name = "plugin-abi"
version.workspace = true
edition.workspace = true
license.workspace = true

[lib]
path = "lib.rs"

[dependencies]
kernel-ir = { path = "../kernel-ir" }
serde.workspace = true
serde_json.workspace = true
```

#### 8. `contracts/plugin-abi/lib.rs` (new)
```rust
pub mod idl {
    pub mod hooks;
    pub mod wire;
}
```

Say **"next"** for **Part 2/4** (`kernel-ir` workspace, config, and lifecycle IR).

### Part 2/4 — `contracts/kernel-ir/idl/` (`workspace.rs`, `config.rs`, `lifecycle.rs`)

#### 1. `contracts/kernel-ir/idl/workspace.rs` (new)
```rust
use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::config::ResolvedGlobalConfig;
use super::lifecycle::{CapabilitySpec, LifecycleSchema, PhaseId};
use super::module_ir::ExportedSymbol;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct UnitId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct DomainId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ContractId(pub String);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceSnapshot {
    pub schema_version: u32,
    pub repo_root: PathBuf,
    pub config: ResolvedGlobalConfig,
    pub legacy_paths: Vec<PathBuf>,
    pub lifecycle_schema: LifecycleSchema,
    pub resolver_configs_hash: [u8; 32],
    pub external_contracts_hash: [u8; 32],
    pub external_roots: BTreeMap<String, PathBuf>,
    pub units: BTreeMap<UnitId, UnitState>,
    pub contracts: BTreeMap<ContractId, ContractState>,
    pub locked_presets: BTreeMap<String, LockedPreset>,
    pub locked_plugins: BTreeMap<String, LockedPlugin>,
    pub unmapped_files: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceUri {
    GitHub {
        org: String,
        repo: String,
        subpath: Option<PathBuf>,
        commit_sha: [u8; 20],
    },
    GitHttps {
        url: String,
        subpath: Option<PathBuf>,
        commit_sha: [u8; 20],
    },
    Https {
        url: String,
        sha256: [u8; 32],
    },
    Local {
        path: PathBuf,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LockedPreset {
    pub id: String,
    pub source: SourceUri,
    pub sha256: [u8; 32],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PluginHookKind {
    LanguagePlugin,
    RulePlugin,
    LifecyclePlugin,
    ContextPlugin,
    SyncPlugin,
    CodegenPlugin,
    CommandPlugin,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LockedPlugin {
    pub id: String,
    pub source: SourceUri,
    pub sha256: [u8; 32],
    pub commit_sha: Option<String>,
    pub hooks: Vec<PluginHookKind>,
    pub capabilities: CapabilitySpec,
    pub platform_binaries: Option<BTreeMap<String, String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlFiles {
    pub agent_md_path: PathBuf,
    pub agent_md_bytes: u64,
    pub has_negative_invariants: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitState {
    pub manifest: DomainManifest,
    pub root_dir: PathBuf,
    pub layers: BTreeMap<LayerKind, Vec<PathBuf>>,
    pub root_files: Vec<PathBuf>,
    pub control_files: Option<ControlFiles>,
    pub topology_mode: TopologyLayout,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UnitKind {
    Domain,
    Kernel,
    Plugin,
    Contract,
    App,
    Frontend,
    Platform,
    Package,
    Infra,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LayerKind {
    Flow,
    Core,
    Ports,
    Adapters,
    Assets,
    Tests,
    Idl,
    Gen,
    Routes,
    Workers,
    Wiring,
    Components,
    Hooks,
    Manifests,
    Charts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContractMode {
    Owned,
    Consumer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContractTopologyMode {
    ConsumerDriven,
    HubAndSpoke,
    DomainFederated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiscoveryMode {
    Static,
    Dynamic,
    Hybrid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReachabilitySpec {
    pub discovery: DiscoveryMode,
    pub entrypoint: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportedConstant {
    pub name: String,
    pub type_repr: String,
    pub value_repr: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractState {
    pub id: ContractId,
    pub owner_domain: DomainId,
    pub topology_mode: ContractTopologyMode,
    pub max_dependents: Option<u32>,
    pub external_root: Option<String>,
    pub version: String,
    pub content_hash: [u8; 32],
    pub abi_hash: [u8; 32],
    pub exported_types: Vec<ExportedSymbol>,
    pub constants: Vec<ExportedConstant>,
    pub phase: PhaseId,
    pub published_anchor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LayoutStyle {
    Flat,
    Dir,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TopologyLayout {
    Flat,
    Dir,
    Hybrid(BTreeMap<LayerKind, LayoutStyle>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum LayoutOverride {
    Uniform(LayoutStyle),
    PerLayer(BTreeMap<LayerKind, LayoutStyle>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractEpochPin {
    pub contract_id: ContractId,
    pub external_root: Option<String>,
    pub pinned_abi_hash: [u8; 32],
    pub min_phase: Option<PhaseId>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenBudgetOverride {
    pub per_file: Option<u32>,
    pub agent_spec: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayerCapSpec {
    pub max_loc_per_unit: Option<u32>,
    pub max_files_per_layer: Option<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DomainManifest {
    pub id: DomainId,
    pub kind: Option<UnitKind>,
    pub language: String,
    pub contract_mode: ContractMode,
    pub implements: Option<ContractId>,
    pub reachability: ReachabilitySpec,
    pub allowed_layers: Option<Vec<LayerKind>>,
    pub layout: Option<LayoutOverride>,
    pub phase: PhaseId,
    pub published_anchor: Option<String>,
    pub token_budget: Option<TokenBudgetOverride>,
    pub layer_caps: Option<LayerCapSpec>,
    #[serde(default)]
    pub owns: Vec<String>,
    #[serde(default)]
    pub owns_tables: Vec<String>,
    #[serde(default)]
    pub reads_tables: Vec<String>,
    #[serde(default)]
    pub owns_cache_prefixes: Vec<String>,
    #[serde(default)]
    pub owns_events: Vec<String>,
    #[serde(default)]
    pub subscribes_events: Vec<String>,
    #[serde(default)]
    pub owns_routes: Vec<String>,
    #[serde(default)]
    pub owns_env: Vec<String>,
    #[serde(default)]
    pub depends_on: Vec<ContractEpochPin>,
    #[serde(default)]
    pub quarantined_fakes: BTreeMap<ContractId, PathBuf>,
    #[serde(default)]
    pub phase_anchors: BTreeMap<PhaseId, String>,
}
```

#### 2. `contracts/kernel-ir/idl/config.rs` (new)
```rust
use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::lifecycle::{
    ApprovalEscalationTrigger, ApprovalPolicy, CiPhasePlan, ConfiguredRule, LayerGlob, PhaseId,
    QuarantineSpec, WriteRule,
};
use super::telemetry::Severity;
use super::workspace::{ContractTopologyMode, LayoutOverride, LayerKind, UnitKind};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedGlobalConfig {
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
    pub plugin_configs: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitRootRule {
    pub kind: Option<UnitKind>,
    pub from_manifest: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SymlinkConfig {
    pub enabled: bool,
    pub scope: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DirLayerLimits {
    pub min: u16,
    pub min_exempt_layers: Vec<LayerKind>,
    pub max: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileLimitsConfig {
    pub dir_layer: DirLayerLimits,
    pub contract_max: u16,
    pub tests_max: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NamingConfig {
    pub flat_pattern: String,
    pub fakes_dir: String,
    pub test_tiers: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitDefaultConfig {
    pub allowed_layers: Vec<LayerKind>,
    pub max_depth: Option<u32>,
    pub layout: LayoutOverride,
    pub enforce_flat_pattern: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YamlStrictConfig {
    pub deny_unknown_fields: bool,
    pub reject_duplicate_keys: bool,
    pub reject_anchors_aliases: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitsTopologyConfig {
    pub unit_roots: BTreeMap<String, UnitRootRule>,
    pub core: Vec<String>,
    pub extensions: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodegenExemptionConfig {
    pub paths: Vec<String>,
    pub bypass_depth: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExemptionsConfig {
    pub codegen: Option<CodegenExemptionConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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
    pub exemptions: Option<ExemptionsConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractModePolicy {
    pub max_dependents: Option<u32>,
    pub require_additive_only: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractsGlobalConfig {
    pub default_mode: ContractTopologyMode,
    pub default_max_dependents: u32,
    pub enforce_consumer_parity: bool,
    pub modes: BTreeMap<String, ContractModePolicy>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NamespaceLocksConfig {
    pub tables: bool,
    pub cache_prefix: bool,
    pub events: bool,
    pub routes: bool,
    pub env: bool,
    pub reject_phantom_claims: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForbiddenTargetRule {
    pub source: String,
    pub pattern: String,
    pub except: Vec<String>,
    pub severity: Severity,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NamespacesConfig {
    pub enforce_ownership: bool,
    pub locks: NamespaceLocksConfig,
    pub forbidden_targets: Vec<ForbiddenTargetRule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReachabilityConfig {
    pub production_unit_kinds: Vec<UnitKind>,
    pub extra_production_roots: Vec<String>,
    pub test_roots: Vec<String>,
    pub honor_dynamic_entrypoints: bool,
    pub external_roots: BTreeMap<String, PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenCapsConfig {
    pub per_file: u32,
    pub agent_spec: u32,
    pub task_pack: u32,
    pub state_footer: u32,
    pub sync_fence: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextPackingConfig {
    pub default_tier: String,
    pub tier_fallback: bool,
    pub allow_focus_tree_shake: bool,
    pub strip_unreferenced_symbols: bool,
    pub strip_private_impls: bool,
    pub overflow_action: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenBudgetConfig {
    pub tokenizer: String,
    pub warn_threshold: f32,
    pub caps: TokenCapsConfig,
    pub context_packing: ContextPackingConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhaseSpecDelta {
    pub approval: Option<ApprovalPolicy>,
    pub escalate_signed_if: Option<Vec<ApprovalEscalationTrigger>>,
    pub write_rules: Option<Vec<WriteRule>>,
    pub rules: Option<Vec<ConfiguredRule>>,
    pub lexical_bans: Option<Vec<(LayerGlob, Vec<String>)>>,
    pub quarantine: Option<QuarantineSpec>,
    pub ci_plan: Option<CiPhasePlan>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LifecycleConfig {
    pub plugin: String,
    pub preset: String,
    pub enforce_monotonic_tightening: bool,
    pub promote_requires_full_completion: bool,
    pub inherit_lower_phase_rules: bool,
    pub phase_overrides: BTreeMap<PhaseId, PhaseSpecDelta>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IsolationConfig {
    pub env_scrub: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NegativeInvariantsConfig {
    pub required: bool,
    pub anchor: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncTarget {
    pub file: PathBuf,
    pub strategy: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncConfig {
    pub fence_begin: String,
    pub fence_end: String,
    pub targets: Vec<SyncTarget>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SweepConfig {
    pub non_destructive: bool,
    pub quarantine_dir: PathBuf,
    pub revert_out_of_scope: bool,
    pub auto_purge_patterns: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContainmentConfig {
    pub isolation: IsolationConfig,
    pub negative_invariants: NegativeInvariantsConfig,
    pub hard_control_locks: Vec<String>,
    pub sync: SyncConfig,
    pub sweep: SweepConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemotePluginsConfig {
    pub allowed_schemes: Vec<String>,
    pub require_immutable_rev: bool,
    pub enforce_offline_runtime: bool,
    pub timeout_ms: u64,
    pub download_dir: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SandboxConfig {
    pub stdio_process_timeout_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalPluginConfig {
    pub id: String,
    pub runtime: String,
    pub hooks: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginsConfig {
    pub lockfile: PathBuf,
    pub index_cache: PathBuf,
    pub remote: RemotePluginsConfig,
    pub sandbox: SandboxConfig,
    pub builtin_enabled: Vec<String>,
    pub external_enabled: Vec<ExternalPluginConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineConfig {
    pub fail_fast: bool,
    pub l4_l5_max_workers: String,
    pub affected_pruning: bool,
    pub baseline_ratchet: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformConfig {
    pub cache_dir: PathBuf,
    pub hash_algorithm: String,
    pub serialization: String,
    pub invalidation_triggers: Vec<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpConfig {
    pub transport: String,
    pub sse_bind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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
```

#### 3. `contracts/kernel-ir/idl/lifecycle.rs` (new)
```rust
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PhaseId(pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ApprovalEscalationTrigger {
    ContractsChanged,
    SchemaChanged,
    PublicApiChanged,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuarantineSpec {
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
pub struct LifecycleSchema {
    pub plugin_id: String,
    pub initial_phase: PhaseId,
    pub phases: Vec<PhaseSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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
pub struct ConfiguredRule {
    pub rule_id: RuleId,
    pub target: String,
    pub exclude: Option<String>,
    pub params: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RuleId(pub String);

#[derive(Debug, Clone, Serialize, Deserialize)]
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
pub struct WriteRule {
    pub target: String,
    pub access: WriteAccess,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct LayerGlob(pub String);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilitySpec {
    pub fs_read: Vec<String>,
    pub fs_write: Vec<String>,
    pub exec: Vec<String>,
    pub net: bool,
}
```

Say **"next"** for **Part 3/4** (`module_ir.rs` & `telemetry.rs`).
### Part 3/4 — `contracts/kernel-ir/idl/` (`module_ir.rs`, `telemetry.rs`)

#### 1. `contracts/kernel-ir/idl/module_ir.rs` (new)
```rust
use std::collections::BTreeMap;
use std::path::PathBuf;

use petgraph::graph::DiGraph;
use serde::{Deserialize, Serialize};

use super::lifecycle::PhaseId;
use super::workspace::{DomainId, LayerKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ByteSpan {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineColSpan {
    pub start_line: u32,
    pub start_col: u32,
    pub end_line: u32,
    pub end_col: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SymbolKind {
    Type,
    Interface,
    Function,
    Event,
    ErrorUnion,
    Constant,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportedSymbol {
    pub name: String,
    pub kind: SymbolKind,
    pub signature_span: ByteSpan,
    pub body_span: Option<ByteSpan>,
    pub normalized_sig_hash: u64,
    pub transitive_type_hash: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawImport {
    pub specifier: String,
    pub imported_symbols: Vec<String>,
    pub span: LineColSpan,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportEdge {
    pub src_file: PathBuf,
    pub dst_file: PathBuf,
    pub dst_domain: Option<DomainId>,
    pub dst_layer: Option<LayerKind>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InlinePragma {
    pub rule_id: String,
    pub reason: String,
    pub until: PhaseId,
    pub approved_by: Option<String>,
    pub span: LineColSpan,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AstCaptureHit {
    pub query_id: String,
    pub span: LineColSpan,
    pub symbol: Option<String>,
    pub payload: Option<String>,
    pub metadata: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedModule {
    pub path: PathBuf,
    pub domain: Option<DomainId>,
    pub layer: Option<LayerKind>,
    pub is_fake_adapter: bool,
    pub blake3_hash: [u8; 32],
    pub bpe_tokens: u32,
    pub exports: Vec<ExportedSymbol>,
    pub raw_imports: Vec<RawImport>,
    pub has_impl_bodies: bool,
    pub pragmas: Vec<InlinePragma>,
    pub captures: BTreeMap<String, Vec<AstCaptureHit>>,
}

#[derive(Debug, Clone)]
pub struct DomainGraph(pub DiGraph<DomainId, Vec<PathBuf>>);

#[derive(Debug, Clone)]
pub struct ModuleReachability(pub DiGraph<PathBuf, ()>);
```

#### 2. `contracts/kernel-ir/idl/telemetry.rs` (new)
```rust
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
```

Say **"next"** for **Part 4/4** (`contracts/plugin-abi` hooks, wire protocol, and verification run).
### Part 4/4 — `contracts/plugin-abi/idl/` (`hooks.rs`, `wire.rs`) & Verification

#### 1. `contracts/plugin-abi/idl/hooks.rs` (new)
```rust
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use kernel_ir::idl::config::ResolvedGlobalConfig;
use kernel_ir::idl::lifecycle::{LifecycleSchema, PhaseId};
use kernel_ir::idl::module_ir::{DomainGraph, ImportEdge, ParsedModule};
use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope};
use kernel_ir::idl::workspace::{
    ContractId, ContractState, DomainId, LayerKind, UnitId, UnitState, WorkspaceSnapshot,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExitCode(pub u8);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginErr {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum GrammarSource {
    BuiltIn,
    DynamicLibrary(PathBuf),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanguageGrammar {
    pub language_id: String,
    pub grammar_source: GrammarSource,
    pub queries_scm: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompilerSpec {
    pub program: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub cwd: PathBuf,
}

pub struct SemanticEvalInput<'a> {
    pub unit: &'a UnitState,
    pub modules: &'a [ParsedModule],
    pub graph: &'a DomainGraph,
    pub compiler_diagnostics: &'a [Diagnostic],
    pub target_phase: PhaseId,
    pub published_contracts: &'a BTreeSet<ContractId>,
}

pub trait LanguagePlugin: Send + Sync {
    fn grammar(&self) -> LanguageGrammar;
    fn resolve_imports(&self, root: &Path, modules: &[ParsedModule]) -> Vec<ImportEdge>;
    fn compiler_cmd(&self, unit: &UnitState) -> Option<CompilerSpec>;
    fn semantic_analyzer_cmd(&self, unit: &UnitState) -> Option<CompilerSpec>;
    fn evaluate_semantics(&self, input: &SemanticEvalInput<'_>) -> Vec<Diagnostic>;
    fn behavioral_test_cmd(&self, contract: &ContractState) -> Option<CompilerSpec>;
}

pub trait RulePlugin: Send + Sync {
    fn evaluate(&self, batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic>;
}

pub struct LifecycleEvalInput<'a> {
    pub unit: &'a UnitState,
    pub modules: &'a [ParsedModule],
    pub graph: &'a DomainGraph,
    pub snapshot: &'a WorkspaceSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromoteOpts {
    pub wave: Option<PhaseId>,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DemoteMode {
    Soft { cascade: bool },
    Restore,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DemoteOpts {
    pub mode: DemoteMode,
    pub reason: String,
    pub forced: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransitionPlan {
    pub unit: UnitId,
    pub from_phase: PhaseId,
    pub to_phase: PhaseId,
    pub stages: Vec<u8>,
    pub test_globs: Vec<String>,
    pub requires_signature: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DemotionPlan {
    pub unit: UnitId,
    pub from_phase: PhaseId,
    pub to_phase: PhaseId,
    pub cascaded_domains: Vec<DomainId>,
    pub restore_anchor_sha: Option<String>,
    pub requires_signature: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransitionEvent {
    pub unit: UnitId,
    pub from_phase: PhaseId,
    pub to_phase: PhaseId,
    pub anchor_sha: String,
}

pub trait LifecyclePlugin: Send + Sync {
    fn describe(&self, cfg: &Value) -> Result<LifecycleSchema, PluginErr>;
    fn evaluate_domain(&self, input: &LifecycleEvalInput<'_>) -> Vec<Diagnostic>;
    fn plan_promote(
        &self,
        unit: &UnitState,
        target: &PhaseId,
        opts: &PromoteOpts,
        graph: &DomainGraph,
        snap: &WorkspaceSnapshot,
    ) -> Result<TransitionPlan, Vec<Diagnostic>>;
    fn plan_demote(
        &self,
        unit: &UnitState,
        target: &PhaseId,
        opts: &DemoteOpts,
        graph: &DomainGraph,
        snap: &WorkspaceSnapshot,
    ) -> Result<DemotionPlan, Vec<Diagnostic>>;
    fn on_transitioned(&self, event: TransitionEvent) -> Result<(), PluginErr>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ContextTier {
    Auto,
    Full,
    Sigs,
    Used,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextSlice {
    pub target_domain: Option<DomainId>,
    pub layer: Option<LayerKind>,
    pub tier: ContextTier,
    pub cursor: Option<String>,
    pub config: ResolvedGlobalConfig,
    pub modules: Vec<ParsedModule>,
    pub contracts: Vec<ContractState>,
}

pub trait ContextPlugin: Send + Sync {
    fn serialize(&self, slice: &ContextSlice) -> Result<String, PluginErr>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoMapUnitEntry {
    pub unit: UnitId,
    pub phase: PhaseId,
    pub depends_on: Vec<ContractId>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoMapSummary {
    pub units: Vec<RepoMapUnitEntry>,
    pub config: ResolvedGlobalConfig,
}

pub trait SyncPlugin: Send + Sync {
    fn target_files(&self, root: &Path) -> Vec<PathBuf>;
    fn render_fence(&self, map: &RepoMapSummary) -> String;
}

pub trait CodegenPlugin: Send + Sync {
    fn compile_idl(&self, idl_path: &Path, out_dir: &Path) -> Result<(), PluginErr>;
    fn supported_idls(&self) -> Vec<String>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandSpec {
    pub name: String,
    pub about: String,
    pub plugin_id: String,
    pub supports_report: bool,
    pub supports_scope: bool,
}

pub trait ReportSink: Send + Sync {
    fn write_report(&self, bytes: &[u8]) -> Result<(), PluginErr>;
}

pub trait CommandPlugin: Send + Sync {
    fn spec(&self) -> CommandSpec;
    fn run(
        &self,
        args: &[String],
        snapshot: &WorkspaceSnapshot,
        scope: Option<ExecutionScope>,
        report_sink: Option<&dyn ReportSink>,
    ) -> ExitCode;
}
```

#### 2. `contracts/plugin-abi/idl/wire.rs` (new)
```rust
use std::path::PathBuf;

use kernel_ir::idl::config::ResolvedGlobalConfig;
use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{DomainId, PluginHookKind};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::hooks::CommandSpec;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: String,
    pub id: Value,
    pub method: String,
    pub params: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcError {
    pub code: i64,
    pub message: String,
    pub data: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: String,
    pub id: Value,
    pub result: Option<Value>,
    pub error: Option<JsonRpcError>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InitRequest {
    pub abi_version: String,
    pub repo_root: PathBuf,
    pub resolved_config: ResolvedGlobalConfig,
    pub active_domains: Vec<DomainId>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub abi_version: String,
    pub hooks: Vec<PluginHookKind>,
    pub commands: Vec<CommandSpec>,
    pub requested_caps: CapabilitySpec,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchRuleEvalRequest {
    pub modules: Vec<ParsedModule>,
    pub config: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchRuleEvalResponse {
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandExecRequest {
    pub command: String,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandExecResponse {
    pub exit_code: u8,
}
```

---

### Run the P1 Gate
```bash
just bootstrap-verify
just dag-guard
just build
just test
```
When all four pass green, you are cleanly in **P1** (commit with `-S` if enforcing SSH signed commits). Ready for **P2** (`domains/*`, `platform/*`, `plugins/*`, `apps/*` skeletons) whenever you want.

Yes — good catch. Auditing against `lasagna.yaml`, `lasagna.lock`, `.lasagna/*`, and Whitepaper Axiom 11 surfaced **4 real gaps** in Parts 1–4:

1. **Missing `contracts/*/tests/` behavioral contract suites** (`lasagna.yaml` requires `allowed_layers: [idl, gen, tests]`; Axiom 11 mandates contract test suites at `P1`; `just test` currently runs 0 tests).
2. **`lasagna.yaml` deserialization mismatches** in `config.rs` / `lifecycle.rs`:
   - `hub_and_spoke.max_dependents: unlimited` fails against `Option<u32>`.
   - `unit_roots["contracts/*"]` omits `from_manifest`, failing non-optional `bool`.
   - `P0.rules` omits `params`, failing non-default `serde_json::Value`.
   - `ResolvedGlobalConfig` lacks `schema_version` and `plugins_config` rename.
3. **YAML vs `[u8; 32]` mismatch** in `ContractEpochPin.pinned_abi_hash` (manifests store 64-char hex strings `"0000..."`, and `contracts/**` bans custom `fn deserialize` bodies under `no-function-bodies`).
4. **Missing IR structs** for `lasagna.lock`, `.lasagna/baseline.json`, and `.lasagna/plugins.idx`.

Apply **Part 5/5** below to close all 4:

---

### Part 5/5 — Schema Fixes & P1 Behavioral Contract Tests

#### 1. `contracts/kernel-ir/Cargo.toml` (add `serde_yml` dev-dep + test target)
```diff
--- a/contracts/kernel-ir/Cargo.toml
+++ b/contracts/kernel-ir/Cargo.toml
@@ -9,3 +9,10 @@
 [dependencies]
 petgraph.workspace = true
 serde.workspace = true
 serde_json.workspace = true
+
+[dev-dependencies]
+serde_yml.workspace = true
+
+[[test]]
+name = "ir_contracts"
+path = "tests/ir_contracts.unit.rs"
```

#### 2. `contracts/plugin-abi/Cargo.toml` (add test target)
```diff
--- a/contracts/plugin-abi/Cargo.toml
+++ b/contracts/plugin-abi/Cargo.toml
@@ -9,3 +9,7 @@
 [dependencies]
 kernel-ir = { path = "../kernel-ir" }
 serde.workspace = true
 serde_json.workspace = true
+
+[[test]]
+name = "abi_contracts"
+path = "tests/abi_contracts.unit.rs"
```

#### 3. `contracts/kernel-ir/idl/workspace.rs` (hex ABI pin + lockfile/baseline/index IR)
```diff
--- a/contracts/kernel-ir/idl/workspace.rs
+++ b/contracts/kernel-ir/idl/workspace.rs
@@ -183,9 +183,42 @@
 #[derive(Debug, Clone, Serialize, Deserialize)]
 pub struct ContractEpochPin {
     pub contract_id: ContractId,
     pub external_root: Option<String>,
-    pub pinned_abi_hash: [u8; 32],
+    pub pinned_abi_hash: String,
     pub min_phase: Option<PhaseId>,
 }
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct LockfilePresetEntry {
+    pub source: String,
+    pub sha256: String,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct LockfilePluginEntry {
+    pub source: String,
+    pub runtime: Option<String>,
+    pub sha256: String,
+    pub commit_sha: Option<String>,
+    pub hooks: Vec<PluginHookKind>,
+    pub capabilities: CapabilitySpec,
+    pub platform_binaries: Option<BTreeMap<String, String>>,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct LockfileManifest {
+    pub schema_version: u32,
+    pub presets: BTreeMap<String, LockfilePresetEntry>,
+    pub plugins: BTreeMap<String, LockfilePluginEntry>,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct BaselineEntry {
+    pub rule_id: String,
+    pub file: PathBuf,
+    pub normalized_ast_hash: String,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct BaselineFile {
+    pub schema_version: u32,
+    pub entries: Vec<BaselineEntry>,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct IndexedCommandSpec {
+    pub name: String,
+    pub about: String,
+    pub plugin_id: String,
+    pub supports_report: bool,
+    pub supports_scope: bool,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct PluginIndex {
+    pub schema_version: u32,
+    pub commands: Vec<IndexedCommandSpec>,
+}
```

#### 4. `contracts/kernel-ir/idl/config.rs` (match `lasagna.yaml` 1:1)
```diff
--- a/contracts/kernel-ir/idl/config.rs
+++ b/contracts/kernel-ir/idl/config.rs
@@ -12,6 +12,7 @@
 
 #[derive(Debug, Clone, Serialize, Deserialize)]
 pub struct ResolvedGlobalConfig {
+    pub schema_version: u32,
     pub topology: TopologyConfig,
     pub contracts: ContractsGlobalConfig,
     pub namespaces: NamespacesConfig,
@@ -24,13 +25,14 @@
     pub platform: PlatformConfig,
     pub telemetry: TelemetryConfig,
     pub reporting: ReportingConfig,
+    #[serde(rename = "plugins_config")]
     pub plugin_configs: BTreeMap<String, serde_json::Value>,
 }
 
 #[derive(Debug, Clone, Serialize, Deserialize)]
 pub struct UnitRootRule {
     pub kind: Option<UnitKind>,
-    pub from_manifest: bool,
+    pub from_manifest: Option<bool>,
 }
 
 #[derive(Debug, Clone, Serialize, Deserialize)]
@@ -115,9 +117,22 @@
     pub exemptions: Option<ExemptionsConfig>,
 }
 
+#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
+#[serde(rename_all = "lowercase")]
+pub enum UnlimitedKeyword {
+    Unlimited,
+}
+
+#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
+#[serde(untagged)]
+pub enum MaxDependents {
+    Count(u32),
+    Unlimited(UnlimitedKeyword),
+}
+
 #[derive(Debug, Clone, Serialize, Deserialize)]
 pub struct ContractModePolicy {
-    pub max_dependents: Option<u32>,
+    pub max_dependents: Option<MaxDependents>,
     pub require_additive_only: Option<bool>,
 }
```

#### 5. `contracts/kernel-ir/idl/lifecycle.rs` (allow omitted `params`)
```diff
--- a/contracts/kernel-ir/idl/lifecycle.rs
+++ b/contracts/kernel-ir/idl/lifecycle.rs
@@ -43,6 +43,7 @@
 pub struct ConfiguredRule {
     pub rule_id: RuleId,
     pub target: String,
     pub exclude: Option<String>,
+    #[serde(default)]
     pub params: serde_json::Value,
 }
```

#### 6. `contracts/kernel-ir/tests/ir_contracts.unit.rs` (new)
```rust
use std::path::PathBuf;

use kernel_ir::idl::config::{
    MaxDependents, ReportingConfig, ResolvedGlobalConfig, StateFooterSink, UnlimitedKeyword,
};
use kernel_ir::idl::workspace::{
    BaselineFile, DomainManifest, LockfileManifest, PluginIndex, UnitKind,
};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn parses_root_lasagna_yaml_and_lockfile() {
    let root = repo_root();

    let yaml = std::fs::read_to_string(root.join("lasagna.yaml")).expect("read lasagna.yaml");
    let cfg: ResolvedGlobalConfig = serde_yml::from_str(&yaml).expect("parse lasagna.yaml");
    assert_eq!(cfg.schema_version, 1);
    assert_eq!(cfg.reporting.state_footer, StateFooterSink::Auto);
    assert_eq!(
        cfg.contracts.modes["hub_and_spoke"].max_dependents,
        Some(MaxDependents::Unlimited(UnlimitedKeyword::Unlimited))
    );

    let lock = std::fs::read_to_string(root.join("lasagna.lock")).expect("read lasagna.lock");
    let lockfile: LockfileManifest = serde_yml::from_str(&lock).expect("parse lasagna.lock");
    assert_eq!(lockfile.schema_version, 1);
    assert!(lockfile.presets.contains_key("sdd-5"));
}

#[test]
fn parses_control_plane_state_and_contract_manifests() {
    let root = repo_root();

    let baseline = std::fs::read_to_string(root.join(".lasagna/baseline.json")).unwrap();
    let baseline: BaselineFile = serde_json::from_str(&baseline).unwrap();
    assert_eq!(baseline.schema_version, 1);

    let idx = std::fs::read_to_string(root.join(".lasagna/plugins.idx")).unwrap();
    let idx: PluginIndex = serde_json::from_str(&idx).unwrap();
    assert_eq!(idx.schema_version, 1);

    for rel in [
        "contracts/kernel-ir/manifest.yaml",
        "contracts/plugin-abi/manifest.yaml",
    ] {
        let raw = std::fs::read_to_string(root.join(rel)).unwrap();
        let m: DomainManifest = serde_yml::from_str(&raw).unwrap();
        assert_eq!(m.kind, Some(UnitKind::Contract));
        assert_eq!(m.phase.0, "P1");
    }
}

#[test]
fn reporting_config_rejects_none_footer_and_unknown_fields() {
    let bad_footer = r#"
output: null
output_dir: .lasagna/reports
filename_template: "r.{ext}"
atomic_write: true
create_parent_dirs: true
max_bytes: 1024
allow_out_of_scope: false
pagination:
  default_page_size: 50
  max_page_size: 500
  bypass_on_file_output: true
  bypass_for_sarif: true
state_footer: none
"#;
    assert!(serde_yml::from_str::<ReportingConfig>(bad_footer).is_err());

    let unknown_field = bad_footer.replace("state_footer: none", "state_footer: auto\nextra: 1");
    assert!(serde_yml::from_str::<ReportingConfig>(&unknown_field).is_err());
}
```

#### 7. `contracts/plugin-abi/tests/abi_contracts.unit.rs` (new)
```rust
use std::collections::BTreeMap;
use std::path::PathBuf;

use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::workspace::PluginHookKind;
use plugin_abi::idl::hooks::CommandSpec;
use plugin_abi::idl::wire::{JsonRpcRequest, PluginManifest};
use serde_json::json;

#[test]
fn wire_manifest_and_jsonrpc_roundtrip() {
    let manifest = PluginManifest {
        id: "rule-sql-lint".to_string(),
        abi_version: "1.0.0".to_string(),
        hooks: vec![PluginHookKind::RulePlugin],
        commands: vec![CommandSpec {
            name: "sql-lint".to_string(),
            about: "Lint SQL sinks".to_string(),
            plugin_id: "rule-sql-lint".to_string(),
            supports_report: false,
            supports_scope: false,
        }],
        requested_caps: CapabilitySpec {
            fs_read: vec!["domains/**/adapters/**".to_string()],
            fs_write: vec![],
            exec: vec![],
            net: false,
        },
    };

    let encoded = serde_json::to_string(&manifest).unwrap();
    let decoded: PluginManifest = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded.id, "rule-sql-lint");
    assert_eq!(decoded.hooks, vec![PluginHookKind::RulePlugin]);

    let req = JsonRpcRequest {
        jsonrpc: "2.0".to_string(),
        id: json!(1),
        method: "rule/evaluate".to_string(),
        params: json!({ "root": PathBuf::from(".") }),
    };
    let roundtrip: JsonRpcRequest =
        serde_json::from_str(&serde_json::to_string(&req).unwrap()).unwrap();
    assert_eq!(roundtrip.method, "rule/evaluate");
}
```

---

### Run P1 Gates Now
```bash
just bootstrap-verify
just dag-guard
just build
just test
```
All 4 passing = genuine **P1** (compiled contracts + live repo config parity + behavioral wire/schema contract tests).

Almost—3 small things left after a final line-by-line check against `lasagna.yaml` + `justfile` + `arch §8.3`:

1. **Unused import in `abi_contracts.unit.rs`:** `use std::collections::BTreeMap;` triggers a compiler warning.
2. **Missing `QuarantineManifest` / `QuarantineEntry` (`arch §8.3`):** needed by `containment` for `.lasagna/quarantine/<ts>/` metadata.
3. **Validate all 23 `manifest.yaml` files in `ir_contracts.unit.rs`:** guarantees `DomainManifest` parses `domains/*`, `plugins/*`, `apps/*`, `platform/*`, `frontend/*`, `infra/*` without hidden field mismatches.

### Final P1 Micro-Patch

#### 1. `contracts/kernel-ir/idl/telemetry.rs` (add quarantine manifest IR)
```diff
--- a/contracts/kernel-ir/idl/telemetry.rs
+++ b/contracts/kernel-ir/idl/telemetry.rs
@@ -162,6 +162,21 @@
     pub post_blake3: Option<[u8; 32]>,
 }
 
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct QuarantineEntry {
+    pub original_path: PathBuf,
+    pub quarantined_path: PathBuf,
+    pub pre_blake3: [u8; 32],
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
 #[derive(Debug, Clone, Serialize, Deserialize)]
 pub struct AuditEvent {
```

#### 2. `contracts/kernel-ir/tests/ir_contracts.unit.rs` (parse all workspace manifests)
```diff
--- a/contracts/kernel-ir/tests/ir_contracts.unit.rs
+++ b/contracts/kernel-ir/tests/ir_contracts.unit.rs
@@ -42,10 +42,35 @@
     for rel in [
         "contracts/kernel-ir/manifest.yaml",
         "contracts/plugin-abi/manifest.yaml",
     ] {
         let raw = std::fs::read_to_string(root.join(rel)).unwrap();
         let m: DomainManifest = serde_yml::from_str(&raw).unwrap();
         assert_eq!(m.kind, Some(UnitKind::Contract));
         assert_eq!(m.phase.0, "P1");
     }
+
+    for group in ["domains", "plugins", "apps", "platform", "frontend", "infra"] {
+        for entry in std::fs::read_dir(root.join(group)).unwrap() {
+            let manifest_path = entry.unwrap().path().join("manifest.yaml");
+            let raw = std::fs::read_to_string(&manifest_path).unwrap();
+            let _: DomainManifest = serde_yml::from_str(&raw)
+                .unwrap_or_else(|e| panic!("failed {}: {e}", manifest_path.display()));
+        }
+    }
 }
```

#### 3. `contracts/plugin-abi/tests/abi_contracts.unit.rs` (drop unused import)
```diff
--- a/contracts/plugin-abi/tests/abi_contracts.unit.rs
+++ b/contracts/plugin-abi/tests/abi_contracts.unit.rs
@@ -1,4 +1,3 @@
-use std::collections::BTreeMap;
 use std::path::PathBuf;
 
 use kernel_ir::idl::lifecycle::CapabilitySpec;
```

*(Note: `AGENTS.md` wasn't in your directory paste—if it's not in repo root yet, `just bootstrap-verify` will fail on `AGENTS.md` missing `<!-- lasagna:begin -->` / `<!-- lasagna:end -->` / `## Negative Invariants`.)*

Run the 4 gates (`just bootstrap-verify && just dag-guard && just build && just test`). If all 4 pass, **P1 is complete.**

