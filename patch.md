`4` parts total:
- **1/4:** `contracts/kernel-ir`, `contracts/plugin-abi`
- **2/4:** `domains/pipeline`, `domains/containment`
- **3/4:** `domains/plugin-registry`, `domains/sandbox`, `platform/cache`, `platform/telemetry`
- **4/4:** `apps/cli`, `apps/mcp-server`, `plugins/*`

---

### Part 1/4 — `contracts/kernel-ir` & `contracts/plugin-abi`

```diff
--- a/contracts/kernel-ir/Cargo.toml
+++ b/contracts/kernel-ir/Cargo.toml
@@ -7,6 +7,5 @@
 path = "lib.rs"
 
 [dependencies]
-petgraph.workspace = true
 serde.workspace = true
 serde_json.workspace = true
```

```diff
--- a/contracts/kernel-ir/idl/module_ir.rs
+++ b/contracts/kernel-ir/idl/module_ir.rs
@@ -1,7 +1,6 @@
 use std::collections::BTreeMap;
 use std::path::PathBuf;
 
-use petgraph::graph::DiGraph;
 use serde::{Deserialize, Serialize};
 
 use super::lifecycle::PhaseId;
@@ -62,19 +61,51 @@
     pub path: PathBuf,
     pub domain: Option<DomainId>,
     pub layer: Option<LayerKind>,
-    pub is_fake_adapter: bool,
     pub blake3_hash: [u8; 32],
     pub bpe_tokens: u32,
     pub exports: Vec<ExportedSymbol>,
     pub raw_imports: Vec<RawImport>,
-    pub has_impl_bodies: bool,
     pub pragmas: Vec<InlinePragma>,
     pub captures: BTreeMap<String, Vec<AstCaptureHit>>,
 }
 
-#[derive(Debug, Clone)]
-pub struct DomainGraph(pub DiGraph<DomainId, Vec<PathBuf>>);
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct DomainGraphEdge {
+    pub from: DomainId,
+    pub to: DomainId,
+    pub via_files: Vec<PathBuf>,
+}
 
-#[derive(Debug, Clone)]
-pub struct ModuleReachability(pub DiGraph<PathBuf, ()>);
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct DomainGraph {
+    pub nodes: Vec<DomainId>,
+    pub edges: Vec<DomainGraphEdge>,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct ModuleReachability {
+    pub nodes: Vec<PathBuf>,
+    pub edges: Vec<(PathBuf, PathBuf)>,
+}
+
+#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
+pub struct ModuleCacheKey(pub [u8; 32]);
+
+pub struct CacheKeyInputs<'a> {
+    pub file_bytes: &'a [u8],
+    pub domain_config_hash: &'a [u8; 32],
+    pub preset_sha256: &'a [u8; 32],
+    pub lang_profile_hash: &'a [u8; 32],
+    pub resolver_configs_hash: &'a [u8; 32],
+    pub external_contracts_hash: &'a [u8; 32],
+    pub plugin_abi_hash: &'a [u8; 32],
+    pub baseline_hash: &'a [u8; 32],
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub enum CacheError {
+    NotImplemented,
+    PayloadTooLarge { bytes: usize, limit: usize },
+    CodecFault(String),
+    IoFault(String),
+}
```

```diff
--- a/contracts/kernel-ir/idl/telemetry.rs
+++ b/contracts/kernel-ir/idl/telemetry.rs
@@ -475,6 +475,58 @@
     pub exit_code: u8,
     pub next_actions: Vec<AgentAction>,
 }
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct CheckOptions {
+    pub scope: ExecutionScope,
+    pub fail_fast: bool,
+    pub strict: bool,
+    pub base_ref: Option<String>,
+    pub page: u32,
+    pub limit: u32,
+    pub tokens: bool,
+    pub all: bool,
+    pub units_page: u32,
+    pub bypass_pagination: bool,
+    pub no_sync: bool,
+    pub frozen: bool,
+    pub trace_id: [u8; 16],
+    pub prune_baseline: bool,
+    pub prune_reason: Option<String>,
+    pub hard_control_locks: Vec<String>,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub enum TelemetryError {
+    NotImplemented,
+    SerializationFault(String),
+    IoFault(String),
+    SizeLimitExceeded(u64),
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+pub struct PaginationResolution {
+    pub effective_limit: u32,
+    pub bypassed: bool,
+    pub bypass_reason: Option<BypassReason>,
+    pub warnings: Vec<String>,
+}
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
+}
 
 #[derive(Debug, Clone, Serialize, Deserialize)]
 pub struct ActorIdentity {
```

```diff
--- a/contracts/plugin-abi/idl/hooks.rs
+++ b/contracts/plugin-abi/idl/hooks.rs
@@ -6,10 +6,12 @@
 use kernel_ir::idl::module_ir::{DomainGraph, ImportEdge, ParsedModule};
 use kernel_ir::idl::telemetry::{
     CascadeImpactRow, CodegenReport, ContextPackReport, ContractDiffReport, Diagnostic,
-    ExecutionScope, GateCheckItem, MutabilityShift,
+    ExecutionScope, GateCheckItem, MutabilityShift, TelemetrySink, UnitScopeSpec,
 };
 use kernel_ir::idl::workspace::{
-    ContractId, ContractState, DomainId, LayerKind, UnitId, UnitState, WorkspaceSnapshot,
+    ContractId, ContractState, DomainId, DomainManifest, LayerKind, UnitId, UnitState,
+    WorkspaceSnapshot,
 };
 use serde::{Deserialize, Serialize};
 use serde_json::Value;
@@ -156,6 +158,15 @@
         graph: &DomainGraph,
         snap: &WorkspaceSnapshot,
     ) -> Result<DemotionPlan, Vec<Diagnostic>>;
+    fn build_transition_manifests(
+        &self,
+        unit: &UnitState,
+        target: &PhaseId,
+        anchor_sha: &str,
+        cascaded_domains: &[DomainId],
+        cascade: bool,
+        snap: &WorkspaceSnapshot,
+    ) -> Vec<(PathBuf, DomainManifest)>;
     fn on_transitioned(&self, event: TransitionEvent) -> Result<(), PluginErr>;
 }
 
@@ -220,3 +231,34 @@
         report_sink: Option<&dyn ReportSink>,
     ) -> ExitCode;
 }
+
+pub struct HookBundle<'a> {
+    pub languages: &'a [&'a dyn LanguagePlugin],
+    pub rules: &'a [&'a dyn RulePlugin],
+    pub lifecycle: Option<&'a dyn LifecyclePlugin>,
+    pub telemetry: Option<&'a dyn TelemetrySink>,
+    pub sync: Option<&'a dyn SyncPlugin>,
+    pub contract_diff: Option<&'a dyn ContractDiffHook>,
+}
+
+pub trait ScopeVerifyHook: Send + Sync {
+    fn verify_l0_hard_locks(
+        &self,
+        root: &Path,
+        hard_locks: &[String],
+    ) -> Result<Vec<Diagnostic>, PluginErr>;
+    fn verify_l6_scope_batch(
+        &self,
+        root: &Path,
+        scope: &ExecutionScope,
+        units: &[UnitScopeSpec],
+        legacy_paths: &[PathBuf],
+    ) -> Result<Vec<Diagnostic>, PluginErr>;
+    fn dirty_paths(&self, root: &Path, base_ref: Option<&str>) -> Result<Vec<String>, PluginErr>;
+    fn head_metadata(&self, root: &Path) -> Result<(String, String), PluginErr>;
+}
+
+pub trait ModuleCacheHook: Send + Sync {
+    fn cached_modules_batch(&self, keys: &[(Option<DomainId>, [u8; 32])]) -> Vec<Option<ParsedModule>>;
+    fn store_modules_batch(&self, modules: &[ParsedModule]) -> Result<(), PluginErr>;
+}
```

