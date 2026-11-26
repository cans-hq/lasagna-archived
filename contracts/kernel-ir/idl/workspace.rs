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
#[serde(deny_unknown_fields)]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PlatformTriple {
    #[serde(rename = "x86_64-unknown-linux-gnu")]
    X86_64UnknownLinuxGnu,
    #[serde(rename = "x86_64-unknown-linux-musl")]
    X86_64UnknownLinuxMusl,
    #[serde(rename = "aarch64-unknown-linux-gnu")]
    Aarch64UnknownLinuxGnu,
    #[serde(rename = "aarch64-apple-darwin")]
    Aarch64AppleDarwin,
    #[serde(rename = "x86_64-apple-darwin")]
    X86_64AppleDarwin,
    #[serde(rename = "x86_64-pc-windows-msvc")]
    X86_64PcWindowsMsvc,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LockedPlugin {
    pub id: String,
    pub source: SourceUri,
    pub sha256: [u8; 32],
    pub commit_sha: Option<String>,
    pub hooks: Vec<PluginHookKind>,
    pub capabilities: CapabilitySpec,
    pub platform_binaries: Option<BTreeMap<PlatformTriple, String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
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
#[serde(deny_unknown_fields)]
pub struct ReachabilitySpec {
    pub discovery: DiscoveryMode,
    #[serde(default)]
    pub entrypoint: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportedConstant {
    pub name: String,
    pub type_repr: String,
    pub value_repr: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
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
    pub const_decls: Vec<ExportedConstant>,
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
#[serde(deny_unknown_fields)]
pub struct ContractEpochPin {
    pub contract_id: ContractId,
    #[serde(default)]
    pub external_root: Option<String>,
    pub pinned_abi_hash: String,
    #[serde(default)]
    pub min_phase: Option<PhaseId>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LockfilePresetEntry {
    pub source: String,
    pub sha256: String,
    #[serde(default)]
    pub commit_sha: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LockfilePluginEntry {
    pub source: String,
    #[serde(default)]
    pub runtime: Option<String>,
    pub sha256: String,
    #[serde(default)]
    pub commit_sha: Option<String>,
    pub hooks: Vec<PluginHookKind>,
    pub capabilities: CapabilitySpec,
    #[serde(default)]
    pub platform_binaries: Option<BTreeMap<PlatformTriple, String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LockfileManifest {
    pub schema_version: u32,
    pub presets: BTreeMap<String, LockfilePresetEntry>,
    pub plugins: BTreeMap<String, LockfilePluginEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BaselineEntry {
    pub rule_id: String,
    pub file: PathBuf,
    pub normalized_ast_hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BaselineFile {
    pub schema_version: u32,
    pub entries: Vec<BaselineEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IndexedCommandSpec {
    pub name: String,
    pub about: String,
    pub plugin_id: String,
    pub supports_report: bool,
    pub supports_scope: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PluginIndex {
    pub schema_version: u32,
    pub commands: Vec<IndexedCommandSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TokenBudgetOverride {
    pub per_file: Option<u32>,
    pub agent_spec: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayerCapSpec {
    pub max_loc_per_unit: Option<u32>,
    pub max_files_per_layer: Option<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DomainManifest {
    pub id: DomainId,
    #[serde(default)]
    pub kind: Option<UnitKind>,
    pub language: String,
    pub contract_mode: ContractMode,
    #[serde(default)]
    pub implements: Option<ContractId>,
    pub reachability: ReachabilitySpec,
    #[serde(default)]
    pub allowed_layers: Option<Vec<LayerKind>>,
    #[serde(default)]
    pub layout: Option<LayoutOverride>,
    pub phase: PhaseId,
    #[serde(default)]
    pub published_anchor: Option<String>,
    #[serde(default)]
    pub token_budget: Option<TokenBudgetOverride>,
    #[serde(default)]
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