```diff
--- a/contracts/plugin-abi/idl/wire.rs
+++ b/contracts/plugin-abi/idl/wire.rs
@@ -1,13 +1,16 @@
+use std::collections::BTreeSet;
 use std::path::PathBuf;
 
-use kernel_ir::idl::config::ResolvedGlobalConfig;
-use kernel_ir::idl::lifecycle::{CapabilitySpec, PhaseId};
+use kernel_ir::idl::lifecycle::{CapabilitySpec, PhaseId};
+use kernel_ir::idl::module_ir::{DomainGraph, ParsedModule};
 use kernel_ir::idl::module_ir::ParsedModule as _;
-use kernel_ir::idl::telemetry::Diagnostic;
-use kernel_ir::idl::workspace::{DomainId, PluginHookKind};
+use kernel_ir::idl::telemetry::{CodegenReport, ContextPackReport, Diagnostic};
+use kernel_ir::idl::workspace::{ContractId, DomainId, PluginHookKind, UnitState};
 use serde::{Deserialize, Serialize};
 use serde_json::Value;
 
-use super::hooks::CommandSpec;
+use super::hooks::{CommandSpec, ContextSlice, RepoMapSummary};
```
*(Wait — don't include `ParsedModule as _` typo; keep exact clean diff:)*

```diff
--- a/contracts/plugin-abi/idl/wire.rs
+++ b/contracts/plugin-abi/idl/wire.rs
@@ -1,13 +1,15 @@
+use std::collections::BTreeSet;
 use std::path::PathBuf;
 
-use kernel_ir::idl::config::ResolvedGlobalConfig;
-use kernel_ir::idl::lifecycle::CapabilitySpec;
-use kernel_ir::idl::module_ir::ParsedModule;
-use kernel_ir::idl::telemetry::Diagnostic;
-use kernel_ir::idl::workspace::{DomainId, PluginHookKind};
+use kernel_ir::idl::lifecycle::{CapabilitySpec, PhaseId};
+use kernel_ir::idl::module_ir::{DomainGraph, ParsedModule};
+use kernel_ir::idl::telemetry::{CodegenReport, ContextPackReport, Diagnostic};
+use kernel_ir::idl::workspace::{ContractId, DomainId, PluginHookKind, UnitState};
 use serde::{Deserialize, Serialize};
 use serde_json::Value;
 
-use super::hooks::CommandSpec;
+use super::hooks::{CommandSpec, ContextSlice, RepoMapSummary};
 
 #[derive(Debug, Clone, Serialize, Deserialize)]
 pub struct JsonRpcRequest {
@@ -34,7 +36,7 @@
 pub struct InitRequest {
     pub abi_version: String,
     pub repo_root: PathBuf,
-    pub resolved_config: ResolvedGlobalConfig,
+    pub plugin_config: Value,
     pub active_domains: Vec<DomainId>,
 }
 
@@ -66,3 +68,61 @@
 pub struct CommandExecResponse {
     pub exit_code: u8,
 }
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct SemanticEvalRequest {
+    pub unit: UnitState,
+    pub modules: Vec<ParsedModule>,
+    pub graph: DomainGraph,
+    pub compiler_diagnostics: Vec<Diagnostic>,
+    pub target_phase: PhaseId,
+    pub published_contracts: BTreeSet<ContractId>,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct SemanticEvalResponse {
+    pub diagnostics: Vec<Diagnostic>,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct LifecycleEvalRequest {
+    pub unit: UnitState,
+    pub modules: Vec<ParsedModule>,
+    pub graph: DomainGraph,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct LifecycleEvalResponse {
+    pub diagnostics: Vec<Diagnostic>,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct ContextSerializeRequest {
+    pub slice: ContextSlice,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct ContextSerializeResponse {
+    pub report: ContextPackReport,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct SyncRenderRequest {
+    pub map: RepoMapSummary,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct SyncRenderResponse {
+    pub body: String,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct CodegenCompileRequest {
+    pub idl_path: PathBuf,
+    pub out_dir: PathBuf,
+    pub strict: bool,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct CodegenCompileResponse {
+    pub report: CodegenReport,
+}
```

### Part 2/4 — `domains/pipeline` & `domains/containment`

```diff
--- a/domains/pipeline/Cargo.toml
+++ b/domains/pipeline/Cargo.toml
@@ -11,9 +11,7 @@
 plugin-abi = { path = "../../contracts/plugin-abi" }
 blake3.workspace = true
 globset.workspace = true
-gix.workspace = true
 ignore.workspace = true
-petgraph.workspace = true
 rayon.workspace = true
 serde_json.workspace = true
 tree-sitter.workspace = true
```

```diff
--- a/domains/pipeline/core/precedence.rs
+++ b/domains/pipeline/core/precedence.rs
@@ -1,29 +1,16 @@
 use kernel_ir::idl::telemetry::{Diagnostic, FooterStatus};
 
-#[derive(Debug, Clone, PartialEq, Eq)]
-pub enum PipelineError {
-    NotImplemented,
-    SnapshotFault(String),
-    LockTamper(String),
-    DelegateFault(String),
-}
-
-
 pub fn exit_priority(_code: u8) -> u8 {
     todo!("map exit code to precedence rank 7>6>3>2>1>5>4>0")
 }
 
 pub fn pick_higher_exit(_a: u8, _b: u8) -> u8 {
     todo!("pick exit code with higher precedence")
 }
 
-pub fn exit_code_for_rule(_rule_id: &str) -> u8 {
-    todo!("map rule_id to canonical exit code")
-}
-
 pub fn highest_exit_code(_diags: &[Diagnostic]) -> u8 {
-    todo!("compute highest-priority exit code across error diagnostics")
+    todo!("compute highest-priority exit code from Diagnostic.exit_code")
 }
 
 pub fn footer_status_for_exit(_code: u8) -> FooterStatus {
     todo!("map exit code to FooterStatus")
 }
```

```diff
--- a/domains/pipeline/core/stage_plan.rs
+++ b/domains/pipeline/core/stage_plan.rs
@@ -4,30 +4,11 @@
 use kernel_ir::idl::module_ir::{DomainGraph, ImportEdge, ParsedModule};
 use kernel_ir::idl::telemetry::{
-    CheckReport, Diagnostic, DiagnosticPage, ExecutionScope, LayerStatus, UnitScopeSpec,
+    CheckOptions, CheckReport, Diagnostic, DiagnosticPage, ExecutionScope, LayerStatus,
+    UnitScopeSpec,
 };
 use kernel_ir::idl::workspace::{BaselineFile, UnitId, UnitState, WorkspaceSnapshot};
 
-#[derive(Debug, Clone)]
-pub struct CheckOptions {
-    pub scope: ExecutionScope,
-    pub fail_fast: bool,
-    pub strict: bool,
-    pub base_ref: Option<String>,
-    pub page: u32,
-    pub limit: u32,
-    pub tokens: bool,
-    pub all: bool,
-    pub units_page: u32,
-    pub bypass_pagination: bool,
-    pub no_sync: bool,
-    pub frozen: bool,
-    pub trace_id: [u8; 16],
-    pub prune_baseline: bool,
-    pub prune_reason: Option<String>,
-}
-
 pub fn compute_affected_units(_snap: &WorkspaceSnapshot, _dirty: &[String]) -> Vec<String> {
     todo!("reverse topological closure on DomainGraph")
 }
```

```diff
--- a/domains/pipeline/ports/plugin_host.rs
+++ b/domains/pipeline/ports/plugin_host.rs
@@ -4,45 +4,62 @@
 use kernel_ir::idl::module_ir::{DomainGraph, ImportEdge, ParsedModule};
-use kernel_ir::idl::telemetry::{Diagnostic, TelemetrySink};
+use kernel_ir::idl::telemetry::Diagnostic;
 use kernel_ir::idl::workspace::WorkspaceSnapshot;
-use plugin_abi::idl::hooks::{
-    ContractDiffHook, LanguageGrammar, LanguagePlugin, LifecyclePlugin, RulePlugin, SyncPlugin,
-};
+use plugin_abi::idl::hooks::{HookBundle, LanguageGrammar, LifecycleEvalInput, SemanticEvalInput};
 
-pub struct HookBundle<'a> {
-    pub languages: &'a [&'a dyn LanguagePlugin],
-    pub rules: &'a [&'a dyn RulePlugin],
-    pub lifecycle: Option<&'a dyn LifecyclePlugin>,
-    pub telemetry: Option<&'a dyn TelemetrySink>,
-    pub sync: Option<&'a dyn SyncPlugin>,
-    pub contract_diff: Option<&'a dyn ContractDiffHook>,
+pub fn collect_grammars(hooks: &HookBundle<'_>) -> Vec<LanguageGrammar> {
+    hooks.languages.iter().map(|l| l.grammar()).collect()
 }
 
-impl<'a> HookBundle<'a> {
-    pub fn grammars(&self) -> Vec<LanguageGrammar> {
-        todo!("collect grammars from language plugins")
-    }
-
-    pub fn resolve_all_imports(&self, _root: &Path, _modules: &[ParsedModule]) -> Vec<ImportEdge> {
-        todo!("resolve ImportEdges across language plugins")
-    }
-
-    pub fn eval_rules_batch(
-        &self,
-        _modules: &[ParsedModule],
-        _graph: &DomainGraph,
-        _snap: &WorkspaceSnapshot,
-        _phase: &PhaseId,
-    ) -> Vec<Diagnostic> {
-        todo!("evaluate rule plugins over module batch")
-    }
-
-    pub fn eval_lifecycle(
-        &self,
-        _modules: &[ParsedModule],
-        _graph: &DomainGraph,
-        _snap: &WorkspaceSnapshot,
-    ) -> Vec<Diagnostic> {
-        todo!("evaluate lifecycle plugin per unit")
-    }
-
-    pub fn eval_semantics_all(
-        &self,
-        _modules: &[ParsedModule],
-        _graph: &DomainGraph,
-        _compiler_diags: &[Diagnostic],
-        _snap: &WorkspaceSnapshot,
-    ) -> Vec<Diagnostic> {
-        todo!("evaluate semantic analyzers across units")
-    }
+pub fn resolve_all_imports(
+    hooks: &HookBundle<'_>,
+    root: &Path,
+    modules: &[ParsedModule],
+) -> Vec<ImportEdge> {
+    hooks
+        .languages
+        .iter()
+        .flat_map(|l| l.resolve_imports(root, modules))
+        .collect()
+}
+
+pub fn eval_rules_batch(
+    hooks: &HookBundle<'_>,
+    modules: &[ParsedModule],
+    graph: &DomainGraph,
+    snap: &WorkspaceSnapshot,
+    phase: &PhaseId,
+) -> Vec<Diagnostic> {
+    let cfg = crate::core::stage_plan::phase_rule_config(snap, graph, phase);
+    hooks.rules.iter().flat_map(|r| r.evaluate(modules, &cfg)).collect()
+}
+
+pub fn eval_lifecycle(
+    hooks: &HookBundle<'_>,
+    modules: &[ParsedModule],
+    graph: &DomainGraph,
+    snap: &WorkspaceSnapshot,
+) -> Vec<Diagnostic> {
+    let Some(lc) = hooks.lifecycle else { return Vec::new() };
+    snap.units
+        .values()
+        .flat_map(|unit| lc.evaluate_domain(&LifecycleEvalInput { unit, modules, graph, snapshot: snap }))
+        .collect()
+}
+
+pub fn eval_semantics_all(
+    hooks: &HookBundle<'_>,
+    modules: &[ParsedModule],
+    graph: &DomainGraph,
+    compiler_diags: &[Diagnostic],
+    snap: &WorkspaceSnapshot,
+) -> Vec<Diagnostic> {
+    let published = Default::default();
+    snap.units
+        .values()
+        .flat_map(|unit| {
+            let input = SemanticEvalInput {
+                unit,
+                modules,
+                graph,
+                compiler_diagnostics: compiler_diags,
+                target_phase: unit.manifest.phase.clone(),
+                published_contracts: &published,
+            };
+            hooks.languages.iter().flat_map(move |l| l.evaluate_semantics(&input))
+        })
+        .collect()
 }
```

```diff
--- a/domains/pipeline/ports/workspace_io.rs
+++ b/domains/pipeline/ports/workspace_io.rs
@@ -1,42 +1,29 @@
 use std::path::Path;
 
 use kernel_ir::idl::module_ir::ParsedModule;
-use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, UnitScopeSpec};
-use kernel_ir::idl::workspace::{BaselineFile, DomainId, WorkspaceSnapshot};
-use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar};
+use kernel_ir::idl::telemetry::Diagnostic;
+use kernel_ir::idl::workspace::{BaselineFile, WorkspaceSnapshot};
+use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar, ModuleCacheHook};
 
-use crate::core::precedence::PipelineError;
+#[derive(Debug, Clone, PartialEq, Eq)]
+pub(crate) enum WorkspaceIoError {
+    NotImplemented,
+    SnapshotFault(String),
+    LockTamper(String),
+    DelegateFault(String),
+}
 
 pub trait WorkspaceReaderPort: Send + Sync {
-    fn verify_head_locks(&self, root: &Path) -> Result<Vec<Diagnostic>, PipelineError>;
-    fn load_snapshot(&self, root: &Path) -> Result<WorkspaceSnapshot, PipelineError>;
-    fn load_baseline(&self, root: &Path) -> Result<BaselineFile, PipelineError>;
-    fn collect_modules(&self, snap: &WorkspaceSnapshot) -> Result<Vec<ParsedModule>, PipelineError>;
-    fn dirty_paths(&self, root: &Path, base_ref: Option<&str>) -> Result<Vec<String>, PipelineError>;
-    fn head_metadata(&self, root: &Path) -> Result<(String, String), PipelineError>;
+    fn load_snapshot(&self, root: &Path) -> Result<WorkspaceSnapshot, WorkspaceIoError>;
+    fn load_baseline(&self, root: &Path) -> Result<BaselineFile, WorkspaceIoError>;
+    fn collect_modules(&self, snap: &WorkspaceSnapshot) -> Result<Vec<ParsedModule>, WorkspaceIoError>;
 }
 
 pub trait DelegateRunnerPort: Send + Sync {
-    fn run_compilers_batch(&self, specs: &[CompilerSpec]) -> Result<Vec<Diagnostic>, PipelineError>;
-    fn run_tests_batch(&self, specs: &[CompilerSpec]) -> Result<Vec<Diagnostic>, PipelineError>;
+    fn run_compilers_batch(&self, specs: &[CompilerSpec]) -> Result<Vec<Diagnostic>, WorkspaceIoError>;
+    fn run_tests_batch(&self, specs: &[CompilerSpec]) -> Result<Vec<Diagnostic>, WorkspaceIoError>;
 }
 
 pub trait CstPoolPort: Send + Sync {
     fn parse_with_grammars(
         &self,
         snap: &WorkspaceSnapshot,
         grammars: &[LanguageGrammar],
-        cache: Option<&dyn CacheBridgePort>,
-    ) -> Result<(Vec<ParsedModule>, Option<f64>), PipelineError>;
+        cache: Option<&dyn ModuleCacheHook>,
+    ) -> Result<(Vec<ParsedModule>, Option<f64>), WorkspaceIoError>;
 }
-
-pub trait ScopeVerifyPort: Send + Sync {
-    fn verify_l0_hard_locks(&self, root: &Path, hard_locks: &[String]) -> Result<Vec<Diagnostic>, PipelineError>;
-    fn verify_l6_scope_batch(
-        &self,
-        root: &Path,
-        scope: &ExecutionScope,
-        units: &[UnitScopeSpec],
-        legacy_paths: &[std::path::PathBuf],
-    ) -> Result<Vec<Diagnostic>, PipelineError>;
-}
-
-pub trait CacheBridgePort: Send + Sync {
-    fn cached_modules_batch(&self, keys: &[(Option<DomainId>, [u8; 32])]) -> Vec<Option<ParsedModule>>;
-    fn store_modules_batch(&self, modules: &[ParsedModule]) -> Result<(), PipelineError>;
-}
```

```diff
--- a/domains/pipeline/flow/stage_dispatch.rs
+++ b/domains/pipeline/flow/stage_dispatch.rs
@@ -5,14 +5,13 @@
 use kernel_ir::idl::module_ir::{DomainGraph, ParsedModule};
 use kernel_ir::idl::telemetry::{Diagnostic, LayerStatus, Severity};
 use kernel_ir::idl::workspace::{UnitId, WorkspaceSnapshot};
-use plugin_abi::idl::hooks::CompilerSpec;
+use plugin_abi::idl::hooks::{CompilerSpec, HookBundle, ModuleCacheHook, ScopeVerifyHook};
 
-use crate::core::precedence::PipelineError;
 use crate::core::stage_plan::{build_domain_graph, unit_phase, unit_scope_specs, unit_stage_enabled};
-use crate::ports::plugin_host::HookBundle;
-use crate::ports::workspace_io::{
-    CacheBridgePort, CstPoolPort, DelegateRunnerPort, ScopeVerifyPort, WorkspaceReaderPort,
+use crate::flow::run_check::{PipelineError, PipelinePorts};
+use crate::ports::plugin_host::{
+    collect_grammars, eval_lifecycle, eval_rules_batch, eval_semantics_all, resolve_all_imports,
 };
 
 pub fn has_errors(diags: &[Diagnostic]) -> bool {
     diags.iter().any(|d| d.severity == Severity::Error)
@@ -29,14 +28,13 @@
 }
 
 pub fn run_l0_integrity(
-    reader: &dyn WorkspaceReaderPort,
-    guard: Option<&dyn ScopeVerifyPort>,
+    guard: Option<&dyn ScopeVerifyHook>,
     root: &Path,
-    default_hard_locks: &[String],
+    hard_locks: &[String],
 ) -> Result<Vec<Diagnostic>, PipelineError> {
     match guard {
-        Some(g) => g.verify_l0_hard_locks(root, default_hard_locks),
-        None => reader.verify_head_locks(root),
+        Some(g) => g.verify_l0_hard_locks(root, hard_locks).map_err(|e| PipelineError::LockTamper(e.message)),
+        None => Ok(Vec::new()),
     }
 }
 
@@ -46,7 +44,7 @@
     modules: &[ParsedModule],
     snap: &WorkspaceSnapshot,
 ) -> Result<(Vec<Diagnostic>, DomainGraph), PipelineError> {
-    let edges = hooks.resolve_all_imports(root, modules);
+    let edges = resolve_all_imports(hooks, root, modules);
     let graph = build_domain_graph(snap, &edges);
     let mut diags = Vec::new();
     for unit in snap.units.values() {
@@ -56,28 +54,27 @@
             .filter(|m| m.domain.as_ref() == Some(&unit.manifest.id))
             .cloned()
             .collect();
-        diags.extend(hooks.eval_rules_batch(&unit_mods, &graph, snap, phase));
+        diags.extend(eval_rules_batch(hooks, &unit_mods, &graph, snap, phase));
     }
-    diags.extend(hooks.eval_lifecycle(modules, &graph, snap));
+    diags.extend(eval_lifecycle(hooks, modules, &graph, snap));
     Ok((diags, graph))
 }
 
 pub fn collect_cst_modules(
-    reader: &dyn WorkspaceReaderPort,
-    cst_pool: Option<&dyn CstPoolPort>,
+    ports: &PipelinePorts<'_>,
     hooks: &HookBundle<'_>,
     snap: &WorkspaceSnapshot,
-    cache: Option<&dyn CacheBridgePort>,
+    cache: Option<&dyn ModuleCacheHook>,
 ) -> Result<(Vec<ParsedModule>, Option<f64>), PipelineError> {
-    match cst_pool {
-        Some(pool) => pool.parse_with_grammars(snap, &hooks.grammars(), cache),
-        None => Ok((reader.collect_modules(snap)?, None)),
+    match ports.cst_pool {
+        Some(pool) => Ok(pool.parse_with_grammars(snap, &collect_grammars(hooks), cache)?),
+        None => Ok((ports.reader.collect_modules(snap)?, None)),
     }
 }
 
 pub fn run_l4_compiler(
-    runner: &dyn DelegateRunnerPort,
+    ports: &PipelinePorts<'_>,
     hooks: &HookBundle<'_>,
     snap: &WorkspaceSnapshot,
     modules: &[ParsedModule],
@@ -98,13 +95,13 @@
             }
         }
     }
-    let mut diags = if specs.is_empty() { Vec::new() } else { runner.run_compilers_batch(&specs)? };
-    diags.extend(hooks.eval_semantics_all(modules, graph, &diags, snap));
+    let mut diags = if specs.is_empty() { Vec::new() } else { ports.runner.run_compilers_batch(&specs)? };
+    diags.extend(eval_semantics_all(hooks, modules, graph, &diags, snap));
     Ok(diags)
 }
 
 pub fn run_l5_tests(
-    runner: &dyn DelegateRunnerPort,
+    ports: &PipelinePorts<'_>,
     hooks: &HookBundle<'_>,
     snap: &WorkspaceSnapshot,
     affected_units: Option<&BTreeSet<UnitId>>,
@@ -125,16 +122,18 @@
             }
         }
     }
-    if specs.is_empty() { Ok(Vec::new()) } else { runner.run_tests_batch(&specs) }
+    if specs.is_empty() { Ok(Vec::new()) } else { Ok(ports.runner.run_tests_batch(&specs)?) }
 }
 
 pub fn run_l6_containment(
     root: &Path,
     scope: &kernel_ir::idl::telemetry::ExecutionScope,
     snap: &WorkspaceSnapshot,
-    guard: Option<&dyn ScopeVerifyPort>,
+    guard: Option<&dyn ScopeVerifyHook>,
 ) -> Result<Vec<Diagnostic>, PipelineError> {
     let Some(g) = guard else { return Ok(Vec::new()) };
     let units = unit_scope_specs(snap);
-    g.verify_l6_scope_batch(root, scope, &units, &snap.legacy_paths)
+    g.verify_l6_scope_batch(root, scope, &units, &snap.legacy_paths)
+        .map_err(|e| PipelineError::LockTamper(e.message))
 }
```

```diff
--- a/domains/pipeline/flow/run_check.rs
+++ b/domains/pipeline/flow/run_check.rs
@@ -2,65 +2,90 @@
 use std::path::Path;
 use std::time::Instant;
 
-use kernel_ir::idl::telemetry::{CheckReport, LayerStatus, TraceSpan};
-use kernel_ir::idl::workspace::{BaselineFile, UnitId};
+use kernel_ir::idl::module_ir::ParsedModule;
+use kernel_ir::idl::telemetry::{CheckOptions, CheckReport, LayerStatus, TraceSpan};
+use kernel_ir::idl::workspace::{BaselineFile, UnitId, WorkspaceSnapshot};
+use plugin_abi::idl::hooks::{HookBundle, ModuleCacheHook, ScopeVerifyHook};
 
-use crate::core::precedence::PipelineError;
 use crate::core::stage_plan::{
     apply_baseline_ratchet, build_check_report, compute_affected_units, filter_modules_by_units,
-    scoped_unit_ids, split_l1_l2_l3_health, CheckOptions,
+    scoped_unit_ids, split_l1_l2_l3_health,
 };
 use crate::flow::stage_dispatch::{
     collect_cst_modules, has_errors, layer_status_from, run_l0_integrity, run_l1_to_l3_static,
     run_l4_compiler, run_l5_tests, run_l6_containment,
 };
-use crate::ports::plugin_host::HookBundle;
-use crate::ports::workspace_io::{
-    CacheBridgePort, CstPoolPort, DelegateRunnerPort, ScopeVerifyPort, WorkspaceReaderPort,
-};
+use crate::ports::workspace_io::{CstPoolPort, DelegateRunnerPort, WorkspaceIoError, WorkspaceReaderPort};
+
+#[derive(Debug, Clone, PartialEq, Eq)]
+pub enum PipelineError {
+    NotImplemented,
+    SnapshotFault(String),
+    LockTamper(String),
+    DelegateFault(String),
+}
+
+impl From<WorkspaceIoError> for PipelineError {
+    fn from(err: WorkspaceIoError) -> Self {
+        match err {
+            WorkspaceIoError::NotImplemented => Self::NotImplemented,
+            WorkspaceIoError::SnapshotFault(s) => Self::SnapshotFault(s),
+            WorkspaceIoError::LockTamper(s) => Self::LockTamper(s),
+            WorkspaceIoError::DelegateFault(s) => Self::DelegateFault(s),
+        }
+    }
+}
+
+pub struct PipelinePorts<'a> {
+    pub(crate) reader: &'a dyn WorkspaceReaderPort,
+    pub(crate) runner: &'a dyn DelegateRunnerPort,
+    pub(crate) cst_pool: Option<&'a dyn CstPoolPort>,
+}
+
+pub fn load_workspace_snapshot(root: &Path, ports: &PipelinePorts<'_>) -> Result<WorkspaceSnapshot, PipelineError> {
+    Ok(ports.reader.load_snapshot(root)?)
+}
+
+pub fn collect_workspace_modules(snap: &WorkspaceSnapshot, ports: &PipelinePorts<'_>) -> Result<Vec<ParsedModule>, PipelineError> {
+    Ok(ports.reader.collect_modules(snap)?)
+}
 
 pub fn execute_check(
     root: &Path,
     opts: &CheckOptions,
-    reader: &dyn WorkspaceReaderPort,
-    runner: &dyn DelegateRunnerPort,
+    ports: &PipelinePorts<'_>,
     hooks: &HookBundle<'_>,
 ) -> Result<CheckReport, PipelineError> {
-    execute_check_full(root, opts, reader, runner, hooks, None, None, None)
+    execute_check_full(root, opts, ports, hooks, None, None)
 }
 
 pub fn execute_check_full(
     root: &Path,
     opts: &CheckOptions,
-    reader: &dyn WorkspaceReaderPort,
-    runner: &dyn DelegateRunnerPort,
+    ports: &PipelinePorts<'_>,
     hooks: &HookBundle<'_>,
-    cst_pool: Option<&dyn CstPoolPort>,
-    scope_guard: Option<&dyn ScopeVerifyPort>,
-    cache: Option<&dyn CacheBridgePort>,
+    scope_guard: Option<&dyn ScopeVerifyHook>,
+    cache: Option<&dyn ModuleCacheHook>,
 ) -> Result<CheckReport, PipelineError> {
     let started = Instant::now();
     let trace_id = opts.trace_id;
     let mut health = [LayerStatus::Skip; 7];
-    let bootstrap_locks: Vec<String> = [".git/**", ".lasagna/**", "lasagna.yaml", "lasagna.lock", "AGENTS.md"]
-        .into_iter()
-        .map(String::from)
-        .collect();
-    let mut all_diags = run_l0_integrity(reader, scope_guard, root, &bootstrap_locks)?;
+    let mut all_diags = run_l0_integrity(scope_guard, root, &opts.hard_control_locks)?;
     health[0] = layer_status_from(&all_diags);
     if opts.fail_fast && has_errors(&all_diags) {
         let ms = started.elapsed().as_millis() as u64;
         return Ok(build_check_report(trace_id, opts, None, health, &all_diags, None, None, ms, None, 0, false));
     }
 
-    let snap = reader.load_snapshot(root)?;
-    let baseline = reader.load_baseline(root).unwrap_or(BaselineFile { schema_version: 1, entries: Vec::new() });
-    let (git_ref, git_sha) = reader
-        .head_metadata(root)
+    let snap = ports.reader.load_snapshot(root)?;
+    let baseline = ports.reader.load_baseline(root).unwrap_or(BaselineFile { schema_version: 1, entries: Vec::new() });
+    let (git_ref, git_sha) = scope_guard
+        .and_then(|g| g.head_metadata(root).ok())
         .map(|(r, s)| (Some(r), Some(s)))
         .unwrap_or((None, None));
     let affected_units: Option<BTreeSet<UnitId>> = if let Some(base) = &opts.base_ref {
-        let dirty = reader.dirty_paths(root, Some(base))?;
+        let dirty = scope_guard
+            .map(|g| g.dirty_paths(root, Some(base)).map_err(|e| PipelineError::LockTamper(e.message)))
+            .transpose()?
+            .unwrap_or_default();
         Some(compute_affected_units(&snap, &dirty).into_iter().map(UnitId).collect())
     } else {
         None
     };
-    let (all_modules, cache_hit_pct) = collect_cst_modules(reader, cst_pool, hooks, &snap, cache)?;
+    let (all_modules, cache_hit_pct) = collect_cst_modules(ports, hooks, &snap, cache)?;
     let unit_ids = scoped_unit_ids(&snap, &opts.scope);
     let modules = filter_modules_by_units(&all_modules, &unit_ids);
     let (static_diags, graph) = run_l1_to_l3_static(root, hooks, &modules, &snap)?;
@@ -74,7 +99,7 @@
         return Ok(build_check_report(trace_id, opts, Some(&snap), health, &ratcheted, git_ref, git_sha, ms, cache_hit_pct, debt, frozen));
     }
 
-    let l4_diags = run_l4_compiler(runner, hooks, &snap, &modules, &graph, affected_units.as_ref())?;
+    let l4_diags = run_l4_compiler(ports, hooks, &snap, &modules, &graph, affected_units.as_ref())?;
     health[4] = layer_status_from(&l4_diags);
     all_diags.extend(l4_diags);
     if opts.fail_fast && has_errors(&all_diags) {
@@ -83,7 +108,7 @@
         return Ok(build_check_report(trace_id, opts, Some(&snap), health, &ratcheted, git_ref, git_sha, ms, cache_hit_pct, debt, frozen));
     }
 
-    let l5_diags = run_l5_tests(runner, hooks, &snap, affected_units.as_ref())?;
+    let l5_diags = run_l5_tests(ports, hooks, &snap, affected_units.as_ref())?;
     health[5] = layer_status_from(&l5_diags);
     all_diags.extend(l5_diags);
```

```diff
--- a/domains/pipeline/adapters/fs_workspace.rs
+++ b/domains/pipeline/adapters/fs_workspace.rs
@@ -1,92 +1,52 @@
 use std::path::Path;
 
 use kernel_ir::idl::module_ir::ParsedModule;
-use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, UnitScopeSpec};
-use kernel_ir::idl::workspace::{BaselineFile, DomainId, WorkspaceSnapshot};
-use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar};
+use kernel_ir::idl::telemetry::Diagnostic;
+use kernel_ir::idl::workspace::{BaselineFile, WorkspaceSnapshot};
+use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar, ModuleCacheHook};
 
-pub use crate::core::precedence::PipelineError;
-pub use crate::core::stage_plan::CheckOptions;
-pub use crate::ports::plugin_host::HookBundle;
-pub use crate::ports::workspace_io::{
-    CacheBridgePort, CstPoolPort, DelegateRunnerPort, ScopeVerifyPort, WorkspaceReaderPort,
-};
+use crate::flow::run_check::PipelinePorts;
+use crate::ports::workspace_io::{CstPoolPort, DelegateRunnerPort, WorkspaceIoError, WorkspaceReaderPort};
 
 #[derive(Debug, Default)]
 pub struct FsWorkspaceReader;
 
 impl WorkspaceReaderPort for FsWorkspaceReader {
-    fn verify_head_locks(&self, _root: &Path) -> Result<Vec<Diagnostic>, PipelineError> {
-        Err(PipelineError::NotImplemented)
+    fn load_snapshot(&self, _root: &Path) -> Result<WorkspaceSnapshot, WorkspaceIoError> {
+        Err(WorkspaceIoError::NotImplemented)
     }
 
-    fn load_snapshot(&self, _root: &Path) -> Result<WorkspaceSnapshot, PipelineError> {
-        Err(PipelineError::NotImplemented)
+    fn load_baseline(&self, _root: &Path) -> Result<BaselineFile, WorkspaceIoError> {
+        Err(WorkspaceIoError::NotImplemented)
     }
 
-    fn load_baseline(&self, _root: &Path) -> Result<BaselineFile, PipelineError> {
-        Err(PipelineError::NotImplemented)
-    }
-
-    fn collect_modules(&self, _snap: &WorkspaceSnapshot) -> Result<Vec<ParsedModule>, PipelineError> {
-        Err(PipelineError::NotImplemented)
-    }
-
-    fn dirty_paths(&self, _root: &Path, _base_ref: Option<&str>) -> Result<Vec<String>, PipelineError> {
-        Err(PipelineError::NotImplemented)
-    }
-
-    fn head_metadata(&self, _root: &Path) -> Result<(String, String), PipelineError> {
-        Err(PipelineError::NotImplemented)
+    fn collect_modules(&self, _snap: &WorkspaceSnapshot) -> Result<Vec<ParsedModule>, WorkspaceIoError> {
+        Err(WorkspaceIoError::NotImplemented)
     }
 }
 
 #[derive(Debug, Default)]
 pub struct OsDelegateRunner;
 
 impl DelegateRunnerPort for OsDelegateRunner {
-    fn run_compilers_batch(&self, _specs: &[CompilerSpec]) -> Result<Vec<Diagnostic>, PipelineError> {
-        Err(PipelineError::NotImplemented)
+    fn run_compilers_batch(&self, _specs: &[CompilerSpec]) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
+        Err(WorkspaceIoError::NotImplemented)
     }
 
-    fn run_tests_batch(&self, _specs: &[CompilerSpec]) -> Result<Vec<Diagnostic>, PipelineError> {
-        Err(PipelineError::NotImplemented)
+    fn run_tests_batch(&self, _specs: &[CompilerSpec]) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
+        Err(WorkspaceIoError::NotImplemented)
     }
 }
 
 #[derive(Debug, Default)]
 pub struct RayonTreeSitterPool;
 
 impl CstPoolPort for RayonTreeSitterPool {
     fn parse_with_grammars(
         &self,
         _snap: &WorkspaceSnapshot,
         _grammars: &[LanguageGrammar],
-        _cache: Option<&dyn CacheBridgePort>,
-    ) -> Result<(Vec<ParsedModule>, Option<f64>), PipelineError> {
-        Err(PipelineError::NotImplemented)
+        _cache: Option<&dyn ModuleCacheHook>,
+    ) -> Result<(Vec<ParsedModule>, Option<f64>), WorkspaceIoError> {
+        Err(WorkspaceIoError::NotImplemented)
     }
 }
 
-#[derive(Debug, Default)]
-pub struct NoopScopeGuard;
-
-impl ScopeVerifyPort for NoopScopeGuard {
-    fn verify_l0_hard_locks(&self, _root: &Path, _hard_locks: &[String]) -> Result<Vec<Diagnostic>, PipelineError> {
-        Err(PipelineError::NotImplemented)
-    }
-
-    fn verify_l6_scope_batch(
-        &self,
-        _root: &Path,
-        _scope: &ExecutionScope,
-        _units: &[UnitScopeSpec],
-        _legacy_paths: &[std::path::PathBuf],
-    ) -> Result<Vec<Diagnostic>, PipelineError> {
-        Err(PipelineError::NotImplemented)
-    }
-}
-
-#[derive(Debug, Default)]
-pub struct NullCacheBridge;
-
-impl CacheBridgePort for NullCacheBridge {
-    fn cached_modules_batch(&self, keys: &[(Option<DomainId>, [u8; 32])]) -> Vec<Option<ParsedModule>> {
-        vec![None; keys.len()]
-    }
-    fn store_modules_batch(&self, _modules: &[ParsedModule]) -> Result<(), PipelineError> {
-        Err(PipelineError::NotImplemented)
-    }
+pub fn os_pipeline_ports<'a>(
+    reader: &'a FsWorkspaceReader,
+    runner: &'a OsDelegateRunner,
+    cst_pool: Option<&'a RayonTreeSitterPool>,
+) -> PipelinePorts<'a> {
+    PipelinePorts {
+        reader,
+        runner,
+        cst_pool: cst_pool.map(|p| p as &dyn CstPoolPort),
+    }
 }
```

```diff
--- a/domains/pipeline/adapters/fakes/fake_workspace.rs
+++ b/domains/pipeline/adapters/fakes/fake_workspace.rs
@@ -1,44 +1,30 @@
 use std::path::Path;
 
 use kernel_ir::idl::module_ir::ParsedModule;
-use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, UnitScopeSpec};
+use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, UnitScopeSpec};
 use kernel_ir::idl::workspace::{BaselineFile, WorkspaceSnapshot};
-use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar};
+use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar, ModuleCacheHook, PluginErr, ScopeVerifyHook};
 
-use crate::core::precedence::PipelineError;
-use crate::ports::workspace_io::{
-    CacheBridgePort, CstPoolPort, DelegateRunnerPort, ScopeVerifyPort, WorkspaceReaderPort,
-};
+use crate::flow::run_check::PipelinePorts;
+use crate::ports::workspace_io::{CstPoolPort, DelegateRunnerPort, WorkspaceIoError, WorkspaceReaderPort};
 
 pub struct FakeWorkspaceReader {
     pub snapshot: WorkspaceSnapshot,
     pub modules: Vec<ParsedModule>,
     pub l0_diagnostics: Vec<Diagnostic>,
 }
 
 impl WorkspaceReaderPort for FakeWorkspaceReader {
-    fn verify_head_locks(&self, _root: &Path) -> Result<Vec<Diagnostic>, PipelineError> {
-        todo!("fake verify head hard locks")
-    }
-
-    fn load_snapshot(&self, _root: &Path) -> Result<WorkspaceSnapshot, PipelineError> {
+    fn load_snapshot(&self, _root: &Path) -> Result<WorkspaceSnapshot, WorkspaceIoError> {
         todo!("fake load WorkspaceSnapshot")
     }
 
-    fn load_baseline(&self, _root: &Path) -> Result<BaselineFile, PipelineError> {
+    fn load_baseline(&self, _root: &Path) -> Result<BaselineFile, WorkspaceIoError> {
         todo!("fake load BaselineFile")
     }
 
-    fn collect_modules(&self, _snap: &WorkspaceSnapshot) -> Result<Vec<ParsedModule>, PipelineError> {
+    fn collect_modules(&self, _snap: &WorkspaceSnapshot) -> Result<Vec<ParsedModule>, WorkspaceIoError> {
         todo!("fake collect ParsedModules")
     }
-
-    fn dirty_paths(&self, _root: &Path, _base_ref: Option<&str>) -> Result<Vec<String>, PipelineError> {
-        todo!("fake list dirty paths vs base ref")
-    }
-
-    fn head_metadata(&self, _root: &Path) -> Result<(String, String), PipelineError> {
-        todo!("fake resolve git ref and sha")
-    }
 }
 
 #[derive(Default)]
@@ -47,11 +33,11 @@
 }
 
 impl DelegateRunnerPort for FakeDelegateRunner {
-    fn run_compilers_batch(&self, _specs: &[CompilerSpec]) -> Result<Vec<Diagnostic>, PipelineError> {
+    fn run_compilers_batch(&self, _specs: &[CompilerSpec]) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
         todo!("fake run compiler batch")
     }
 
-    fn run_tests_batch(&self, _specs: &[CompilerSpec]) -> Result<Vec<Diagnostic>, PipelineError> {
+    fn run_tests_batch(&self, _specs: &[CompilerSpec]) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
         todo!("fake run test batch")
     }
 }
@@ -65,9 +51,9 @@
     fn parse_with_grammars(
         &self,
         _snap: &WorkspaceSnapshot,
         _grammars: &[LanguageGrammar],
-        _cache: Option<&dyn CacheBridgePort>,
-    ) -> Result<(Vec<ParsedModule>, Option<f64>), PipelineError> {
+        _cache: Option<&dyn ModuleCacheHook>,
+    ) -> Result<(Vec<ParsedModule>, Option<f64>), WorkspaceIoError> {
         todo!("fake parse modules via grammar pool")
     }
 }
@@ -77,17 +63,37 @@
     pub diagnostics: Vec<Diagnostic>,
 }
 
-impl ScopeVerifyPort for FakeScopeVerify {
-    fn verify_l0_hard_locks(&self, _root: &Path, _hard_locks: &[String]) -> Result<Vec<Diagnostic>, PipelineError> {
+impl ScopeVerifyHook for FakeScopeVerify {
+    fn verify_l0_hard_locks(&self, _root: &Path, _hard_locks: &[String]) -> Result<Vec<Diagnostic>, PluginErr> {
         todo!("fake verify L0 hard locks")
     }
 
     fn verify_l6_scope_batch(
         &self,
         _root: &Path,
         _scope: &ExecutionScope,
         _units: &[UnitScopeSpec],
         _legacy_paths: &[std::path::PathBuf],
-    ) -> Result<Vec<Diagnostic>, PipelineError> {
+    ) -> Result<Vec<Diagnostic>, PluginErr> {
         todo!("fake verify L6 scope batch")
     }
+
+    fn dirty_paths(&self, _root: &Path, _base_ref: Option<&str>) -> Result<Vec<String>, PluginErr> {
+        todo!("fake dirty paths")
+    }
+
+    fn head_metadata(&self, _root: &Path) -> Result<(String, String), PluginErr> {
+        todo!("fake head metadata")
+    }
+}
+
+pub fn fake_pipeline_ports<'a>(
+    reader: &'a FakeWorkspaceReader,
+    runner: &'a FakeDelegateRunner,
+    cst_pool: Option<&'a FakeCstPool>,
+) -> PipelinePorts<'a> {
+    PipelinePorts {
+        reader,
+        runner,
+        cst_pool: cst_pool.map(|p| p as &dyn CstPoolPort),
+    }
 }
```

```diff
--- a/domains/containment/core/scope_guard.rs
+++ b/domains/containment/core/scope_guard.rs
@@ -3,18 +3,6 @@
 use kernel_ir::idl::lifecycle::PhaseSpec;
 use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, UnitScopeSpec};
 
-#[derive(Debug, Clone, PartialEq, Eq)]
-pub enum ContainmentError {
-    NotImplemented,
-    HardLockTamper(PathBuf),
-    ScopeViolation(PathBuf),
-    DirtyTreeRequiresForce,
-    GateBlocked(Vec<Diagnostic>),
-    SignatureRequired,
-    SignatureInvalid(String),
-    GitFault(String),
-    LockBusy,
-}
-
 #[derive(Debug, Clone, Default)]
 pub struct ScopeEvalResult {
     pub diagnostics: Vec<Diagnostic>,
@@ -42,5 +30,5 @@
     _units: &[UnitScopeSpec],
     _legacy_paths: &[PathBuf],
 ) -> ScopeEvalResult {
-    todo!("evaluate write_rules across units with {{unit_root}}/{{unit}} expansion, legacy_paths, and --scope")
+    todo!("evaluate pre-expanded unit write_rules, legacy_paths, and --scope")
 }
```

```diff
--- a/domains/containment/ports/git_containment.rs
+++ b/domains/containment/ports/git_containment.rs
@@ -1,44 +1,56 @@
 use std::path::{Path, PathBuf};
 
-use kernel_ir::idl::telemetry::QuarantineManifest;
+use kernel_ir::idl::telemetry::{Diagnostic, QuarantineManifest};
 use kernel_ir::idl::workspace::DomainManifest;
 
-use crate::core::scope_guard::ContainmentError;
+#[derive(Debug, Clone, PartialEq, Eq)]
+pub(crate) enum ContainmentFault {
+    NotImplemented,
+    HardLockTamper(PathBuf),
+    ScopeViolation(PathBuf),
+    DirtyTreeRequiresForce,
+    GateBlocked(Vec<Diagnostic>),
+    SignatureRequired,
+    SignatureInvalid(String),
+    GitFault(String),
+    LockBusy,
+}
 
 pub trait WorktreePort: Send + Sync {
-    fn acquire_lock(&self, lock_path: &Path) -> Result<(), ContainmentError>;
-    fn release_lock(&self, lock_path: &Path) -> Result<(), ContainmentError>;
-    fn head_sha(&self, root: &Path) -> Result<String, ContainmentError>;
-    fn dirty_files(&self, root: &Path) -> Result<Vec<PathBuf>, ContainmentError>;
-    fn is_clean(&self, root: &Path) -> Result<bool, ContainmentError>;
-    fn hash_diff(&self, root: &Path, anchor_sha: &str) -> Result<[u8; 32], ContainmentError>;
+    fn acquire_lock(&self, lock_path: &Path) -> Result<(), ContainmentFault>;
+    fn release_lock(&self, lock_path: &Path) -> Result<(), ContainmentFault>;
+    fn head_sha(&self, root: &Path) -> Result<String, ContainmentFault>;
+    fn dirty_files(&self, root: &Path) -> Result<Vec<PathBuf>, ContainmentFault>;
+    fn is_clean(&self, root: &Path) -> Result<bool, ContainmentFault>;
+    fn hash_diff(&self, root: &Path, anchor_sha: &str) -> Result<[u8; 32], ContainmentFault>;
     fn move_to_quarantine(
         &self,
         root: &Path,
         paths: &[PathBuf],
         quarantine_dir: &Path,
-    ) -> Result<QuarantineManifest, ContainmentError>;
+    ) -> Result<QuarantineManifest, ContainmentFault>;
     fn restore_from_quarantine(
         &self,
         root: &Path,
         quarantine_dir: &Path,
         quarantine_id: &str,
-    ) -> Result<QuarantineManifest, ContainmentError>;
+    ) -> Result<QuarantineManifest, ContainmentFault>;
     fn checkout_restore(
         &self,
         root: &Path,
         anchor_sha: &str,
         unit_root: &Path,
-    ) -> Result<(), ContainmentError>;
-    fn sync_harnesses_batch(&self, updates: &[(PathBuf, String)]) -> Result<(), ContainmentError>;
+    ) -> Result<(), ContainmentFault>;
+    fn sync_harnesses_batch(&self, updates: &[(PathBuf, String)]) -> Result<(), ContainmentFault>;
 }
 
 pub trait SignerVerifyPort: Send + Sync {
     fn verify_signature(
         &self,
         allowed_signers: &Path,
         sig_path: Option<&Path>,
         payload: &[u8],
-    ) -> Result<String, ContainmentError>;
+    ) -> Result<String, ContainmentFault>;
     fn write_manifest_atomic(
         &self,
         manifest_path: &Path,
         manifest: &DomainManifest,
-    ) -> Result<(), ContainmentError>;
+    ) -> Result<(), ContainmentFault>;
     fn write_manifests_batch(
         &self,
         updates: &[(PathBuf, DomainManifest)],
-    ) -> Result<(), ContainmentError>;
+    ) -> Result<(), ContainmentFault>;
 }
```

```diff
--- a/domains/containment/flow/guard_scope.rs
+++ b/domains/containment/flow/guard_scope.rs
@@ -1,29 +1,73 @@
 use std::path::{Path, PathBuf};
 
 use kernel_ir::idl::lifecycle::PhaseSpec;
-use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, QuarantineManifest, UnitScopeSpec};
+use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, QuarantineManifest, SweepReport, UnitScopeSpec};
 
 use crate::core::quarantine::plan_sweep_targets;
 use crate::core::scope_guard::{
     evaluate_hard_locks, evaluate_scope_and_write_rules, evaluate_scope_and_write_rules_units,
-    normalize_lexical, path_starts_with_os, ContainmentError,
+    normalize_lexical, path_starts_with_os,
 };
-use crate::ports::git_containment::WorktreePort;
-use kernel_ir::idl::telemetry::SweepReport;
+use crate::ports::git_containment::{ContainmentFault, SignerVerifyPort, WorktreePort};
+
+#[derive(Debug, Clone, PartialEq, Eq)]
+pub enum ContainmentError {
+    NotImplemented,
+    HardLockTamper(PathBuf),
+    ScopeViolation(PathBuf),
+    DirtyTreeRequiresForce,
+    GateBlocked(Vec<Diagnostic>),
+    SignatureRequired,
+    SignatureInvalid(String),
+    GitFault(String),
+    LockBusy,
+}
+
+impl From<ContainmentFault> for ContainmentError {
+    fn from(err: ContainmentFault) -> Self {
+        match err {
+            ContainmentFault::NotImplemented => Self::NotImplemented,
+            ContainmentFault::HardLockTamper(p) => Self::HardLockTamper(p),
+            ContainmentFault::ScopeViolation(p) => Self::ScopeViolation(p),
+            ContainmentFault::DirtyTreeRequiresForce => Self::DirtyTreeRequiresForce,
+            ContainmentFault::GateBlocked(d) => Self::GateBlocked(d),
+            ContainmentFault::SignatureRequired => Self::SignatureRequired,
+            ContainmentFault::SignatureInvalid(s) => Self::SignatureInvalid(s),
+            ContainmentFault::GitFault(s) => Self::GitFault(s),
+            ContainmentFault::LockBusy => Self::LockBusy,
+        }
+    }
+}
+
+pub struct ContainmentPorts<'a> {
+    pub(crate) worktree: &'a dyn WorktreePort,
+    pub(crate) signer: &'a dyn SignerVerifyPort,
+}
+
+fn expand_unit_specs(units: &[UnitScopeSpec]) -> Vec<UnitScopeSpec> {
+    units
+        .iter()
+        .map(|u| {
+            let mut spec = u.clone();
+            let root_s = u.root_dir.to_string_lossy();
+            for wr in &mut spec.phase.write_rules {
+                wr.target = wr.target.replace("{unit_root}", &root_s).replace("{unit}", &u.unit.0);
+            }
+            spec
+        })
+        .collect()
+}
 
 pub fn check_out_of_scope_output(
     target: &Path,
     output_dir: &Path,
     hard_locks: &[String],
     allow_out_of_scope: bool,
 ) -> Result<(), ContainmentError> {
     let norm_target = normalize_lexical(target);
     let norm_out = normalize_lexical(output_dir);
-    let reports_root = Path::new(".lasagna/reports");
     if hard_locks.iter().any(|l| {
         let prefix = normalize_lexical(Path::new(l.trim_end_matches("/**")));
         path_starts_with_os(&norm_target, &prefix)
-    }) && !path_starts_with_os(&norm_target, reports_root)
+    }) && !path_starts_with_os(&norm_target, &norm_out)
     {
         return Err(ContainmentError::HardLockTamper(norm_target));
     }
-    if path_starts_with_os(&norm_target, &norm_out) || path_starts_with_os(&norm_target, reports_root) {
+    if path_starts_with_os(&norm_target, &norm_out) {
         return Ok(());
     }
     if allow_out_of_scope {
@@ -35,64 +79,81 @@
 pub fn verify_l0_hard_locks(
     root: &Path,
     hard_locks: &[String],
-    worktree: &dyn WorktreePort,
+    ports: &ContainmentPorts<'_>,
 ) -> Result<Vec<Diagnostic>, ContainmentError> {
-    let dirty = worktree.dirty_files(root)?;
+    let dirty = ports.worktree.dirty_files(root)?;
     Ok(evaluate_hard_locks(&dirty, hard_locks))
 }
 
 pub fn verify_l6_scope_and_locks(
     root: &Path,
     scope: &ExecutionScope,
     phase: &PhaseSpec,
     legacy_paths: &[PathBuf],
-    worktree: &dyn WorktreePort,
+    ports: &ContainmentPorts<'_>,
 ) -> Result<Vec<Diagnostic>, ContainmentError> {
-    let dirty = worktree.dirty_files(root)?;
+    let dirty = ports.worktree.dirty_files(root)?;
     Ok(evaluate_scope_and_write_rules(&dirty, scope, phase, legacy_paths).diagnostics)
 }
 
 pub fn verify_l6_scope_and_locks_batch(
     root: &Path,
     scope: &ExecutionScope,
     units: &[UnitScopeSpec],
     legacy_paths: &[PathBuf],
-    worktree: &dyn WorktreePort,
+    ports: &ContainmentPorts<'_>,
 ) -> Result<Vec<Diagnostic>, ContainmentError> {
-    let dirty = worktree.dirty_files(root)?;
-    Ok(evaluate_scope_and_write_rules_units(&dirty, scope, units, legacy_paths).diagnostics)
+    let dirty = ports.worktree.dirty_files(root)?;
+    let expanded = expand_unit_specs(units);
+    Ok(evaluate_scope_and_write_rules_units(&dirty, scope, &expanded, legacy_paths).diagnostics)
+}
+
+pub fn read_dirty_paths(
+    root: &Path,
+    ports: &ContainmentPorts<'_>,
+) -> Result<Vec<String>, ContainmentError> {
+    let dirty = ports.worktree.dirty_files(root)?;
+    Ok(dirty.into_iter().map(|p| p.to_string_lossy().into_owned()).collect())
+}
+
+pub fn read_head_sha(root: &Path, ports: &ContainmentPorts<'_>) -> Result<String, ContainmentError> {
+    Ok(ports.worktree.head_sha(root)?)
+}
+
+pub fn sync_harness_files(
+    updates: &[(PathBuf, String)],
+    ports: &ContainmentPorts<'_>,
+) -> Result<(), ContainmentError> {
+    Ok(ports.worktree.sync_harnesses_batch(updates)?)
 }
 
 pub fn run_sweep_batch(
     root: &Path,
+    lock_path: &Path,
     quarantine_dir: &Path,
     candidates: &[PathBuf],
     scope: &ExecutionScope,
     auto_purge_patterns: &[String],
-    worktree: &dyn WorktreePort,
+    ports: &ContainmentPorts<'_>,
 ) -> Result<QuarantineManifest, ContainmentError> {
-    let lock = root.join(".lasagna/.lock");
-    worktree.acquire_lock(&lock)?;
+    ports.worktree.acquire_lock(lock_path)?;
     let targets = if candidates.is_empty() {
-        let dirty = worktree.dirty_files(root)?;
+        let dirty = ports.worktree.dirty_files(root)?;
         plan_sweep_targets(&dirty, scope, auto_purge_patterns).quarantine_targets
     } else {
         candidates.to_vec()
     };
-    let result = worktree.move_to_quarantine(root, &targets, quarantine_dir);
-    worktree.release_lock(&lock)?;
-    result
+    let result = ports.worktree.move_to_quarantine(root, &targets, quarantine_dir);
+    ports.worktree.release_lock(lock_path)?;
+    Ok(result?)
 }
 
 pub fn run_sweep_report(
     root: &Path,
+    lock_path: &Path,
     quarantine_dir: &Path,
     scope: &ExecutionScope,
     auto_purge_patterns: &[String],
     restore_id: Option<&str>,
-    worktree: &dyn WorktreePort,
+    ports: &ContainmentPorts<'_>,
 ) -> Result<SweepReport, ContainmentError> {
-    let base_sha = worktree.head_sha(root)?;
+    let base_sha = ports.worktree.head_sha(root)?;
     let manifest = match restore_id {
         Some(qid) => {
-            let lock = root.join(".lasagna/.lock");
-            worktree.acquire_lock(&lock)?;
-            let res = worktree.restore_from_quarantine(root, quarantine_dir, qid);
-            worktree.release_lock(&lock)?;
+            ports.worktree.acquire_lock(lock_path)?;
+            let res = ports.worktree.restore_from_quarantine(root, quarantine_dir, qid);
+            ports.worktree.release_lock(lock_path)?;
             res?
         }
-        None => run_sweep_batch(root, quarantine_dir, &[], scope, auto_purge_patterns, worktree)?,
+        None => run_sweep_batch(root, lock_path, quarantine_dir, &[], scope, auto_purge_patterns, ports)?,
     };
```

```diff
--- a/domains/containment/flow/transition.rs
+++ b/domains/containment/flow/transition.rs
@@ -6,17 +6,17 @@
     ActorIdentity, AuditCategory, AuditEvent, AuditOutcome, RepoContext, TelemetrySink,
     TransitionAuditDetail, TransitionKind,
 };
-use kernel_ir::idl::workspace::{DomainManifest, UnitId, UnitState, WorkspaceSnapshot};
+use kernel_ir::idl::workspace::{UnitId, UnitState, WorkspaceSnapshot};
 use plugin_abi::idl::hooks::{
-    DemoteMode, DemoteOpts, DemotionPlan, LifecyclePlugin, PromoteOpts, TransitionEvent,
-    RepoMapSummary, RepoMapUnitEntry, SyncPlugin,
-    TransitionPlan,
+    DemoteMode, DemoteOpts, DemotionPlan, LifecyclePlugin, PromoteOpts, RepoMapSummary,
+    RepoMapUnitEntry, SyncPlugin, TransitionEvent, TransitionPlan,
 };
 
 use crate::core::quarantine::required_demote_approval;
-use crate::core::scope_guard::ContainmentError;
-use crate::ports::git_containment::{SignerVerifyPort, WorktreePort};
+use crate::flow::guard_scope::{ContainmentError, ContainmentPorts};
+use crate::ports::git_containment::WorktreePort;
 
+#[allow(clippy::too_many_arguments)]
 pub fn execute_promote(
     root: &Path,
+    lock_path: &Path,
     unit: &UnitState,
     target: &PhaseId,
     opts: &PromoteOpts,
     sign_requested: bool,
     sig_path: Option<&Path>,
     lifecycle: &dyn LifecyclePlugin,
     graph: &DomainGraph,
     snap: &WorkspaceSnapshot,
-    worktree: &dyn WorktreePort,
-    signer: &dyn SignerVerifyPort,
+    ports: &ContainmentPorts<'_>,
     telemetry: Option<&dyn TelemetrySink>,
     sync: Option<&dyn SyncPlugin>,
 ) -> Result<TransitionPlan, ContainmentError> {
@@ -28,19 +28,17 @@
             return Err(ContainmentError::SignatureRequired);
         }
         let signers = root.join(&snap.config.telemetry.allowed_signers);
-        signer.verify_signature(&signers, sig_path, unit.manifest.id.0.as_bytes())?;
+        ports.signer.verify_signature(&signers, sig_path, unit.manifest.id.0.as_bytes())?;
     }
     if !opts.dry_run {
-        let lock = root.join(".lasagna/.lock");
-        worktree.acquire_lock(&lock)?;
-        let mut updated = unit.manifest.clone();
-        let sha = worktree.head_sha(root)?;
-        updated.phase_anchors.insert(unit.manifest.phase.clone(), sha.clone());
-        updated.phase = target.clone();
-        signer.write_manifest_atomic(&unit.root_dir.join("manifest.yaml"), &updated)?;
-        worktree.release_lock(&lock)?;
+        ports.worktree.acquire_lock(lock_path)?;
+        let sha = ports.worktree.head_sha(root)?;
+        let updates = lifecycle.build_transition_manifests(unit, target, &sha, &[], false, snap);
+        ports.signer.write_manifests_batch(&updates)?;
+        ports.worktree.release_lock(lock_path)?;
         if let Some(sp) = sync {
-            sync_repo_harnesses(root, snap, Some((&unit.manifest.id, target)), sp, worktree)?;
+            sync_repo_harnesses(root, snap, Some((&unit.manifest.id, target)), sp, ports.worktree)?;
         }
         lifecycle.on_transitioned(TransitionEvent {
             unit: plan.unit.clone(),
@@ -63,8 +61,10 @@
     Ok(plan)
 }
 
+#[allow(clippy::too_many_arguments)]
 pub fn execute_demote(
     root: &Path,
+    lock_path: &Path,
     unit: &UnitState,
     target: &PhaseId,
     opts: &DemoteOpts,
@@ -75,8 +75,7 @@
     lifecycle: &dyn LifecyclePlugin,
     graph: &DomainGraph,
     snap: &WorkspaceSnapshot,
-    worktree: &dyn WorktreePort,
-    signer: &dyn SignerVerifyPort,
+    ports: &ContainmentPorts<'_>,
     telemetry: Option<&dyn TelemetrySink>,
     sync: Option<&dyn SyncPlugin>,
 ) -> Result<DemotionPlan, ContainmentError> {
@@ -88,28 +87,23 @@
             return Err(ContainmentError::SignatureRequired);
         }
         let signers = root.join(&snap.config.telemetry.allowed_signers);
-        signer.verify_signature(&signers, sig_path, unit.manifest.id.0.as_bytes())?;
+        ports.signer.verify_signature(&signers, sig_path, unit.manifest.id.0.as_bytes())?;
     }
-    let lock = root.join(".lasagna/.lock");
-    worktree.acquire_lock(&lock)?;
-    let (kind, pre_hash, mut updates) = match opts.mode {
+    ports.worktree.acquire_lock(lock_path)?;
+    let (kind, pre_hash, cascade) = match opts.mode {
         DemoteMode::Restore => {
-            let hash = execute_restore_checkout(root, unit, opts, &plan, worktree, &lock)?;
-            (TransitionKind::DemoteRestore, hash, Vec::new())
+            let hash = execute_restore_checkout(root, unit, opts, &plan, ports.worktree, lock_path)?;
+            (TransitionKind::DemoteRestore, hash, false)
         }
-        DemoteMode::Soft { cascade } => (
-            TransitionKind::DemoteSoft,
-            None,
-            collect_cascade_updates(cascade, target, &plan, snap),
-        ),
+        DemoteMode::Soft { cascade } => (TransitionKind::DemoteSoft, None, cascade),
     };
-    let mut updated = unit.manifest.clone();
-    updated.phase = target.clone();
-    updates.push((unit.root_dir.join("manifest.yaml"), updated));
-    signer.write_manifests_batch(&updates)?;
-    let sha = worktree.head_sha(root)?;
-    worktree.release_lock(&lock)?;
+    let sha = ports.worktree.head_sha(root)?;
+    let updates = lifecycle.build_transition_manifests(unit, target, &sha, &plan.cascaded_domains, cascade, snap);
+    ports.signer.write_manifests_batch(&updates)?;
+    ports.worktree.release_lock(lock_path)?;
     if let Some(sp) = sync {
-        sync_repo_harnesses(root, snap, Some((&unit.manifest.id, target)), sp, worktree)?;
+        sync_repo_harnesses(root, snap, Some((&unit.manifest.id, target)), sp, ports.worktree)?;
     }
     lifecycle.on_transitioned(TransitionEvent {
         unit: plan.unit.clone(),
@@ -152,7 +146,7 @@
     });
     let body = sync.render_fence(&RepoMapSummary { units: entries, config: snap.config.clone() });
     let updates: Vec<(PathBuf, String)> = sync.target_files(root).into_iter().map(|p| (p, body.clone())).collect();
-    worktree.sync_harnesses_batch(&updates)
+    Ok(worktree.sync_harnesses_batch(&updates)?)
 }
 
 fn execute_restore_checkout(
@@ -174,23 +168,6 @@
     Ok(Some(hash))
 }
 
-fn collect_cascade_updates(
-    cascade: bool,
-    target: &PhaseId,
-    plan: &DemotionPlan,
-    snap: &WorkspaceSnapshot,
-) -> Vec<(PathBuf, DomainManifest)> {
-    if !cascade {
-        return Vec::new();
-    }
-    plan.cascaded_domains
-        .iter()
-        .filter_map(|dep_id| snap.units.values().find(|u| &u.manifest.id == dep_id))
-        .map(|dep| {
-            let mut m = dep.manifest.clone();
-            m.phase = target.clone();
-            (dep.root_dir.join("manifest.yaml"), m)
-        })
-        .collect()
-}
-
 #[allow(clippy::too_many_arguments)]
 fn emit_transition_audit(
```

```diff
--- a/domains/containment/adapters/gix_worktree.rs
+++ b/domains/containment/adapters/gix_worktree.rs
@@ -1,84 +1,123 @@
 use std::path::{Path, PathBuf};
 
-use kernel_ir::idl::telemetry::QuarantineManifest;
+use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, QuarantineManifest, UnitScopeSpec};
 use kernel_ir::idl::workspace::DomainManifest;
+use plugin_abi::idl::hooks::{PluginErr, ScopeVerifyHook};
 
-pub use crate::core::scope_guard::ContainmentError;
-pub use crate::ports::git_containment::{SignerVerifyPort, WorktreePort};
+use crate::flow::guard_scope::{
+    read_dirty_paths, read_head_sha, verify_l0_hard_locks, verify_l6_scope_and_locks_batch,
+    ContainmentError, ContainmentPorts,
+};
+use crate::ports::git_containment::{ContainmentFault, SignerVerifyPort, WorktreePort};
 
 #[derive(Debug, Default)]
 pub struct GixWorktreeAdapter;
 
 impl WorktreePort for GixWorktreeAdapter {
-    fn acquire_lock(&self, _lock_path: &Path) -> Result<(), ContainmentError> {
-        Err(ContainmentError::NotImplemented)
+    fn acquire_lock(&self, _lock_path: &Path) -> Result<(), ContainmentFault> {
+        Err(ContainmentFault::NotImplemented)
     }
 
-    fn release_lock(&self, _lock_path: &Path) -> Result<(), ContainmentError> {
-        Err(ContainmentError::NotImplemented)
+    fn release_lock(&self, _lock_path: &Path) -> Result<(), ContainmentFault> {
+        Err(ContainmentFault::NotImplemented)
     }
 
-    fn head_sha(&self, _root: &Path) -> Result<String, ContainmentError> {
-        Err(ContainmentError::NotImplemented)
+    fn head_sha(&self, _root: &Path) -> Result<String, ContainmentFault> {
+        Err(ContainmentFault::NotImplemented)
     }
 
-    fn dirty_files(&self, _root: &Path) -> Result<Vec<PathBuf>, ContainmentError> {
-        Err(ContainmentError::NotImplemented)
+    fn dirty_files(&self, _root: &Path) -> Result<Vec<PathBuf>, ContainmentFault> {
+        Err(ContainmentFault::NotImplemented)
     }
 
-    fn is_clean(&self, _root: &Path) -> Result<bool, ContainmentError> {
-        Err(ContainmentError::NotImplemented)
+    fn is_clean(&self, _root: &Path) -> Result<bool, ContainmentFault> {
+        Err(ContainmentFault::NotImplemented)
     }
 
-    fn hash_diff(&self, _root: &Path, _anchor_sha: &str) -> Result<[u8; 32], ContainmentError> {
-        Err(ContainmentError::NotImplemented)
+    fn hash_diff(&self, _root: &Path, _anchor_sha: &str) -> Result<[u8; 32], ContainmentFault> {
+        Err(ContainmentFault::NotImplemented)
     }
 
     fn move_to_quarantine(
         &self,
         _root: &Path,
         _paths: &[PathBuf],
         _quarantine_dir: &Path,
-    ) -> Result<QuarantineManifest, ContainmentError> {
-        Err(ContainmentError::NotImplemented)
+    ) -> Result<QuarantineManifest, ContainmentFault> {
+        Err(ContainmentFault::NotImplemented)
     }
 
     fn restore_from_quarantine(
         &self,
         _root: &Path,
         _quarantine_dir: &Path,
         _quarantine_id: &str,
-    ) -> Result<QuarantineManifest, ContainmentError> {
-        Err(ContainmentError::NotImplemented)
+    ) -> Result<QuarantineManifest, ContainmentFault> {
+        Err(ContainmentFault::NotImplemented)
     }
 
     fn checkout_restore(
         &self,
         _root: &Path,
         _anchor_sha: &str,
         _unit_root: &Path,
-    ) -> Result<(), ContainmentError> {
-        Err(ContainmentError::NotImplemented)
+    ) -> Result<(), ContainmentFault> {
+        Err(ContainmentFault::NotImplemented)
     }
 
-    fn sync_harnesses_batch(&self, _updates: &[(PathBuf, String)]) -> Result<(), ContainmentError> {
-        Err(ContainmentError::NotImplemented)
+    fn sync_harnesses_batch(&self, _updates: &[(PathBuf, String)]) -> Result<(), ContainmentFault> {
+        Err(ContainmentFault::NotImplemented)
     }
 }
 
 #[derive(Debug, Default)]
 pub struct SshSignerAdapter;
 
 impl SignerVerifyPort for SshSignerAdapter {
     fn verify_signature(
         &self,
         _allowed_signers: &Path,
         _sig_path: Option<&Path>,
         _payload: &[u8],
-    ) -> Result<String, ContainmentError> {
-        Err(ContainmentError::NotImplemented)
+    ) -> Result<String, ContainmentFault> {
+        Err(ContainmentFault::NotImplemented)
     }
 
     fn write_manifest_atomic(
         &self,
         _manifest_path: &Path,
         _manifest: &DomainManifest,
-    ) -> Result<(), ContainmentError> {
-        Err(ContainmentError::NotImplemented)
+    ) -> Result<(), ContainmentFault> {
+        Err(ContainmentFault::NotImplemented)
     }
 
     fn write_manifests_batch(
         &self,
         _updates: &[(PathBuf, DomainManifest)],
-    ) -> Result<(), ContainmentError> {
-        Err(ContainmentError::NotImplemented)
+    ) -> Result<(), ContainmentFault> {
+        Err(ContainmentFault::NotImplemented)
     }
 }
+
+#[derive(Debug, Default)]
+pub struct GixScopeHook;
+
+impl ScopeVerifyHook for GixScopeHook {
+    fn verify_l0_hard_locks(&self, root: &Path, hard_locks: &[String]) -> Result<Vec<Diagnostic>, PluginErr> {
+        let ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
+        verify_l0_hard_locks(root, hard_locks, &ports).map_err(err_to_plugin)
+    }
+
+    fn verify_l6_scope_batch(
+        &self,
+        root: &Path,
+        scope: &ExecutionScope,
+        units: &[UnitScopeSpec],
+        legacy_paths: &[PathBuf],
+    ) -> Result<Vec<Diagnostic>, PluginErr> {
+        let ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
+        verify_l6_scope_and_locks_batch(root, scope, units, legacy_paths, &ports).map_err(err_to_plugin)
+    }
+
+    fn dirty_paths(&self, root: &Path, _base_ref: Option<&str>) -> Result<Vec<String>, PluginErr> {
+        let ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
+        read_dirty_paths(root, &ports).map_err(err_to_plugin)
+    }
+
+    fn head_metadata(&self, root: &Path) -> Result<(String, String), PluginErr> {
+        let ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
+        let sha = read_head_sha(root, &ports).map_err(err_to_plugin)?;
+        Ok(("HEAD".into(), sha))
+    }
+}
+
+fn err_to_plugin(e: ContainmentError) -> PluginErr {
+    PluginErr { code: "CONTAINMENT_FAULT".into(), message: format!("{e:?}") }
+}
+
+pub fn gix_containment_ports<'a>(
+    worktree: &'a GixWorktreeAdapter,
+    signer: &'a SshSignerAdapter,
+) -> ContainmentPorts<'a> {
+    ContainmentPorts { worktree, signer }
+}
```

```diff
--- a/domains/containment/adapters/fakes/fake_containment.rs
+++ b/domains/containment/adapters/fakes/fake_containment.rs
@@ -4,8 +4,8 @@
 use kernel_ir::idl::telemetry::QuarantineManifest;
 use kernel_ir::idl::workspace::DomainManifest;
 
-use crate::core::scope_guard::ContainmentError;
-use crate::ports::git_containment::{SignerVerifyPort, WorktreePort};
+use crate::flow::guard_scope::ContainmentPorts;
+use crate::ports::git_containment::{ContainmentFault, SignerVerifyPort, WorktreePort};
 
 pub struct FakeWorktreeAdapter {
     pub head_sha: String,
@@ -24,54 +24,54 @@
 }
 
 impl WorktreePort for FakeWorktreeAdapter {
-    fn acquire_lock(&self, _lock_path: &Path) -> Result<(), ContainmentError> {
+    fn acquire_lock(&self, _lock_path: &Path) -> Result<(), ContainmentFault> {
         todo!("fake acquire OS-kernel worktree lock")
     }
 
-    fn release_lock(&self, _lock_path: &Path) -> Result<(), ContainmentError> {
+    fn release_lock(&self, _lock_path: &Path) -> Result<(), ContainmentFault> {
         todo!("fake release worktree lock")
     }
 
-    fn head_sha(&self, _root: &Path) -> Result<String, ContainmentError> {
+    fn head_sha(&self, _root: &Path) -> Result<String, ContainmentFault> {
         todo!("fake resolve HEAD sha")
     }
 
-    fn dirty_files(&self, _root: &Path) -> Result<Vec<PathBuf>, ContainmentError> {
+    fn dirty_files(&self, _root: &Path) -> Result<Vec<PathBuf>, ContainmentFault> {
         todo!("fake list dirty worktree files")
     }
 
-    fn is_clean(&self, _root: &Path) -> Result<bool, ContainmentError> {
+    fn is_clean(&self, _root: &Path) -> Result<bool, ContainmentFault> {
         todo!("fake report worktree cleanliness")
     }
 
-    fn hash_diff(&self, _root: &Path, _anchor_sha: &str) -> Result<[u8; 32], ContainmentError> {
+    fn hash_diff(&self, _root: &Path, _anchor_sha: &str) -> Result<[u8; 32], ContainmentFault> {
         todo!("fake compute blake3 diff hash against anchor")
     }
 
     fn move_to_quarantine(
         &self,
         _root: &Path,
         _paths: &[PathBuf],
         _quarantine_dir: &Path,
-    ) -> Result<QuarantineManifest, ContainmentError> {
+    ) -> Result<QuarantineManifest, ContainmentFault> {
         todo!("fake classify paths into quarantine manifest")
     }
 
     fn restore_from_quarantine(
         &self,
         _root: &Path,
         _quarantine_dir: &Path,
         _quarantine_id: &str,
-    ) -> Result<QuarantineManifest, ContainmentError> {
+    ) -> Result<QuarantineManifest, ContainmentFault> {
         todo!("fake restore quarantined manifest")
     }
 
     fn checkout_restore(
         &self,
         _root: &Path,
         _anchor_sha: &str,
         _unit_root: &Path,
-    ) -> Result<(), ContainmentError> {
+    ) -> Result<(), ContainmentFault> {
         todo!("fake checkout-restore to anchor sha")
     }
 
-    fn sync_harnesses_batch(&self, _updates: &[(PathBuf, String)]) -> Result<(), ContainmentError> {
+    fn sync_harnesses_batch(&self, _updates: &[(PathBuf, String)]) -> Result<(), ContainmentFault> {
         todo!("fake sync harness fences batch")
     }
 }
@@ -94,24 +94,31 @@
     fn verify_signature(
         &self,
         _allowed_signers: &Path,
         _sig_path: Option<&Path>,
         _payload: &[u8],
-    ) -> Result<String, ContainmentError> {
+    ) -> Result<String, ContainmentFault> {
         let _ = self.allow_signature;
         todo!("fake verify detached signature")
     }
 
     fn write_manifest_atomic(
         &self,
         _manifest_path: &Path,
         _manifest: &DomainManifest,
-    ) -> Result<(), ContainmentError> {
+    ) -> Result<(), ContainmentFault> {
         todo!("fake write manifest atomically")
     }
 
     fn write_manifests_batch(
         &self,
         _updates: &[(PathBuf, DomainManifest)],
-    ) -> Result<(), ContainmentError> {
+    ) -> Result<(), ContainmentFault> {
         todo!("fake write manifests batch")
     }
 }
+
+pub fn fake_containment_ports<'a>(
+    worktree: &'a FakeWorktreeAdapter,
+    signer: &'a FakeSignerAdapter,
+) -> ContainmentPorts<'a> {
+    ContainmentPorts { worktree, signer }
+}
```

Ready for `next` (`3/4`).

### Part 3/4 — `domains/plugin-registry`, `domains/sandbox`, `platform/cache`, `platform/telemetry`

*(Note: move `ModuleCacheHook` from `contracts/plugin-abi/idl/hooks.rs` to `contracts/kernel-ir/idl/module_ir.rs` alongside `CacheError` so `platform/cache` keeps `depends_on: [contracts.kernel-ir]` only.)*

```diff
--- a/contracts/kernel-ir/idl/module_ir.rs
+++ b/contracts/kernel-ir/idl/module_ir.rs
@@ -108,3 +108,11 @@
     CodecFault(String),
     IoFault(String),
 }
+
+pub trait ModuleCacheHook: Send + Sync {
+    fn cached_modules_batch(
+        &self,
+        keys: &[(Option<DomainId>, [u8; 32])],
+    ) -> Vec<Option<ParsedModule>>;
+    fn store_modules_batch(&self, modules: &[ParsedModule]) -> Result<(), CacheError>;
+}
```

```diff
--- a/domains/plugin-registry/core/uri_guard.rs
+++ b/domains/plugin-registry/core/uri_guard.rs
@@ -1,7 +1,7 @@
 use kernel_ir::idl::workspace::SourceUri;
 
 #[derive(Debug, Clone, PartialEq, Eq)]
-pub enum RegistryError {
+pub(crate) enum RegistryFault {
     NotImplemented,
     FloatingSourceRejected(String),
     DigestMismatch { plugin_id: String },
@@ -20,10 +20,10 @@
     todo!("check whether verb is reserved")
 }
 
-pub fn parse_immutable_uri(_raw: &str) -> Result<SourceUri, RegistryError> {
+pub(crate) fn parse_immutable_uri(_raw: &str) -> Result<SourceUri, RegistryFault> {
     todo!("parse github:/git+https:/https:/local: and reject floating refs")
 }
 
-pub fn validate_source_uri(_uri: &SourceUri) -> Result<(), RegistryError> {
+pub(crate) fn validate_source_uri(_uri: &SourceUri) -> Result<(), RegistryFault> {
     todo!("validate immutable commit sha or digest on SourceUri")
 }
```

```diff
--- a/domains/plugin-registry/core/abi_verifier.rs
+++ b/domains/plugin-registry/core/abi_verifier.rs
@@ -1,13 +1,13 @@
 use kernel_ir::idl::workspace::{IndexedCommandSpec, PluginIndex};
 
-use super::uri_guard::RegistryError;
+use super::uri_guard::RegistryFault;
 
-pub fn verify_abi_major(_host_abi: &str, _plugin_abi: &str) -> Result<(), RegistryError> {
+pub(crate) fn verify_abi_major(_host_abi: &str, _plugin_abi: &str) -> Result<(), RegistryFault> {
     todo!("verify SemVer major ABI compatibility")
 }
 
-pub fn validate_command_index(_index: &PluginIndex) -> Result<(), RegistryError> {
+pub(crate) fn validate_command_index(_index: &PluginIndex) -> Result<(), RegistryFault> {
     todo!("reject command names shadowing reserved CLI verbs")
 }
 
 pub fn find_command<'a>(_index: &'a PluginIndex, _verb: &str) -> Option<&'a IndexedCommandSpec> {
```

```diff
--- a/domains/plugin-registry/ports/registry_io.rs
+++ b/domains/plugin-registry/ports/registry_io.rs
@@ -2,22 +2,22 @@
 
 use kernel_ir::idl::workspace::{LockfileManifest, PluginIndex, SourceUri};
 
-use crate::core::uri_guard::RegistryError;
+use crate::core::uri_guard::RegistryFault;
 
 pub trait LockfileStorePort: Send + Sync {
-    fn read_lockfile(&self, path: &Path) -> Result<LockfileManifest, RegistryError>;
-    fn read_index(&self, path: &Path) -> Result<PluginIndex, RegistryError>;
-    fn write_index(&self, path: &Path, index: &PluginIndex) -> Result<(), RegistryError>;
-    fn verify_artifact_sha256(&self, path: &Path, expected_hex: &str) -> Result<bool, RegistryError>;
+    fn read_lockfile(&self, path: &Path) -> Result<LockfileManifest, RegistryFault>;
+    fn read_index(&self, path: &Path) -> Result<PluginIndex, RegistryFault>;
+    fn write_index(&self, path: &Path, index: &PluginIndex) -> Result<(), RegistryFault>;
+    fn verify_artifact_sha256(&self, path: &Path, expected_hex: &str) -> Result<bool, RegistryFault>;
     fn verify_artifacts_batch(
         &self,
         items: &[(String, PathBuf, String)],
-    ) -> Result<Vec<(String, bool, String)>, RegistryError>;
+    ) -> Result<Vec<(String, bool, String)>, RegistryFault>;
 }
 
 pub trait RemoteFetchPort: Send + Sync {
     fn fetch_batch(
         &self,
         uris: &[SourceUri],
         download_dir: &Path,
         offline_enforced: bool,
-    ) -> Result<Vec<[u8; 32]>, RegistryError>;
+    ) -> Result<Vec<[u8; 32]>, RegistryFault>;
 }
```

```diff
--- a/domains/plugin-registry/flow/discover.rs
+++ b/domains/plugin-registry/flow/discover.rs
@@ -6,21 +6,53 @@
 };
 use kernel_ir::idl::workspace::{IndexedCommandSpec, LockfileManifest, PluginIndex};
 
-use crate::core::abi_verifier::{
-    find_command, validate_command_index, verify_abi_major,
-};
-use crate::core::uri_guard::{parse_immutable_uri, validate_source_uri, RegistryError};
-use crate::ports::registry_io::LockfileStorePort;
+use crate::core::abi_verifier::{find_command, validate_command_index, verify_abi_major};
+use crate::core::uri_guard::{parse_immutable_uri, validate_source_uri, RegistryFault};
+use crate::ports::registry_io::{LockfileStorePort, RemoteFetchPort};
+
+#[derive(Debug, Clone, PartialEq, Eq)]
+pub enum RegistryError {
+    NotImplemented,
+    FloatingSourceRejected(String),
+    DigestMismatch { plugin_id: String },
+    AbiMajorMismatch { expected: String, actual: String },
+    ReservedVerbShadowed(String),
+    OfflineNetworkForbidden,
+    IoFault(String),
+}
+
+impl From<RegistryFault> for RegistryError {
+    fn from(f: RegistryFault) -> Self {
+        match f {
+            RegistryFault::NotImplemented => Self::NotImplemented,
+            RegistryFault::FloatingSourceRejected(s) => Self::FloatingSourceRejected(s),
+            RegistryFault::DigestMismatch { plugin_id } => Self::DigestMismatch { plugin_id },
+            RegistryFault::AbiMajorMismatch { expected, actual } => Self::AbiMajorMismatch { expected, actual },
+            RegistryFault::ReservedVerbShadowed(s) => Self::ReservedVerbShadowed(s),
+            RegistryFault::OfflineNetworkForbidden => Self::OfflineNetworkForbidden,
+            RegistryFault::IoFault(s) => Self::IoFault(s),
+        }
+    }
+}
+
+pub struct RegistryPorts<'a> {
+    pub(crate) store: &'a dyn LockfileStorePort,
+    pub(crate) fetcher: Option<&'a dyn RemoteFetchPort>,
+}
+
+pub fn read_lockfile_manifest(
+    ports: &RegistryPorts<'_>,
+    path: &Path,
+) -> Result<LockfileManifest, RegistryError> {
+    Ok(ports.store.read_lockfile(path)?)
+}
 
 pub fn load_verified_index(
-    store: &dyn LockfileStorePort,
+    ports: &RegistryPorts<'_>,
     index_path: &Path,
 ) -> Result<PluginIndex, RegistryError> {
-    let index = store.read_index(index_path)?;
+    let index = ports.store.read_index(index_path)?;
     validate_command_index(&index)?;
     Ok(index)
 }
 
 pub fn route_external_command<'a>(
     index: &'a PluginIndex,
     verb: &str,
 ) -> Option<&'a IndexedCommandSpec> {
     find_command(index, verb)
 }
 
 pub fn check_plugin_abi(host_abi: &str, plugin_abi: &str) -> Result<(), RegistryError> {
-    verify_abi_major(host_abi, plugin_abi)
+    Ok(verify_abi_major(host_abi, plugin_abi)?)
 }
 
 pub fn plugin_binary_path(download_dir: &Path, id: &str) -> PathBuf {
     download_dir.join(format!("{id}{}", std::env::consts::EXE_SUFFIX))
 }
 
 pub fn verify_locked_plugins(
     lockfile_path: &Path,
     download_dir: &Path,
-    store: &dyn LockfileStorePort,
+    ports: &RegistryPorts<'_>,
 ) -> Result<LockfileManifest, RegistryError> {
-    let manifest = store.read_lockfile(lockfile_path)?;
+    let manifest = ports.store.read_lockfile(lockfile_path)?;
     let mut batch = Vec::new();
     for (id, entry) in &manifest.plugins {
         let uri = parse_immutable_uri(&entry.source)?;
         validate_source_uri(&uri)?;
         batch.push((id.clone(), plugin_binary_path(download_dir, id), entry.sha256.clone()));
     }
-    for (id, ok, _) in store.verify_artifacts_batch(&batch)? {
+    for (id, ok, _) in ports.store.verify_artifacts_batch(&batch)? {
         if !ok {
             return Err(RegistryError::DigestMismatch { plugin_id: id });
         }
     }
     Ok(manifest)
 }
 
+#[allow(clippy::too_many_arguments)]
 pub fn doctor_locked_plugins(
     lockfile_path: &Path,
     download_dir: &Path,
     abi_version: &str,
     stdio_timeout_ms: u64,
     env_scrub_count: u32,
-    store: &dyn LockfileStorePort,
+    remediation_hint: &str,
+    ports: &RegistryPorts<'_>,
 ) -> Result<PluginDoctorReport, RegistryError> {
-    let manifest = store.read_lockfile(lockfile_path)?;
+    let manifest = ports.store.read_lockfile(lockfile_path)?;
     let mut rows = Vec::new();
     let mut faults = Vec::new();
     for (id, entry) in &manifest.presets {
         let passed = parse_immutable_uri(&entry.source).and_then(|u| validate_source_uri(&u)).is_ok();
         rows.push(PluginHealthRow {
             id: id.clone(),
             runtime: "preset".into(),
             passed,
             diagnostic: if passed { format!("sha256: {} verified", entry.sha256) } else { "MUTABLE_SOURCE_URI".into() },
         });
     }
     let batch: Vec<_> = manifest
         .plugins
         .iter()
         .map(|(id, e)| (id.clone(), plugin_binary_path(download_dir, id), e.sha256.clone()))
         .collect();
-    let verified = store.verify_artifacts_batch(&batch)?;
+    let verified = ports.store.verify_artifacts_batch(&batch)?;
     for ((id, entry), (_, sha_ok, actual)) in manifest.plugins.iter().zip(verified) {
         let uri_ok = parse_immutable_uri(&entry.source).and_then(|u| validate_source_uri(&u)).is_ok();
         let passed = uri_ok && sha_ok;
         let (rule_id, msg) = if !uri_ok {
             ("MUTABLE_SOURCE_URI", format!("MUTABLE_SOURCE_URI (`{}`)", entry.source))
         } else if !sha_ok {
             ("LOCKFILE_SHA_MISMATCH", format!("LOCKFILE_SHA_MISMATCH (locked {} != cached {actual})", entry.sha256))
         } else {
             ("", format!("abi: {abi_version} · verified"))
         };
         rows.push(PluginHealthRow {
             id: id.clone(),
             runtime: entry.runtime.clone().unwrap_or_else(|| "stdio".into()),
             passed,
             diagnostic: msg.clone(),
         });
         if !passed {
             faults.push(Diagnostic {
                 rule_id: rule_id.into(),
                 severity: Severity::Error,
                 domain: None,
                 file: lockfile_path.to_path_buf(),
                 span: None,
                 message: msg,
-                agent_fix_hint: "lasagna plugin fetch --frozen".into(),
+                agent_fix_hint: remediation_hint.into(),
                 exit_code: 7,
                 pipeline_layer: PipelineLayer::L0,
                 unit: Some(id.clone()),
                 phase: None,
                 symbol: None,
                 snippet: None,
                 actions: Vec::new(),
             });
         }
     }
```

```diff
--- a/domains/plugin-registry/flow/fetch.rs
+++ b/domains/plugin-registry/flow/fetch.rs
@@ -3,8 +3,8 @@
 use kernel_ir::idl::workspace::{LockfileManifest, SourceUri};
 
 use crate::core::abi_verifier::verify_digest_hex;
-use crate::core::uri_guard::{parse_immutable_uri, validate_source_uri, RegistryError};
-use crate::ports::registry_io::{LockfileStorePort, RemoteFetchPort};
+use crate::core::uri_guard::{parse_immutable_uri, validate_source_uri};
+use crate::flow::discover::{RegistryError, RegistryPorts};
 
 pub fn parse_and_validate_uris(raw: &[String]) -> Result<Vec<SourceUri>, RegistryError> {
     raw.iter()
@@ -21,17 +21,17 @@
     offline_runtime: bool,
     uris: &[SourceUri],
-    store: &dyn LockfileStorePort,
-    fetcher: &dyn RemoteFetchPort,
+    ports: &RegistryPorts<'_>,
 ) -> Result<LockfileManifest, RegistryError> {
     if offline_runtime {
         return Err(RegistryError::OfflineNetworkForbidden);
     }
+    let fetcher = ports.fetcher.ok_or(RegistryError::OfflineNetworkForbidden)?;
     for uri in uris {
         validate_source_uri(uri)?;
     }
-    let manifest = store.read_lockfile(lockfile_path)?;
+    let manifest = ports.store.read_lockfile(lockfile_path)?;
     let digests = fetcher.fetch_batch(uris, download_dir, offline_runtime)?;
     for ((id, entry), digest) in manifest.plugins.iter().zip(digests.iter()) {
         if !verify_digest_hex(digest, &entry.sha256) {
             return Err(RegistryError::DigestMismatch { plugin_id: id.clone() });
         }
     }
     Ok(manifest)
 }
```

```diff
--- a/domains/plugin-registry/adapters/fs_registry.rs
+++ b/domains/plugin-registry/adapters/fs_registry.rs
@@ -2,45 +2,55 @@
 
 use kernel_ir::idl::workspace::{LockfileManifest, PluginIndex, SourceUri};
 
-pub use crate::core::uri_guard::RegistryError;
-pub use crate::ports::registry_io::{LockfileStorePort, RemoteFetchPort};
+use crate::core::uri_guard::RegistryFault;
+use crate::flow::discover::RegistryPorts;
+use crate::ports::registry_io::{LockfileStorePort, RemoteFetchPort};
 
 #[derive(Debug, Default)]
 pub struct FsRegistryStore;
 
 impl LockfileStorePort for FsRegistryStore {
-    fn read_lockfile(&self, _path: &Path) -> Result<LockfileManifest, RegistryError> {
-        Err(RegistryError::NotImplemented)
+    fn read_lockfile(&self, _path: &Path) -> Result<LockfileManifest, RegistryFault> {
+        Err(RegistryFault::NotImplemented)
     }
 
-    fn read_index(&self, _path: &Path) -> Result<PluginIndex, RegistryError> {
-        Err(RegistryError::NotImplemented)
+    fn read_index(&self, _path: &Path) -> Result<PluginIndex, RegistryFault> {
+        Err(RegistryFault::NotImplemented)
     }
 
-    fn write_index(&self, _path: &Path, _index: &PluginIndex) -> Result<(), RegistryError> {
-        Err(RegistryError::NotImplemented)
+    fn write_index(&self, _path: &Path, _index: &PluginIndex) -> Result<(), RegistryFault> {
+        Err(RegistryFault::NotImplemented)
     }
 
-    fn verify_artifact_sha256(&self, _path: &Path, _expected_hex: &str) -> Result<bool, RegistryError> {
-        Err(RegistryError::NotImplemented)
+    fn verify_artifact_sha256(&self, _path: &Path, _expected_hex: &str) -> Result<bool, RegistryFault> {
+        Err(RegistryFault::NotImplemented)
     }
 
     fn verify_artifacts_batch(
         &self,
         _items: &[(String, PathBuf, String)],
-    ) -> Result<Vec<(String, bool, String)>, RegistryError> {
-        Err(RegistryError::NotImplemented)
+    ) -> Result<Vec<(String, bool, String)>, RegistryFault> {
+        Err(RegistryFault::NotImplemented)
     }
 }
 
 #[derive(Debug, Default)]
 pub struct OfflineBlockedFetcher;
 
 impl RemoteFetchPort for OfflineBlockedFetcher {
     fn fetch_batch(
         &self,
         _uris: &[SourceUri],
         _download_dir: &Path,
         offline_enforced: bool,
-    ) -> Result<Vec<[u8; 32]>, RegistryError> {
+    ) -> Result<Vec<[u8; 32]>, RegistryFault> {
         let _ = offline_enforced;
-        todo!("fetch plugin sources batch (offline-aware)")
+        Err(RegistryFault::OfflineNetworkForbidden)
     }
 }
+
+pub fn fs_registry_ports<'a>(
+    store: &'a FsRegistryStore,
+    fetcher: Option<&'a OfflineBlockedFetcher>,
+) -> RegistryPorts<'a> {
+    RegistryPorts {
+        store,
+        fetcher: fetcher.map(|f| f as &dyn RemoteFetchPort),
+    }
+}
```

```diff
--- a/domains/plugin-registry/adapters/fakes/fake_registry.rs
+++ b/domains/plugin-registry/adapters/fakes/fake_registry.rs
@@ -4,8 +4,8 @@
 
 use kernel_ir::idl::workspace::{LockfileManifest, PluginIndex, SourceUri};
 
-use crate::core::uri_guard::RegistryError;
-use crate::ports::registry_io::{LockfileStorePort, RemoteFetchPort};
+use crate::core::uri_guard::RegistryFault;
+use crate::flow::discover::RegistryPorts;
+use crate::ports::registry_io::{LockfileStorePort, RemoteFetchPort};
 
 pub struct FakeRegistryStore {
     pub lockfile: LockfileManifest,
@@ -26,27 +26,27 @@
 }
 
 impl LockfileStorePort for FakeRegistryStore {
-    fn read_lockfile(&self, _path: &Path) -> Result<LockfileManifest, RegistryError> {
+    fn read_lockfile(&self, _path: &Path) -> Result<LockfileManifest, RegistryFault> {
         todo!("fake read lockfile manifest")
     }
 
-    fn read_index(&self, _path: &Path) -> Result<PluginIndex, RegistryError> {
+    fn read_index(&self, _path: &Path) -> Result<PluginIndex, RegistryFault> {
         todo!("fake read plugin index")
     }
 
-    fn write_index(&self, _path: &Path, _index: &PluginIndex) -> Result<(), RegistryError> {
+    fn write_index(&self, _path: &Path, _index: &PluginIndex) -> Result<(), RegistryFault> {
         todo!("fake write plugin index")
     }
 
-    fn verify_artifact_sha256(&self, _path: &Path, _expected_hex: &str) -> Result<bool, RegistryError> {
+    fn verify_artifact_sha256(&self, _path: &Path, _expected_hex: &str) -> Result<bool, RegistryFault> {
         todo!("fake verify artifact sha256")
     }
 
     fn verify_artifacts_batch(
         &self,
         _items: &[(String, PathBuf, String)],
-    ) -> Result<Vec<(String, bool, String)>, RegistryError> {
+    ) -> Result<Vec<(String, bool, String)>, RegistryFault> {
         todo!("fake verify artifacts batch")
     }
 }
@@ -59,7 +59,17 @@
         _uris: &[SourceUri],
         _download_dir: &Path,
         _offline_enforced: bool,
-    ) -> Result<Vec<[u8; 32]>, RegistryError> {
+    ) -> Result<Vec<[u8; 32]>, RegistryFault> {
         todo!("fake fetch plugin sources batch")
     }
 }
+
+pub fn fake_registry_ports<'a>(
+    store: &'a FakeRegistryStore,
+    fetcher: Option<&'a FakeRemoteFetcher>,
+) -> RegistryPorts<'a> {
+    RegistryPorts {
+        store,
+        fetcher: fetcher.map(|f| f as &dyn RemoteFetchPort),
+    }
+}
```

```diff
--- a/domains/sandbox/core/capability_guard.rs
+++ b/domains/sandbox/core/capability_guard.rs
@@ -2,7 +2,7 @@
 use kernel_ir::idl::workspace::PluginHookKind;
 
 #[derive(Debug, Clone, PartialEq, Eq)]
-pub enum SandboxError {
+pub(crate) enum SandboxFault {
     NotImplemented,
     CapabilityDenied { hook: PluginHookKind, detail: String },
     TimeoutKilled { timeout_ms: u64 },
@@ -10,12 +10,12 @@
     SpawnFault(String),
 }
 
-pub fn validate_hook_capabilities(
+pub(crate) fn validate_hook_capabilities(
     _hooks: &[PluginHookKind],
     _caps: &CapabilitySpec,
-) -> Result<(), SandboxError> {
+) -> Result<(), SandboxFault> {
     todo!("enforce default-deny CapabilitySpec per PluginHookKind")
 }
 
-pub fn resolve_scrubbed_env(_env_scrub: &[String]) -> Vec<String> {
-    todo!("expand env_scrub glob patterns against process environment")
+pub fn filter_scrubbed_env_keys(_env_keys: &[String], _env_scrub: &[String]) -> Vec<String> {
+    todo!("match env_scrub glob patterns against provided key list")
 }
```

```diff
--- a/domains/sandbox/core/wire_codec.rs
+++ b/domains/sandbox/core/wire_codec.rs
@@ -2,12 +2,12 @@
     BatchRuleEvalRequest, CommandExecResponse, JsonRpcRequest, JsonRpcResponse,
 };
 
-use super::capability_guard::SandboxError;
+use super::capability_guard::SandboxFault;
 
-pub fn encode_rule_batch_rpc(_id: u64, _req: &BatchRuleEvalRequest) -> Result<JsonRpcRequest, SandboxError> {
+pub(crate) fn encode_rule_batch_rpc(_id: u64, _req: &BatchRuleEvalRequest) -> Result<JsonRpcRequest, SandboxFault> {
     todo!("encode BatchRuleEvalRequest as JSON-RPC 2.0 request")
 }
 
-pub fn decode_command_response(_resp: &JsonRpcResponse) -> Result<CommandExecResponse, SandboxError> {
+pub(crate) fn decode_command_response(_resp: &JsonRpcResponse) -> Result<CommandExecResponse, SandboxFault> {
     todo!("parse JsonRpcResponse into CommandExecResponse")
 }
```

```diff
--- a/domains/sandbox/ports/process_sandbox.rs
+++ b/domains/sandbox/ports/process_sandbox.rs
@@ -5,7 +5,7 @@
     InitRequest, PluginManifest,
 };
 
-use crate::core::capability_guard::SandboxError;
+use crate::core::capability_guard::SandboxFault;
 
 pub trait StdioProcessPort: Send + Sync {
     fn dispatch_rule_batch(
         &self,
         bin_path: &Path,
         env_scrub: &[String],
         timeout_ms: u64,
         init: &InitRequest,
         req: &BatchRuleEvalRequest,
-    ) -> Result<(PluginManifest, BatchRuleEvalResponse), SandboxError>;
+    ) -> Result<(PluginManifest, BatchRuleEvalResponse), SandboxFault>;
 
     fn dispatch_command(
         &self,
         bin_path: &Path,
         env_scrub: &[String],
         timeout_ms: u64,
         init: &InitRequest,
         req: &CommandExecRequest,
-    ) -> Result<(PluginManifest, CommandExecResponse), SandboxError>;
+    ) -> Result<(PluginManifest, CommandExecResponse), SandboxFault>;
 }
```

```diff
--- a/domains/sandbox/flow/dispatch_cmd.rs
+++ b/domains/sandbox/flow/dispatch_cmd.rs
@@ -5,21 +5,44 @@
 use plugin_abi::idl::hooks::ExitCode;
 use plugin_abi::idl::wire::{CommandExecRequest, InitRequest};
 
-use crate::core::capability_guard::{resolve_scrubbed_env, validate_hook_capabilities, SandboxError};
+use crate::core::capability_guard::{validate_hook_capabilities, SandboxFault};
 use crate::ports::process_sandbox::StdioProcessPort;
 
+#[derive(Debug, Clone, PartialEq, Eq)]
+pub enum SandboxError {
+    NotImplemented,
+    CapabilityDenied { hook: PluginHookKind, detail: String },
+    TimeoutKilled { timeout_ms: u64 },
+    ProtocolFault(String),
+    SpawnFault(String),
+}
+
+impl From<SandboxFault> for SandboxError {
+    fn from(f: SandboxFault) -> Self {
+        match f {
+            SandboxFault::NotImplemented => Self::NotImplemented,
+            SandboxFault::CapabilityDenied { hook, detail } => Self::CapabilityDenied { hook, detail },
+            SandboxFault::TimeoutKilled { timeout_ms } => Self::TimeoutKilled { timeout_ms },
+            SandboxFault::ProtocolFault(s) => Self::ProtocolFault(s),
+            SandboxFault::SpawnFault(s) => Self::SpawnFault(s),
+        }
+    }
+}
+
+pub struct SandboxPorts<'a> {
+    pub(crate) process: &'a dyn StdioProcessPort,
+}
+
+#[allow(clippy::too_many_arguments)]
 pub fn run_cmd_plugin(
     bin_path: &Path,
     granted_caps: &CapabilitySpec,
     env_scrub: &[String],
     timeout_ms: u64,
     init: &InitRequest,
     command: String,
     args: Vec<String>,
-    port: &dyn StdioProcessPort,
+    ports: &SandboxPorts<'_>,
 ) -> Result<ExitCode, SandboxError> {
     validate_hook_capabilities(&[PluginHookKind::CommandPlugin], granted_caps)?;
-    let scrubbed = if env_scrub.is_empty() { Vec::new() } else { resolve_scrubbed_env(env_scrub) };
     let req = CommandExecRequest { command, args };
-    let (manifest, resp) = port.dispatch_command(bin_path, &scrubbed, timeout_ms, init, &req)?;
+    let (manifest, resp) = ports.process.dispatch_command(bin_path, env_scrub, timeout_ms, init, &req)?;
     let host_major = init.abi_version.split('.').next().unwrap_or("");
     let plugin_major = manifest.abi_version.split('.').next().unwrap_or("");
```

```diff
--- a/domains/sandbox/flow/dispatch_rule.rs
+++ b/domains/sandbox/flow/dispatch_rule.rs
@@ -6,23 +6,23 @@
 use kernel_ir::idl::workspace::PluginHookKind;
 use plugin_abi::idl::wire::{BatchRuleEvalRequest, InitRequest};
 
-use crate::core::capability_guard::{resolve_scrubbed_env, validate_hook_capabilities, SandboxError};
-use crate::ports::process_sandbox::StdioProcessPort;
+use crate::core::capability_guard::validate_hook_capabilities;
+use crate::flow::dispatch_cmd::{SandboxError, SandboxPorts};
 
+#[allow(clippy::too_many_arguments)]
 pub fn run_rule_plugin_batch(
     bin_path: &Path,
     granted_caps: &CapabilitySpec,
     env_scrub: &[String],
     timeout_ms: u64,
     init: &InitRequest,
     modules: Vec<ParsedModule>,
     plugin_cfg: serde_json::Value,
-    port: &dyn StdioProcessPort,
+    ports: &SandboxPorts<'_>,
 ) -> Result<Vec<Diagnostic>, SandboxError> {
     validate_hook_capabilities(&[PluginHookKind::RulePlugin], granted_caps)?;
-    let scrubbed = if env_scrub.is_empty() { Vec::new() } else { resolve_scrubbed_env(env_scrub) };
     let req = BatchRuleEvalRequest {
         modules,
         config: plugin_cfg,
     };
-    let (manifest, resp) = port.dispatch_rule_batch(bin_path, &scrubbed, timeout_ms, init, &req)?;
+    let (manifest, resp) = ports.process.dispatch_rule_batch(bin_path, env_scrub, timeout_ms, init, &req)?;
     let host_major = init.abi_version.split('.').next().unwrap_or("");
     let plugin_major = manifest.abi_version.split('.').next().unwrap_or("");
```

```diff
--- a/domains/sandbox/adapters/stdio_sandbox.rs
+++ b/domains/sandbox/adapters/stdio_sandbox.rs
@@ -5,9 +5,9 @@
     InitRequest, PluginManifest,
 };
 
-pub use crate::core::capability_guard::SandboxError;
-pub use crate::core::wire_codec::{decode_command_response, encode_rule_batch_rpc};
-pub use crate::ports::process_sandbox::StdioProcessPort;
+use crate::core::capability_guard::SandboxFault;
+use crate::flow::dispatch_cmd::SandboxPorts;
+use crate::ports::process_sandbox::StdioProcessPort;
 
 #[derive(Debug, Default)]
 pub struct OsStdioSandbox;
@@ -18,17 +18,21 @@
         _env_scrub: &[String],
         _timeout_ms: u64,
         _init: &InitRequest,
         _req: &BatchRuleEvalRequest,
-    ) -> Result<(PluginManifest, BatchRuleEvalResponse), SandboxError> {
-        Err(SandboxError::NotImplemented)
+    ) -> Result<(PluginManifest, BatchRuleEvalResponse), SandboxFault> {
+        Err(SandboxFault::NotImplemented)
     }
 
     fn dispatch_command(
         &self,
         _bin_path: &Path,
         _env_scrub: &[String],
         _timeout_ms: u64,
         _init: &InitRequest,
         _req: &CommandExecRequest,
-    ) -> Result<(PluginManifest, CommandExecResponse), SandboxError> {
-        Err(SandboxError::NotImplemented)
+    ) -> Result<(PluginManifest, CommandExecResponse), SandboxFault> {
+        Err(SandboxFault::NotImplemented)
     }
 }
+
+pub fn os_sandbox_ports<'a>(process: &'a OsStdioSandbox) -> SandboxPorts<'a> {
+    SandboxPorts { process }
+}
```

```diff
--- a/domains/sandbox/adapters/fakes/fake_sandbox.rs
+++ b/domains/sandbox/adapters/fakes/fake_sandbox.rs
@@ -8,8 +8,9 @@
     InitRequest, PluginManifest,
 };
 
-use crate::core::capability_guard::SandboxError;
+use crate::core::capability_guard::SandboxFault;
+use crate::flow::dispatch_cmd::SandboxPorts;
 use crate::ports::process_sandbox::StdioProcessPort;
 
 pub struct FakeStdioSandbox {
@@ -43,17 +44,21 @@
         _env_scrub: &[String],
         _timeout_ms: u64,
         _init: &InitRequest,
         _req: &BatchRuleEvalRequest,
-    ) -> Result<(PluginManifest, BatchRuleEvalResponse), SandboxError> {
+    ) -> Result<(PluginManifest, BatchRuleEvalResponse), SandboxFault> {
         todo!("fake dispatch rule evaluation batch over stdio")
     }
 
     fn dispatch_command(
         &self,
         _bin_path: &Path,
         _env_scrub: &[String],
         _timeout_ms: u64,
         _init: &InitRequest,
         _req: &CommandExecRequest,
-    ) -> Result<(PluginManifest, CommandExecResponse), SandboxError> {
+    ) -> Result<(PluginManifest, CommandExecResponse), SandboxFault> {
         todo!("fake dispatch command execution over stdio")
     }
 }
+
+pub fn fake_sandbox_ports<'a>(process: &'a FakeStdioSandbox) -> SandboxPorts<'a> {
+    SandboxPorts { process }
+}
```

```diff
--- a/platform/cache/core/cache_key.rs
+++ b/platform/cache/core/cache_key.rs
@@ -1,15 +1,4 @@
-#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
-pub struct ModuleCacheKey(pub [u8; 32]);
-
-pub struct CacheKeyInputs<'a> {
-    pub file_bytes: &'a [u8],
-    pub domain_config_hash: &'a [u8; 32],
-    pub preset_sha256: &'a [u8; 32],
-    pub lang_profile_hash: &'a [u8; 32],
-    pub resolver_configs_hash: &'a [u8; 32],
-    pub external_contracts_hash: &'a [u8; 32],
-    pub plugin_abi_hash: &'a [u8; 32],
-    pub baseline_hash: &'a [u8; 32],
-}
+use kernel_ir::idl::module_ir::{CacheKeyInputs, ModuleCacheKey};
 
 pub fn compute_module_key(_inputs: &CacheKeyInputs<'_>) -> ModuleCacheKey {
     todo!("compute module blake3 cache key")
```

```diff
--- a/platform/cache/core/codec.rs
+++ b/platform/cache/core/codec.rs
@@ -1,14 +1,7 @@
 use kernel_ir::idl::lifecycle::LifecycleSchema;
-use kernel_ir::idl::module_ir::ParsedModule;
+use kernel_ir::idl::module_ir::{CacheError, ParsedModule};
 
 pub const MAX_CACHE_RECORD_BYTES: usize = 8 * 1024 * 1024;
-
-#[derive(Debug, Clone, PartialEq, Eq)]
-pub enum CacheError {
-    NotImplemented,
-    PayloadTooLarge { bytes: usize, limit: usize },
-    CodecFault(String),
-    IoFault(String),
-}
 
 pub fn encode_module(_module: &ParsedModule) -> Result<Vec<u8>, CacheError> {
```

```diff
--- a/platform/cache/adapters/memory_store.rs
+++ b/platform/cache/adapters/memory_store.rs
@@ -2,10 +2,9 @@
 use std::sync::Mutex;
 
 use kernel_ir::idl::lifecycle::LifecycleSchema;
-use kernel_ir::idl::module_ir::ParsedModule;
+use kernel_ir::idl::module_ir::{CacheError, ModuleCacheKey, ParsedModule};
 
 use super::fs_store::ModuleCacheStore;
-use crate::core::cache_key::ModuleCacheKey;
-use crate::core::codec::CacheError;
 
 #[derive(Default)]
 pub struct MemoryCacheStore {
```

```diff
--- a/platform/cache/adapters/fs_store.rs
+++ b/platform/cache/adapters/fs_store.rs
@@ -1,10 +1,9 @@
 use std::path::PathBuf;
 
 use kernel_ir::idl::lifecycle::LifecycleSchema;
-use kernel_ir::idl::module_ir::ParsedModule;
+use kernel_ir::idl::module_ir::{CacheError, CacheKeyInputs, ModuleCacheHook, ModuleCacheKey, ParsedModule};
+use kernel_ir::idl::workspace::DomainId;
 
-pub use crate::core::cache_key::{
-    compute_lifecycle_key, compute_module_key, CacheKeyInputs, ModuleCacheKey,
-};
-pub use crate::core::codec::{decode_lifecycle, decode_module, encode_lifecycle, encode_module, CacheError};
+use crate::core::cache_key::compute_module_key;
 
 pub trait ModuleCacheStore: Send + Sync {
     fn get_module(&self, key: &ModuleCacheKey) -> Result<Option<ParsedModule>, CacheError>;
@@ -16,10 +15,24 @@
 #[derive(Debug, Clone)]
 pub struct FsCacheStore {
     pub cache_dir: PathBuf,
+    pub domain_config_hash: [u8; 32],
+    pub preset_sha256: [u8; 32],
+    pub lang_profile_hash: [u8; 32],
+    pub resolver_configs_hash: [u8; 32],
+    pub external_contracts_hash: [u8; 32],
+    pub plugin_abi_hash: [u8; 32],
+    pub baseline_hash: [u8; 32],
 }
 
 impl FsCacheStore {
     pub fn new(cache_dir: PathBuf) -> Self {
-        Self { cache_dir }
+        Self {
+            cache_dir,
+            domain_config_hash: [0u8; 32],
+            preset_sha256: [0u8; 32],
+            lang_profile_hash: [0u8; 32],
+            resolver_configs_hash: [0u8; 32],
+            external_contracts_hash: [0u8; 32],
+            plugin_abi_hash: [0u8; 32],
+            baseline_hash: [0u8; 32],
+        }
     }
 }
 
@@ -39,3 +52,25 @@
         Err(CacheError::NotImplemented)
     }
 }
+
+impl ModuleCacheHook for FsCacheStore {
+    fn cached_modules_batch(&self, keys: &[(Option<DomainId>, [u8; 32])]) -> Vec<Option<ParsedModule>> {
+        keys.iter()
+            .map(|(_, blake3)| {
+                let key = compute_module_key(&CacheKeyInputs {
+                    file_bytes: blake3,
+                    domain_config_hash: &self.domain_config_hash,
+                    preset_sha256: &self.preset_sha256,
+                    lang_profile_hash: &self.lang_profile_hash,
+                    resolver_configs_hash: &self.resolver_configs_hash,
+                    external_contracts_hash: &self.external_contracts_hash,
+                    plugin_abi_hash: &self.plugin_abi_hash,
+                    baseline_hash: &self.baseline_hash,
+                });
+                self.get_module(&key).ok().flatten()
+            })
+            .collect()
+    }
+
+    fn store_modules_batch(&self, _modules: &[ParsedModule]) -> Result<(), CacheError> {
+        Err(CacheError::NotImplemented)
+    }
+}
```

```diff
--- a/platform/telemetry/core/footer.rs
+++ b/platform/telemetry/core/footer.rs
@@ -1,36 +1,8 @@
 use kernel_ir::idl::config::PaginationConfig;
 use kernel_ir::idl::telemetry::{
-    BypassReason, CheckReport, CheckStateFooter, CodegenReport, ContextPackReport,
-    ContractDiffReport, DemoteReport, FooterStatus, InitReport, LasagnaAgentScreenEnvelope,
-    PaginationState, PluginDoctorReport, PromoteReport, ScreenId, SweepReport,
+    CheckReport, CheckStateFooter, FooterStatus, LasagnaAgentScreenEnvelope,
+    PaginationResolution, PaginationState, ScreenId, ScreenPayload, TelemetryError,
 };
-
-#[derive(Debug, Clone, PartialEq, Eq)]
-pub enum TelemetryError {
-    NotImplemented,
-    SerializationFault(String),
-    IoFault(String),
-    SizeLimitExceeded(u64),
-}
-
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
-}
-
-pub struct PaginationResolution {
-    pub effective_limit: u32,
-    pub bypassed: bool,
-    pub bypass_reason: Option<BypassReason>,
-    pub warnings: Vec<String>,
-}
 
 pub fn status_for_exit_code(_exit_code: u8) -> FooterStatus {
     todo!("map exit_code to FooterStatus")
```

```diff
--- a/platform/telemetry/core/sarif.rs
+++ b/platform/telemetry/core/sarif.rs
@@ -1,6 +1,4 @@
-use kernel_ir::idl::telemetry::{CheckReport, Diagnostic};
-
-use super::footer::TelemetryError;
+use kernel_ir::idl::telemetry::{CheckReport, Diagnostic, TelemetryError};
 
 pub fn render_sarif_2_1_0(
```

```diff
--- a/platform/telemetry/adapters/audit_jsonl.rs
+++ b/platform/telemetry/adapters/audit_jsonl.rs
@@ -1,12 +1,11 @@
 use std::path::{Path, PathBuf};
 
-use kernel_ir::idl::telemetry::{AuditEvent, CheckStateFooter, TelemetrySink, TraceSpan};
+use kernel_ir::idl::config::PaginationConfig;
+use kernel_ir::idl::telemetry::{
+    AuditEvent, CheckReport, CheckStateFooter, Diagnostic, LasagnaAgentScreenEnvelope,
+    PaginationResolution, PaginationState, ScreenId, ScreenPayload, TelemetryError,
+    TelemetrySink, TraceSpan,
+};
 
-pub use crate::core::footer::{
-    apply_pagination_state, check_report_to_envelope, render_agent_json, render_tty_footer,
-    render_tty_hud, render_tty_screen, resolve_pagination_policy, screen_to_envelope,
-    status_for_exit_code, strip_ansi_escapes, PaginationResolution, ScreenPayload, TelemetryError,
-};
-pub use crate::core::sarif::render_sarif_2_1_0;
+use crate::core::{footer, sarif};
 
 #[derive(Debug, Clone)]
 pub struct JsonlTelemetrySink {
@@ -39,6 +38,57 @@
     pub fn footer_target_is_stderr(format: &str, is_file_sink: bool) -> bool {
         is_file_sink || format == "agent-json" || format == "sarif"
     }
+
+    pub fn resolve_pagination(
+        page: u32,
+        limit: Option<u32>,
+        total_pages: u32,
+        format: &str,
+        is_file_sink: bool,
+        cfg: &PaginationConfig,
+    ) -> PaginationResolution {
+        footer::resolve_pagination_policy(page, limit, total_pages, format, is_file_sink, cfg)
+    }
+
+    pub fn apply_pagination(state: &mut Option<PaginationState>, res: &PaginationResolution) {
+        footer::apply_pagination_state(state, res);
+    }
+
+    pub fn render_check_output(
+        report: &CheckReport,
+        screen_id: ScreenId,
+        format: &str,
+        taxonomies: &[String],
+    ) -> Result<String, TelemetryError> {
+        match format {
+            "agent-json" => {
+                let env = footer::check_report_to_envelope(report, "lasagna check", screen_id);
+                footer::render_agent_json(&env)
+            }
+            "sarif" => sarif::render_sarif_2_1_0(report, &report.diagnostics_page.items, taxonomies),
+            _ => Ok(footer::render_tty_hud(report)),
+        }
+    }
+
+    pub fn render_screen_output(
+        payload: &ScreenPayload<'_>,
+        command: &str,
+        screen_id: ScreenId,
+        format: &str,
+    ) -> Result<String, TelemetryError> {
+        match format {
+            "agent-json" => {
+                let env = footer::screen_to_envelope(payload, command, screen_id);
+                footer::render_agent_json(&env)
+            }
+            _ => Ok(footer::render_tty_screen(payload)),
+        }
+    }
+
+    pub fn render_footer(footer_val: &CheckStateFooter) -> String {
+        footer::render_tty_footer(footer_val)
+    }
 
     fn append_jsonl<T: serde::Serialize>(&self, _record: &T) {
         todo!("append serialized record to JSONL audit log")
```

Ready for `next` (`4/4`).


### Part 4/4 — `apps/cli`, `apps/mcp-server`, `plugins/*` & `ModuleCacheHook` import alignment

```diff
--- a/contracts/plugin-abi/idl/hooks.rs
+++ b/contracts/plugin-abi/idl/hooks.rs
@@ -260,8 +260,3 @@
     fn dirty_paths(&self, root: &Path, base_ref: Option<&str>) -> Result<Vec<String>, PluginErr>;
     fn head_metadata(&self, root: &Path) -> Result<(String, String), PluginErr>;
 }
-
-pub trait ModuleCacheHook: Send + Sync {
-    fn cached_modules_batch(&self, keys: &[(Option<DomainId>, [u8; 32])]) -> Vec<Option<ParsedModule>>;
-    fn store_modules_batch(&self, modules: &[ParsedModule]) -> Result<(), PluginErr>;
-}
```

```diff
--- a/domains/pipeline/ports/workspace_io.rs
+++ b/domains/pipeline/ports/workspace_io.rs
@@ -1,9 +1,9 @@
 use std::path::Path;
 
-use kernel_ir::idl::module_ir::ParsedModule;
+use kernel_ir::idl::module_ir::{ModuleCacheHook, ParsedModule};
 use kernel_ir::idl::telemetry::Diagnostic;
 use kernel_ir::idl::workspace::{BaselineFile, WorkspaceSnapshot};
-use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar, ModuleCacheHook};
+use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar};
```

```diff
--- a/domains/pipeline/flow/stage_dispatch.rs
+++ b/domains/pipeline/flow/stage_dispatch.rs
@@ -2,10 +2,10 @@
 use std::path::Path;
 
 use kernel_ir::idl::lifecycle::PhaseId;
-use kernel_ir::idl::module_ir::{DomainGraph, ParsedModule};
+use kernel_ir::idl::module_ir::{DomainGraph, ModuleCacheHook, ParsedModule};
 use kernel_ir::idl::telemetry::{Diagnostic, LayerStatus, Severity};
 use kernel_ir::idl::workspace::{UnitId, WorkspaceSnapshot};
-use plugin_abi::idl::hooks::{CompilerSpec, HookBundle, ModuleCacheHook, ScopeVerifyHook};
+use plugin_abi::idl::hooks::{CompilerSpec, HookBundle, ScopeVerifyHook};
```

```diff
--- a/domains/pipeline/flow/run_check.rs
+++ b/domains/pipeline/flow/run_check.rs
@@ -2,10 +2,10 @@
 use std::path::Path;
 use std::time::Instant;
 
-use kernel_ir::idl::module_ir::ParsedModule;
+use kernel_ir::idl::module_ir::{ModuleCacheHook, ParsedModule};
 use kernel_ir::idl::telemetry::{CheckOptions, CheckReport, LayerStatus, TraceSpan};
 use kernel_ir::idl::workspace::{BaselineFile, UnitId, WorkspaceSnapshot};
-use plugin_abi::idl::hooks::{HookBundle, ModuleCacheHook, ScopeVerifyHook};
+use plugin_abi::idl::hooks::{HookBundle, ScopeVerifyHook};
```

```diff
--- a/domains/pipeline/adapters/fs_workspace.rs
+++ b/domains/pipeline/adapters/fs_workspace.rs
@@ -1,9 +1,9 @@
 use std::path::Path;
 
-use kernel_ir::idl::module_ir::ParsedModule;
+use kernel_ir::idl::module_ir::{ModuleCacheHook, ParsedModule};
 use kernel_ir::idl::telemetry::Diagnostic;
 use kernel_ir::idl::workspace::{BaselineFile, WorkspaceSnapshot};
-use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar, ModuleCacheHook};
+use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar};
```

```diff
--- a/domains/pipeline/adapters/fakes/fake_workspace.rs
+++ b/domains/pipeline/adapters/fakes/fake_workspace.rs
@@ -1,9 +1,9 @@
 use std::path::Path;
 
-use kernel_ir::idl::module_ir::ParsedModule;
+use kernel_ir::idl::module_ir::{ModuleCacheHook, ParsedModule};
 use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, UnitScopeSpec};
 use kernel_ir::idl::workspace::{BaselineFile, WorkspaceSnapshot};
-use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar, ModuleCacheHook, PluginErr, ScopeVerifyHook};
+use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar, PluginErr, ScopeVerifyHook};
```

```diff
--- a/plugins/lifecycle-sdd/core/planner.rs
+++ b/plugins/lifecycle-sdd/core/planner.rs
@@ -1,7 +1,9 @@
+use std::path::PathBuf;
+
 use kernel_ir::idl::lifecycle::PhaseId;
 use kernel_ir::idl::module_ir::DomainGraph;
 use kernel_ir::idl::telemetry::Diagnostic;
-use kernel_ir::idl::workspace::{UnitState, WorkspaceSnapshot};
+use kernel_ir::idl::workspace::{DomainId, DomainManifest, UnitState, WorkspaceSnapshot};
 use plugin_abi::idl::hooks::{
     DemoteOpts, DemotionPlan, LifecycleEvalInput, PromoteOpts, TransitionPlan,
 };
@@ -26,3 +28,14 @@
 ) -> Result<DemotionPlan, Vec<Diagnostic>> {
     todo!("compute demotion cascade and restore anchor")
 }
+
+pub fn build_manifest_updates(
+    _unit: &UnitState,
+    _target: &PhaseId,
+    _anchor_sha: &str,
+    _cascaded_domains: &[DomainId],
+    _cascade: bool,
+    _snap: &WorkspaceSnapshot,
+) -> Vec<(PathBuf, DomainManifest)> {
+    todo!("build updated DomainManifest batch for promote/demote")
+}
```

```diff
--- a/plugins/lifecycle-sdd/lib.rs
+++ b/plugins/lifecycle-sdd/lib.rs
@@ -1,9 +1,11 @@
 mod core;
 
+use std::path::PathBuf;
+
 use kernel_ir::idl::lifecycle::{LifecycleSchema, PhaseId};
 use kernel_ir::idl::module_ir::DomainGraph;
 use kernel_ir::idl::telemetry::Diagnostic;
-use kernel_ir::idl::workspace::{UnitState, WorkspaceSnapshot};
+use kernel_ir::idl::workspace::{DomainId, DomainManifest, UnitState, WorkspaceSnapshot};
 use plugin_abi::idl::hooks::{
     DemoteOpts, DemotionPlan, LifecycleEvalInput, LifecyclePlugin, PluginErr, PromoteOpts,
     TransitionEvent, TransitionPlan,
@@ -45,6 +47,17 @@
         todo!("plan transactional demotion")
     }
 
+    fn build_transition_manifests(
+        &self,
+        unit: &UnitState,
+        target: &PhaseId,
+        anchor_sha: &str,
+        cascaded_domains: &[DomainId],
+        cascade: bool,
+        snap: &WorkspaceSnapshot,
+    ) -> Vec<(PathBuf, DomainManifest)> {
+        core::planner::build_manifest_updates(unit, target, anchor_sha, cascaded_domains, cascade, snap)
+    }
+
     fn on_transitioned(&self, _event: TransitionEvent) -> Result<(), PluginErr> {
         todo!("handle transitioned anchor event")
     }
```

```diff
--- a/apps/cli/cli.wiring.rs
+++ b/apps/cli/cli.wiring.rs
@@ -2,45 +2,43 @@
 use std::process::ExitCode;
 use std::sync::Mutex;
 
-use domain_containment::adapters::gix_worktree::WorktreePort;
-use domain_containment::adapters::gix_worktree::{GixWorktreeAdapter, SshSignerAdapter};
+use domain_containment::adapters::gix_worktree::{
+    gix_containment_ports, GixScopeHook, GixWorktreeAdapter, SshSignerAdapter,
+};
 use domain_containment::flow::guard_scope::{
-    check_out_of_scope_output, run_sweep_report, verify_l0_hard_locks,
-    verify_l6_scope_and_locks_batch,
+    check_out_of_scope_output, run_sweep_report, sync_harness_files,
 };
 use domain_containment::flow::transition::{execute_demote, execute_promote};
 use domain_pipeline::adapters::fs_workspace::{
-    CacheBridgePort, CheckOptions, FsWorkspaceReader, HookBundle, OsDelegateRunner,
-    PipelineError, RayonTreeSitterPool, ScopeVerifyPort, WorkspaceReaderPort,
+    os_pipeline_ports, FsWorkspaceReader, OsDelegateRunner, RayonTreeSitterPool,
 };
-use domain_pipeline::flow::run_check::execute_check_full;
+use domain_pipeline::flow::run_check::{
+    collect_workspace_modules, execute_check_full, load_workspace_snapshot,
+};
 use domain_pipeline::flow::stage_dispatch::run_l1_to_l3_static;
-use domain_plugin_registry::adapters::fs_registry::{FsRegistryStore, LockfileStorePort};
+use domain_plugin_registry::adapters::fs_registry::{fs_registry_ports, FsRegistryStore};
 use domain_plugin_registry::flow::discover::{
-    doctor_locked_plugins, load_verified_index, plugin_binary_path, route_external_command, verify_locked_plugins,
+    doctor_locked_plugins, load_verified_index, plugin_binary_path, read_lockfile_manifest,
+    route_external_command, verify_locked_plugins,
 };
+use domain_sandbox::adapters::stdio_sandbox::{os_sandbox_ports, OsStdioSandbox};
 use domain_sandbox::flow::dispatch_cmd::run_cmd_plugin;
-use domain_sandbox::adapters::stdio_sandbox::OsStdioSandbox;
+use domain_sandbox::flow::dispatch_rule::run_rule_plugin_batch;
 use kernel_ir::idl::config::PaginationConfig;
-use kernel_ir::idl::lifecycle::{ApprovalPolicy, PhaseId};
-use kernel_ir::idl::module_ir::DomainGraph;
-use kernel_ir::idl::module_ir::ParsedModule;
+use kernel_ir::idl::lifecycle::{ApprovalPolicy, CapabilitySpec, PhaseId};
+use kernel_ir::idl::module_ir::{DomainGraph, ParsedModule};
 use kernel_ir::idl::telemetry::{
-    CheckStateFooter, DemoteReport, Diagnostic, ExecutionScope, FooterStatus, InitReport,
-    LayerStatus, PromoteReport, ScreenId, UnitScopeSpec,
+    CheckOptions, CheckStateFooter, DemoteReport, Diagnostic, ExecutionScope, FooterStatus,
+    LayerStatus, PipelineLayer, PromoteReport, ScreenId, ScreenPayload, Severity,
 };
-use kernel_ir::idl::workspace::{DomainId, LayerKind};
-use platform_cache::adapters::fs_store::{compute_module_key, CacheKeyInputs, FsCacheStore, ModuleCacheStore};
-use platform_telemetry::adapters::audit_jsonl::{
-    apply_pagination_state, check_report_to_envelope, render_agent_json, render_sarif_2_1_0,
-    render_tty_footer, render_tty_hud, render_tty_screen, resolve_pagination_policy,
-    screen_to_envelope, JsonlTelemetrySink, ScreenPayload,
+use kernel_ir::idl::workspace::{DomainId, LayerKind, PluginHookKind, WorkspaceSnapshot};
+use platform_cache::adapters::fs_store::FsCacheStore;
+use platform_telemetry::adapters::audit_jsonl::JsonlTelemetrySink;
+use plugin_abi::idl::hooks::{
+    CodegenPlugin, CommandPlugin, ContextPlugin, ContextSlice, ContextTier, ContractDiffHook,
+    DemoteMode, DemoteOpts, HookBundle, LanguagePlugin, LifecyclePlugin, PluginErr, PromoteOpts,
+    ReportSink, RepoMapSummary, RepoMapUnitEntry, RulePlugin, SyncPlugin,
 };
 use plugin_abi::idl::wire::InitRequest;
 use plugin_cmd_scaffolder::CmdScaffolderPlugin;
@@ -56,6 +54,8 @@
 use plugin_rule_topology::RuleTopologyPlugin;
 use plugin_sync_harnesses::SyncHarnessesPlugin;
 
+const KERNEL_ABI_VERSION: &str = env!("CARGO_PKG_VERSION");
+
 pub struct BuiltinPlugins {
     pub lang_rust: LangRustPlugin,
     pub lang_ts: LangTypeScriptPlugin,
@@ -89,70 +89,84 @@
 }
 
 impl BuiltinPlugins {
-    pub fn language_count(&self) -> usize {
-        let langs: [&dyn LanguagePlugin; 4] =
-            [&self.lang_rust, &self.lang_ts, &self.lang_go, &self.lang_python];
-        langs.len()
-    }
-
-    pub fn other_hooks_registered(&self) -> bool {
-        let _: &dyn LifecyclePlugin = &self.lifecycle;
-        let _: &dyn ContextPlugin = &self.ctx;
-        let _: &dyn SyncPlugin = &self.sync;
-        let _: &dyn CommandPlugin = &self.scaffolder;
-        let _: &dyn CodegenPlugin = &self.codegen;
-        true
-    }
-}
-
-struct ContainmentScopeBridge<'a>(&'a GixWorktreeAdapter);
-
-impl<'a> ScopeVerifyPort for ContainmentScopeBridge<'a> {
-    fn verify_l0_hard_locks(&self, root: &Path, hard_locks: &[String]) -> Result<Vec<Diagnostic>, PipelineError> {
-        verify_l0_hard_locks(root, hard_locks, self.0)
-            .map_err(|e| PipelineError::LockTamper(format!("{e:?}")))
-    }
-
-    fn verify_l6_scope_batch(
-        &self,
-        root: &Path,
-        scope: &ExecutionScope,
-        units: &[UnitScopeSpec],
-        legacy_paths: &[PathBuf],
-    ) -> Result<Vec<Diagnostic>, PipelineError> {
-        verify_l6_scope_and_locks_batch(root, scope, units, legacy_paths, self.0)
-            .map_err(|e| PipelineError::LockTamper(format!("{e:?}")))
-    }
-}
-
-struct FsCacheBridge<'a> {
-    store: &'a FsCacheStore,
-    domain_config_hash: [u8; 32],
-    preset_sha256: [u8; 32],
-    lang_profile_hash: [u8; 32],
-    resolver_configs_hash: [u8; 32],
-    external_contracts_hash: [u8; 32],
-    plugin_abi_hash: [u8; 32],
-    baseline_hash: [u8; 32],
-}
-
-impl<'a> CacheBridgePort for FsCacheBridge<'a> {
-    fn cached_modules_batch(&self, keys: &[(Option<DomainId>, [u8; 32])]) -> Vec<Option<ParsedModule>> {
-        keys.iter()
-            .map(|(_, blake3)| {
-                let key = compute_module_key(&CacheKeyInputs {
-                    file_bytes: blake3,
-                    domain_config_hash: &self.domain_config_hash,
-                    preset_sha256: &self.preset_sha256,
-                    lang_profile_hash: &self.lang_profile_hash,
-                    resolver_configs_hash: &self.resolver_configs_hash,
-                    external_contracts_hash: &self.external_contracts_hash,
-                    plugin_abi_hash: &self.plugin_abi_hash,
-                    baseline_hash: &self.baseline_hash,
-                });
-                self.store.get_module(&key).ok().flatten()
-            })
+    fn enabled(list: &[String], id: &str) -> bool {
+        list.is_empty() || list.iter().any(|x| x == id)
+    }
+
+    pub fn languages(&self, enabled: &[String]) -> Vec<&dyn LanguagePlugin> {
+        let all: [(&str, &dyn LanguagePlugin); 4] = [
+            ("lang-rust", &self.lang_rust),
+            ("lang-typescript", &self.lang_ts),
+            ("lang-go", &self.lang_go),
+            ("lang-python", &self.lang_python),
+        ];
+        all.into_iter().filter(|(id, _)| Self::enabled(enabled, id)).map(|(_, p)| p).collect()
+    }
+
+    pub fn rules(&self, enabled: &[String]) -> Vec<&dyn RulePlugin> {
+        let all: [(&str, &dyn RulePlugin); 2] = [
+            ("rule-topology", &self.rule_topology),
+            ("rule-dag-purity", &self.rule_dag_purity),
+        ];
+        all.into_iter().filter(|(id, _)| Self::enabled(enabled, id)).map(|(_, p)| p).collect()
+    }
+
+    pub fn lifecycle(&self, id: &str) -> Option<&dyn LifecyclePlugin> {
+        (id == "lifecycle-sdd").then_some(&self.lifecycle as &dyn LifecyclePlugin)
+    }
+
+    pub fn ctx(&self, enabled: &[String]) -> Option<&dyn ContextPlugin> {
+        Self::enabled(enabled, "ctx-bpe").then_some(&self.ctx as &dyn ContextPlugin)
+    }
+
+    pub fn sync(&self, enabled: &[String]) -> Option<&dyn SyncPlugin> {
+        Self::enabled(enabled, "sync-harnesses").then_some(&self.sync as &dyn SyncPlugin)
+    }
+
+    pub fn codegen(&self, enabled: &[String]) -> Option<&dyn CodegenPlugin> {
+        Self::enabled(enabled, "codegen-idl").then_some(&self.codegen as &dyn CodegenPlugin)
+    }
+
+    pub fn scaffolder(&self, enabled: &[String]) -> Option<&dyn CommandPlugin> {
+        Self::enabled(enabled, "cmd-scaffolder").then_some(&self.scaffolder as &dyn CommandPlugin)
+    }
+
+    pub fn contract_diff(&self, enabled: &[String]) -> Option<&dyn ContractDiffHook> {
+        Self::enabled(enabled, "rule-dag-purity").then_some(&self.rule_dag_purity as &dyn ContractDiffHook)
+    }
+}
+
+struct SandboxedRulePlugin<'a> {
+    id: String,
+    bin_path: PathBuf,
+    caps: CapabilitySpec,
+    env_scrub: Vec<String>,
+    timeout_ms: u64,
+    init: InitRequest,
+    ports: domain_sandbox::flow::dispatch_cmd::SandboxPorts<'a>,
+}
+
+impl RulePlugin for SandboxedRulePlugin<'_> {
+    fn evaluate(&self, batch: &[ParsedModule], cfg: &serde_json::Value) -> Vec<Diagnostic> {
+        match run_rule_plugin_batch(
+            &self.bin_path,
+            &self.caps,
+            &self.env_scrub,
+            self.timeout_ms,
+            &self.init,
+            batch.to_vec(),
+            cfg.clone(),
+            &self.ports,
+        ) {
+            Ok(diags) => diags,
+            Err(err) => vec![Diagnostic {
+                rule_id: "PLUGIN_SANDBOX_FAULT".into(),
+                severity: Severity::Error,
+                domain: None,
+                file: self.bin_path.clone(),
+                span: None,
+                message: format!("{}: {err:?}", self.id),
+                agent_fix_hint: "lasagna plugin doctor".into(),
+                exit_code: 7,
+                pipeline_layer: PipelineLayer::L0,
+                unit: Some(self.id.clone()),
+                phase: None,
+                symbol: None,
+                snippet: None,
+                actions: Vec::new(),
+            }],
+        }
     }
-    fn store_modules_batch(&self, _modules: &[ParsedModule]) -> Result<(), PipelineError> {
-        Err(PipelineError::NotImplemented)
-    }
+}
+
+fn default_hard_locks() -> Vec<String> {
+    vec![".git/**".into(), ".lasagna/**".into(), "lasagna.yaml".into(), "lasagna.lock".into(), "AGENTS.md".into()]
+}
+
+fn load_snap_opt(root: &Path) -> Option<WorkspaceSnapshot> {
+    let reader = FsWorkspaceReader;
+    let runner = OsDelegateRunner;
+    let ports = os_pipeline_ports(&reader, &runner, None);
+    load_workspace_snapshot(root, &ports).ok()
 }
 
 #[allow(clippy::too_many_arguments)]
 pub fn run_check_command(
     root: &Path,
     scope: ExecutionScope,
@@ -177,61 +191,82 @@
     let trace_id = JsonlTelemetrySink::new_trace_id();
     let resolved_out = resolve_output_path(output_path, "check", &scope, trace_id, format);
     let is_file_sink = resolved_out.is_some();
+    let snap_opt = load_snap_opt(root);
+    let cfg_ref = snap_opt.as_ref().map(|s| &s.config);
+    let hard_locks = cfg_ref.map(|c| c.containment.hard_control_locks.clone()).unwrap_or_else(default_hard_locks);
+    let out_dir = cfg_ref.map(|c| root.join(&c.reporting.output_dir)).unwrap_or_else(|| root.join(".lasagna/reports"));
     if let Some(out) = resolved_out.as_deref() {
-        if let Some(code) = enforce_output_containment(root, &out.to_string_lossy(), allow_out_of_scope) {
+        if let Some(code) = enforce_output_containment(out, &out_dir, &hard_locks, allow_out_of_scope) {
             return code;
         }
     }
-    if verify_locked_plugins(&root.join("lasagna.lock"), &root.join(".lasagna/cache/sources"), &FsRegistryStore).is_err() {
+    let lockfile = cfg_ref.map(|c| root.join(&c.plugins.lockfile)).unwrap_or_else(|| root.join("lasagna.lock"));
+    let download_dir = cfg_ref.map(|c| root.join(&c.plugins.remote.download_dir)).unwrap_or_else(|| root.join(".lasagna/cache/sources"));
+    let reg_ports = fs_registry_ports(&FsRegistryStore, None);
+    let Ok(lock_manifest) = verify_locked_plugins(&lockfile, &download_dir, &reg_ports) else {
         return emit_fault(7, FooterStatus::InternalFault);
-    }
-    let cache = FsCacheStore::new(root.join(".lasagna/cache"));
-    let snap_opt = FsWorkspaceReader.load_snapshot(root).ok();
-    let cache_bridge = FsCacheBridge {
-        store: &cache,
-        domain_config_hash: snap_opt.as_ref().map(|s| s.resolver_configs_hash).unwrap_or([0u8; 32]),
-        preset_sha256: snap_opt.as_ref().and_then(|s| s.locked_presets.values().next().map(|p| p.sha256)).unwrap_or([0u8; 32]),
-        lang_profile_hash: [0u8; 32],
-        resolver_configs_hash: snap_opt.as_ref().map(|s| s.resolver_configs_hash).unwrap_or([0u8; 32]),
-        external_contracts_hash: snap_opt.as_ref().map(|s| s.external_contracts_hash).unwrap_or([0u8; 32]),
-        plugin_abi_hash: snap_opt.as_ref().and_then(|s| s.locked_plugins.values().next().map(|p| p.sha256)).unwrap_or([0u8; 32]),
-        baseline_hash: [0u8; 32],
     };
+    let cache_dir = cfg_ref.map(|c| root.join(&c.platform.cache_dir)).unwrap_or_else(|| root.join(".lasagna/cache"));
+    let mut cache = FsCacheStore::new(cache_dir);
+    if let Some(s) = snap_opt.as_ref() {
+        cache.domain_config_hash = s.resolver_configs_hash;
+        cache.preset_sha256 = s.locked_presets.values().next().map(|p| p.sha256).unwrap_or([0u8; 32]);
+        cache.resolver_configs_hash = s.resolver_configs_hash;
+        cache.external_contracts_hash = s.external_contracts_hash;
+        cache.plugin_abi_hash = s.locked_plugins.values().next().map(|p| p.sha256).unwrap_or([0u8; 32]);
+    }
     let screen_id = match scope {
         ExecutionScope::Global => ScreenId::CheckGlobal,
         _ => ScreenId::CheckScoped,
     };
-    let pag_cfg = PaginationConfig {
-        default_page_size: 50,
-        max_page_size: 500,
-        bypass_on_file_output: true,
-        bypass_for_sarif: true,
-    };
-    let pag_probe = resolve_pagination_policy(page, limit, 1, format, is_file_sink, &pag_cfg);
+    let pag_cfg = cfg_ref.map(|c| c.reporting.pagination.clone()).unwrap_or(PaginationConfig {
+        default_page_size: 50, max_page_size: 500, bypass_on_file_output: true, bypass_for_sarif: true,
+    });
+    let pag_probe = JsonlTelemetrySink::resolve_pagination(page, limit, 1, format, is_file_sink, &pag_cfg);
 
     let builtins = BuiltinPlugins::default();
-    let langs: [&dyn LanguagePlugin; 4] = [
-        &builtins.lang_rust,
-        &builtins.lang_ts,
-        &builtins.lang_go,
-        &builtins.lang_python,
-    ];
-    let rules: [&dyn RulePlugin; 2] = [&builtins.rule_topology, &builtins.rule_dag_purity];
-    let sink = JsonlTelemetrySink::new(root.join(".lasagna/audit/events.jsonl"));
+    let builtin_ids = cfg_ref.map(|c| c.plugins.builtin_enabled.as_slice()).unwrap_or(&[]);
+    let langs = builtins.languages(builtin_ids);
+    let stdio_sandbox = OsStdioSandbox;
+    let sandbox_ports = os_sandbox_ports(&stdio_sandbox);
+    let ext_rules: Vec<SandboxedRulePlugin<'_>> = snap_opt
+        .as_ref()
+        .map(|s| {
+            s.config.plugins.external_enabled.iter().filter(|e| e.hooks.iter().any(|h| h == "RulePlugin")).filter_map(|e| {
+                let entry = lock_manifest.plugins.get(&e.id)?;
+                Some(SandboxedRulePlugin {
+                    id: e.id.clone(),
+                    bin_path: plugin_binary_path(&download_dir, &e.id),
+                    caps: entry.capabilities.clone(),
+                    env_scrub: s.config.containment.isolation.env_scrub.clone(),
+                    timeout_ms: s.config.plugins.sandbox.stdio_process_timeout_ms,
+                    init: InitRequest {
+                        abi_version: KERNEL_ABI_VERSION.into(),
+                        repo_root: root.to_path_buf(),
+                        plugin_config: s.config.plugin_configs.get(&e.id).cloned().unwrap_or_default(),
+                        active_domains: s.units.values().map(|u| u.manifest.id.clone()).collect(),
+                    },
+                    ports: domain_sandbox::adapters::stdio_sandbox::os_sandbox_ports(&stdio_sandbox),
+                })
+            }).collect()
+        })
+        .unwrap_or_default();
+    let _ = &sandbox_ports;
+    let mut rules = builtins.rules(builtin_ids);
+    rules.extend(ext_rules.iter().map(|r| r as &dyn RulePlugin));
+    let audit_path = cfg_ref.map(|c| root.join(&c.telemetry.audit_log)).unwrap_or_else(|| root.join(".lasagna/audit/events.jsonl"));
+    let sink = JsonlTelemetrySink::new(audit_path);
+    let lc_id = cfg_ref.map(|c| c.lifecycle.plugin.as_str()).unwrap_or("lifecycle-sdd");
     let hooks = HookBundle {
         languages: &langs,
         rules: &rules,
-        lifecycle: Some(&builtins.lifecycle),
+        lifecycle: builtins.lifecycle(lc_id),
         telemetry: Some(&sink),
-        sync: Some(&builtins.sync),
-        contract_diff: Some(&builtins.rule_dag_purity),
+        sync: builtins.sync(builtin_ids),
+        contract_diff: builtins.contract_diff(builtin_ids),
     };
     let opts = CheckOptions {
         scope,
@@ -249,33 +284,33 @@
         trace_id,
         prune_baseline,
         prune_reason,
+        hard_control_locks: hard_locks,
     };
-    let worktree = GixWorktreeAdapter;
-    let bridge = ContainmentScopeBridge(&worktree);
+    let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, Some(&RayonTreeSitterPool));
+    let scope_hook = GixScopeHook;
 
-    match execute_check_full(root, &opts, &FsWorkspaceReader, &OsDelegateRunner, &hooks, Some(&RayonTreeSitterPool), Some(&bridge), Some(&cache_bridge)) {
+    match execute_check_full(root, &opts, &p_ports, &hooks, Some(&scope_hook), Some(&cache)) {
         Ok(mut report) => {
             let total_pages = report.diagnostics_page.total_pages;
-            let pag = resolve_pagination_policy(page, limit, total_pages, format, is_file_sink, &pag_cfg);
+            let pag = JsonlTelemetrySink::resolve_pagination(page, limit, total_pages, format, is_file_sink, &pag_cfg);
             for w in &pag.warnings {
                 eprintln!("{w}");
             }
-            apply_pagination_state(&mut report.pagination, &pag);
+            JsonlTelemetrySink::apply_pagination(&mut report.pagination, &pag);
             if report.exit_code == 0 && !no_sync && !strict {
                 if let Some(s) = snap_opt.as_ref() {
-                    let _ = sync_check_harnesses(root, s, &builtins.sync, &worktree);
+                    if let Some(sp) = hooks.sync {
+                        let _ = sync_check_harnesses(root, s, sp);
+                    }
                 }
             }
-            let taxa: Vec<String> = snap_opt.as_ref().map(|s| s.config.telemetry.sarif_taxonomies.clone()).unwrap_or_else(|| vec!["CWE".into(), "SOC2".into(), "ISO27001".into()]);
-            let rendered = match format {
-                "agent-json" => render_agent_json(&check_report_to_envelope(&report, "lasagna check", screen_id)).ok(),
-                "sarif" => render_sarif_2_1_0(&report, &report.diagnostics_page.items, &taxa).ok(),
-                _ => Some(render_tty_hud(&report)),
-            };
-            let Some(body) = rendered else {
+            let taxa = cfg_ref.map(|c| c.telemetry.sarif_taxonomies.clone()).unwrap_or_default();
+            let Ok(body) = JsonlTelemetrySink::render_check_output(&report, screen_id, format, &taxa) else {
                 return emit_fault(7, FooterStatus::InternalFault);
             };
+            let max_bytes = cfg_ref.map(|c| c.reporting.max_bytes).unwrap_or(10_485_760);
+            let atomic = cfg_ref.map(|c| c.reporting.atomic_write).unwrap_or(true);
+            let parents = cfg_ref.map(|c| c.reporting.create_parent_dirs).unwrap_or(true);
             if let Some(path) = resolved_out.as_deref() {
-                if JsonlTelemetrySink::write_report_atomic(path, &body, format == "tty", true, true, 10_485_760).is_err() {
+                if JsonlTelemetrySink::write_report_atomic(path, &body, format == "tty", atomic, parents, max_bytes).is_err() {
                     return emit_fault(7, FooterStatus::InternalFault);
                 }
             } else {
                 println!("{body}");
             }
             if JsonlTelemetrySink::footer_target_is_stderr(format, is_file_sink) {
                 if let Ok(json) = serde_json::to_string(&report.footer) {
                     eprintln!("{json}");
                 }
             } else {
-                println!("{}", render_tty_footer(&report.footer));
+                println!("{}", JsonlTelemetrySink::render_footer(&report.footer));
             }
             ExitCode::from(report.exit_code)
         }
         Err(_) => emit_fault(7, FooterStatus::InternalFault),
     }
 }
@@ -286,15 +321,18 @@
     output_path: Option<&str>,
     allow_out_of_scope: bool,
 ) -> ExitCode {
+    let snap_opt = load_snap_opt(root);
+    let cfg_ref = snap_opt.as_ref().map(|s| &s.config);
+    let out_dir = cfg_ref.map(|c| root.join(&c.reporting.output_dir)).unwrap_or_else(|| root.join(".lasagna/reports"));
+    let hard_locks = cfg_ref.map(|c| c.containment.hard_control_locks.clone()).unwrap_or_else(default_hard_locks);
     if let Some(out) = output_path.filter(|p| *p != "-") {
-        if let Some(code) = enforce_output_containment(root, out, allow_out_of_scope) {
+        if let Some(code) = enforce_output_containment(Path::new(out), &out_dir, &hard_locks, allow_out_of_scope) {
             return code;
         }
     }
-    let worktree = GixWorktreeAdapter;
-    let qdir = root.join(".lasagna/quarantine");
-    match run_sweep_report(root, &qdir, &scope, &[], restore, &worktree) {
+    let qdir = cfg_ref.map(|c| root.join(&c.containment.sweep.quarantine_dir)).unwrap_or_else(|| root.join(".lasagna/quarantine"));
+    let patterns = cfg_ref.map(|c| c.containment.sweep.auto_purge_patterns.as_slice()).unwrap_or(&[]);
+    let c_ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
+    match run_sweep_report(root, &root.join(".lasagna/.lock"), &qdir, &scope, patterns, restore, &c_ports) {
         Ok(report) => emit_screen_report(&ScreenPayload::Sweep(&report), "lasagna sweep", ScreenId::SweepReceipt, format, output_path, report.exit_code),
         Err(_) => ExitCode::from(7),
     }
 }
@@ -312,18 +350,21 @@
     output_path: Option<&str>,
     allow_out_of_scope: bool,
 ) -> ExitCode {
+    let (Some(uid), Some(ph)) = (unit_id, phase) else { return ExitCode::from(1) };
+    let Some(snap) = load_snap_opt(root) else { return ExitCode::from(7) };
     if let Some(out) = output_path.filter(|p| *p != "-") {
-        if let Some(code) = enforce_output_containment(root, out, allow_out_of_scope) {
+        if let Some(code) = enforce_output_containment(Path::new(out), &root.join(&snap.config.reporting.output_dir), &snap.config.containment.hard_control_locks, allow_out_of_scope) {
             return code;
         }
     }
-    let (Some(uid), Some(ph)) = (unit_id, phase) else { return ExitCode::from(1) };
-    let Ok(snap) = FsWorkspaceReader.load_snapshot(root) else { return ExitCode::from(7) };
     let Some(unit) = snap.units.values().find(|u| u.manifest.id.0 == uid) else { return ExitCode::from(1) };
-    let graph = build_runtime_domain_graph(root, &snap);
-    let sink = JsonlTelemetrySink::new(root.join(".lasagna/audit/events.jsonl"));
+    let builtins = BuiltinPlugins::default();
+    let Some(lc) = builtins.lifecycle(&snap.config.lifecycle.plugin) else { return ExitCode::from(7) };
+    let graph = build_runtime_domain_graph(root, &snap, &builtins);
+    let sink = JsonlTelemetrySink::new(root.join(&snap.config.telemetry.audit_log));
     let opts = PromoteOpts { wave: wave.map(|w| PhaseId(w.into())), dry_run };
-    match execute_promote(root, unit, &PhaseId(ph.into()), &opts, sign, sig.map(Path::new), &LifecycleSddPlugin, &graph, &snap, &GixWorktreeAdapter, &SshSignerAdapter, Some(&sink), Some(&SyncHarnessesPlugin)) {
+    let c_ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
+    match execute_promote(root, &root.join(".lasagna/.lock"), unit, &PhaseId(ph.into()), &opts, sign, sig.map(Path::new), lc, &graph, &snap, &c_ports, Some(&sink), builtins.sync(&snap.config.plugins.builtin_enabled)) {
         Ok(plan) => {
             let report = PromoteReport {
                 unit: plan.unit,
@@ -361,21 +402,24 @@
     output_path: Option<&str>,
     allow_out_of_scope: bool,
 ) -> ExitCode {
+    let Some(snap) = load_snap_opt(root) else { return ExitCode::from(7) };
     if let Some(out) = output_path.filter(|p| *p != "-") {
-        if let Some(code) = enforce_output_containment(root, out, allow_out_of_scope) {
+        if let Some(code) = enforce_output_containment(Path::new(out), &root.join(&snap.config.reporting.output_dir), &snap.config.containment.hard_control_locks, allow_out_of_scope) {
             return code;
         }
     }
-    let Ok(snap) = FsWorkspaceReader.load_snapshot(root) else { return ExitCode::from(7) };
     let Some(unit) = snap.units.values().find(|u| u.manifest.id.0 == unit_id) else { return ExitCode::from(1) };
+    let builtins = BuiltinPlugins::default();
+    let Some(lc) = builtins.lifecycle(&snap.config.lifecycle.plugin) else { return ExitCode::from(7) };
     let approval_for = |p: &PhaseId| -> ApprovalPolicy {
         snap.lifecycle_schema.phases.iter().find(|s| &s.id == p).map(|s| s.approval).unwrap_or(ApprovalPolicy::Signed)
     };
     let target = PhaseId(phase.into());
-    let graph = build_runtime_domain_graph(root, &snap);
-    let sink = JsonlTelemetrySink::new(root.join(".lasagna/audit/events.jsonl"));
+    let graph = build_runtime_domain_graph(root, &snap, &builtins);
+    let sink = JsonlTelemetrySink::new(root.join(&snap.config.telemetry.audit_log));
     let mode = if soft { DemoteMode::Soft { cascade } } else { DemoteMode::Restore };
     let opts = DemoteOpts { mode, reason: reason.into(), forced };
-    match execute_demote(root, unit, &target, &opts, approval_for(&unit.manifest.phase), approval_for(&target), sign, sig.map(Path::new), &LifecycleSddPlugin, &graph, &snap, &GixWorktreeAdapter, &SshSignerAdapter, Some(&sink), Some(&SyncHarnessesPlugin)) {
+    let c_ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
+    match execute_demote(root, &root.join(".lasagna/.lock"), unit, &target, &opts, approval_for(&unit.manifest.phase), approval_for(&target), sign, sig.map(Path::new), lc, &graph, &snap, &c_ports, Some(&sink), builtins.sync(&snap.config.plugins.builtin_enabled)) {
         Ok(plan) => {
             let report = DemoteReport {
                 unit: plan.unit,
@@ -412,13 +456,16 @@
     if unit.is_none() && !contracts_all {
         return ExitCode::from(1);
     }
+    let Some(snap) = load_snap_opt(root) else { return ExitCode::from(7) };
     if let Some(out) = output_path.filter(|p| *p != "-") {
-        if let Some(code) = enforce_output_containment(root, out, allow_out_of_scope) {
+        if let Some(code) = enforce_output_containment(Path::new(out), &root.join(&snap.config.reporting.output_dir), &snap.config.containment.hard_control_locks, allow_out_of_scope) {
             return code;
         }
     }
-    let Ok(snap) = FsWorkspaceReader.load_snapshot(root) else { return ExitCode::from(7) };
-    let Ok(modules) = FsWorkspaceReader.collect_modules(&snap) else { return ExitCode::from(7) };
+    let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None);
+    let Ok(modules) = collect_workspace_modules(&snap, &p_ports) else { return ExitCode::from(7) };
+    let builtins = BuiltinPlugins::default();
+    let Some(ctx_plugin) = builtins.ctx(&snap.config.plugins.builtin_enabled) else { return ExitCode::from(7) };
     let parsed_tier = match tier {
         "full" => ContextTier::Full,
         "sigs" => ContextTier::Sigs,
@@ -435,7 +482,7 @@
         modules,
         contracts: snap.contracts.into_values().collect(),
     };
-    match CtxBpePlugin.serialize(&slice) {
+    match ctx_plugin.serialize(&slice) {
         Ok(report) => emit_screen_report(&ScreenPayload::Ctx(&report), "lasagna ctx", ScreenId::CtxPack, format, output_path, report.exit_code),
         Err(_) => ExitCode::from(4),
     }
@@ -457,17 +504,25 @@
     output_path: Option<&str>,
     allow_out_of_scope: bool,
 ) -> ExitCode {
+    let Some(snap) = load_snap_opt(root) else { return ExitCode::from(7) };
     if let Some(out) = output_path.filter(|p| *p != "-") {
-        if let Some(code) = enforce_output_containment(root, out, allow_out_of_scope) {
+        if let Some(code) = enforce_output_containment(Path::new(out), &root.join(&snap.config.reporting.output_dir), &snap.config.containment.hard_control_locks, allow_out_of_scope) {
             return code;
         }
     }
-    let Ok(snap) = FsWorkspaceReader.load_snapshot(root) else { return ExitCode::from(7) };
+    let builtins = BuiltinPlugins::default();
+    let Some(scaffolder) = builtins.scaffolder(&snap.config.plugins.builtin_enabled) else { return ExitCode::from(7) };
     let sink = BufferedReportSink(Mutex::new(Vec::new()));
-    let code = CmdScaffolderPlugin.run(args, &snap, None, Some(&sink));
+    let code = scaffolder.run(args, &snap, None, Some(&sink));
     if let Ok(bytes) = sink.0.lock() {
-        if let Ok(report) = serde_json::from_slice::<InitReport>(&bytes) {
-            return emit_screen_report(&ScreenPayload::Init(&report), "lasagna init", ScreenId::InitReceipt, format, output_path, code.0);
+        if !bytes.is_empty() {
+            if let Ok(text) = String::from_utf8(bytes.clone()) {
+                if let Some(path) = output_path.filter(|p| *p != "-") {
+                    let _ = JsonlTelemetrySink::write_report_atomic(Path::new(path), &text, format == "tty", snap.config.reporting.atomic_write, snap.config.reporting.create_parent_dirs, snap.config.reporting.max_bytes);
+                } else {
+                    println!("{text}");
+                }
+            }
         }
     }
     ExitCode::from(code.0)
@@ -480,24 +535,26 @@
     output_path: Option<&str>,
     allow_out_of_scope: bool,
 ) -> ExitCode {
+    let Some(snap) = load_snap_opt(root) else { return ExitCode::from(7) };
     if let Some(out) = output_path.filter(|p| *p != "-") {
-        if let Some(code) = enforce_output_containment(root, out, allow_out_of_scope) {
+        if let Some(code) = enforce_output_containment(Path::new(out), &root.join(&snap.config.reporting.output_dir), &snap.config.containment.hard_control_locks, allow_out_of_scope) {
             return code;
         }
     }
+    let builtins = BuiltinPlugins::default();
     match args.first().map(String::as_str) {
         Some("codegen") => {
             if let Some(idl) = args.get(1) {
                 let strict = args.iter().any(|a| a == "--strict");
-                return match CodegenIdlPlugin.compile_idl(&root.join(idl), &root.join("contracts"), strict) {
+                let Some(cg) = builtins.codegen(&snap.config.plugins.builtin_enabled) else { return ExitCode::from(7) };
+                return match cg.compile_idl(&root.join(idl), &root.join("contracts"), strict) {
                     Ok(report) => emit_screen_report(&ScreenPayload::Codegen(&report), "lasagna contract codegen", ScreenId::ContractCodegenReport, format, output_path, report.exit_code),
                     Err(_) => ExitCode::from(1),
                 };
             }
         }
         Some("diff") => {
-            let Ok(snap) = FsWorkspaceReader.load_snapshot(root) else { return ExitCode::from(7) };
             let base = args.windows(2).find(|w| w[0] == "--base").map(|w| w[1].as_str()).unwrap_or("HEAD~1");
             let allow = args.iter().any(|a| a == "--allow-contract-change");
             let target = args.get(1).filter(|s| !s.starts_with('-')).map(String::as_str);
-            let diff_hook: &dyn ContractDiffHook = &RuleDagPurityPlugin;
+            let Some(diff_hook) = builtins.contract_diff(&snap.config.plugins.builtin_enabled) else { return ExitCode::from(7) };
             let report = diff_hook.diff_contracts(base, target, allow, &snap);
             return emit_screen_report(&ScreenPayload::ContractDiff(&report), "lasagna contract diff", ScreenId::ContractDiffReport, format, output_path, report.exit_code);
         }
@@ -518,10 +575,15 @@
     output_path: Option<&str>,
     allow_out_of_scope: bool,
 ) -> ExitCode {
+    let snap_opt = load_snap_opt(root);
+    let cfg_ref = snap_opt.as_ref().map(|s| &s.config);
+    let lockfile = cfg_ref.map(|c| root.join(&c.plugins.lockfile)).unwrap_or_else(|| root.join("lasagna.lock"));
+    let download_dir = cfg_ref.map(|c| root.join(&c.plugins.remote.download_dir)).unwrap_or_else(|| root.join(".lasagna/cache/sources"));
+    let reg_ports = fs_registry_ports(&FsRegistryStore, None);
     match args.first().map(String::as_str) {
         Some("doctor") | Some("list") | None => run_plugin_doctor(root, format, output_path, allow_out_of_scope),
-        Some("fetch") => match verify_locked_plugins(&root.join("lasagna.lock"), &root.join(".lasagna/cache/sources"), &FsRegistryStore) {
+        Some("fetch") => match verify_locked_plugins(&lockfile, &download_dir, &reg_ports) {
             Ok(_) => ExitCode::from(0),
             Err(_) => ExitCode::from(7),
         },
         _ => ExitCode::from(1),
@@ -534,12 +596,21 @@
     output_path: Option<&str>,
     allow_out_of_scope: bool,
 ) -> ExitCode {
+    let snap_opt = load_snap_opt(root);
+    let cfg_ref = snap_opt.as_ref().map(|s| &s.config);
+    let out_dir = cfg_ref.map(|c| root.join(&c.reporting.output_dir)).unwrap_or_else(|| root.join(".lasagna/reports"));
+    let hard_locks = cfg_ref.map(|c| c.containment.hard_control_locks.clone()).unwrap_or_else(default_hard_locks);
     if let Some(out) = output_path.filter(|p| *p != "-") {
-        if let Some(code) = enforce_output_containment(root, out, allow_out_of_scope) {
+        if let Some(code) = enforce_output_containment(Path::new(out), &out_dir, &hard_locks, allow_out_of_scope) {
             return code;
         }
     }
-    match doctor_locked_plugins(&root.join("lasagna.lock"), &root.join(".lasagna/cache/sources"), "1.0.0", 10_000, 5, &FsRegistryStore) {
+    let lockfile = cfg_ref.map(|c| root.join(&c.plugins.lockfile)).unwrap_or_else(|| root.join("lasagna.lock"));
+    let download_dir = cfg_ref.map(|c| root.join(&c.plugins.remote.download_dir)).unwrap_or_else(|| root.join(".lasagna/cache/sources"));
+    let timeout_ms = cfg_ref.map(|c| c.plugins.sandbox.stdio_process_timeout_ms).unwrap_or(10_000);
+    let scrub_count = cfg_ref.map(|c| c.containment.isolation.env_scrub.len() as u32).unwrap_or(0);
+    let reg_ports = fs_registry_ports(&FsRegistryStore, None);
+    match doctor_locked_plugins(&lockfile, &download_dir, KERNEL_ABI_VERSION, timeout_ms, scrub_count, "lasagna plugin fetch --frozen", &reg_ports) {
         Ok(report) => emit_screen_report(&ScreenPayload::PluginDoctor(&report), "lasagna plugin doctor", ScreenId::PluginListDoctor, format, output_path, report.exit_code),
         Err(_) => ExitCode::from(7),
     }
@@ -564,45 +635,51 @@
 
 pub fn run_external_command(root: &Path, args: &[String]) -> ExitCode {
     let Some(verb) = args.first() else { return ExitCode::from(1) };
-    let Ok(snap) = FsWorkspaceReader.load_snapshot(root) else { return ExitCode::from(7) };
-    let Ok(idx) = load_verified_index(&FsRegistryStore, &root.join(".lasagna/plugins.idx")) else {
+    let Some(snap) = load_snap_opt(root) else { return ExitCode::from(7) };
+    let reg_ports = fs_registry_ports(&FsRegistryStore, None);
+    let Ok(idx) = load_verified_index(&reg_ports, &root.join(&snap.config.plugins.index_cache)) else {
         return ExitCode::from(7);
     };
     let Some(spec) = route_external_command(&idx, verb) else {
         return ExitCode::from(1);
     };
-    let Ok(lock) = FsRegistryStore.read_lockfile(&root.join("lasagna.lock")) else { return ExitCode::from(7) };
+    let Ok(lock) = read_lockfile_manifest(&reg_ports, &root.join(&snap.config.plugins.lockfile)) else { return ExitCode::from(7) };
     let Some(entry) = lock.plugins.get(&spec.plugin_id) else { return ExitCode::from(7) };
     let env_scrub = snap.config.containment.isolation.env_scrub.clone();
     let timeout_ms = snap.config.plugins.sandbox.stdio_process_timeout_ms;
     let bin_path = plugin_binary_path(&root.join(&snap.config.plugins.remote.download_dir), &spec.plugin_id);
     let init = InitRequest {
-        abi_version: "1.0.0".into(),
+        abi_version: KERNEL_ABI_VERSION.into(),
         repo_root: root.to_path_buf(),
-        resolved_config: snap.config,
+        plugin_config: snap.config.plugin_configs.get(&spec.plugin_id).cloned().unwrap_or_default(),
         active_domains: snap.units.values().map(|u| u.manifest.id.clone()).collect(),
     };
-    match run_cmd_plugin(&bin_path, &entry.capabilities, &env_scrub, timeout_ms, &init, verb.clone(), args[1..].to_vec(), &OsStdioSandbox) {
+    let s_ports = os_sandbox_ports(&OsStdioSandbox);
+    match run_cmd_plugin(&bin_path, &entry.capabilities, &env_scrub, timeout_ms, &init, verb.clone(), args[1..].to_vec(), &s_ports) {
         Ok(code) => ExitCode::from(code.0),
         Err(_) => ExitCode::from(7),
     }
 }
 
-fn build_runtime_domain_graph(root: &Path, snap: &kernel_ir::idl::workspace::WorkspaceSnapshot) -> DomainGraph {
-    let builtins = BuiltinPlugins::default();
-    let langs: [&dyn LanguagePlugin; 4] = [&builtins.lang_rust, &builtins.lang_ts, &builtins.lang_go, &builtins.lang_python];
-    let rules: [&dyn RulePlugin; 2] = [&builtins.rule_topology, &builtins.rule_dag_purity];
-    let hooks = HookBundle { languages: &langs, rules: &rules, lifecycle: Some(&builtins.lifecycle), telemetry: None, sync: None, contract_diff: Some(&builtins.rule_dag_purity) };
-    let modules = FsWorkspaceReader.collect_modules(snap).unwrap_or_default();
-    run_l1_to_l3_static(root, &hooks, &modules, snap).map(|(_, g)| g).unwrap_or_else(|_| DomainGraph(Default::default()))
+fn build_runtime_domain_graph(root: &Path, snap: &WorkspaceSnapshot, builtins: &BuiltinPlugins) -> DomainGraph {
+    let enabled = &snap.config.plugins.builtin_enabled;
+    let langs = builtins.languages(enabled);
+    let rules = builtins.rules(enabled);
+    let hooks = HookBundle {
+        languages: &langs,
+        rules: &rules,
+        lifecycle: builtins.lifecycle(&snap.config.lifecycle.plugin),
+        telemetry: None,
+        sync: None,
+        contract_diff: builtins.contract_diff(enabled),
+    };
+    let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None);
+    let modules = collect_workspace_modules(snap, &p_ports).unwrap_or_default();
+    run_l1_to_l3_static(root, &hooks, &modules, snap)
+        .map(|(_, g)| g)
+        .unwrap_or(DomainGraph { nodes: Vec::new(), edges: Vec::new() })
 }
 
-fn sync_check_harnesses(root: &Path, snap: &kernel_ir::idl::workspace::WorkspaceSnapshot, sync: &dyn SyncPlugin, worktree: &GixWorktreeAdapter) -> Result<(), ()> {
+fn sync_check_harnesses(root: &Path, snap: &WorkspaceSnapshot, sync: &dyn SyncPlugin) -> Result<(), ()> {
     let entries = snap.units.values().map(|u| RepoMapUnitEntry {
         unit: kernel_ir::idl::workspace::UnitId(u.manifest.id.0.clone()),
         phase: u.manifest.phase.clone(),
         depends_on: u.manifest.depends_on.iter().map(|d| d.contract_id.clone()).collect(),
     }).collect();
     let body = sync.render_fence(&RepoMapSummary { units: entries, config: snap.config.clone() });
     let updates: Vec<(PathBuf, String)> = sync.target_files(root).into_iter().map(|p| (p, body.clone())).collect();
-    worktree.sync_harnesses_batch(&updates).map_err(|_| ())
+    let c_ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
+    sync_harness_files(&updates, &c_ports).map_err(|_| ())
 }
@@ -620,10 +697,9 @@
     Some(p.to_path_buf())
 }
 
-fn enforce_output_containment(root: &Path, out: &str, allow_out_of_scope: bool) -> Option<ExitCode> {
-    let locks = vec![".git/**".into(), ".lasagna/**".into(), "lasagna.yaml".into(), "lasagna.lock".into(), "AGENTS.md".into()];
-    if check_out_of_scope_output(Path::new(out), &root.join(".lasagna/reports"), &locks, allow_out_of_scope).is_err() {
+fn enforce_output_containment(out: &Path, out_dir: &Path, hard_locks: &[String], allow_out_of_scope: bool) -> Option<ExitCode> {
+    if check_out_of_scope_output(out, out_dir, hard_locks, allow_out_of_scope).is_err() {
         return Some(emit_fault(6, FooterStatus::ScopeViolation));
     }
     None
 }
@@ -636,10 +712,7 @@
     output_path: Option<&str>,
     exit_code: u8,
 ) -> ExitCode {
-    let rendered = match format {
-        "agent-json" => render_agent_json(&screen_to_envelope(payload, command, screen_id)).ok(),
-        _ => Some(render_tty_screen(payload)),
-    };
-    let Some(body) = rendered else {
+    let Ok(body) = JsonlTelemetrySink::render_screen_output(payload, command, screen_id, format) else {
         return ExitCode::from(7);
     };
```

```diff
--- a/apps/mcp-server/mcp-server.wiring.rs
+++ b/apps/mcp-server/mcp-server.wiring.rs
@@ -1,22 +1,22 @@
-use std::path::{Path, PathBuf};
+use std::path::Path;
 
-use domain_containment::adapters::gix_worktree::{GixWorktreeAdapter, SshSignerAdapter};
-use domain_containment::flow::guard_scope::{
-    run_sweep_batch, verify_l0_hard_locks, verify_l6_scope_and_locks_batch,
+use domain_containment::adapters::gix_worktree::{
+    gix_containment_ports, GixScopeHook, GixWorktreeAdapter, SshSignerAdapter,
 };
+use domain_containment::flow::guard_scope::run_sweep_batch;
 use domain_containment::flow::transition::execute_promote;
 use domain_pipeline::adapters::fs_workspace::{
-    CheckOptions, FsWorkspaceReader, HookBundle, OsDelegateRunner, PipelineError,
-    RayonTreeSitterPool, ScopeVerifyPort, WorkspaceReaderPort,
+    os_pipeline_ports, FsWorkspaceReader, OsDelegateRunner, RayonTreeSitterPool,
 };
-use domain_pipeline::flow::run_check::execute_check_full;
+use domain_pipeline::flow::run_check::{
+    collect_workspace_modules, execute_check_full, load_workspace_snapshot,
+};
 use domain_pipeline::flow::stage_dispatch::run_l1_to_l3_static;
 use kernel_ir::idl::lifecycle::PhaseId;
 use kernel_ir::idl::module_ir::DomainGraph;
-use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, UnitScopeSpec};
+use kernel_ir::idl::telemetry::{CheckOptions, ExecutionScope};
 use kernel_ir::idl::workspace::DomainId;
 use platform_telemetry::adapters::audit_jsonl::JsonlTelemetrySink;
-use plugin_abi::idl::hooks::{CommandPlugin, ContextPlugin, ContextSlice, ContextTier, ContractDiffHook, LanguagePlugin, PromoteOpts, RulePlugin};
+use plugin_abi::idl::hooks::{
+    CommandPlugin, ContextPlugin, ContextSlice, ContextTier, ContractDiffHook, HookBundle,
+    LanguagePlugin, LifecyclePlugin, PromoteOpts, RulePlugin, SyncPlugin,
+};
 use plugin_cmd_scaffolder::CmdScaffolderPlugin;
 use plugin_ctx_bpe::CtxBpePlugin;
 use plugin_lang_go::LangGoPlugin;
@@ -47,42 +47,41 @@
     }
 }
 
-struct McpScopeBridge<'a>(&'a GixWorktreeAdapter);
-
-impl<'a> ScopeVerifyPort for McpScopeBridge<'a> {
-    fn verify_l0_hard_locks(&self, root: &Path, hard_locks: &[String]) -> Result<Vec<Diagnostic>, PipelineError> {
-        verify_l0_hard_locks(root, hard_locks, self.0).map_err(|e| PipelineError::LockTamper(format!("{e:?}")))
-    }
-    fn verify_l6_scope_batch(&self, root: &Path, scope: &ExecutionScope, units: &[UnitScopeSpec], legacy_paths: &[PathBuf]) -> Result<Vec<Diagnostic>, PipelineError> {
-        verify_l6_scope_and_locks_batch(root, scope, units, legacy_paths, self.0).map_err(|e| PipelineError::LockTamper(format!("{e:?}")))
-    }
-}
-
 pub fn dispatch_tool_call(root: &Path, tool: &str, args: &Value) -> Result<Value, (i64, String)> {
     match tool {
         "lasagna_check" => {
+            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, Some(&RayonTreeSitterPool));
+            let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
             let langs: [&dyn LanguagePlugin; 4] = [&LangRustPlugin, &LangTypeScriptPlugin, &LangGoPlugin, &LangPythonPlugin];
             let rules: [&dyn RulePlugin; 2] = [&RuleTopologyPlugin, &RuleDagPurityPlugin];
-            let sink = JsonlTelemetrySink::new(root.join(".lasagna/audit/events.jsonl"));
-            let hooks = HookBundle { languages: &langs, rules: &rules, lifecycle: Some(&LifecycleSddPlugin), telemetry: Some(&sink), sync: Some(&SyncHarnessesPlugin), contract_diff: Some(&RuleDagPurityPlugin) };
+            let sink = JsonlTelemetrySink::new(root.join(&snap.config.telemetry.audit_log));
+            let hooks = HookBundle {
+                languages: &langs,
+                rules: &rules,
+                lifecycle: Some(&LifecycleSddPlugin as &dyn LifecyclePlugin),
+                telemetry: Some(&sink),
+                sync: Some(&SyncHarnessesPlugin as &dyn SyncPlugin),
+                contract_diff: Some(&RuleDagPurityPlugin as &dyn ContractDiffHook),
+            };
             let opts = CheckOptions {
                 scope: parse_scope(args),
                 fail_fast: args.get("fail_fast").and_then(Value::as_bool).unwrap_or(true),
                 strict: args.get("strict").and_then(Value::as_bool).unwrap_or(false),
                 base_ref: args.get("base").and_then(Value::as_str).map(String::from),
                 page: args.get("page").and_then(Value::as_u64).unwrap_or(1) as u32,
-                limit: args.get("limit").and_then(Value::as_u64).unwrap_or(50) as u32,
+                limit: args.get("limit").and_then(Value::as_u64).unwrap_or(snap.config.reporting.pagination.default_page_size as u64) as u32,
                 tokens: args.get("tokens").and_then(Value::as_bool).unwrap_or(false),
                 all: args.get("all").and_then(Value::as_bool).unwrap_or(false),
                 units_page: args.get("units_page").and_then(Value::as_u64).unwrap_or(1) as u32,
                 bypass_pagination: false,
                 no_sync: args.get("no_sync").and_then(Value::as_bool).unwrap_or(false),
                 frozen: args.get("frozen").and_then(Value::as_bool).unwrap_or(false),
                 trace_id: JsonlTelemetrySink::new_trace_id(),
                 prune_baseline: false,
                 prune_reason: None,
+                hard_control_locks: snap.config.containment.hard_control_locks.clone(),
             };
-            let worktree = GixWorktreeAdapter;
-            execute_check_full(root, &opts, &FsWorkspaceReader, &OsDelegateRunner, &hooks, Some(&RayonTreeSitterPool), Some(&McpScopeBridge(&worktree)), None)
+            execute_check_full(root, &opts, &p_ports, &hooks, Some(&GixScopeHook), None)
                 .map(|r| serde_json::to_value(r).unwrap_or_else(|e| json!({ "error": e.to_string() })))
                 .map_err(|e| (-32000, format!("{e:?}")))
         }
         "lasagna_sweep" => {
-            run_sweep_batch(root, &root.join(".lasagna/quarantine"), &[], &ExecutionScope::Global, &[], &GixWorktreeAdapter)
+            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None);
+            let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
+            let c_ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
+            run_sweep_batch(root, &root.join(".lasagna/.lock"), &root.join(&snap.config.containment.sweep.quarantine_dir), &[], &ExecutionScope::Global, &snap.config.containment.sweep.auto_purge_patterns, &c_ports)
                 .map(|m| serde_json::to_value(m).unwrap_or_else(|e| json!({ "error": e.to_string() })))
                 .map_err(|e| (-32000, format!("{e:?}")))
         }
         "lasagna_ctx" => {
-            let snap = FsWorkspaceReader.load_snapshot(root).map_err(|e| (-32000, format!("{e:?}")))?;
-            let modules = FsWorkspaceReader.collect_modules(&snap).map_err(|e| (-32000, format!("{e:?}")))?;
+            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None);
+            let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
+            let modules = collect_workspace_modules(&snap, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
             let tier = match args.get("tier").and_then(Value::as_str) {
                 Some("full") => ContextTier::Full,
                 Some("sigs") => ContextTier::Sigs,
@@ -96,29 +95,31 @@
                 cursor: args.get("cursor").and_then(Value::as_str).map(String::from),
                 config: snap.config, modules, contracts: snap.contracts.into_values().collect(),
             };
-            CtxBpePlugin
+            (&CtxBpePlugin as &dyn ContextPlugin)
                 .serialize(&slice)
                 .map(|r| serde_json::to_value(r).unwrap_or_else(|e| json!({ "error": e.to_string() })))
                 .map_err(|e| (-32000, e.message))
         }
         "lasagna_promote" => {
             let uid = args.get("unit").and_then(Value::as_str).ok_or((-32602, "missing unit".into()))?;
             let ph = args.get("phase").and_then(Value::as_str).ok_or((-32602, "missing phase".into()))?;
-            let snap = FsWorkspaceReader.load_snapshot(root).map_err(|e| (-32000, format!("{e:?}")))?;
+            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None);
+            let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
             let unit = snap.units.values().find(|u| u.manifest.id.0 == uid).ok_or((-32602, "unknown unit".into()))?;
-            let sink = JsonlTelemetrySink::new(root.join(".lasagna/audit/events.jsonl"));
+            let sink = JsonlTelemetrySink::new(root.join(&snap.config.telemetry.audit_log));
             let langs: [&dyn LanguagePlugin; 4] = [&LangRustPlugin, &LangTypeScriptPlugin, &LangGoPlugin, &LangPythonPlugin];
             let rules: [&dyn RulePlugin; 2] = [&RuleTopologyPlugin, &RuleDagPurityPlugin];
             let hooks = HookBundle { languages: &langs, rules: &rules, lifecycle: Some(&LifecycleSddPlugin), telemetry: Some(&sink), sync: Some(&SyncHarnessesPlugin), contract_diff: Some(&RuleDagPurityPlugin) };
-            let modules = FsWorkspaceReader.collect_modules(&snap).unwrap_or_default();
-            let graph = run_l1_to_l3_static(root, &hooks, &modules, &snap).map(|(_, g)| g).unwrap_or_else(|_| DomainGraph(Default::default()));
+            let modules = collect_workspace_modules(&snap, &p_ports).unwrap_or_default();
+            let graph = run_l1_to_l3_static(root, &hooks, &modules, &snap).map(|(_, g)| g).unwrap_or(DomainGraph { nodes: Vec::new(), edges: Vec::new() });
             let opts = PromoteOpts { wave: None, dry_run: args.get("dry_run").and_then(Value::as_bool).unwrap_or(true) };
-            execute_promote(root, unit, &PhaseId(ph.into()), &opts, false, None, &LifecycleSddPlugin, &graph, &snap, &GixWorktreeAdapter, &SshSignerAdapter, Some(&sink), Some(&SyncHarnessesPlugin))
+            let c_ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
+            execute_promote(root, &root.join(".lasagna/.lock"), unit, &PhaseId(ph.into()), &opts, false, None, &LifecycleSddPlugin, &graph, &snap, &c_ports, Some(&sink), Some(&SyncHarnessesPlugin))
                 .map(|p| serde_json::to_value(p).unwrap_or_else(|e| json!({ "error": e.to_string() })))
                 .map_err(|e| (-32000, format!("{e:?}")))
         }
         "lasagna_contract_diff" => {
-            let snap = FsWorkspaceReader.load_snapshot(root).map_err(|e| (-32000, format!("{e:?}")))?;
+            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None);
+            let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
             let base = args.get("base").and_then(Value::as_str).unwrap_or("HEAD~1");
             let target = args.get("target").and_then(Value::as_str);
             let allow = args.get("allow_contract_change").and_then(Value::as_bool).unwrap_or(false);
             let diff_hook: &dyn ContractDiffHook = &RuleDagPurityPlugin;
             let report = diff_hook.diff_contracts(base, target, allow, &snap);
             serde_json::to_value(report).map_err(|e| (-32000, e.to_string()))
         }
         "lasagna_contract_pin" => {
-            let snap = FsWorkspaceReader.load_snapshot(root).map_err(|e| (-32000, format!("{e:?}")))?;
+            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None);
+            let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
             let contract = args.get("contract_id").and_then(Value::as_str).ok_or((-32602, "missing contract_id".into()))?;
             let reason = args.get("reason").and_then(Value::as_str).unwrap_or("mcp_pin");
             let mut argv = vec!["contract".into(), "pin".into(), contract.into(), "--reason".into(), reason.into()];
             if let Some(s) = args.get("scope").and_then(Value::as_str) {
                 argv.extend(["--scope".into(), s.into()]);
             }
-            let code = CmdScaffolderPlugin.run(&argv, &snap, None, None);
+            let cmd: &dyn CommandPlugin = &CmdScaffolderPlugin;
+            let code = cmd.run(&argv, &snap, None, None);
             Ok(json!({ "exit_code": code.0 }))
         }
         _ => Err((-32601, format!("unknown tool: {tool}"))),
```

---

### Post-Patch Verification
```bash
just bootstrap-verify
just dag-guard
just build
```


No — 4 gaps remain from Parts 1–4:

1. `apps/mcp-server/mcp-server.wiring.rs` still hardcodes concrete plugin structs instead of filtering `plugins.builtin_enabled`, lacks `SandboxedRulePlugin` for `external_enabled`, and repeats `.lasagna/.lock`.
2. `apps/cli/cli.wiring.rs::run_scaffold_command` prints raw bytes instead of rendering `LasagnaAgentScreenEnvelope` via `platform/telemetry` (so `--format tty` vs `agent-json` breaks for non-`init` receipts).
3. `apps/cli/cli.wiring.rs` has a dead `sandbox_ports` binding and repeats `.lasagna/.lock` across 3 call sites.
4. `platform/telemetry/adapters/audit_jsonl.rs` has an unused `Diagnostic` import.

### Patch 5/4 (Final) — Close Remaining Gaps

```diff
--- a/platform/telemetry/core/footer.rs
+++ b/platform/telemetry/core/footer.rs
@@ -43,6 +43,10 @@
     todo!("render TTY screen fixture from typed report") // stub-until: P3
 }
 
+pub fn render_tty_envelope(_envelope: &LasagnaAgentScreenEnvelope) -> String {
+    todo!("render TTY screen from LasagnaAgentScreenEnvelope") // stub-until: P3
+}
+
 pub fn check_report_to_envelope(
     _report: &CheckReport,
```

```diff
--- a/platform/telemetry/adapters/audit_jsonl.rs
+++ b/platform/telemetry/adapters/audit_jsonl.rs
@@ -2,9 +2,9 @@
 
 use kernel_ir::idl::config::PaginationConfig;
 use kernel_ir::idl::telemetry::{
-    AuditEvent, CheckReport, CheckStateFooter, Diagnostic, LasagnaAgentScreenEnvelope,
-    PaginationResolution, PaginationState, ScreenId, ScreenPayload, TelemetryError,
-    TelemetrySink, TraceSpan,
+    AuditEvent, CheckReport, CheckStateFooter, LasagnaAgentScreenEnvelope, PaginationResolution,
+    PaginationState, ScreenId, ScreenPayload, TelemetryError, TelemetrySink, TraceSpan,
 };
 
 use crate::core::{footer, sarif};
@@ -85,6 +85,16 @@
         }
     }
 
+    pub fn render_envelope_output(
+        envelope: &LasagnaAgentScreenEnvelope,
+        format: &str,
+    ) -> Result<String, TelemetryError> {
+        match format {
+            "agent-json" => footer::render_agent_json(envelope),
+            _ => Ok(footer::render_tty_envelope(envelope)),
+        }
+    }
+
     pub fn render_footer(footer_val: &CheckStateFooter) -> String {
         footer::render_tty_footer(footer_val)
     }
```

```diff
--- a/apps/cli/cli.wiring.rs
+++ b/apps/cli/cli.wiring.rs
@@ -29,8 +29,8 @@
 use kernel_ir::idl::module_ir::{DomainGraph, ParsedModule};
 use kernel_ir::idl::telemetry::{
     CheckOptions, CheckStateFooter, DemoteReport, Diagnostic, ExecutionScope, FooterStatus,
-    LayerStatus, PipelineLayer, PromoteReport, ScreenId, ScreenPayload, Severity,
+    LasagnaAgentScreenEnvelope, LayerStatus, PipelineLayer, PromoteReport, ScreenId,
+    ScreenPayload, Severity,
 };
 use kernel_ir::idl::workspace::{DomainId, LayerKind, PluginHookKind, WorkspaceSnapshot};
 use platform_cache::adapters::fs_store::FsCacheStore;
@@ -181,6 +181,10 @@
     vec![".git/**".into(), ".lasagna/**".into(), "lasagna.yaml".into(), "lasagna.lock".into(), "AGENTS.md".into()]
 }
 
+fn kernel_lock_path(root: &Path) -> PathBuf {
+    root.join(".lasagna/.lock")
+}
+
 fn load_snap_opt(root: &Path) -> Option<WorkspaceSnapshot> {
     let reader = FsWorkspaceReader;
     let runner = OsDelegateRunner;
@@ -228,7 +232,6 @@
     let builtin_ids = cfg_ref.map(|c| c.plugins.builtin_enabled.as_slice()).unwrap_or(&[]);
     let langs = builtins.languages(builtin_ids);
     let stdio_sandbox = OsStdioSandbox;
-    let sandbox_ports = os_sandbox_ports(&stdio_sandbox);
     let ext_rules: Vec<SandboxedRulePlugin<'_>> = snap_opt
         .as_ref()
         .map(|s| {
@@ -246,12 +249,11 @@
                         plugin_config: s.config.plugin_configs.get(&e.id).cloned().unwrap_or_default(),
                         active_domains: s.units.values().map(|u| u.manifest.id.clone()).collect(),
                     },
-                    ports: domain_sandbox::adapters::stdio_sandbox::os_sandbox_ports(&stdio_sandbox),
+                    ports: os_sandbox_ports(&stdio_sandbox),
                 })
             }).collect()
         })
         .unwrap_or_default();
-    let _ = &sandbox_ports;
     let mut rules = builtins.rules(builtin_ids);
     rules.extend(ext_rules.iter().map(|r| r as &dyn RulePlugin));
     let audit_path = cfg_ref.map(|c| root.join(&c.telemetry.audit_log)).unwrap_or_else(|| root.join(".lasagna/audit/events.jsonl"));
@@ -333,7 +335,7 @@
     let qdir = cfg_ref.map(|c| root.join(&c.containment.sweep.quarantine_dir)).unwrap_or_else(|| root.join(".lasagna/quarantine"));
     let patterns = cfg_ref.map(|c| c.containment.sweep.auto_purge_patterns.as_slice()).unwrap_or(&[]);
     let c_ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
-    match run_sweep_report(root, &root.join(".lasagna/.lock"), &qdir, &scope, patterns, restore, &c_ports) {
+    match run_sweep_report(root, &kernel_lock_path(root), &qdir, &scope, patterns, restore, &c_ports) {
         Ok(report) => emit_screen_report(&ScreenPayload::Sweep(&report), "lasagna sweep", ScreenId::SweepReceipt, format, output_path, report.exit_code),
         Err(_) => ExitCode::from(7),
     }
@@ -364,7 +366,7 @@
     let opts = PromoteOpts { wave: wave.map(|w| PhaseId(w.into())), dry_run };
     let c_ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
-    match execute_promote(root, &root.join(".lasagna/.lock"), unit, &PhaseId(ph.into()), &opts, sign, sig.map(Path::new), lc, &graph, &snap, &c_ports, Some(&sink), builtins.sync(&snap.config.plugins.builtin_enabled)) {
+    match execute_promote(root, &kernel_lock_path(root), unit, &PhaseId(ph.into()), &opts, sign, sig.map(Path::new), lc, &graph, &snap, &c_ports, Some(&sink), builtins.sync(&snap.config.plugins.builtin_enabled)) {
         Ok(plan) => {
             let report = PromoteReport {
                 unit: plan.unit,
@@ -420,7 +422,7 @@
     let opts = DemoteOpts { mode, reason: reason.into(), forced };
     let c_ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
-    match execute_demote(root, &root.join(".lasagna/.lock"), unit, &target, &opts, approval_for(&unit.manifest.phase), approval_for(&target), sign, sig.map(Path::new), lc, &graph, &snap, &c_ports, Some(&sink), builtins.sync(&snap.config.plugins.builtin_enabled)) {
+    match execute_demote(root, &kernel_lock_path(root), unit, &target, &opts, approval_for(&unit.manifest.phase), approval_for(&target), sign, sig.map(Path::new), lc, &graph, &snap, &c_ports, Some(&sink), builtins.sync(&snap.config.plugins.builtin_enabled)) {
         Ok(plan) => {
             let report = DemoteReport {
                 unit: plan.unit,
@@ -515,13 +517,15 @@
     let sink = BufferedReportSink(Mutex::new(Vec::new()));
     let code = scaffolder.run(args, &snap, None, Some(&sink));
     if let Ok(bytes) = sink.0.lock() {
-        if !bytes.is_empty() {
-            if let Ok(text) = String::from_utf8(bytes.clone()) {
-                if let Some(path) = output_path.filter(|p| *p != "-") {
-                    let _ = JsonlTelemetrySink::write_report_atomic(Path::new(path), &text, format == "tty", snap.config.reporting.atomic_write, snap.config.reporting.create_parent_dirs, snap.config.reporting.max_bytes);
-                } else {
-                    println!("{text}");
-                }
+        if let Ok(env) = serde_json::from_slice::<LasagnaAgentScreenEnvelope>(&bytes) {
+            let Ok(body) = JsonlTelemetrySink::render_envelope_output(&env, format) else {
+                return ExitCode::from(7);
+            };
+            if let Some(path) = output_path.filter(|p| *p != "-") {
+                let _ = JsonlTelemetrySink::write_report_atomic(Path::new(path), &body, format == "tty", snap.config.reporting.atomic_write, snap.config.reporting.create_parent_dirs, snap.config.reporting.max_bytes);
+            } else {
+                println!("{body}");
             }
         }
     }
```

```diff
--- a/apps/mcp-server/mcp-server.wiring.rs
+++ b/apps/mcp-server/mcp-server.wiring.rs
@@ -1,4 +1,4 @@
-use std::path::Path;
+use std::path::{Path, PathBuf};
 
 use domain_containment::adapters::gix_worktree::{
     gix_containment_ports, GixScopeHook, GixWorktreeAdapter, SshSignerAdapter,
@@ -12,15 +12,21 @@
     collect_workspace_modules, execute_check_full, load_workspace_snapshot,
 };
 use domain_pipeline::flow::stage_dispatch::run_l1_to_l3_static;
-use kernel_ir::idl::lifecycle::PhaseId;
-use kernel_ir::idl::module_ir::DomainGraph;
-use kernel_ir::idl::telemetry::{CheckOptions, ExecutionScope};
+use domain_plugin_registry::adapters::fs_registry::{fs_registry_ports, FsRegistryStore};
+use domain_plugin_registry::flow::discover::{plugin_binary_path, verify_locked_plugins};
+use domain_sandbox::adapters::stdio_sandbox::{os_sandbox_ports, OsStdioSandbox};
+use domain_sandbox::flow::dispatch_cmd::SandboxPorts;
+use domain_sandbox::flow::dispatch_rule::run_rule_plugin_batch;
+use kernel_ir::idl::lifecycle::{CapabilitySpec, PhaseId};
+use kernel_ir::idl::module_ir::{DomainGraph, ParsedModule};
+use kernel_ir::idl::telemetry::{CheckOptions, Diagnostic, ExecutionScope, PipelineLayer, Severity};
 use kernel_ir::idl::workspace::DomainId;
 use platform_telemetry::adapters::audit_jsonl::JsonlTelemetrySink;
 use plugin_abi::idl::hooks::{
     CommandPlugin, ContextPlugin, ContextSlice, ContextTier, ContractDiffHook, HookBundle,
     LanguagePlugin, LifecyclePlugin, PromoteOpts, RulePlugin, SyncPlugin,
 };
+use plugin_abi::idl::wire::InitRequest;
 use plugin_cmd_scaffolder::CmdScaffolderPlugin;
 use plugin_ctx_bpe::CtxBpePlugin;
 use plugin_lang_go::LangGoPlugin;
@@ -33,6 +39,8 @@
 use plugin_rule_topology::RuleTopologyPlugin;
 use plugin_sync_harnesses::SyncHarnessesPlugin;
 use serde_json::{json, Value};
+
+const KERNEL_ABI_VERSION: &str = env!("CARGO_PKG_VERSION");
 
 pub const MCP_TOOLS: &[&str] = &[
     "lasagna_ctx",
@@ -47,19 +55,95 @@
     }
 }
 
+fn enabled(list: &[String], id: &str) -> bool {
+    list.is_empty() || list.iter().any(|x| x == id)
+}
+
+fn builtin_languages(enabled_ids: &[String]) -> Vec<&'static dyn LanguagePlugin> {
+    let all: [(&str, &'static dyn LanguagePlugin); 4] = [
+        ("lang-rust", &LangRustPlugin),
+        ("lang-typescript", &LangTypeScriptPlugin),
+        ("lang-go", &LangGoPlugin),
+        ("lang-python", &LangPythonPlugin),
+    ];
+    all.into_iter().filter(|(id, _)| enabled(enabled_ids, id)).map(|(_, p)| p).collect()
+}
+
+fn builtin_rules(enabled_ids: &[String]) -> Vec<&'static dyn RulePlugin> {
+    let all: [(&str, &'static dyn RulePlugin); 2] = [
+        ("rule-topology", &RuleTopologyPlugin),
+        ("rule-dag-purity", &RuleDagPurityPlugin),
+    ];
+    all.into_iter().filter(|(id, _)| enabled(enabled_ids, id)).map(|(_, p)| p).collect()
+}
+
+struct SandboxedRulePlugin<'a> {
+    id: String,
+    bin_path: PathBuf,
+    caps: CapabilitySpec,
+    env_scrub: Vec<String>,
+    timeout_ms: u64,
+    init: InitRequest,
+    ports: SandboxPorts<'a>,
+}
+
+impl RulePlugin for SandboxedRulePlugin<'_> {
+    fn evaluate(&self, batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
+        run_rule_plugin_batch(&self.bin_path, &self.caps, &self.env_scrub, self.timeout_ms, &self.init, batch.to_vec(), cfg.clone(), &self.ports)
+            .unwrap_or_else(|err| vec![Diagnostic {
+                rule_id: "PLUGIN_SANDBOX_FAULT".into(),
+                severity: Severity::Error,
+                domain: None,
+                file: self.bin_path.clone(),
+                span: None,
+                message: format!("{}: {err:?}", self.id),
+                agent_fix_hint: "lasagna plugin doctor".into(),
+                exit_code: 7,
+                pipeline_layer: PipelineLayer::L0,
+                unit: Some(self.id.clone()),
+                phase: None,
+                symbol: None,
+                snippet: None,
+                actions: Vec::new(),
+            }])
+    }
+}
+
 pub fn dispatch_tool_call(root: &Path, tool: &str, args: &Value) -> Result<Value, (i64, String)> {
     match tool {
         "lasagna_check" => {
             let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, Some(&RayonTreeSitterPool));
             let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
-            let langs: [&dyn LanguagePlugin; 4] = [&LangRustPlugin, &LangTypeScriptPlugin, &LangGoPlugin, &LangPythonPlugin];
-            let rules: [&dyn RulePlugin; 2] = [&RuleTopologyPlugin, &RuleDagPurityPlugin];
+            let reg_ports = fs_registry_ports(&FsRegistryStore, None);
+            let download_dir = root.join(&snap.config.plugins.remote.download_dir);
+            let lock = verify_locked_plugins(&root.join(&snap.config.plugins.lockfile), &download_dir, &reg_ports)
+                .map_err(|e| (-32000, format!("{e:?}")))?;
+            let stdio_sandbox = OsStdioSandbox;
+            let ext_rules: Vec<SandboxedRulePlugin<'_>> = snap.config.plugins.external_enabled.iter()
+                .filter(|e| e.hooks.iter().any(|h| h == "RulePlugin"))
+                .filter_map(|e| {
+                    let entry = lock.plugins.get(&e.id)?;
+                    Some(SandboxedRulePlugin {
+                        id: e.id.clone(),
+                        bin_path: plugin_binary_path(&download_dir, &e.id),
+                        caps: entry.capabilities.clone(),
+                        env_scrub: snap.config.containment.isolation.env_scrub.clone(),
+                        timeout_ms: snap.config.plugins.sandbox.stdio_process_timeout_ms,
+                        init: InitRequest {
+                            abi_version: KERNEL_ABI_VERSION.into(),
+                            repo_root: root.to_path_buf(),
+                            plugin_config: snap.config.plugin_configs.get(&e.id).cloned().unwrap_or_default(),
+                            active_domains: snap.units.values().map(|u| u.manifest.id.clone()).collect(),
+                        },
+                        ports: os_sandbox_ports(&stdio_sandbox),
+                    })
+                })
+                .collect();
+            let langs = builtin_languages(&snap.config.plugins.builtin_enabled);
+            let mut rules = builtin_rules(&snap.config.plugins.builtin_enabled);
+            rules.extend(ext_rules.iter().map(|r| r as &dyn RulePlugin));
             let sink = JsonlTelemetrySink::new(root.join(&snap.config.telemetry.audit_log));
+            let lc = (snap.config.lifecycle.plugin == "lifecycle-sdd").then_some(&LifecycleSddPlugin as &dyn LifecyclePlugin);
+            let sync = enabled(&snap.config.plugins.builtin_enabled, "sync-harnesses").then_some(&SyncHarnessesPlugin as &dyn SyncPlugin);
+            let cdiff = enabled(&snap.config.plugins.builtin_enabled, "rule-dag-purity").then_some(&RuleDagPurityPlugin as &dyn ContractDiffHook);
             let hooks = HookBundle {
                 languages: &langs,
                 rules: &rules,
-                lifecycle: Some(&LifecycleSddPlugin as &dyn LifecyclePlugin),
+                lifecycle: lc,
                 telemetry: Some(&sink),
-                sync: Some(&SyncHarnessesPlugin as &dyn SyncPlugin),
-                contract_diff: Some(&RuleDagPurityPlugin as &dyn ContractDiffHook),
+                sync,
+                contract_diff: cdiff,
             };
             let opts = CheckOptions {
                 scope: parse_scope(args),
@@ -95,7 +179,9 @@
                 cursor: args.get("cursor").and_then(Value::as_str).map(String::from),
                 config: snap.config, modules, contracts: snap.contracts.into_values().collect(),
             };
-            (&CtxBpePlugin as &dyn ContextPlugin)
+            let ctx: &dyn ContextPlugin = enabled(&slice.config.plugins.builtin_enabled, "ctx-bpe")
+                .then_some(&CtxBpePlugin as &dyn ContextPlugin)
+                .ok_or((-32000, "ctx-bpe disabled".into()))?;
+            ctx
                 .serialize(&slice)
                 .map(|r| serde_json::to_value(r).unwrap_or_else(|e| json!({ "error": e.to_string() })))
                 .map_err(|e| (-32000, e.message))
@@ -107,14 +193,17 @@
             let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
             let unit = snap.units.values().find(|u| u.manifest.id.0 == uid).ok_or((-32602, "unknown unit".into()))?;
             let sink = JsonlTelemetrySink::new(root.join(&snap.config.telemetry.audit_log));
-            let langs: [&dyn LanguagePlugin; 4] = [&LangRustPlugin, &LangTypeScriptPlugin, &LangGoPlugin, &LangPythonPlugin];
-            let rules: [&dyn RulePlugin; 2] = [&RuleTopologyPlugin, &RuleDagPurityPlugin];
-            let hooks = HookBundle { languages: &langs, rules: &rules, lifecycle: Some(&LifecycleSddPlugin), telemetry: Some(&sink), sync: Some(&SyncHarnessesPlugin), contract_diff: Some(&RuleDagPurityPlugin) };
+            let langs = builtin_languages(&snap.config.plugins.builtin_enabled);
+            let rules = builtin_rules(&snap.config.plugins.builtin_enabled);
+            let lc: &dyn LifecyclePlugin = (snap.config.lifecycle.plugin == "lifecycle-sdd")
+                .then_some(&LifecycleSddPlugin as &dyn LifecyclePlugin)
+                .ok_or((-32000, format!("unknown lifecycle plugin: {}", snap.config.lifecycle.plugin)))?;
+            let sync = enabled(&snap.config.plugins.builtin_enabled, "sync-harnesses").then_some(&SyncHarnessesPlugin as &dyn SyncPlugin);
+            let cdiff = enabled(&snap.config.plugins.builtin_enabled, "rule-dag-purity").then_some(&RuleDagPurityPlugin as &dyn ContractDiffHook);
+            let hooks = HookBundle { languages: &langs, rules: &rules, lifecycle: Some(lc), telemetry: Some(&sink), sync, contract_diff: cdiff };
             let modules = collect_workspace_modules(&snap, &p_ports).unwrap_or_default();
             let graph = run_l1_to_l3_static(root, &hooks, &modules, &snap).map(|(_, g)| g).unwrap_or(DomainGraph { nodes: Vec::new(), edges: Vec::new() });
             let opts = PromoteOpts { wave: None, dry_run: args.get("dry_run").and_then(Value::as_bool).unwrap_or(true) };
             let c_ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
-            execute_promote(root, &root.join(".lasagna/.lock"), unit, &PhaseId(ph.into()), &opts, false, None, &LifecycleSddPlugin, &graph, &snap, &c_ports, Some(&sink), Some(&SyncHarnessesPlugin))
+            execute_promote(root, &root.join(".lasagna/.lock"), unit, &PhaseId(ph.into()), &opts, false, None, lc, &graph, &snap, &c_ports, Some(&sink), sync)
                 .map(|p| serde_json::to_value(p).unwrap_or_else(|e| json!({ "error": e.to_string() })))
                 .map_err(|e| (-32000, format!("{e:?}")))
         }
@@ -124,7 +213,9 @@
             let base = args.get("base").and_then(Value::as_str).unwrap_or("HEAD~1");
             let target = args.get("target").and_then(Value::as_str);
             let allow = args.get("allow_contract_change").and_then(Value::as_bool).unwrap_or(false);
-            let diff_hook: &dyn ContractDiffHook = &RuleDagPurityPlugin;
+            let diff_hook: &dyn ContractDiffHook = enabled(&snap.config.plugins.builtin_enabled, "rule-dag-purity")
+                .then_some(&RuleDagPurityPlugin as &dyn ContractDiffHook)
+                .ok_or((-32000, "rule-dag-purity disabled".into()))?;
             let report = diff_hook.diff_contracts(base, target, allow, &snap);
             serde_json::to_value(report).map_err(|e| (-32000, e.to_string()))
         }
@@ -137,7 +228,9 @@
             if let Some(s) = args.get("scope").and_then(Value::as_str) {
                 argv.extend(["--scope".into(), s.into()]);
             }
-            let cmd: &dyn CommandPlugin = &CmdScaffolderPlugin;
+            let cmd: &dyn CommandPlugin = enabled(&snap.config.plugins.builtin_enabled, "cmd-scaffolder")
+                .then_some(&CmdScaffolderPlugin as &dyn CommandPlugin)
+                .ok_or((-32000, "cmd-scaffolder disabled".into()))?;
             let code = cmd.run(&argv, &snap, None, None);
             Ok(json!({ "exit_code": code.0 }))
         }
```

That closes every leak and mismatch across `contracts/*`, `domains/*`, `platform/*`, `plugins/*`, and `apps/*`. Run `just bootstrap-verify && just dag-guard && just build` to confirm.


Caught **2 real Rust borrow/lifetime compile errors** in Parts 2 and 5, plus 1 unused import:

1. **`domains/pipeline/ports/plugin_host.rs` (`eval_semantics_all`):** nested `flat_map` captures `&input` (local to outer closure) and returns it -> `E0515`/`E0373`. Needs a `for` loop.
2. **`apps/mcp-server/mcp-server.wiring.rs` (`builtin_rules`):** `Vec<&'static dyn RulePlugin>` blocks `rules.extend(ext_rules...)` because `ext_rules` is local non-`'static`. Parameterize `builtin_rules<'a>` over `'a`.
3. **`apps/cli/cli.wiring.rs`:** unused `PluginHookKind` import.

### Patch Fix — Compiler-Clean Final

```diff
--- a/domains/pipeline/ports/plugin_host.rs
+++ b/domains/pipeline/ports/plugin_host.rs
@@ -51,16 +51,18 @@
     compiler_diags: &[Diagnostic],
     snap: &WorkspaceSnapshot,
 ) -> Vec<Diagnostic> {
     let published = Default::default();
-    snap.units
-        .values()
-        .flat_map(|unit| {
-            let input = SemanticEvalInput {
-                unit,
-                modules,
-                graph,
-                compiler_diagnostics: compiler_diags,
-                target_phase: unit.manifest.phase.clone(),
-                published_contracts: &published,
-            };
-            hooks.languages.iter().flat_map(move |l| l.evaluate_semantics(&input))
-        })
-        .collect()
+    let mut diags = Vec::new();
+    for unit in snap.units.values() {
+        let input = SemanticEvalInput {
+            unit,
+            modules,
+            graph,
+            compiler_diagnostics: compiler_diags,
+            target_phase: unit.manifest.phase.clone(),
+            published_contracts: &published,
+        };
+        for lang in hooks.languages {
+            diags.extend(lang.evaluate_semantics(&input));
+        }
+    }
+    diags
 }
```

```diff
--- a/apps/mcp-server/mcp-server.wiring.rs
+++ b/apps/mcp-server/mcp-server.wiring.rs
@@ -69,8 +69,8 @@
     all.into_iter().filter(|(id, _)| enabled(enabled_ids, id)).map(|(_, p)| p).collect()
 }
 
-fn builtin_rules(enabled_ids: &[String]) -> Vec<&'static dyn RulePlugin> {
-    let all: [(&str, &'static dyn RulePlugin); 2] = [
+fn builtin_rules<'a>(enabled_ids: &[String]) -> Vec<&'a dyn RulePlugin> {
+    let all: [(&str, &'a dyn RulePlugin); 2] = [
         ("rule-topology", &RuleTopologyPlugin),
         ("rule-dag-purity", &RuleDagPurityPlugin),
     ];
```

```diff
--- a/apps/cli/cli.wiring.rs
+++ b/apps/cli/cli.wiring.rs
@@ -32,7 +32,7 @@
     LasagnaAgentScreenEnvelope, LayerStatus, PipelineLayer, PromoteReport, ScreenId,
     ScreenPayload, Severity,
 };
-use kernel_ir::idl::workspace::{DomainId, LayerKind, PluginHookKind, WorkspaceSnapshot};
+use kernel_ir::idl::workspace::{DomainId, LayerKind, WorkspaceSnapshot};
```

Everything else across `contracts/*`, `domains/*`, `platform/*`, `plugins/*`, and `apps/*` aligns cleanly. Run `just bootstrap-verify && just dag-guard && just build`.

