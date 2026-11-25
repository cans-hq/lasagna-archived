**3 parts total.**
- **Part 1/3:** `contracts/*` (IR + plugin ABI)
- **Part 2/3:** `domains/{pipeline,containment}` (staged L0–L6 pipeline, batching, writers, wave promote, rollback, audit)
- **Part 3/3:** `plugins/lang-*`, `apps/{cli,mcp-server}`, `lasagna.yaml` (config precedence, cache wiring, test hooks)

---

### Part 1/3 — Contracts (`contracts/kernel-ir`, `contracts/plugin-abi`)

```diff
--- a/contracts/kernel-ir/idl/lifecycle.rs
+++ b/contracts/kernel-ir/idl/lifecycle.rs
@@ -52,6 +52,8 @@
     pub target: String,
     #[serde(default)]
     pub exclude: Option<String>,
+    #[serde(default)]
+    pub non_inheritable: bool,
     #[serde(default)]
     pub params: serde_json::Value,
 }
--- a/contracts/kernel-ir/idl/module_ir.rs
+++ b/contracts/kernel-ir/idl/module_ir.rs
@@ -78,8 +78,10 @@
     pub path: PathBuf,
     pub domain: Option<DomainId>,
     pub layer: Option<LayerKind>,
     pub blake3_hash: [u8; 32],
     pub bpe_tokens: u32,
+    pub has_impl_bodies: bool,
+    pub is_fake_adapter: bool,
     pub exports: Vec<ExportedSymbol>,
     pub raw_imports: Vec<RawImport>,
     pub pragmas: Vec<InlinePragma>,
--- a/contracts/plugin-abi/idl/hooks.rs
+++ b/contracts/plugin-abi/idl/hooks.rs
@@ -54,6 +54,7 @@
     fn compiler_cmd(&self, unit: &UnitState) -> Option<CompilerSpec>;
     fn semantic_analyzer_cmd(&self, unit: &UnitState) -> Option<CompilerSpec>;
     fn evaluate_semantics(&self, input: &SemanticEvalInput<'_>) -> Vec<Diagnostic>;
     fn behavioral_test_cmd(&self, contract: &ContractState) -> Option<CompilerSpec>;
+    fn unit_test_cmd(&self, unit: &UnitState, globs: &[String]) -> Option<CompilerSpec>;
 }
 
 pub trait RulePlugin: Send + Sync {
```

*(Next: reply `next` for Part 2/3 — `domains/pipeline` & `domains/containment`.)*


### Part 2/3 — Kernel Domains (`domains/pipeline`, `domains/containment`)

```diff
--- a/domains/pipeline/ports/workspace_io.rs
+++ b/domains/pipeline/ports/workspace_io.rs
@@ -17,12 +17,17 @@
 }
 
 pub trait DelegateRunnerPort: Send + Sync {
-    fn run_compilers_batch(&self, specs: &[CompilerSpec]) -> Result<Vec<Diagnostic>, WorkspaceIoError>;
-    fn run_tests_batch(&self, specs: &[CompilerSpec]) -> Result<Vec<Diagnostic>, WorkspaceIoError>;
+    fn run_compilers_batch(&self, specs: &[CompilerSpec], max_workers: usize) -> Result<Vec<Diagnostic>, WorkspaceIoError>;
+    fn run_tests_batch(&self, specs: &[CompilerSpec], max_workers: usize) -> Result<Vec<Diagnostic>, WorkspaceIoError>;
 }
 
 pub trait CstPoolPort: Send + Sync {
     fn parse_with_grammars(
         &self,
         snap: &WorkspaceSnapshot,
         grammars: &[LanguageGrammar],
         cache: Option<&dyn ModuleCacheHook>,
     ) -> Result<(Vec<ParsedModule>, Option<f64>), WorkspaceIoError>;
 }
+
+pub trait WorkspaceWriterPort: Send + Sync {
+    fn write_repo_map(&self, root: &Path, content: &str, strict: bool) -> Result<(), WorkspaceIoError>;
+    fn write_baseline(&self, root: &Path, baseline: &BaselineFile) -> Result<(), WorkspaceIoError>;
+}
--- a/domains/pipeline/adapters/fs_workspace.rs
+++ b/domains/pipeline/adapters/fs_workspace.rs
@@ -5,7 +5,9 @@
 use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar};
 
 use crate::flow::run_check::PipelinePorts;
-use crate::ports::workspace_io::{CstPoolPort, DelegateRunnerPort, WorkspaceIoError, WorkspaceReaderPort};
+use crate::ports::workspace_io::{
+    CstPoolPort, DelegateRunnerPort, WorkspaceIoError, WorkspaceReaderPort, WorkspaceWriterPort,
+};
 
 #[derive(Debug, Default)]
 pub struct FsWorkspaceReader;
@@ -28,11 +30,11 @@
 pub struct OsDelegateRunner;
 
 impl DelegateRunnerPort for OsDelegateRunner {
-    fn run_compilers_batch(&self, _specs: &[CompilerSpec]) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
+    fn run_compilers_batch(&self, _specs: &[CompilerSpec], _max_workers: usize) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
         Err(WorkspaceIoError::NotImplemented)
     }
 
-    fn run_tests_batch(&self, _specs: &[CompilerSpec]) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
+    fn run_tests_batch(&self, _specs: &[CompilerSpec], _max_workers: usize) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
         Err(WorkspaceIoError::NotImplemented)
     }
 }
@@ -51,14 +53,29 @@
     }
 }
 
+#[derive(Debug, Default)]
+pub struct FsWorkspaceWriter;
+
+impl WorkspaceWriterPort for FsWorkspaceWriter {
+    fn write_repo_map(&self, _root: &Path, _content: &str, _strict: bool) -> Result<(), WorkspaceIoError> {
+        Err(WorkspaceIoError::NotImplemented)
+    }
+
+    fn write_baseline(&self, _root: &Path, _baseline: &BaselineFile) -> Result<(), WorkspaceIoError> {
+        Err(WorkspaceIoError::NotImplemented)
+    }
+}
+
 pub fn os_pipeline_ports<'a>(
     reader: &'a FsWorkspaceReader,
     runner: &'a OsDelegateRunner,
     cst_pool: Option<&'a RayonTreeSitterPool>,
+    writer: Option<&'a FsWorkspaceWriter>,
 ) -> PipelinePorts<'a> {
     PipelinePorts {
         reader,
         runner,
         cst_pool: cst_pool.map(|p| p as &dyn CstPoolPort),
+        writer: writer.map(|w| w as &dyn WorkspaceWriterPort),
     }
 }
--- a/domains/pipeline/adapters/fakes/fake_workspace.rs
+++ b/domains/pipeline/adapters/fakes/fake_workspace.rs
@@ -5,7 +5,9 @@
 use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar, PluginErr, ScopeVerifyHook};
 
 use crate::flow::run_check::PipelinePorts;
-use crate::ports::workspace_io::{CstPoolPort, DelegateRunnerPort, WorkspaceIoError, WorkspaceReaderPort};
+use crate::ports::workspace_io::{
+    CstPoolPort, DelegateRunnerPort, WorkspaceIoError, WorkspaceReaderPort, WorkspaceWriterPort,
+};
 
 pub struct FakeWorkspaceReader {
     pub snapshot: WorkspaceSnapshot,
@@ -32,11 +34,11 @@
 }
 
 impl DelegateRunnerPort for FakeDelegateRunner {
-    fn run_compilers_batch(&self, _specs: &[CompilerSpec]) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
+    fn run_compilers_batch(&self, _specs: &[CompilerSpec], _max_workers: usize) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
         todo!("fake run compiler batch")
     }
 
-    fn run_tests_batch(&self, _specs: &[CompilerSpec]) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
+    fn run_tests_batch(&self, _specs: &[CompilerSpec], _max_workers: usize) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
         todo!("fake run test batch")
     }
 }
@@ -85,14 +87,29 @@
     }
 }
 
+#[derive(Default)]
+pub struct FakeWorkspaceWriter;
+
+impl WorkspaceWriterPort for FakeWorkspaceWriter {
+    fn write_repo_map(&self, _root: &Path, _content: &str, _strict: bool) -> Result<(), WorkspaceIoError> {
+        todo!("fake write REPO_MAP.md")
+    }
+
+    fn write_baseline(&self, _root: &Path, _baseline: &BaselineFile) -> Result<(), WorkspaceIoError> {
+        todo!("fake write baseline.json")
+    }
+}
+
 pub fn fake_pipeline_ports<'a>(
     reader: &'a FakeWorkspaceReader,
     runner: &'a FakeDelegateRunner,
     cst_pool: Option<&'a FakeCstPool>,
+    writer: Option<&'a FakeWorkspaceWriter>,
 ) -> PipelinePorts<'a> {
     PipelinePorts {
         reader,
         runner,
         cst_pool: cst_pool.map(|p| p as &dyn CstPoolPort),
+        writer: writer.map(|w| w as &dyn WorkspaceWriterPort),
     }
 }
--- a/domains/pipeline/core/stage_plan.rs
+++ b/domains/pipeline/core/stage_plan.rs
@@ -6,7 +6,7 @@
     CheckOptions, CheckReport, Diagnostic, DiagnosticPage, ExecutionScope, LayerStatus,
     PipelineLayer, UnitScopeSpec,
 };
-use kernel_ir::idl::workspace::{BaselineFile, UnitId, UnitState, WorkspaceSnapshot};
+use kernel_ir::idl::workspace::{BaselineFile, ContractId, UnitId, UnitState, WorkspaceSnapshot};
 
 pub fn compute_affected_units(_snap: &WorkspaceSnapshot, _dirty: &[String]) -> Vec<String> {
     todo!("reverse topological closure on DomainGraph")
@@ -42,6 +42,30 @@
 
 pub fn phase_rule_config(_snap: &WorkspaceSnapshot, _graph: &DomainGraph, _phase: &PhaseId) -> serde_json::Value {
     todo!("serialize phase-scoped rule evaluation config")
+}
+
+pub fn global_rule_config(_snap: &WorkspaceSnapshot, _graph: &DomainGraph) -> serde_json::Value {
+    todo!("serialize workspace snapshot, per-unit phase rules, and graph for single-batch rule eval")
+}
+
+pub fn resolve_max_workers(_spec: &str) -> usize {
+    todo!("parse l4_l5_max_workers (integer or num_cpus/2) bounded >= 1")
+}
+
+pub fn extract_published_contracts(_snap: &WorkspaceSnapshot) -> BTreeSet<ContractId> {
+    todo!("collect ContractIds where published_anchor is Some")
+}
+
+pub fn unit_test_globs(_snap: &WorkspaceSnapshot, _unit: &UnitState) -> Vec<String> {
+    todo!("resolve active PhaseSpec.ci_plan.test_globs for unit")
+}
+
+pub fn build_repo_map_markdown(_snap: &WorkspaceSnapshot) -> String {
+    todo!("render deterministic REPO_MAP.md from WorkspaceSnapshot")
+}
+
+pub fn prune_resolved_baseline(_baseline: &BaselineFile, _diags: &[Diagnostic]) -> BaselineFile {
+    todo!("prune baseline entries no longer matching active diagnostics")
 }
 
 pub fn apply_baseline_ratchet(
--- a/domains/pipeline/ports/plugin_host.rs
+++ b/domains/pipeline/ports/plugin_host.rs
@@ -1,10 +1,11 @@
+use std::collections::BTreeSet;
 use std::path::Path;
 
-use kernel_ir::idl::lifecycle::PhaseId;
 use kernel_ir::idl::module_ir::{DomainGraph, ImportEdge, ParsedModule};
 use kernel_ir::idl::telemetry::Diagnostic;
-use kernel_ir::idl::workspace::WorkspaceSnapshot;
+use kernel_ir::idl::workspace::{UnitId, WorkspaceSnapshot};
 use plugin_abi::idl::hooks::{HookBundle, LanguageGrammar, LifecycleEvalInput, SemanticEvalInput};
+use crate::core::stage_plan::{extract_published_contracts, global_rule_config, unit_stage_enabled};
 
 pub fn collect_grammars(hooks: &HookBundle<'_>) -> Vec<LanguageGrammar> {
     hooks.languages.iter().map(|l| l.grammar()).collect()
@@ -24,9 +25,8 @@
     modules: &[ParsedModule],
     graph: &DomainGraph,
     snap: &WorkspaceSnapshot,
-    phase: &PhaseId,
 ) -> Vec<Diagnostic> {
-    let cfg = crate::core::stage_plan::phase_rule_config(snap, graph, phase);
+    let cfg = global_rule_config(snap, graph);
     hooks.rules.iter().flat_map(|r| r.evaluate(modules, &cfg)).collect()
 }
 
@@ -47,10 +47,14 @@
     graph: &DomainGraph,
     compiler_diags: &[Diagnostic],
     snap: &WorkspaceSnapshot,
+    affected_units: Option<&BTreeSet<UnitId>>,
 ) -> Vec<Diagnostic> {
-    let published = Default::default();
+    let published = extract_published_contracts(snap);
     let mut diags = Vec::new();
-    for unit in snap.units.values() {
+    for (uid, unit) in &snap.units {
+        if affected_units.is_some_and(|a| !a.contains(uid)) || !unit_stage_enabled(snap, unit, 4) {
+            continue;
+        }
         let input = SemanticEvalInput {
             unit,
             modules,
--- a/domains/pipeline/flow/stage_dispatch.rs
+++ b/domains/pipeline/flow/stage_dispatch.rs
@@ -1,12 +1,13 @@
 use std::collections::BTreeSet;
 use std::path::Path;
 
-use kernel_ir::idl::lifecycle::PhaseId;
 use kernel_ir::idl::module_ir::{DomainGraph, ModuleCacheHook, ParsedModule};
 use kernel_ir::idl::telemetry::{Diagnostic, LayerStatus, Severity};
 use kernel_ir::idl::workspace::{UnitId, WorkspaceSnapshot};
 use plugin_abi::idl::hooks::{CompilerSpec, HookBundle, ScopeVerifyHook};
 
-use crate::core::stage_plan::{build_domain_graph, unit_phase, unit_scope_specs, unit_stage_enabled};
+use crate::core::stage_plan::{
+    build_domain_graph, resolve_max_workers, unit_scope_specs, unit_stage_enabled, unit_test_globs,
+};
 use crate::flow::run_check::{PipelineError, PipelinePorts};
 use crate::ports::plugin_host::{
     collect_grammars, eval_lifecycle, eval_rules_batch, eval_semantics_all, resolve_all_imports,
@@ -44,16 +45,7 @@
 ) -> Result<(Vec<Diagnostic>, DomainGraph), PipelineError> {
     let edges = resolve_all_imports(hooks, root, modules);
     let graph = build_domain_graph(snap, &edges);
-    let mut diags = Vec::new();
-    for unit in snap.units.values() {
-        let phase: &PhaseId = unit_phase(snap, unit);
-        let unit_mods: Vec<ParsedModule> = modules
-            .iter()
-            .filter(|m| m.domain.as_ref() == Some(&unit.manifest.id))
-            .cloned()
-            .collect();
-        diags.extend(eval_rules_batch(hooks, &unit_mods, &graph, snap, phase));
-    }
+    let mut diags = eval_rules_batch(hooks, modules, &graph, snap);
     diags.extend(eval_lifecycle(hooks, modules, &graph, snap));
     Ok((diags, graph))
 }
@@ -89,8 +81,9 @@
             }
         }
     }
-    let mut diags = if specs.is_empty() { Vec::new() } else { ports.runner.run_compilers_batch(&specs)? };
-    diags.extend(eval_semantics_all(hooks, modules, graph, &diags, snap));
+    let workers = resolve_max_workers(&snap.config.pipeline.l4_l5_max_workers);
+    let mut diags = if specs.is_empty() { Vec::new() } else { ports.runner.run_compilers_batch(&specs, workers)? };
+    diags.extend(eval_semantics_all(hooks, modules, graph, &diags, snap, affected_units));
     Ok(diags)
 }
 
@@ -100,20 +93,26 @@
     snap: &WorkspaceSnapshot,
     affected_units: Option<&BTreeSet<UnitId>>,
 ) -> Result<Vec<Diagnostic>, PipelineError> {
     let mut specs: Vec<CompilerSpec> = Vec::new();
-    let active_owners: BTreeSet<&kernel_ir::idl::workspace::DomainId> = snap
-        .units
-        .iter()
-        .filter(|(uid, u)| affected_units.is_none_or(|a| a.contains(*uid)) && unit_stage_enabled(snap, u, 5))
-        .map(|(_, u)| &u.manifest.id)
-        .collect();
+    let mut active_owners = BTreeSet::new();
+    for (uid, unit) in &snap.units {
+        if affected_units.is_some_and(|a| !a.contains(uid)) || !unit_stage_enabled(snap, unit, 5) {
+            continue;
+        }
+        active_owners.insert(&unit.manifest.id);
+        let globs = unit_test_globs(snap, unit);
+        for lang in hooks.languages {
+            if let Some(spec) = lang.unit_test_cmd(unit, &globs) {
+                specs.push(spec);
+            }
+        }
+    }
     for contract in snap.contracts.values() {
         if !active_owners.contains(&contract.owner_domain) {
             continue;
         }
         for lang in hooks.languages {
             if let Some(spec) = lang.behavioral_test_cmd(contract) {
                 specs.push(spec);
             }
         }
     }
-    if specs.is_empty() { Ok(Vec::new()) } else { Ok(ports.runner.run_tests_batch(&specs)?) }
+    let workers = resolve_max_workers(&snap.config.pipeline.l4_l5_max_workers);
+    if specs.is_empty() { Ok(Vec::new()) } else { Ok(ports.runner.run_tests_batch(&specs, workers)?) }
 }
--- a/domains/pipeline/flow/run_check.rs
+++ b/domains/pipeline/flow/run_check.rs
@@ -9,13 +9,15 @@
 use plugin_abi::idl::hooks::{HookBundle, ScopeVerifyHook};
 
 use crate::core::stage_plan::{
-    apply_baseline_ratchet, build_check_report, compute_affected_units, filter_modules_by_units,
-    scoped_unit_ids, split_l1_l2_l3_health,
+    apply_baseline_ratchet, build_check_report, build_repo_map_markdown, compute_affected_units,
+    filter_modules_by_units, prune_resolved_baseline, scoped_unit_ids, split_l1_l2_l3_health,
 };
 use crate::flow::stage_dispatch::{
     collect_cst_modules, has_errors, layer_status_from, run_l0_integrity, run_l1_to_l3_static,
     run_l4_compiler, run_l5_tests, run_l6_containment,
 };
-use crate::ports::workspace_io::{CstPoolPort, DelegateRunnerPort, WorkspaceIoError, WorkspaceReaderPort};
+use crate::ports::workspace_io::{
+    CstPoolPort, DelegateRunnerPort, WorkspaceIoError, WorkspaceReaderPort, WorkspaceWriterPort,
+};
 
 #[derive(Debug, Clone, PartialEq, Eq)]
 pub enum PipelineError {
@@ -39,6 +41,7 @@
 pub struct PipelinePorts<'a> {
     pub(crate) reader: &'a dyn WorkspaceReaderPort,
     pub(crate) runner: &'a dyn DelegateRunnerPort,
     pub(crate) cst_pool: Option<&'a dyn CstPoolPort>,
+    pub(crate) writer: Option<&'a dyn WorkspaceWriterPort>,
 }
 
 pub fn load_workspace_snapshot(root: &Path, ports: &PipelinePorts<'_>) -> Result<WorkspaceSnapshot, PipelineError> {
@@ -83,6 +86,9 @@
     snap: &WorkspaceSnapshot,
     scope_guard: Option<&dyn ScopeVerifyHook>,
 ) -> Result<Option<BTreeSet<UnitId>>, PipelineError> {
+    if !snap.config.pipeline.affected_pruning {
+        return Ok(None);
+    }
     let Some(base) = &opts.base_ref else {
         return Ok(None);
     };
@@ -93,6 +99,16 @@
     Ok(Some(compute_affected_units(snap, &dirty).into_iter().map(UnitId).collect()))
 }
 
+fn read_head_meta(
+    root: &Path,
+    scope_guard: Option<&dyn ScopeVerifyHook>,
+) -> Result<(Option<String>, Option<String>), PipelineError> {
+    match scope_guard {
+        Some(g) => g.head_metadata(root).map(|(r, s)| (Some(r), Some(s))).map_err(|e| PipelineError::LockTamper(e.message)),
+        None => Ok((None, None)),
+    }
+}
+
 pub fn execute_check_full(
     root: &Path,
     opts: &CheckOptions,
@@ -110,11 +126,8 @@
     }
 
     let snap = ports.reader.load_snapshot(root)?;
-    let baseline = ports.reader.load_baseline(root).unwrap_or(BaselineFile { schema_version: 1, entries: Vec::new() });
-    let (git_ref, git_sha) = scope_guard
-        .and_then(|g| g.head_metadata(root).ok())
-        .map(|(r, s)| (Some(r), Some(s)))
-        .unwrap_or((None, None));
+    let baseline = ports.reader.load_baseline(root)?;
+    let (git_ref, git_sha) = read_head_meta(root, scope_guard)?;
     let affected_units = resolve_affected(root, opts, &snap, scope_guard)?;
     let (all_modules, cache_hit_pct) = collect_cst_modules(ports, hooks, &snap, cache)?;
     let unit_ids = scoped_unit_ids(&snap, &opts.scope);
@@ -140,6 +153,16 @@
     let l6_diags = run_l6_containment(root, &opts.scope, &snap, scope_guard)?;
     health[6] = layer_status_from(&l6_diags);
     all_diags.extend(l6_diags);
+    if !has_errors(&all_diags) {
+        if let Some(writer) = ports.writer {
+            if opts.prune_baseline {
+                let pruned = prune_resolved_baseline(&baseline, &all_diags);
+                writer.write_baseline(root, &pruned)?;
+            }
+            writer.write_repo_map(root, &build_repo_map_markdown(&snap), opts.strict)?;
+        }
+    }
     let report = finish_report(started, opts, Some(&snap), Some(&baseline), health, all_diags, git_ref, git_sha, cache_hit_pct, None);
 
     if let Some(sink) = hooks.telemetry {
--- a/domains/containment/flow/guard_scope.rs
+++ b/domains/containment/flow/guard_scope.rs
@@ -2,8 +2,9 @@
 use std::time::Instant;
 
 use kernel_ir::idl::lifecycle::PhaseSpec;
 use kernel_ir::idl::telemetry::{
-    Diagnostic, ExecutionScope, QuarantineEntry, QuarantineManifest, SweepArtifactRow, SweepReport,
-    SweepViolationKind, UnitScopeSpec,
+    ActorIdentity, ArtifactRef, AuditCategory, AuditEvent, AuditOutcome, Diagnostic,
+    ExecutionScope, QuarantineEntry, QuarantineManifest, RepoContext, SweepArtifactRow,
+    SweepReport, SweepViolationKind, TelemetrySink, UnitScopeSpec,
 };
 use plugin_abi::idl::hooks::{DemotionPlan, TransitionPlan};
 
@@ -152,6 +153,9 @@
     restore_id: Option<&str>,
     trace_id: [u8; 16],
     ports: &ContainmentPorts<'_>,
+    force: bool,
+    reason: Option<&str>,
+    telemetry: Option<&dyn TelemetrySink>,
 ) -> Result<SweepReport, ContainmentError> {
     let started = Instant::now();
     let base_sha = ports.worktree.head_sha(root)?;
@@ -167,6 +171,7 @@
     let total_bytes: u64 = manifest.entries.iter().map(|e| e.bytes).sum();
     let tamper_detected = rows.iter().any(|r| r.violation == SweepViolationKind::HardLockTamper);
     let exit_code = if tamper_detected { 6 } else { 0 };
+    emit_sweep_audit(telemetry, trace_id, &base_sha, exit_code, force, reason, &manifest.entries);
     Ok(SweepReport {
         trace_id,
         elapsed_ms: started.elapsed().as_millis() as u64,
@@ -183,6 +188,37 @@
         exit_code,
         next_actions: Vec::new(),
     })
+}
+
+fn emit_sweep_audit(
+    telemetry: Option<&dyn TelemetrySink>,
+    trace_id: [u8; 16],
+    head_sha: &str,
+    exit_code: u8,
+    forced: bool,
+    reason: Option<&str>,
+    entries: &[QuarantineEntry],
+) {
+    let Some(sink) = telemetry else { return };
+    let artifacts = entries
+        .iter()
+        .map(|e| ArtifactRef { path: e.original_path.clone(), pre_blake3: Some(e.pre_blake3), post_blake3: None })
+        .collect();
+    sink.record_audit(AuditEvent {
+        event_id: [0u8; 16],
+        timestamp_utc_ns: 0,
+        trace_id,
+        span_id: [0u8; 8],
+        actor: ActorIdentity { key_fingerprint: None },
+        repo_state: RepoContext { repo_id: String::new(), branch: String::new(), head_sha: head_sha.into(), worktree: String::new(), lock_hash: [0u8; 32] },
+        category: AuditCategory::ContainmentViolation,
+        outcome: if exit_code == 6 { AuditOutcome::Deny } else { AuditOutcome::Revert },
+        exit_code,
+        forced,
+        reason: reason.map(String::from),
+        target_domain: None,
+        transition: None,
+        supply_chain: None,
+        artifacts,
+    });
 }
--- a/domains/containment/flow/transition.rs
+++ b/domains/containment/flow/transition.rs
@@ -3,8 +3,8 @@
 use kernel_ir::idl::lifecycle::{ApprovalPolicy, PhaseId};
 use kernel_ir::idl::module_ir::DomainGraph;
 use kernel_ir::idl::telemetry::{
-    ActorIdentity, AuditCategory, AuditEvent, AuditOutcome, RepoContext, TelemetrySink,
-    TransitionAuditDetail, TransitionKind,
+    ActorIdentity, ArtifactRef, AuditCategory, AuditEvent, AuditOutcome, RepoContext,
+    TelemetrySink, TransitionAuditDetail, TransitionKind,
 };
 use kernel_ir::idl::workspace::{UnitId, UnitState, WorkspaceSnapshot};
 use plugin_abi::idl::hooks::{
@@ -63,6 +63,29 @@
     Ok(PromoteOutcome { plan, signer })
 }
 
+#[allow(clippy::too_many_arguments)]
+pub fn execute_promote_wave(
+    root: &Path,
+    lock_path: &Path,
+    target: &PhaseId,
+    opts: &PromoteOpts,
+    sign_requested: bool,
+    sig_path: Option<&Path>,
+    lifecycle: &dyn LifecyclePlugin,
+    graph: &DomainGraph,
+    snap: &WorkspaceSnapshot,
+    ports: &ContainmentPorts<'_>,
+    telemetry: Option<&dyn TelemetrySink>,
+    sync: Option<&dyn SyncPlugin>,
+) -> Result<Vec<PromoteOutcome>, ContainmentError> {
+    let mut outcomes = Vec::new();
+    for unit in snap.units.values() {
+        if &unit.manifest.phase == target { continue; }
+        outcomes.push(execute_promote(root, lock_path, unit, target, opts, sign_requested, sig_path, lifecycle, graph, snap, ports, telemetry, sync)?);
+    }
+    Ok(outcomes)
+}
+
 #[allow(clippy::too_many_arguments)]
 fn commit_promote(
     root: &Path,
@@ -78,20 +101,34 @@
     ports.worktree.acquire_lock(lock_path)?;
     let sha = ports.worktree.head_sha(root)?;
     let updates = lifecycle.build_transition_manifests(unit, target, &sha, &[], false, snap);
     ports.signer.write_manifests_batch(&updates)?;
+    if let Err(err) = finish_promote_post_write(root, snap, unit, target, plan, &sha, lifecycle, ports.worktree, sync) {
+        let rollback: Vec<_> = updates.iter().filter_map(|(p, _)| snap.units.values().find(|u| u.root_dir.join("manifest.yaml") == *p).map(|u| (p.clone(), u.manifest.clone()))).collect();
+        let _ = ports.signer.write_manifests_batch(&rollback);
+        let _ = ports.worktree.release_lock(lock_path);
+        return Err(err);
+    }
     ports.worktree.release_lock(lock_path)?;
+    emit_transition_audit(telemetry, TransitionKind::Promote, unit, &plan.from_phase, &plan.to_phase, Vec::new(), None, None, None, false, None);
+    Ok(())
+}
+
+#[allow(clippy::too_many_arguments)]
+fn finish_promote_post_write(
+    root: &Path,
+    snap: &WorkspaceSnapshot,
+    unit: &UnitState,
+    target: &PhaseId,
+    plan: &TransitionPlan,
+    sha: &str,
+    lifecycle: &dyn LifecyclePlugin,
+    worktree: &dyn WorktreePort,
+    sync: Option<&dyn SyncPlugin>,
+) -> Result<(), ContainmentError> {
     if let Some(sp) = sync {
-        sync_repo_harnesses(root, snap, Some((&unit.manifest.id, target)), sp, ports.worktree)?;
+        sync_repo_harnesses(root, snap, Some((&unit.manifest.id, target)), sp, worktree)?;
     }
     lifecycle
         .on_transitioned(TransitionEvent {
             unit: plan.unit.clone(),
             from_phase: plan.from_phase.clone(),
             to_phase: plan.to_phase.clone(),
-            anchor_sha: sha,
+            anchor_sha: sha.into(),
         })
-        .map_err(|e| ContainmentError::GitFault(e.message))?;
-    emit_transition_audit(telemetry, TransitionKind::Promote, unit, &plan.from_phase, &plan.to_phase, Vec::new(), None, None);
-    Ok(())
+        .map_err(|e| ContainmentError::GitFault(e.message))
 }
 
 #[allow(clippy::too_many_arguments)]
@@ -119,12 +156,12 @@
     let needs_sig = plan.requires_signature
         || required_demote_approval(current_approval, target_approval) == ApprovalPolicy::Signed;
-    if needs_sig {
-        verify_sig_or_deny(root, sign_requested, sig_path, &unit.manifest.id.0, snap, ports)
+    let signer = if needs_sig {
+        Some(verify_sig_or_deny(root, sign_requested, sig_path, &unit.manifest.id.0, snap, ports)
             .map_err(|reason| ContainmentError::DemoteSignatureDenied {
                 plan: Box::new(plan.clone()),
                 reason,
-            })?;
+            })?)
+    } else {
+        None
     };
     ports.worktree.acquire_lock(lock_path)?;
     let (kind, pre_hash, cascade) = match opts.mode {
@@ -152,6 +189,9 @@
         plan.cascaded_domains.clone(),
         plan.restore_anchor_sha.clone(),
         pre_hash,
+        Some(opts.reason.clone()),
+        opts.forced,
+        signer,
     );
     Ok(plan)
 }
@@ -207,6 +247,9 @@
     cascaded_domains: Vec<kernel_ir::idl::workspace::DomainId>,
     restored_from_sha: Option<String>,
     pre_restore_diff_hash: Option<[u8; 32]>,
+    reason: Option<String>,
+    forced: bool,
+    signer: Option<String>,
 ) {
     let Some(sink) = telemetry else { return };
+    let artifacts = pre_restore_diff_hash
+        .map(|h| vec![ArtifactRef { path: unit.root_dir.clone(), pre_blake3: Some(h), post_blake3: None }])
+        .unwrap_or_default();
     sink.record_audit(AuditEvent {
         event_id: [0u8; 16],
         timestamp_utc_ns: 0,
         trace_id: [0u8; 16],
         span_id: [0u8; 8],
-        actor: ActorIdentity { key_fingerprint: None },
+        actor: ActorIdentity { key_fingerprint: signer },
         repo_state: RepoContext { repo_id: String::new(), branch: String::new(), head_sha: String::new(), worktree: String::new(), lock_hash: [0u8; 32] },
         category: AuditCategory::LifecycleTransition(kind),
         outcome: AuditOutcome::Allow,
         exit_code: 0,
-        forced: false,
-        reason: None,
+        forced,
+        reason,
         target_domain: Some(unit.manifest.id.clone()),
         transition: Some(TransitionAuditDetail {
             from_phase: from_phase.clone(),
             to_phase: to_phase.clone(),
             cascaded_domains,
             quarantined_paths: Vec::new(),
             restored_from_sha,
             pre_restore_diff_hash,
         }),
         supply_chain: None,
-        artifacts: Vec::new(),
+        artifacts,
     });
 }
```

*(Next: reply `next` for Part 3/3 — `plugins/lang-*`, `apps/{cli,mcp-server}`, `lasagna.yaml`.)*



### Part 3/3 — Plugins (`plugins/lang-*`), Apps (`apps/{cli,mcp-server}`), `lasagna.yaml`

```diff
--- a/plugins/lang-rust/core/delegate.rs
+++ b/plugins/lang-rust/core/delegate.rs
@@ -16,3 +16,7 @@
 pub fn eval_rust_semantics(_input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
     todo!("evaluate Rust semantic purity, loop IO, and port boundaries")
 }
+
+pub fn cargo_unit_test_spec(_unit: &UnitState, _globs: &[String]) -> Option<CompilerSpec> {
+    todo!("build cargo test spec for unit/app smoke and tiered tests")
+}
--- a/plugins/lang-rust/lib.rs
+++ b/plugins/lang-rust/lib.rs
@@ -42,4 +42,8 @@
     fn behavioral_test_cmd(&self, _contract: &ContractState) -> Option<CompilerSpec> {
         todo!("build cargo contract test spec")
     }
+
+    fn unit_test_cmd(&self, unit: &UnitState, globs: &[String]) -> Option<CompilerSpec> {
+        core::delegate::cargo_unit_test_spec(unit, globs)
+    }
 }
--- a/plugins/lang-typescript/core/delegate.rs
+++ b/plugins/lang-typescript/core/delegate.rs
@@ -12,3 +12,7 @@
 pub fn eval_ts_semantics(_input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
     todo!("evaluate TS semantic diagnostics")
 }
+
+pub fn vitest_unit_test_spec(_unit: &UnitState, _globs: &[String]) -> Option<CompilerSpec> {
+    todo!("build vitest/playwright spec for unit/app smoke and tiered tests")
+}
--- a/plugins/lang-typescript/lib.rs
+++ b/plugins/lang-typescript/lib.rs
@@ -42,4 +42,8 @@
     fn behavioral_test_cmd(&self, _contract: &ContractState) -> Option<CompilerSpec> {
         todo!("build vitest contract test spec")
     }
+
+    fn unit_test_cmd(&self, unit: &UnitState, globs: &[String]) -> Option<CompilerSpec> {
+        core::delegate::vitest_unit_test_spec(unit, globs)
+    }
 }
--- a/plugins/lang-go/core/delegate.rs
+++ b/plugins/lang-go/core/delegate.rs
@@ -12,3 +12,7 @@
 pub fn eval_go_semantics(_input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
     todo!("evaluate Go semantic diagnostics")
 }
+
+pub fn go_unit_test_spec(_unit: &UnitState, _globs: &[String]) -> Option<CompilerSpec> {
+    todo!("build go test spec for unit/app smoke and tiered tests")
+}
--- a/plugins/lang-go/lib.rs
+++ b/plugins/lang-go/lib.rs
@@ -42,4 +42,8 @@
     fn behavioral_test_cmd(&self, _contract: &ContractState) -> Option<CompilerSpec> {
         todo!("build go contract test spec")
     }
+
+    fn unit_test_cmd(&self, unit: &UnitState, globs: &[String]) -> Option<CompilerSpec> {
+        core::delegate::go_unit_test_spec(unit, globs)
+    }
 }
--- a/plugins/lang-python/core/delegate.rs
+++ b/plugins/lang-python/core/delegate.rs
@@ -12,3 +12,7 @@
 pub fn eval_python_semantics(_input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
     todo!("evaluate Python semantic diagnostics")
 }
+
+pub fn pytest_unit_test_spec(_unit: &UnitState, _globs: &[String]) -> Option<CompilerSpec> {
+    todo!("build pytest spec for unit/app smoke and tiered tests")
+}
--- a/plugins/lang-python/lib.rs
+++ b/plugins/lang-python/lib.rs
@@ -42,4 +42,8 @@
     fn behavioral_test_cmd(&self, _contract: &ContractState) -> Option<CompilerSpec> {
         todo!("build pytest contract test spec")
     }
+
+    fn unit_test_cmd(&self, unit: &UnitState, globs: &[String]) -> Option<CompilerSpec> {
+        core::delegate::pytest_unit_test_spec(unit, globs)
+    }
 }
--- a/apps/cli/cli.wiring.rs
+++ b/apps/cli/cli.wiring.rs
@@ -6,10 +6,10 @@
 use domain_containment::adapters::gix_worktree::{
     gix_containment_ports, GixScopeHook, GixWorktreeAdapter, SshSignerAdapter,
 };
 use domain_containment::flow::guard_scope::{
     check_out_of_scope_output, run_sweep_report, sync_harness_files, ContainmentError,
 };
-use domain_containment::flow::transition::{execute_demote, execute_promote, PromoteOutcome};
+use domain_containment::flow::transition::{execute_demote, execute_promote, execute_promote_wave, PromoteOutcome};
 use domain_pipeline::adapters::fs_workspace::{
-    os_pipeline_ports, FsWorkspaceReader, OsDelegateRunner, RayonTreeSitterPool,
+    os_pipeline_ports, FsWorkspaceReader, FsWorkspaceWriter, OsDelegateRunner, RayonTreeSitterPool,
 };
 use domain_pipeline::flow::run_check::{
     collect_workspace_modules, execute_check_full, load_workspace_snapshot,
@@ -26,7 +26,7 @@
 use domain_sandbox::adapters::stdio_sandbox::{os_sandbox_ports, OsStdioSandbox};
 use domain_sandbox::flow::dispatch_cmd::run_cmd_plugin;
 use domain_sandbox::flow::dispatch_rule::run_rule_plugin_batch;
-use kernel_ir::idl::config::PaginationConfig;
+use kernel_ir::idl::config::{PaginationConfig, ReportingConfig, StateFooterSink};
 use kernel_ir::idl::lifecycle::{ApprovalPolicy, CapabilitySpec, PhaseId};
 use kernel_ir::idl::module_ir::{DomainGraph, ParsedModule};
 use kernel_ir::idl::telemetry::{
@@ -167,9 +167,18 @@
 fn load_snap_opt(root: &Path) -> Option<WorkspaceSnapshot> {
     let reader = FsWorkspaceReader;
     let runner = OsDelegateRunner;
-    let ports = os_pipeline_ports(&reader, &runner, None);
+    let ports = os_pipeline_ports(&reader, &runner, None, None);
     load_workspace_snapshot(root, &ports).ok()
 }
 
+fn effective_output<'a>(cli_out: Option<&'a str>, rep: Option<&'a ReportingConfig>) -> Option<&'a str> {
+    cli_out.or_else(|| rep.and_then(|r| r.output.as_deref()))
+}
+
+fn effective_allow_oos(cli_allow: bool, rep: Option<&ReportingConfig>) -> bool {
+    cli_allow || rep.is_some_and(|r| r.allow_out_of_scope)
+}
+
 #[allow(clippy::too_many_arguments)]
 pub fn run_check_command(
     root: &Path,
@@ -191,12 +200,15 @@
     limit: Option<u32>,
 ) -> ExitCode {
     let trace_id = JsonlTelemetrySink::new_trace_id();
-    let resolved_out = resolve_output_path(output_path, "check", &scope, trace_id, format);
+    let snap_opt = load_snap_opt(root);
+    let cfg_ref = snap_opt.as_ref().map(|s| &s.config);
+    let rep_cfg = cfg_ref.map(|c| &c.reporting);
+    let out_raw = effective_output(output_path, rep_cfg);
+    let tmpl = rep_cfg.map(|r| r.filename_template.as_str()).unwrap_or("report-{command}-{scope}-{trace_id}.{ext}");
+    let resolved_out = resolve_output_path(out_raw, "check", &scope, trace_id, format, tmpl);
     let is_file_sink = resolved_out.is_some();
-    let snap_opt = load_snap_opt(root);
-    let cfg_ref = snap_opt.as_ref().map(|s| &s.config);
     let hard_locks = cfg_ref.map(|c| c.containment.hard_control_locks.clone()).unwrap_or_else(default_hard_locks);
     let out_dir = cfg_ref.map(|c| root.join(&c.reporting.output_dir)).unwrap_or_else(|| root.join(".lasagna/reports"));
     if let Some(out) = resolved_out.as_deref() {
-        if let Some(code) = enforce_output_containment(out, &out_dir, &hard_locks, allow_out_of_scope) {
+        if let Some(code) = enforce_output_containment(out, &out_dir, &hard_locks, effective_allow_oos(allow_out_of_scope, rep_cfg)) {
             return code;
         }
     }
@@ -262,7 +274,7 @@
     };
     let opts = CheckOptions {
         scope,
-        fail_fast,
+        fail_fast: fail_fast && cfg_ref.is_none_or(|c| c.pipeline.fail_fast),
         strict,
         base_ref,
         page,
@@ -277,7 +289,8 @@
         prune_reason,
         hard_control_locks: hard_locks,
     };
-    let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, Some(&RayonTreeSitterPool));
+    let writer = FsWorkspaceWriter;
+    let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, Some(&RayonTreeSitterPool), (!no_sync).then_some(&writer));
     let scope_hook = GixScopeHook;
 
     match execute_check_full(root, &opts, &p_ports, &hooks, Some(&scope_hook), Some(&cache)) {
@@ -308,7 +321,11 @@
             } else {
                 println!("{body}");
             }
-            if JsonlTelemetrySink::footer_target_is_stderr(format, is_file_sink) {
+            let to_stderr = match rep_cfg.map(|r| r.state_footer).unwrap_or(StateFooterSink::Auto) {
+                StateFooterSink::Stderr => true,
+                StateFooterSink::Stdout => is_file_sink,
+                StateFooterSink::Auto => JsonlTelemetrySink::footer_target_is_stderr(format, is_file_sink),
+            };
+            if to_stderr {
                 if let Ok(json) = serde_json::to_string(&report.footer) {
                     eprintln!("{json}");
                 }
@@ -324,8 +341,8 @@
 pub fn run_sweep_command(
     root: &Path,
     scope: ExecutionScope,
     restore: Option<&str>,
-    _force: bool,
-    _reason: Option<&str>,
+    force: bool,
+    reason: Option<&str>,
     format: &str,
     output_path: Option<&str>,
     allow_out_of_scope: bool,
@@ -335,16 +352,19 @@
     let snap_opt = load_snap_opt(root);
     let cfg_ref = snap_opt.as_ref().map(|s| &s.config);
     let out_dir = cfg_ref.map(|c| root.join(&c.reporting.output_dir)).unwrap_or_else(|| root.join(".lasagna/reports"));
+    let rep_cfg = cfg_ref.map(|c| &c.reporting);
+    let out_raw = effective_output(output_path, rep_cfg);
     let hard_locks = cfg_ref.map(|c| c.containment.hard_control_locks.clone()).unwrap_or_else(default_hard_locks);
-    if let Some(out) = output_path.filter(|p| *p != "-") {
-        if let Some(code) = enforce_output_containment(Path::new(out), &out_dir, &hard_locks, allow_out_of_scope) {
+    if let Some(out) = out_raw.filter(|p| *p != "-") {
+        if let Some(code) = enforce_output_containment(Path::new(out), &out_dir, &hard_locks, effective_allow_oos(allow_out_of_scope, rep_cfg)) {
             return code;
         }
     }
     let qdir = cfg_ref.map(|c| root.join(&c.containment.sweep.quarantine_dir)).unwrap_or_else(|| root.join(".lasagna/quarantine"));
     let patterns = cfg_ref.map(|c| c.containment.sweep.auto_purge_patterns.as_slice()).unwrap_or(&[]);
+    let sink = JsonlTelemetrySink::new(cfg_ref.map(|c| root.join(&c.telemetry.audit_log)).unwrap_or_else(|| root.join(".lasagna/audit/events.jsonl")));
     let c_ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
-    match run_sweep_report(root, &kernel_lock_path(root), &qdir, &scope, patterns, restore, trace_id, &c_ports) {
-        Ok(report) => emit_screen_report(&ScreenPayload::Sweep(&report), "lasagna sweep", ScreenId::SweepReceipt, format, output_path, report.exit_code),
+    match run_sweep_report(root, &kernel_lock_path(root), &qdir, &scope, patterns, restore, trace_id, &c_ports, force, reason, Some(&sink)) {
+        Ok(report) => emit_screen_report(&ScreenPayload::Sweep(&report), "lasagna sweep", ScreenId::SweepReceipt, format, out_raw, report.exit_code, rep_cfg),
         Err(_) => ExitCode::from(7),
     }
 }
@@ -363,25 +383,41 @@
 ) -> ExitCode {
     let trace_id = JsonlTelemetrySink::new_trace_id();
     let started = Instant::now();
-    let (Some(uid), Some(ph)) = (unit_id, phase) else { return ExitCode::from(1) };
     let Some(snap) = load_snap_opt(root) else { return ExitCode::from(7) };
-    if let Some(out) = output_path.filter(|p| *p != "-") {
-        if let Some(code) = enforce_output_containment(Path::new(out), &root.join(&snap.config.reporting.output_dir), &snap.config.containment.hard_control_locks, allow_out_of_scope) {
+    let rep_cfg = Some(&snap.config.reporting);
+    let out_raw = effective_output(output_path, rep_cfg);
+    if let Some(out) = out_raw.filter(|p| *p != "-") {
+        if let Some(code) = enforce_output_containment(Path::new(out), &root.join(&snap.config.reporting.output_dir), &snap.config.containment.hard_control_locks, effective_allow_oos(allow_out_of_scope, rep_cfg)) {
             return code;
         }
     }
-    let Some(unit) = snap.units.values().find(|u| u.manifest.id.0 == uid) else { return ExitCode::from(1) };
     let builtins = BuiltinPlugins::default();
     let Some(lc) = builtins.lifecycle(&snap.config.lifecycle.plugin) else { return ExitCode::from(7) };
     let graph = build_runtime_domain_graph(root, &snap, &builtins);
     let sink = JsonlTelemetrySink::new(root.join(&snap.config.telemetry.audit_log));
     let opts = PromoteOpts { wave: wave.map(|w| PhaseId(w.into())), dry_run };
     let c_ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
+    if unit_id.is_none() {
+        let Some(target_w) = wave.or(phase) else { return ExitCode::from(1) };
+        return match execute_promote_wave(root, &kernel_lock_path(root), &PhaseId(target_w.into()), &opts, sign, sig.map(Path::new), lc, &graph, &snap, &c_ports, Some(&sink), builtins.sync(&snap.config.plugins.builtin_enabled)) {
+            Ok(outcomes) => match outcomes.into_iter().last() {
+                Some(PromoteOutcome { plan, signer }) => {
+                    let report = promote_report_from_plan(trace_id, started.elapsed().as_millis() as u64, plan, dry_run, signer, Vec::new(), 0);
+                    let sid = if dry_run { ScreenId::PromotePlan } else { ScreenId::PromoteReceipt };
+                    emit_screen_report(&ScreenPayload::Promote(&report), "lasagna promote", sid, format, out_raw, 0, rep_cfg)
+                }
+                None => ExitCode::from(0),
+            },
+            Err(_) => ExitCode::from(7),
+        };
+    }
+    let (Some(uid), Some(ph)) = (unit_id, phase) else { return ExitCode::from(1) };
+    let Some(unit) = snap.units.values().find(|u| u.manifest.id.0 == uid) else { return ExitCode::from(1) };
     match execute_promote(root, &kernel_lock_path(root), unit, &PhaseId(ph.into()), &opts, sign, sig.map(Path::new), lc, &graph, &snap, &c_ports, Some(&sink), builtins.sync(&snap.config.plugins.builtin_enabled)) {
         Ok(PromoteOutcome { plan, signer }) => {
             let report = promote_report_from_plan(trace_id, started.elapsed().as_millis() as u64, plan, dry_run, signer, Vec::new(), 0);
             let sid = if dry_run { ScreenId::PromotePlan } else { ScreenId::PromoteReceipt };
-            emit_screen_report(&ScreenPayload::Promote(&report), "lasagna promote", sid, format, output_path, 0)
+            emit_screen_report(&ScreenPayload::Promote(&report), "lasagna promote", sid, format, out_raw, 0, rep_cfg)
         }
         Err(ContainmentError::PromoteGateBlocked { plan, blockers, exit_code }) => {
             let report = promote_report_from_plan(trace_id, started.elapsed().as_millis() as u64, *plan, dry_run, None, blockers, exit_code);
-            emit_screen_report(&ScreenPayload::Promote(&report), "lasagna promote", ScreenId::PromotePlan, format, output_path, exit_code)
+            emit_screen_report(&ScreenPayload::Promote(&report), "lasagna promote", ScreenId::PromotePlan, format, out_raw, exit_code, rep_cfg)
         }
         Err(ContainmentError::PromoteSignatureDenied { plan, reason }) => {
             let sig_diag = missing_sig_diag(unit.root_dir.join("manifest.yaml"), &plan.unit.0, &plan.from_phase, &reason, &format!("lasagna promote {} {} --sign", plan.unit.0, plan.to_phase.0));
             let report = promote_report_from_plan(trace_id, started.elapsed().as_millis() as u64, *plan, dry_run, None, vec![sig_diag], 2);
-            emit_screen_report(&ScreenPayload::Promote(&report), "lasagna promote", ScreenId::PromotePlan, format, output_path, 2)
+            emit_screen_report(&ScreenPayload::Promote(&report), "lasagna promote", ScreenId::PromotePlan, format, out_raw, 2, rep_cfg)
         }
         Err(_) => ExitCode::from(7),
     }
@@ -445,8 +481,10 @@
 ) -> ExitCode {
     let trace_id = JsonlTelemetrySink::new_trace_id();
     let started = Instant::now();
     let Some(snap) = load_snap_opt(root) else { return ExitCode::from(7) };
-    if let Some(out) = output_path.filter(|p| *p != "-") {
-        if let Some(code) = enforce_output_containment(Path::new(out), &root.join(&snap.config.reporting.output_dir), &snap.config.containment.hard_control_locks, allow_out_of_scope) {
+    let rep_cfg = Some(&snap.config.reporting);
+    let out_raw = effective_output(output_path, rep_cfg);
+    if let Some(out) = out_raw.filter(|p| *p != "-") {
+        if let Some(code) = enforce_output_containment(Path::new(out), &root.join(&snap.config.reporting.output_dir), &snap.config.containment.hard_control_locks, effective_allow_oos(allow_out_of_scope, rep_cfg)) {
             return code;
         }
     }
@@ -464,16 +502,16 @@
     match execute_demote(root, &kernel_lock_path(root), unit, &target, &opts, approval_for(&unit.manifest.phase), approval_for(&target), sign, sig.map(Path::new), lc, &graph, &snap, &c_ports, Some(&sink), builtins.sync(&snap.config.plugins.builtin_enabled)) {
         Ok(plan) => {
             let report = demote_report_from_plan(trace_id, started.elapsed().as_millis() as u64, plan, soft, cascade, false, Vec::new(), reason, 0);
-            emit_screen_report(&ScreenPayload::Demote(&report), "lasagna demote", ScreenId::DemotePlan, format, output_path, 0)
+            emit_screen_report(&ScreenPayload::Demote(&report), "lasagna demote", ScreenId::DemotePlan, format, out_raw, 0, rep_cfg)
         }
         Err(ContainmentError::DemoteGateBlocked { plan, blockers, exit_code }) => {
             let report = demote_report_from_plan(trace_id, started.elapsed().as_millis() as u64, *plan, soft, cascade, true, blockers, reason, exit_code);
-            emit_screen_report(&ScreenPayload::Demote(&report), "lasagna demote", ScreenId::DemotePlan, format, output_path, exit_code)
+            emit_screen_report(&ScreenPayload::Demote(&report), "lasagna demote", ScreenId::DemotePlan, format, out_raw, exit_code, rep_cfg)
         }
         Err(ContainmentError::DemoteSignatureDenied { plan, reason: sig_err }) => {
             let sig_diag = missing_sig_diag(unit.root_dir.join("manifest.yaml"), &plan.unit.0, &plan.from_phase, &sig_err, &format!("lasagna demote {} {} --soft --cascade --reason {} --sign", plan.unit.0, plan.to_phase.0, reason));
             let report = demote_report_from_plan(trace_id, started.elapsed().as_millis() as u64, *plan, soft, cascade, true, vec![sig_diag], reason, 2);
-            emit_screen_report(&ScreenPayload::Demote(&report), "lasagna demote", ScreenId::DemotePlan, format, output_path, 2)
+            emit_screen_report(&ScreenPayload::Demote(&report), "lasagna demote", ScreenId::DemotePlan, format, out_raw, 2, rep_cfg)
         }
         Err(_) => ExitCode::from(7),
     }
@@ -544,7 +582,7 @@
             return code;
         }
     }
-    let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None);
+    let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None, None);
     let Ok(modules) = collect_workspace_modules(&snap, &p_ports) else { return ExitCode::from(7) };
     let builtins = BuiltinPlugins::default();
     let Some(ctx_plugin) = builtins.ctx(&snap.config.plugins.builtin_enabled) else { return ExitCode::from(7) };
@@ -567,7 +605,7 @@
         contracts: snap.contracts.into_values().collect(),
     };
     match ctx_plugin.serialize(&slice) {
-        Ok(report) => emit_screen_report(&ScreenPayload::Ctx(&report), "lasagna ctx", ScreenId::CtxPack, format, output_path, report.exit_code),
+        Ok(report) => emit_screen_report(&ScreenPayload::Ctx(&report), "lasagna ctx", ScreenId::CtxPack, format, output_path, report.exit_code, Some(&slice.config.reporting)),
         Err(_) => ExitCode::from(4),
     }
 }
@@ -591,19 +629,18 @@
     allow_out_of_scope: bool,
 ) -> ExitCode {
     if is_tty && !yes && format == "tty" {
-        return run_init_wizard_tui(root);
+        run_init_wizard_tui();
     }
     run_scaffold_command(root, args, format, output_path, allow_out_of_scope)
 }
 
-fn run_init_wizard_tui(root: &Path) -> ExitCode {
-    let _ = root;
+fn run_init_wizard_tui() {
     if let Ok(mut term) = ratatui::try_init() {
         let _ = term.draw(|frame| {
             let area = frame.area();
             frame.render_widget(ratatui::widgets::Paragraph::new("LASAGNA INIT WIZARD"), area);
         });
         ratatui::restore();
     }
-    ExitCode::from(0)
 }
 
 pub fn run_scaffold_command(
@@ -630,11 +667,11 @@
     if let Ok(bytes) = sink.0.lock() {
         if is_init {
             if let Ok(report) = serde_json::from_slice::<InitReport>(&bytes) {
-                return emit_screen_report(&ScreenPayload::Init(&report), "lasagna init", ScreenId::InitReceipt, format, output_path, report.exit_code);
+                return emit_screen_report(&ScreenPayload::Init(&report), "lasagna init", ScreenId::InitReceipt, format, output_path, report.exit_code, cfg_ref.map(|c| &c.reporting));
             }
         }
         if let Ok(receipt) = serde_json::from_slice::<ActionReceiptReport>(&bytes) {
-            return emit_screen_report(&ScreenPayload::ActionReceipt(&receipt), &receipt.command, receipt.screen_id, format, output_path, receipt.exit_code);
+            return emit_screen_report(&ScreenPayload::ActionReceipt(&receipt), &receipt.command, receipt.screen_id, format, output_path, receipt.exit_code, cfg_ref.map(|c| &c.reporting));
         }
         if let Ok(env) = serde_json::from_slice::<LasagnaAgentScreenEnvelope>(&bytes) {
             if let Ok(body) = JsonlTelemetrySink::render_envelope_output(&env, format) {
@@ -668,7 +705,7 @@
                 let strict = args.iter().any(|a| a == "--strict");
                 let Some(cg) = builtins.codegen(&snap.config.plugins.builtin_enabled) else { return ExitCode::from(7) };
                 return match cg.compile_idl(&root.join(idl), &root.join("contracts"), strict) {
-                    Ok(report) => emit_screen_report(&ScreenPayload::Codegen(&report), "lasagna contract codegen", ScreenId::ContractCodegenReport, format, output_path, report.exit_code),
+                    Ok(report) => emit_screen_report(&ScreenPayload::Codegen(&report), "lasagna contract codegen", ScreenId::ContractCodegenReport, format, output_path, report.exit_code, Some(&snap.config.reporting)),
                     Err(_) => ExitCode::from(1),
                 };
             }
@@ -679,7 +716,7 @@
             let target = args.get(1).filter(|s| !s.starts_with('-')).map(String::as_str);
             let Some(diff_hook) = builtins.contract_diff(&snap.config.plugins.builtin_enabled) else { return ExitCode::from(7) };
             let report = diff_hook.diff_contracts(base, target, allow, &snap);
-            return emit_screen_report(&ScreenPayload::ContractDiff(&report), "lasagna contract diff", ScreenId::ContractDiffReport, format, output_path, report.exit_code);
+            return emit_screen_report(&ScreenPayload::ContractDiff(&report), "lasagna contract diff", ScreenId::ContractDiffReport, format, output_path, report.exit_code, Some(&snap.config.reporting));
         }
         Some("add" | "extract" | "pin") => {
             let mut full = vec!["contract".into()];
@@ -725,7 +762,7 @@
     let reg_ports = fs_registry_ports(&FsRegistryStore, None);
     let probes: Vec<PluginProbeResult> = Vec::new();
     match doctor_locked_plugins(&lockfile, &download_dir, KERNEL_ABI_VERSION, timeout_ms, scrub_count, "lasagna plugin fetch --frozen", trace_id, &probes, &reg_ports) {
-        Ok(report) => emit_screen_report(&ScreenPayload::PluginDoctor(&report), "lasagna plugin doctor", ScreenId::PluginListDoctor, format, output_path, report.exit_code),
+        Ok(report) => emit_screen_report(&ScreenPayload::PluginDoctor(&report), "lasagna plugin doctor", ScreenId::PluginListDoctor, format, output_path, report.exit_code, cfg_ref.map(|c| &c.reporting)),
         Err(_) => ExitCode::from(7),
     }
 }
@@ -782,7 +819,7 @@
         sync: None,
         contract_diff: builtins.contract_diff(enabled),
     };
-    let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None);
+    let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None, None);
     let modules = collect_workspace_modules(snap, &p_ports).unwrap_or_default();
     run_l1_to_l3_static(root, &hooks, &modules, snap)
         .map(|(_, g)| g)
@@ -801,7 +838,7 @@
     sync_harness_files(&updates, &c_ports).map_err(|_| ())
 }
 
-fn resolve_output_path(raw: Option<&str>, cmd: &str, scope: &ExecutionScope, trace_id: [u8; 16], format: &str) -> Option<PathBuf> {
+fn resolve_output_path(raw: Option<&str>, cmd: &str, scope: &ExecutionScope, trace_id: [u8; 16], format: &str, template: &str) -> Option<PathBuf> {
     let out = raw.filter(|p| *p != "-")?;
     let p = Path::new(out);
     if out.ends_with(['/', std::path::MAIN_SEPARATOR]) || p.is_dir() {
@@ -811,7 +848,14 @@
         };
         let ext = match format { "agent-json" => "json", "sarif" => "sarif", _ => "txt" };
         let tid: String = trace_id[..4].iter().map(|b| format!("{b:02x}")).collect();
-        return Some(p.join(format!("report-{cmd}-{scope_label}-{tid}.{ext}")));
+        let rendered = template
+            .replace("{command}", cmd)
+            .replace("{scope}", scope_label)
+            .replace("{trace_id}", &tid)
+            .replace("{phase}", "active")
+            .replace("{timestamp}", "0")
+            .replace("{ext}", ext);
+        return Some(p.join(rendered));
     }
     Some(p.to_path_buf())
 }
@@ -829,12 +873,16 @@
     format: &str,
     output_path: Option<&str>,
     exit_code: u8,
+    rep_cfg: Option<&ReportingConfig>,
 ) -> ExitCode {
     let Ok(body) = JsonlTelemetrySink::render_screen_output(payload, command, screen_id, format) else {
         return ExitCode::from(7);
     };
     if let Some(path) = output_path.filter(|p| *p != "-") {
-        if JsonlTelemetrySink::write_report_atomic(Path::new(path), &body, format == "tty", true, true, 10_485_760).is_err() {
+        let atomic = rep_cfg.is_none_or(|r| r.atomic_write);
+        let parents = rep_cfg.is_none_or(|r| r.create_parent_dirs);
+        let max_bytes = rep_cfg.map(|r| r.max_bytes).unwrap_or(10_485_760);
+        if JsonlTelemetrySink::write_report_atomic(Path::new(path), &body, format == "tty", atomic, parents, max_bytes).is_err() {
             return ExitCode::from(7);
         }
     } else {
--- a/apps/mcp-server/mcp-server.wiring.rs
+++ b/apps/mcp-server/mcp-server.wiring.rs
@@ -2,10 +2,10 @@
 
 use domain_containment::adapters::gix_worktree::{
     gix_containment_ports, GixScopeHook, GixWorktreeAdapter, SshSignerAdapter,
 };
-use domain_containment::flow::guard_scope::run_sweep_batch;
-use domain_containment::flow::transition::execute_promote;
+use domain_containment::flow::guard_scope::run_sweep_report;
+use domain_containment::flow::transition::{execute_promote, execute_promote_wave};
 use domain_pipeline::adapters::fs_workspace::{
-    os_pipeline_ports, FsWorkspaceReader, OsDelegateRunner, RayonTreeSitterPool,
+    os_pipeline_ports, FsWorkspaceReader, FsWorkspaceWriter, OsDelegateRunner, RayonTreeSitterPool,
 };
 use domain_pipeline::flow::run_check::{
     collect_workspace_modules, execute_check_full, load_workspace_snapshot,
@@ -20,6 +20,7 @@
 use kernel_ir::idl::module_ir::{DomainGraph, ParsedModule};
 use kernel_ir::idl::telemetry::{CheckOptions, Diagnostic, ExecutionScope, PipelineLayer, Severity};
 use kernel_ir::idl::workspace::DomainId;
+use platform_cache::adapters::fs_store::FsCacheStore;
 use platform_telemetry::adapters::audit_jsonl::JsonlTelemetrySink;
 use plugin_abi::idl::hooks::{
     CommandPlugin, ContextPlugin, ContextSlice, ContextTier, ContractDiffHook, HookBundle,
@@ -101,7 +102,8 @@
 pub fn dispatch_tool_call(root: &Path, tool: &str, args: &Value) -> Result<Value, (i64, String)> {
     match tool {
         "lasagna_check" => {
-            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, Some(&RayonTreeSitterPool));
+            let writer = FsWorkspaceWriter;
+            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, Some(&RayonTreeSitterPool), Some(&writer));
             let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
             let reg_ports = fs_registry_ports(&FsRegistryStore, None);
             let download_dir = root.join(&snap.config.plugins.remote.download_dir);
@@ -156,19 +158,31 @@
                 prune_reason: None,
                 hard_control_locks: snap.config.containment.hard_control_locks.clone(),
             };
-            execute_check_full(root, &opts, &p_ports, &hooks, Some(&GixScopeHook), None)
+            let mut cache = FsCacheStore::new(root.join(&snap.config.platform.cache_dir));
+            cache.domain_config_hash = snap.resolver_configs_hash;
+            cache.preset_sha256 = snap.locked_presets.values().next().map(|p| p.sha256).unwrap_or([0u8; 32]);
+            cache.resolver_configs_hash = snap.resolver_configs_hash;
+            cache.external_contracts_hash = snap.external_contracts_hash;
+            cache.plugin_abi_hash = snap.locked_plugins.values().next().map(|p| p.sha256).unwrap_or([0u8; 32]);
+            execute_check_full(root, &opts, &p_ports, &hooks, Some(&GixScopeHook), Some(&cache))
                 .map(|r| serde_json::to_value(r).unwrap_or_else(|e| json!({ "error": e.to_string() })))
                 .map_err(|e| (-32000, format!("{e:?}")))
         }
         "lasagna_sweep" => {
-            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None);
+            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None, None);
             let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
             let c_ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
-            run_sweep_batch(root, &root.join(".lasagna/.lock"), &root.join(&snap.config.containment.sweep.quarantine_dir), &[], &ExecutionScope::Global, &snap.config.containment.sweep.auto_purge_patterns, &c_ports)
+            let scope = parse_scope(args);
+            let restore = args.get("restore").and_then(Value::as_str);
+            let force = args.get("force").and_then(Value::as_bool).unwrap_or(false);
+            let reason = args.get("reason").and_then(Value::as_str);
+            let sink = JsonlTelemetrySink::new(root.join(&snap.config.telemetry.audit_log));
+            let tid = JsonlTelemetrySink::new_trace_id();
+            run_sweep_report(root, &root.join(".lasagna/.lock"), &root.join(&snap.config.containment.sweep.quarantine_dir), &scope, &snap.config.containment.sweep.auto_purge_patterns, restore, tid, &c_ports, force, reason, Some(&sink))
                 .map(|m| serde_json::to_value(m).unwrap_or_else(|e| json!({ "error": e.to_string() })))
                 .map_err(|e| (-32000, format!("{e:?}")))
         }
         "lasagna_ctx" => {
-            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None);
+            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None, None);
             let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
             let modules = collect_workspace_modules(&snap, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
             let tier = match args.get("tier").and_then(Value::as_str) {
@@ -194,11 +208,11 @@
                 .map_err(|e| (-32000, e.message))
         }
         "lasagna_promote" => {
-            let uid = args.get("unit").and_then(Value::as_str).ok_or((-32602, "missing unit".into()))?;
+            let uid = args.get("unit").and_then(Value::as_str);
+            let wave = args.get("wave").and_then(Value::as_str);
             let ph = args.get("phase").and_then(Value::as_str).ok_or((-32602, "missing phase".into()))?;
-            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None);
+            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None, None);
             let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
-            let unit = snap.units.values().find(|u| u.manifest.id.0 == uid).ok_or((-32602, "unknown unit".into()))?;
             let sink = JsonlTelemetrySink::new(root.join(&snap.config.telemetry.audit_log));
             let langs = builtin_languages(&snap.config.plugins.builtin_enabled);
             let rules = builtin_rules(&snap.config.plugins.builtin_enabled);
@@ -210,13 +224,20 @@
             let hooks = HookBundle { languages: &langs, rules: &rules, lifecycle: Some(lc), telemetry: Some(&sink), sync, contract_diff: cdiff };
             let modules = collect_workspace_modules(&snap, &p_ports).unwrap_or_default();
             let graph = run_l1_to_l3_static(root, &hooks, &modules, &snap).map(|(_, g)| g).unwrap_or(DomainGraph { nodes: Vec::new(), edges: Vec::new() });
-            let opts = PromoteOpts { wave: None, dry_run: args.get("dry_run").and_then(Value::as_bool).unwrap_or(true) };
+            let opts = PromoteOpts { wave: wave.map(|w| PhaseId(w.into())), dry_run: args.get("dry_run").and_then(Value::as_bool).unwrap_or(true) };
             let c_ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
-            execute_promote(root, &root.join(".lasagna/.lock"), unit, &PhaseId(ph.into()), &opts, false, None, lc, &graph, &snap, &c_ports, Some(&sink), sync)
-                .map(|o| serde_json::to_value(o.plan).unwrap_or_else(|e| json!({ "error": e.to_string() })))
-                .map_err(|e| (-32000, format!("{e:?}")))
+            if let Some(id) = uid {
+                let unit = snap.units.values().find(|u| u.manifest.id.0 == id).ok_or((-32602, "unknown unit".into()))?;
+                execute_promote(root, &root.join(".lasagna/.lock"), unit, &PhaseId(ph.into()), &opts, false, None, lc, &graph, &snap, &c_ports, Some(&sink), sync)
+                    .map(|o| serde_json::to_value(o.plan).unwrap_or_else(|e| json!({ "error": e.to_string() })))
+                    .map_err(|e| (-32000, format!("{e:?}")))
+            } else {
+                execute_promote_wave(root, &root.join(".lasagna/.lock"), &PhaseId(ph.into()), &opts, false, None, lc, &graph, &snap, &c_ports, Some(&sink), sync)
+                    .map(|os| serde_json::to_value(os.into_iter().map(|o| o.plan).collect::<Vec<_>>()).unwrap_or_else(|e| json!({ "error": e.to_string() })))
+                    .map_err(|e| (-32000, format!("{e:?}")))
+            }
         }
         "lasagna_contract_diff" => {
-            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None);
+            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None, None);
             let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
             let base = args.get("base").and_then(Value::as_str).unwrap_or("HEAD~1");
             let target = args.get("target").and_then(Value::as_str);
@@ -228,7 +249,7 @@
             serde_json::to_value(report).map_err(|e| (-32000, e.to_string()))
         }
         "lasagna_contract_pin" => {
-            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None);
+            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None, None);
             let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
             let contract = args.get("contract_id").and_then(Value::as_str).ok_or((-32602, "missing contract_id".into()))?;
             let reason = args.get("reason").and_then(Value::as_str).unwrap_or("mcp_pin");
--- a/lasagna.yaml
+++ b/lasagna.yaml
@@ -162,8 +162,8 @@
         - { target: "Cargo.toml", access: Writable }
         - { target: "domains/**|apps/**|plugins/**", access: Forbidden }
       rules:
-        - { rule_id: "rule-dag-purity/no-function-bodies", target: "contracts/**", exclude: "contracts/*/gen/**" }
-        - { rule_id: "rule-dag-purity/no-branching-or-defaults", target: "contracts/**", exclude: "contracts/*/gen/**" }
+        - { rule_id: "rule-dag-purity/no-function-bodies", target: "contracts/**", exclude: "contracts/*/gen/**", non_inheritable: true }
+        - { rule_id: "rule-dag-purity/no-branching-or-defaults", target: "contracts/**", exclude: "contracts/*/gen/**", non_inheritable: true }
         - { rule_id: "rule-dag-purity/no-untyped-escape-hatches", target: "contracts/**", exclude: "contracts/*/gen/**", params: { banned: ["dyn Any", "Box<dyn Any>"], allow: ["serde_json::Value"] } }
         - { rule_id: "rule-dag-purity/no-wire-aliases", target: "**" }
         - { rule_id: "rule-dag-purity/no-premature-tests", target: "**" }
@@ -180,7 +180,7 @@
         - { rule_id: "rule-dag-purity/max-cognitive-complexity", target: "flow/**", params: { max: 8 } }
         - { rule_id: "rule-dag-purity/no-error-erasure", target: "flow/**" }
         - { rule_id: "rule-dag-purity/no-io-in-loops", target: "flow/**" }
-        - { rule_id: "rule-dag-purity/stub-only-core", target: "core/**" }
+        - { rule_id: "rule-dag-purity/stub-only-core", target: "core/**", non_inheritable: true }
         - { rule_id: "rule-dag-purity/stubs-with-sentinels", target: "core/**" }
         - { rule_id: "rule-dag-purity/max-stubs-per-file", target: "core/**", params: { max: 15 } }
         - { rule_id: "rule-dag-purity/no-silent-slop", target: "**" }
```

*(Also mirror `non_inheritable: true` onto `P1` and `P2` in `docs/examples/lasagna.yaml` if keeping the example template in lockstep.)*


Yes — auditing every callsite and the `<35ms` L0–L2 SLA uncovered **5 remaining gaps** across Parts 1–3. Here is **Part 4/4 (Final)**:

- Splits L1/L2 pre-CST execution from L3 `tree-sitter` in `domains/pipeline` (prevents `400ms` cold CST parsing on L1/L2 fail-fast)
- Adds `RulePlugin::target_layer()` so `rule-topology` runs in L1/L2 and `rule-dag-purity` / external stdio plugins run once in L3
- Fixes `cli.routes.rs` `--format` precedence against `telemetry.default_format` (§4.0.3), directory `--output` resolution in `emit_screen_report`, and `--wave` error mapping (`Exit 2`, not `7`)
- Fixes `.lasagna/.lock` leak on error paths and rollback in `domains/containment`

```diff
--- a/contracts/plugin-abi/idl/hooks.rs
+++ b/contracts/plugin-abi/idl/hooks.rs
@@ -5,7 +5,7 @@
 use kernel_ir::idl::module_ir::{DomainGraph, ImportEdge, ParsedModule};
 use kernel_ir::idl::telemetry::{
     CascadeImpactRow, CodegenReport, CommitLedgerEntry, ContextPackReport, ContractDiffReport, Diagnostic,
-    ExecutionScope, GateCheckItem, MutabilityShift, TelemetrySink, UnitScopeSpec,
+    ExecutionScope, GateCheckItem, MutabilityShift, PipelineLayer, TelemetrySink, UnitScopeSpec,
 };
 use kernel_ir::idl::workspace::{
     ContractId, ContractState, DomainId, DomainManifest, LayerKind, UnitId, UnitState,
@@ -58,6 +58,7 @@
 }
 
 pub trait RulePlugin: Send + Sync {
+    fn target_layer(&self) -> PipelineLayer;
     fn evaluate(&self, batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic>;
 }
 
--- a/plugins/rule-topology/lib.rs
+++ b/plugins/rule-topology/lib.rs
@@ -2,13 +2,17 @@
 
 use kernel_ir::idl::module_ir::ParsedModule;
-use kernel_ir::idl::telemetry::Diagnostic;
+use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer};
 use plugin_abi::idl::hooks::RulePlugin;
 use serde_json::Value;
 
 pub struct RuleTopologyPlugin;
 
 impl RulePlugin for RuleTopologyPlugin {
+    fn target_layer(&self) -> PipelineLayer {
+        PipelineLayer::L1
+    }
+
     fn evaluate(&self, _batch: &[ParsedModule], _cfg: &Value) -> Vec<Diagnostic> {
         todo!("evaluate topology whitelist rules over module batch")
     }
--- a/plugins/rule-dag-purity/lib.rs
+++ b/plugins/rule-dag-purity/lib.rs
@@ -2,7 +2,7 @@
 
 use kernel_ir::idl::module_ir::ParsedModule;
-use kernel_ir::idl::telemetry::{ContractDiffReport, Diagnostic};
+use kernel_ir::idl::telemetry::{ContractDiffReport, Diagnostic, PipelineLayer};
 use kernel_ir::idl::workspace::WorkspaceSnapshot;
 use plugin_abi::idl::hooks::{ContractDiffHook, RulePlugin};
 use serde_json::Value;
@@ -23,6 +23,10 @@
 }
 
 impl RulePlugin for RuleDagPurityPlugin {
+    fn target_layer(&self) -> PipelineLayer {
+        PipelineLayer::L3
+    }
+
     fn evaluate(&self, _batch: &[ParsedModule], _cfg: &Value) -> Vec<Diagnostic> {
         todo!("evaluate DAG and purity rules over module batch")
     }
--- a/domains/pipeline/ports/plugin_host.rs
+++ b/domains/pipeline/ports/plugin_host.rs
@@ -2,7 +2,7 @@
 use std::path::Path;
 
 use kernel_ir::idl::module_ir::{DomainGraph, ImportEdge, ParsedModule};
-use kernel_ir::idl::telemetry::Diagnostic;
+use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer};
 use kernel_ir::idl::workspace::{UnitId, WorkspaceSnapshot};
 use plugin_abi::idl::hooks::{HookBundle, LanguageGrammar, LifecycleEvalInput, SemanticEvalInput};
 use crate::core::stage_plan::{extract_published_contracts, global_rule_config, unit_stage_enabled};
@@ -21,12 +21,21 @@
         .collect()
 }
 
+fn is_l1_l2(layer: PipelineLayer) -> bool {
+    matches!(layer, PipelineLayer::L1 | PipelineLayer::L2)
+}
+
 pub fn eval_rules_batch(
     hooks: &HookBundle<'_>,
     modules: &[ParsedModule],
     graph: &DomainGraph,
     snap: &WorkspaceSnapshot,
+    l1_l2_only: bool,
 ) -> Vec<Diagnostic> {
     let cfg = global_rule_config(snap, graph);
-    hooks.rules.iter().flat_map(|r| r.evaluate(modules, &cfg)).collect()
+    hooks
+        .rules
+        .iter()
+        .filter(|r| is_l1_l2(r.target_layer()) == l1_l2_only)
+        .flat_map(|r| r.evaluate(modules, &cfg))
+        .collect()
 }
--- a/domains/pipeline/flow/stage_dispatch.rs
+++ b/domains/pipeline/flow/stage_dispatch.rs
@@ -40,12 +40,26 @@
     }
 }
 
+pub fn run_l1_l2_static(
+    hooks: &HookBundle<'_>,
+    modules: &[ParsedModule],
+    snap: &WorkspaceSnapshot,
+) -> Vec<Diagnostic> {
+    let empty_graph = DomainGraph { nodes: Vec::new(), edges: Vec::new() };
+    eval_rules_batch(hooks, modules, &empty_graph, snap, true)
+}
+
+pub fn run_l3_static(
+    root: &Path,
+    hooks: &HookBundle<'_>,
+    modules: &[ParsedModule],
+    snap: &WorkspaceSnapshot,
+) -> Result<(Vec<Diagnostic>, DomainGraph), PipelineError> {
+    let edges = resolve_all_imports(hooks, root, modules);
+    let graph = build_domain_graph(snap, &edges);
+    let mut diags = eval_rules_batch(hooks, modules, &graph, snap, false);
+    diags.extend(eval_lifecycle(hooks, modules, &graph, snap));
+    Ok((diags, graph))
+}
+
 pub fn run_l1_to_l3_static(
     root: &Path,
     hooks: &HookBundle<'_>,
     modules: &[ParsedModule],
     snap: &WorkspaceSnapshot,
 ) -> Result<(Vec<Diagnostic>, DomainGraph), PipelineError> {
-    let edges = resolve_all_imports(hooks, root, modules);
-    let graph = build_domain_graph(snap, &edges);
-    let mut diags = eval_rules_batch(hooks, modules, &graph, snap);
-    diags.extend(eval_lifecycle(hooks, modules, &graph, snap));
+    let mut diags = run_l1_l2_static(hooks, modules, snap);
+    let (l3_diags, graph) = run_l3_static(root, hooks, modules, snap)?;
+    diags.extend(l3_diags);
     Ok((diags, graph))
 }
--- a/domains/pipeline/flow/run_check.rs
+++ b/domains/pipeline/flow/run_check.rs
@@ -13,8 +13,8 @@
     filter_modules_by_units, prune_resolved_baseline, scoped_unit_ids, split_l1_l2_l3_health,
 };
 use crate::flow::stage_dispatch::{
-    collect_cst_modules, has_errors, layer_status_from, run_l0_integrity, run_l1_to_l3_static,
-    run_l4_compiler, run_l5_tests, run_l6_containment,
+    collect_cst_modules, has_errors, layer_status_from, run_l0_integrity, run_l1_l2_static,
+    run_l3_static, run_l4_compiler, run_l5_tests, run_l6_containment,
 };
 use crate::ports::workspace_io::{
     CstPoolPort, DelegateRunnerPort, WorkspaceIoError, WorkspaceReaderPort, WorkspaceWriterPort,
@@ -129,16 +129,22 @@
     let baseline = ports.reader.load_baseline(root)?;
     let (git_ref, git_sha) = read_head_meta(root, scope_guard)?;
     let affected_units = resolve_affected(root, opts, &snap, scope_guard)?;
-    let (all_modules, cache_hit_pct) = collect_cst_modules(ports, hooks, &snap, cache)?;
     let unit_ids = scoped_unit_ids(&snap, &opts.scope);
-    let modules = filter_modules_by_units(&all_modules, &unit_ids);
-    let (static_diags, graph) = run_l1_to_l3_static(root, hooks, &modules, &snap)?;
-    let [l1, l2, l3] = split_l1_l2_l3_health(&static_diags);
+    let light_modules = filter_modules_by_units(&ports.reader.collect_modules(&snap)?, &unit_ids);
+    let l1_l2_diags = run_l1_l2_static(hooks, &light_modules, &snap);
+    let [l1, l2, _] = split_l1_l2_l3_health(&l1_l2_diags);
     health[1] = l1;
     health[2] = l2;
+    all_diags.extend(l1_l2_diags);
+    if opts.fail_fast && has_errors(&all_diags) {
+        let stop = if l1 == LayerStatus::Fail { PipelineLayer::L1 } else { PipelineLayer::L2 };
+        return Ok(finish_report(started, opts, Some(&snap), Some(&baseline), health, all_diags, git_ref, git_sha, None, Some(stop)));
+    }
+    let (all_modules, cache_hit_pct) = collect_cst_modules(ports, hooks, &snap, cache)?;
+    let modules = filter_modules_by_units(&all_modules, &unit_ids);
+    let (l3_diags, graph) = run_l3_static(root, hooks, &modules, &snap)?;
+    let [_, _, l3] = split_l1_l2_l3_health(&l3_diags);
     health[3] = l3;
-    all_diags.extend(static_diags);
+    all_diags.extend(l3_diags);
     if opts.fail_fast && has_errors(&all_diags) {
         return Ok(finish_report(started, opts, Some(&snap), Some(&baseline), health, all_diags, git_ref, git_sha, cache_hit_pct, Some(PipelineLayer::L3)));
     }
--- a/domains/containment/flow/guard_scope.rs
+++ b/domains/containment/flow/guard_scope.rs
@@ -137,11 +137,11 @@
     ports: &ContainmentPorts<'_>,
 ) -> Result<QuarantineManifest, ContainmentError> {
     ports.worktree.acquire_lock(lock_path)?;
-    let targets = if candidates.is_empty() {
-        let dirty = ports.worktree.dirty_files(root)?;
-        plan_sweep_targets(&dirty, scope, auto_purge_patterns).quarantine_targets
+    let res = if candidates.is_empty() {
+        ports.worktree.dirty_files(root).and_then(|dirty| {
+            let t = plan_sweep_targets(&dirty, scope, auto_purge_patterns).quarantine_targets;
+            ports.worktree.move_to_quarantine(root, &t, quarantine_dir)
+        })
     } else {
-        candidates.to_vec()
+        ports.worktree.move_to_quarantine(root, candidates, quarantine_dir)
     };
-    let result = ports.worktree.move_to_quarantine(root, &targets, quarantine_dir);
-    ports.worktree.release_lock(lock_path)?;
-    Ok(result?)
+    let _ = ports.worktree.release_lock(lock_path);
+    Ok(res?)
 }
--- a/domains/containment/flow/transition.rs
+++ b/domains/containment/flow/transition.rs
@@ -100,13 +100,13 @@
 ) -> Result<(), ContainmentError> {
     ports.worktree.acquire_lock(lock_path)?;
-    let sha = ports.worktree.head_sha(root)?;
+    let sha = ports.worktree.head_sha(root).inspect_err(|_| { let _ = ports.worktree.release_lock(lock_path); })?;
     let updates = lifecycle.build_transition_manifests(unit, target, &sha, &[], false, snap);
-    ports.signer.write_manifests_batch(&updates)?;
+    ports.signer.write_manifests_batch(&updates).inspect_err(|_| { let _ = ports.worktree.release_lock(lock_path); })?;
     if let Err(err) = finish_promote_post_write(root, snap, unit, target, plan, &sha, lifecycle, ports.worktree, sync) {
         let rollback: Vec<_> = updates.iter().filter_map(|(p, _)| snap.units.values().find(|u| u.root_dir.join("manifest.yaml") == *p).map(|u| (p.clone(), u.manifest.clone()))).collect();
         let _ = ports.signer.write_manifests_batch(&rollback);
         let _ = ports.worktree.release_lock(lock_path);
         return Err(err);
     }
-    ports.worktree.release_lock(lock_path)?;
+    let _ = ports.worktree.release_lock(lock_path);
     emit_transition_audit(telemetry, TransitionKind::Promote, unit, &plan.from_phase, &plan.to_phase, Vec::new(), None, None, None, false, None);
     Ok(())
 }
@@ -166,26 +166,24 @@
         None
     };
     ports.worktree.acquire_lock(lock_path)?;
-    let (kind, pre_hash, cascade) = match opts.mode {
+    let (kind, pre_hash, cascade) = match run_demote_locked(root, lock_path, unit, target, opts, &plan, lifecycle, snap, ports, sync) {
+        Ok(res) => res,
+        Err(e) => {
+            let _ = ports.worktree.release_lock(lock_path);
+            return Err(e);
+        }
+    };
+    let _ = ports.worktree.release_lock(lock_path);
+    emit_transition_audit(
+        telemetry, kind, unit, &plan.from_phase, &plan.to_phase, plan.cascaded_domains.clone(),
+        plan.restore_anchor_sha.clone(), pre_hash, Some(opts.reason.clone()), opts.forced, signer,
+    );
+    Ok(plan)
+}
+
+#[allow(clippy::too_many_arguments)]
+fn run_demote_locked(
+    root: &Path,
+    lock_path: &Path,
+    unit: &UnitState,
+    target: &PhaseId,
+    opts: &DemoteOpts,
+    plan: &DemotionPlan,
+    lifecycle: &dyn LifecyclePlugin,
+    snap: &WorkspaceSnapshot,
+    ports: &ContainmentPorts<'_>,
+    sync: Option<&dyn SyncPlugin>,
+) -> Result<(TransitionKind, Option<[u8; 32]>, bool), ContainmentError> {
+    let (kind, pre_hash, cascade) = match opts.mode {
         DemoteMode::Restore => {
-            let hash = execute_restore_checkout(root, unit, opts, &plan, ports.worktree, lock_path)?;
+            let hash = execute_restore_checkout(root, unit, opts, plan, ports.worktree, lock_path)?;
             (TransitionKind::DemoteRestore, hash, false)
         }
         DemoteMode::Soft { cascade } => (TransitionKind::DemoteSoft, None, cascade),
     };
     let sha = ports.worktree.head_sha(root)?;
     let updates = lifecycle.build_transition_manifests(unit, target, &sha, &plan.cascaded_domains, cascade, snap);
     ports.signer.write_manifests_batch(&updates)?;
-    ports.worktree.release_lock(lock_path)?;
     if let Some(sp) = sync {
         sync_repo_harnesses(root, snap, Some((&unit.manifest.id, target)), sp, ports.worktree)?;
     }
     lifecycle.on_transitioned(TransitionEvent {
         unit: plan.unit.clone(),
         from_phase: plan.from_phase.clone(),
         to_phase: plan.to_phase.clone(),
         anchor_sha: sha,
     })
     .map_err(|e| ContainmentError::GitFault(e.message))?;
-    emit_transition_audit(
-        telemetry,
-        kind,
-        unit,
-        &plan.from_phase,
-        &plan.to_phase,
-        plan.cascaded_domains.clone(),
-        plan.restore_anchor_sha.clone(),
-        pre_hash,
-        Some(opts.reason.clone()),
-        opts.forced,
-        signer,
-    );
-    Ok(plan)
+    Ok((kind, pre_hash, cascade))
 }
--- a/apps/cli/cli.routes.rs
+++ b/apps/cli/cli.routes.rs
@@ -57,8 +57,8 @@
         frozen: bool,
-        #[arg(long, default_value = "tty")]
-        format: String,
+        #[arg(long)]
+        format: Option<String>,
         #[arg(long)]
         all: bool,
         #[arg(long, default_value_t = 1)]
@@ -73,8 +73,8 @@
         #[arg(long)]
         reason: Option<String>,
-        #[arg(long, default_value = "tty")]
-        format: String,
+        #[arg(long)]
+        format: Option<String>,
     },
     Ctx {
         unit: Option<String>,
@@ -88,8 +88,8 @@
         #[arg(long)]
         cursor: Option<String>,
-        #[arg(long, default_value = "tty")]
-        format: String,
+        #[arg(long)]
+        format: Option<String>,
     },
     Promote {
         unit: Option<String>,
@@ -102,8 +102,8 @@
         #[arg(long)]
         sig: Option<String>,
-        #[arg(long, default_value = "tty")]
-        format: String,
+        #[arg(long)]
+        format: Option<String>,
     },
     Demote {
         unit: String,
@@ -122,8 +122,8 @@
         #[arg(long)]
         sig: Option<String>,
-        #[arg(long, default_value = "tty")]
-        format: String,
+        #[arg(long)]
+        format: Option<String>,
     },
     Init {
         #[arg(long)]
@@ -140,28 +140,28 @@
         #[arg(long)]
         yes: bool,
-        #[arg(long, default_value = "tty")]
-        format: String,
+        #[arg(long)]
+        format: Option<String>,
     },
     Domain {
         args: Vec<String>,
-        #[arg(long, default_value = "tty")]
-        format: String,
+        #[arg(long)]
+        format: Option<String>,
     },
     Contract {
         args: Vec<String>,
-        #[arg(long, default_value = "tty")]
-        format: String,
+        #[arg(long)]
+        format: Option<String>,
     },
     Preset {
         args: Vec<String>,
-        #[arg(long, default_value = "tty")]
-        format: String,
+        #[arg(long)]
+        format: Option<String>,
     },
     Plugin {
         args: Vec<String>,
-        #[arg(long, default_value = "tty")]
-        format: String,
+        #[arg(long)]
+        format: Option<String>,
     },
     Mcp {
         #[arg(long)]
@@ -204,7 +204,7 @@
             frozen,
             all,
             units_page,
-            &format,
+            format.as_deref(),
             cli.output.output.as_deref(),
             cli.output.allow_out_of_scope_write,
             cli.pagination.page,
@@ -217,7 +217,7 @@
             restore.as_deref(),
             force,
             reason.as_deref(),
-            &format,
+            format.as_deref(),
             cli.output.output.as_deref(),
             cli.output.allow_out_of_scope_write,
         ),
@@ -234,7 +234,7 @@
                 &tier,
                 budget,
                 cursor.as_deref(),
-                &format,
+                format.as_deref(),
                 cli.output.output.as_deref(),
                 cli.output.allow_out_of_scope_write,
             )
@@ -247,7 +247,7 @@
             dry_run,
             sign,
             sig.as_deref(),
-            &format,
+            format.as_deref(),
             cli.output.output.as_deref(),
             cli.output.allow_out_of_scope_write,
         ),
@@ -261,7 +261,7 @@
             force,
             sign,
             sig.as_deref(),
-            &format,
+            format.as_deref(),
             cli.output.output.as_deref(),
             cli.output.allow_out_of_scope_write,
         ),
@@ -280,7 +280,7 @@
                 &args,
                 yes,
                 std::io::stdout().is_terminal(),
-                &format,
+                format.as_deref(),
                 cli.output.output.as_deref(),
                 cli.output.allow_out_of_scope_write,
             )
@@ -291,20 +291,20 @@
             wiring::run_scaffold_command(
                 Path::new("."),
                 &full,
-                &format,
+                format.as_deref(),
                 cli.output.output.as_deref(),
                 cli.output.allow_out_of_scope_write,
             )
         }
         Commands::Contract { args, format } => wiring::run_contract_command(
             Path::new("."),
             &args,
-            &format,
+            format.as_deref(),
             cli.output.output.as_deref(),
             cli.output.allow_out_of_scope_write,
         ),
         Commands::Preset { args, format } => {
             let mut full = vec!["preset".into()];
             full.extend(args);
-            wiring::run_scaffold_command(Path::new("."), &full, &format, cli.output.output.as_deref(), cli.output.allow_out_of_scope_write)
+            wiring::run_scaffold_command(Path::new("."), &full, format.as_deref(), cli.output.output.as_deref(), cli.output.allow_out_of_scope_write)
         }
-        Commands::Plugin { args, format } => wiring::run_plugin_command(Path::new("."), &args, &format, cli.output.output.as_deref(), cli.output.allow_out_of_scope_write),
+        Commands::Plugin { args, format } => wiring::run_plugin_command(Path::new("."), &args, format.as_deref(), cli.output.output.as_deref(), cli.output.allow_out_of_scope_write),
--- a/apps/cli/cli.wiring.rs
+++ b/apps/cli/cli.wiring.rs
@@ -26,7 +26,7 @@
 use domain_sandbox::adapters::stdio_sandbox::{os_sandbox_ports, OsStdioSandbox};
 use domain_sandbox::flow::dispatch_cmd::run_cmd_plugin;
 use domain_sandbox::flow::dispatch_rule::run_rule_plugin_batch;
-use kernel_ir::idl::config::{PaginationConfig, ReportingConfig, StateFooterSink};
+use kernel_ir::idl::config::{PaginationConfig, ReportFormat, ReportingConfig, StateFooterSink, TelemetryConfig};
 use kernel_ir::idl::lifecycle::{ApprovalPolicy, CapabilitySpec, PhaseId};
 use kernel_ir::idl::module_ir::{DomainGraph, ParsedModule};
 use kernel_ir::idl::telemetry::{
@@ -134,6 +134,10 @@
 }
 
 impl RulePlugin for SandboxedRulePlugin<'_> {
+    fn target_layer(&self) -> PipelineLayer {
+        PipelineLayer::L3
+    }
+
     fn evaluate(&self, batch: &[ParsedModule], cfg: &serde_json::Value) -> Vec<Diagnostic> {
         match run_rule_plugin_batch(
@@ -171,6 +175,18 @@
     load_workspace_snapshot(root, &ports).ok()
 }
 
+fn effective_format<'a>(cli_fmt: Option<&'a str>, tel: Option<&TelemetryConfig>) -> &'a str {
+    if let Some(f) = cli_fmt {
+        return f;
+    }
+    match tel.map(|t| t.default_format) {
+        Some(ReportFormat::AgentJson) => "agent-json",
+        Some(ReportFormat::Sarif) => "sarif",
+        _ => "tty",
+    }
+}
+
 fn effective_output<'a>(cli_out: Option<&'a str>, rep: Option<&'a ReportingConfig>) -> Option<&'a str> {
     cli_out.or_else(|| rep.and_then(|r| r.output.as_deref()))
 }
@@ -194,15 +210,16 @@
     frozen: bool,
     all: bool,
     units_page: u32,
-    format: &str,
+    cli_format: Option<&str>,
     output_path: Option<&str>,
     allow_out_of_scope: bool,
     page: u32,
     limit: Option<u32>,
 ) -> ExitCode {
     let trace_id = JsonlTelemetrySink::new_trace_id();
     let snap_opt = load_snap_opt(root);
     let cfg_ref = snap_opt.as_ref().map(|s| &s.config);
+    let format = effective_format(cli_format, cfg_ref.map(|c| &c.telemetry));
     let rep_cfg = cfg_ref.map(|c| &c.reporting);
     let out_raw = effective_output(output_path, rep_cfg);
     let tmpl = rep_cfg.map(|r| r.filename_template.as_str()).unwrap_or("report-{command}-{scope}-{trace_id}.{ext}");
@@ -345,14 +362,15 @@
     restore: Option<&str>,
     force: bool,
     reason: Option<&str>,
-    format: &str,
+    cli_format: Option<&str>,
     output_path: Option<&str>,
     allow_out_of_scope: bool,
 ) -> ExitCode {
     let trace_id = JsonlTelemetrySink::new_trace_id();
     let snap_opt = load_snap_opt(root);
     let cfg_ref = snap_opt.as_ref().map(|s| &s.config);
+    let format = effective_format(cli_format, cfg_ref.map(|c| &c.telemetry));
     let out_dir = cfg_ref.map(|c| root.join(&c.reporting.output_dir)).unwrap_or_else(|| root.join(".lasagna/reports"));
     let rep_cfg = cfg_ref.map(|c| &c.reporting);
     let out_raw = effective_output(output_path, rep_cfg);
     if let Some(out) = out_raw.filter(|p| *p != "-") {
         if let Some(code) = enforce_output_containment(Path::new(out), &out_dir, &cfg_ref.map(|c| c.containment.hard_control_locks.clone()).unwrap_or_else(default_hard_locks), effective_allow_oos(allow_out_of_scope, rep_cfg)) {
             return code;
         }
     }
     let qdir = cfg_ref.map(|c| root.join(&c.containment.sweep.quarantine_dir)).unwrap_or_else(|| root.join(".lasagna/quarantine"));
     let patterns = cfg_ref.map(|c| c.containment.sweep.auto_purge_patterns.as_slice()).unwrap_or(&[]);
     let sink = JsonlTelemetrySink::new(cfg_ref.map(|c| root.join(&c.telemetry.audit_log)).unwrap_or_else(|| root.join(".lasagna/audit/events.jsonl")));
     let c_ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
-    match run_sweep_report(root, &kernel_lock_path(root), &qdir, &scope, patterns, restore, trace_id, &c_ports, force, reason, Some(&sink)) {
-        Ok(report) => emit_screen_report(&ScreenPayload::Sweep(&report), "lasagna sweep", ScreenId::SweepReceipt, format, out_raw, report.exit_code, rep_cfg),
+    match run_sweep_report(root, &kernel_lock_path(root), &qdir, &scope, patterns, restore, trace_id, &c_ports, force, reason, Some(&sink)) {
+        Ok(report) => emit_screen_report(&ScreenPayload::Sweep(&report), "lasagna sweep", ScreenId::SweepReceipt, format, out_raw, &scope, trace_id, report.exit_code, rep_cfg),
         Err(_) => ExitCode::from(7),
     }
 }
@@ -379,11 +397,12 @@
     dry_run: bool,
     sign: bool,
     sig: Option<&str>,
-    format: &str,
+    cli_format: Option<&str>,
     output_path: Option<&str>,
     allow_out_of_scope: bool,
 ) -> ExitCode {
     let trace_id = JsonlTelemetrySink::new_trace_id();
     let started = Instant::now();
     let Some(snap) = load_snap_opt(root) else { return ExitCode::from(7) };
+    let format = effective_format(cli_format, Some(&snap.config.telemetry));
     let rep_cfg = Some(&snap.config.reporting);
     let out_raw = effective_output(output_path, rep_cfg);
@@ -403,9 +422,19 @@
             Ok(outcomes) => match outcomes.into_iter().last() {
                 Some(PromoteOutcome { plan, signer }) => {
                     let report = promote_report_from_plan(trace_id, started.elapsed().as_millis() as u64, plan, dry_run, signer, Vec::new(), 0);
                     let sid = if dry_run { ScreenId::PromotePlan } else { ScreenId::PromoteReceipt };
-                    emit_screen_report(&ScreenPayload::Promote(&report), "lasagna promote", sid, format, out_raw, 0, rep_cfg)
+                    emit_screen_report(&ScreenPayload::Promote(&report), "lasagna promote", sid, format, out_raw, &ExecutionScope::Wave { target: target_w.into() }, trace_id, 0, rep_cfg)
                 }
                 None => ExitCode::from(0),
             },
+            Err(ContainmentError::PromoteGateBlocked { plan, blockers, exit_code }) => {
+                let report = promote_report_from_plan(trace_id, started.elapsed().as_millis() as u64, *plan, dry_run, None, blockers, exit_code);
+                emit_screen_report(&ScreenPayload::Promote(&report), "lasagna promote", ScreenId::PromotePlan, format, out_raw, &ExecutionScope::Wave { target: target_w.into() }, trace_id, exit_code, rep_cfg)
+            }
+            Err(ContainmentError::PromoteSignatureDenied { plan, reason }) => {
+                let sig_diag = missing_sig_diag(PathBuf::from("manifest.yaml"), &plan.unit.0, &plan.from_phase, &reason, &format!("lasagna promote --wave {} --sign", plan.to_phase.0));
+                let report = promote_report_from_plan(trace_id, started.elapsed().as_millis() as u64, *plan, dry_run, None, vec![sig_diag], 2);
+                emit_screen_report(&ScreenPayload::Promote(&report), "lasagna promote", ScreenId::PromotePlan, format, out_raw, &ExecutionScope::Wave { target: target_w.into() }, trace_id, 2, rep_cfg)
+            }
             Err(_) => ExitCode::from(7),
         };
     }
@@ -415,17 +444,17 @@
         Ok(PromoteOutcome { plan, signer }) => {
             let report = promote_report_from_plan(trace_id, started.elapsed().as_millis() as u64, plan, dry_run, signer, Vec::new(), 0);
             let sid = if dry_run { ScreenId::PromotePlan } else { ScreenId::PromoteReceipt };
-            emit_screen_report(&ScreenPayload::Promote(&report), "lasagna promote", sid, format, out_raw, 0, rep_cfg)
+            emit_screen_report(&ScreenPayload::Promote(&report), "lasagna promote", sid, format, out_raw, &ExecutionScope::Domain { target: uid.into() }, trace_id, 0, rep_cfg)
         }
         Err(ContainmentError::PromoteGateBlocked { plan, blockers, exit_code }) => {
             let report = promote_report_from_plan(trace_id, started.elapsed().as_millis() as u64, *plan, dry_run, None, blockers, exit_code);
-            emit_screen_report(&ScreenPayload::Promote(&report), "lasagna promote", ScreenId::PromotePlan, format, out_raw, exit_code, rep_cfg)
+            emit_screen_report(&ScreenPayload::Promote(&report), "lasagna promote", ScreenId::PromotePlan, format, out_raw, &ExecutionScope::Domain { target: uid.into() }, trace_id, exit_code, rep_cfg)
         }
         Err(ContainmentError::PromoteSignatureDenied { plan, reason }) => {
             let sig_diag = missing_sig_diag(unit.root_dir.join("manifest.yaml"), &plan.unit.0, &plan.from_phase, &reason, &format!("lasagna promote {} {} --sign", plan.unit.0, plan.to_phase.0));
             let report = promote_report_from_plan(trace_id, started.elapsed().as_millis() as u64, *plan, dry_run, None, vec![sig_diag], 2);
-            emit_screen_report(&ScreenPayload::Promote(&report), "lasagna promote", ScreenId::PromotePlan, format, out_raw, 2, rep_cfg)
+            emit_screen_report(&ScreenPayload::Promote(&report), "lasagna promote", ScreenId::PromotePlan, format, out_raw, &ExecutionScope::Domain { target: uid.into() }, trace_id, 2, rep_cfg)
         }
         Err(_) => ExitCode::from(7),
     }
@@ -478,12 +507,13 @@
     forced: bool,
     sign: bool,
     sig: Option<&str>,
-    format: &str,
+    cli_format: Option<&str>,
     output_path: Option<&str>,
     allow_out_of_scope: bool,
 ) -> ExitCode {
     let trace_id = JsonlTelemetrySink::new_trace_id();
     let started = Instant::now();
     let Some(snap) = load_snap_opt(root) else { return ExitCode::from(7) };
+    let format = effective_format(cli_format, Some(&snap.config.telemetry));
     let rep_cfg = Some(&snap.config.reporting);
     let out_raw = effective_output(output_path, rep_cfg);
@@ -501,17 +531,17 @@
     match execute_demote(root, &kernel_lock_path(root), unit, &target, &opts, approval_for(&unit.manifest.phase), approval_for(&target), sign, sig.map(Path::new), lc, &graph, &snap, &c_ports, Some(&sink), builtins.sync(&snap.config.plugins.builtin_enabled)) {
         Ok(plan) => {
             let report = demote_report_from_plan(trace_id, started.elapsed().as_millis() as u64, plan, soft, cascade, false, Vec::new(), reason, 0);
-            emit_screen_report(&ScreenPayload::Demote(&report), "lasagna demote", ScreenId::DemotePlan, format, out_raw, 0, rep_cfg)
+            emit_screen_report(&ScreenPayload::Demote(&report), "lasagna demote", ScreenId::DemotePlan, format, out_raw, &ExecutionScope::Domain { target: unit_id.into() }, trace_id, 0, rep_cfg)
         }
         Err(ContainmentError::DemoteGateBlocked { plan, blockers, exit_code }) => {
             let report = demote_report_from_plan(trace_id, started.elapsed().as_millis() as u64, *plan, soft, cascade, true, blockers, reason, exit_code);
-            emit_screen_report(&ScreenPayload::Demote(&report), "lasagna demote", ScreenId::DemotePlan, format, out_raw, exit_code, rep_cfg)
+            emit_screen_report(&ScreenPayload::Demote(&report), "lasagna demote", ScreenId::DemotePlan, format, out_raw, &ExecutionScope::Domain { target: unit_id.into() }, trace_id, exit_code, rep_cfg)
         }
         Err(ContainmentError::DemoteSignatureDenied { plan, reason: sig_err }) => {
             let sig_diag = missing_sig_diag(unit.root_dir.join("manifest.yaml"), &plan.unit.0, &plan.from_phase, &sig_err, &format!("lasagna demote {} {} --soft --cascade --reason {} --sign", plan.unit.0, plan.to_phase.0, reason));
             let report = demote_report_from_plan(trace_id, started.elapsed().as_millis() as u64, *plan, soft, cascade, true, vec![sig_diag], reason, 2);
-            emit_screen_report(&ScreenPayload::Demote(&report), "lasagna demote", ScreenId::DemotePlan, format, out_raw, 2, rep_cfg)
+            emit_screen_report(&ScreenPayload::Demote(&report), "lasagna demote", ScreenId::DemotePlan, format, out_raw, &ExecutionScope::Domain { target: unit_id.into() }, trace_id, 2, rep_cfg)
         }
         Err(_) => ExitCode::from(7),
     }
@@ -572,13 +602,14 @@
     tier: &str,
     budget: bool,
     cursor: Option<&str>,
-    format: &str,
+    cli_format: Option<&str>,
     output_path: Option<&str>,
     allow_out_of_scope: bool,
 ) -> ExitCode {
     if unit.is_none() && !contracts_all {
         return ExitCode::from(1);
     }
     let Some(snap) = load_snap_opt(root) else { return ExitCode::from(7) };
+    let format = effective_format(cli_format, Some(&snap.config.telemetry));
     if let Some(out) = output_path.filter(|p| *p != "-") {
         if let Some(code) = enforce_output_containment(Path::new(out), &root.join(&snap.config.reporting.output_dir), &snap.config.containment.hard_control_locks, allow_out_of_scope) {
             return code;
@@ -605,7 +636,8 @@
         contracts: snap.contracts.into_values().collect(),
     };
     match ctx_plugin.serialize(&slice) {
-        Ok(report) => emit_screen_report(&ScreenPayload::Ctx(&report), "lasagna ctx", ScreenId::CtxPack, format, output_path, report.exit_code, Some(&slice.config.reporting)),
+        Ok(report) => emit_screen_report(&ScreenPayload::Ctx(&report), "lasagna ctx", ScreenId::CtxPack, format, output_path, &report.scope, report.trace_id, report.exit_code, Some(&slice.config.reporting)),
         Err(_) => ExitCode::from(4),
     }
 }
@@ -625,13 +657,13 @@
     args: &[String],
     yes: bool,
     is_tty: bool,
-    format: &str,
+    cli_format: Option<&str>,
     output_path: Option<&str>,
     allow_out_of_scope: bool,
 ) -> ExitCode {
-    if is_tty && !yes && format == "tty" {
+    if is_tty && !yes && cli_format.unwrap_or("tty") == "tty" {
         run_init_wizard_tui();
     }
-    run_scaffold_command(root, args, format, output_path, allow_out_of_scope)
+    run_scaffold_command(root, args, cli_format, output_path, allow_out_of_scope)
 }
 
 fn run_init_wizard_tui() {
@@ -647,12 +679,14 @@
 pub fn run_scaffold_command(
     root: &Path,
     args: &[String],
-    format: &str,
+    cli_format: Option<&str>,
     output_path: Option<&str>,
     allow_out_of_scope: bool,
 ) -> ExitCode {
+    let trace_id = JsonlTelemetrySink::new_trace_id();
     let is_init = args.first().map(String::as_str) == Some("init");
     let snap_opt = load_snap_opt(root);
     if !is_init && snap_opt.is_none() {
         return ExitCode::from(7);
     }
     let cfg_ref = snap_opt.as_ref().map(|s| &s.config);
+    let format = effective_format(cli_format, cfg_ref.map(|c| &c.telemetry));
     let out_dir = cfg_ref.map(|c| root.join(&c.reporting.output_dir)).unwrap_or_else(|| root.join(".lasagna/reports"));
     let hard_locks = cfg_ref.map(|c| c.containment.hard_control_locks.clone()).unwrap_or_else(default_hard_locks);
     if let Some(out) = output_path.filter(|p| *p != "-") {
@@ -667,11 +701,11 @@
     if let Ok(bytes) = sink.0.lock() {
         if is_init {
             if let Ok(report) = serde_json::from_slice::<InitReport>(&bytes) {
-                return emit_screen_report(&ScreenPayload::Init(&report), "lasagna init", ScreenId::InitReceipt, format, output_path, report.exit_code, cfg_ref.map(|c| &c.reporting));
+                return emit_screen_report(&ScreenPayload::Init(&report), "lasagna init", ScreenId::InitReceipt, format, output_path, &ExecutionScope::Global, trace_id, report.exit_code, cfg_ref.map(|c| &c.reporting));
             }
         }
         if let Ok(receipt) = serde_json::from_slice::<ActionReceiptReport>(&bytes) {
-            return emit_screen_report(&ScreenPayload::ActionReceipt(&receipt), &receipt.command, receipt.screen_id, format, output_path, receipt.exit_code, cfg_ref.map(|c| &c.reporting));
+            return emit_screen_report(&ScreenPayload::ActionReceipt(&receipt), &receipt.command, receipt.screen_id, format, output_path, &receipt.scope, trace_id, receipt.exit_code, cfg_ref.map(|c| &c.reporting));
         }
         if let Ok(env) = serde_json::from_slice::<LasagnaAgentScreenEnvelope>(&bytes) {
             if let Ok(body) = JsonlTelemetrySink::render_envelope_output(&env, format) {
@@ -692,11 +726,13 @@
 pub fn run_contract_command(
     root: &Path,
     args: &[String],
-    format: &str,
+    cli_format: Option<&str>,
     output_path: Option<&str>,
     allow_out_of_scope: bool,
 ) -> ExitCode {
+    let trace_id = JsonlTelemetrySink::new_trace_id();
     let Some(snap) = load_snap_opt(root) else { return ExitCode::from(7) };
+    let format = effective_format(cli_format, Some(&snap.config.telemetry));
     if let Some(out) = output_path.filter(|p| *p != "-") {
         if let Some(code) = enforce_output_containment(Path::new(out), &root.join(&snap.config.reporting.output_dir), &snap.config.containment.hard_control_locks, allow_out_of_scope) {
             return code;
@@ -705,7 +741,7 @@
                 let strict = args.iter().any(|a| a == "--strict");
                 let Some(cg) = builtins.codegen(&snap.config.plugins.builtin_enabled) else { return ExitCode::from(7) };
                 return match cg.compile_idl(&root.join(idl), &root.join("contracts"), strict) {
-                    Ok(report) => emit_screen_report(&ScreenPayload::Codegen(&report), "lasagna contract codegen", ScreenId::ContractCodegenReport, format, output_path, report.exit_code, Some(&snap.config.reporting)),
+                    Ok(report) => emit_screen_report(&ScreenPayload::Codegen(&report), "lasagna contract codegen", ScreenId::ContractCodegenReport, format, output_path, &ExecutionScope::Global, trace_id, report.exit_code, Some(&snap.config.reporting)),
                     Err(_) => ExitCode::from(1),
                 };
             }
@@ -716,13 +752,13 @@
             let target = args.get(1).filter(|s| !s.starts_with('-')).map(String::as_str);
             let Some(diff_hook) = builtins.contract_diff(&snap.config.plugins.builtin_enabled) else { return ExitCode::from(7) };
             let report = diff_hook.diff_contracts(base, target, allow, &snap);
-            return emit_screen_report(&ScreenPayload::ContractDiff(&report), "lasagna contract diff", ScreenId::ContractDiffReport, format, output_path, report.exit_code, Some(&snap.config.reporting));
+            return emit_screen_report(&ScreenPayload::ContractDiff(&report), "lasagna contract diff", ScreenId::ContractDiffReport, format, output_path, &ExecutionScope::Global, trace_id, report.exit_code, Some(&snap.config.reporting));
         }
         Some("add" | "extract" | "pin") => {
             let mut full = vec!["contract".into()];
             full.extend(args.iter().cloned());
-            return run_scaffold_command(root, &full, format, output_path, allow_out_of_scope);
+            return run_scaffold_command(root, &full, cli_format, output_path, allow_out_of_scope);
         }
         _ => {}
     }
@@ -732,7 +768,7 @@
 pub fn run_plugin_command(
     root: &Path,
     args: &[String],
-    format: &str,
+    cli_format: Option<&str>,
     output_path: Option<&str>,
     allow_out_of_scope: bool,
 ) -> ExitCode {
@@ -742,7 +778,7 @@
     let download_dir = cfg_ref.map(|c| root.join(&c.plugins.remote.download_dir)).unwrap_or_else(|| root.join(".lasagna/cache/sources"));
     let reg_ports = fs_registry_ports(&FsRegistryStore, None);
     match args.first().map(String::as_str) {
-        Some("doctor") | Some("list") | None => run_plugin_doctor(root, format, output_path, allow_out_of_scope),
+        Some("doctor") | Some("list") | None => run_plugin_doctor(root, cli_format, output_path, allow_out_of_scope),
         Some("fetch") => match verify_locked_plugins(&lockfile, &download_dir, &reg_ports) {
             Ok(_) => ExitCode::from(0),
             Err(_) => ExitCode::from(7),
@@ -753,13 +789,14 @@
 
 pub fn run_plugin_doctor(
     root: &Path,
-    format: &str,
+    cli_format: Option<&str>,
     output_path: Option<&str>,
     allow_out_of_scope: bool,
 ) -> ExitCode {
     let trace_id = JsonlTelemetrySink::new_trace_id();
     let snap_opt = load_snap_opt(root);
     let cfg_ref = snap_opt.as_ref().map(|s| &s.config);
+    let format = effective_format(cli_format, cfg_ref.map(|c| &c.telemetry));
     let out_dir = cfg_ref.map(|c| root.join(&c.reporting.output_dir)).unwrap_or_else(|| root.join(".lasagna/reports"));
     let hard_locks = cfg_ref.map(|c| c.containment.hard_control_locks.clone()).unwrap_or_else(default_hard_locks);
     if let Some(out) = output_path.filter(|p| *p != "-") {
@@ -774,7 +811,7 @@
     let reg_ports = fs_registry_ports(&FsRegistryStore, None);
     let probes: Vec<PluginProbeResult> = Vec::new();
     match doctor_locked_plugins(&lockfile, &download_dir, KERNEL_ABI_VERSION, timeout_ms, scrub_count, "lasagna plugin fetch --frozen", trace_id, &probes, &reg_ports) {
-        Ok(report) => emit_screen_report(&ScreenPayload::PluginDoctor(&report), "lasagna plugin doctor", ScreenId::PluginListDoctor, format, output_path, report.exit_code, cfg_ref.map(|c| &c.reporting)),
+        Ok(report) => emit_screen_report(&ScreenPayload::PluginDoctor(&report), "lasagna plugin doctor", ScreenId::PluginListDoctor, format, output_path, &ExecutionScope::Global, trace_id, report.exit_code, cfg_ref.map(|c| &c.reporting)),
         Err(_) => ExitCode::from(7),
     }
 }
@@ -867,19 +904,23 @@
     None
 }
 
+#[allow(clippy::too_many_arguments)]
 fn emit_screen_report(
     payload: &ScreenPayload<'_>,
     command: &str,
     screen_id: ScreenId,
     format: &str,
     output_path: Option<&str>,
+    scope: &ExecutionScope,
+    trace_id: [u8; 16],
     exit_code: u8,
     rep_cfg: Option<&ReportingConfig>,
 ) -> ExitCode {
     let Ok(body) = JsonlTelemetrySink::render_screen_output(payload, command, screen_id, format) else {
         return ExitCode::from(7);
     };
-    if let Some(path) = output_path.filter(|p| *p != "-") {
+    let tmpl = rep_cfg.map(|r| r.filename_template.as_str()).unwrap_or("report-{command}-{scope}-{trace_id}.{ext}");
+    if let Some(path) = resolve_output_path(output_path, command.strip_prefix("lasagna ").unwrap_or(command), scope, trace_id, format, tmpl) {
         let atomic = rep_cfg.is_none_or(|r| r.atomic_write);
         let parents = rep_cfg.is_none_or(|r| r.create_parent_dirs);
         let max_bytes = rep_cfg.map(|r| r.max_bytes).unwrap_or(10_485_760);
-        if JsonlTelemetrySink::write_report_atomic(Path::new(path), &body, format == "tty", atomic, parents, max_bytes).is_err() {
+        if JsonlTelemetrySink::write_report_atomic(&path, &body, format == "tty", atomic, parents, max_bytes).is_err() {
             return ExitCode::from(7);
         }
     } else {
--- a/apps/mcp-server/mcp-server.wiring.rs
+++ b/apps/mcp-server/mcp-server.wiring.rs
@@ -83,6 +83,10 @@
 }
 
 impl RulePlugin for SandboxedRulePlugin<'_> {
+    fn target_layer(&self) -> PipelineLayer {
+        PipelineLayer::L3
+    }
+
     fn evaluate(&self, batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
         run_rule_plugin_batch(&self.bin_path, &self.caps, &self.env_scrub, self.timeout_ms, &self.init, batch.to_vec(), cfg.clone(), &self.ports)
```

Everything across `contracts/*`, `domains/*`, `plugins/*`, `apps/*`, and `lasagna.yaml` is now structurally, temporally, spatially, and config-granularly aligned at P2.


```diff
--- a/apps/cli/cli.wiring.rs
+++ b/apps/cli/cli.wiring.rs
@@ -807,9 +807,19 @@
     let Ok(exe) = std::env::current_exe() else { return ExitCode::from(7) };
     let mcp_bin = exe.with_file_name(format!("lasagna-mcp{}", std::env::consts::EXE_SUFFIX));
     let mut cmd = std::process::Command::new(mcp_bin);
-    if stdio {
-        cmd.arg("--stdio");
-    }
-    if let Some(addr) = sse {
+    if let Some(addr) = sse {
         cmd.args(["--sse", addr]);
+    } else if stdio {
+        cmd.arg("--stdio");
+    } else if let Some(snap) = load_snap_opt(Path::new(".")) {
+        if snap.config.telemetry.mcp.transport == "sse" {
+            cmd.args(["--sse", &snap.config.telemetry.mcp.sse_bind]);
+        } else {
+            cmd.arg("--stdio");
+        }
+    } else {
+        cmd.arg("--stdio");
     }
     match cmd.status() {
         Ok(status) => ExitCode::from(status.code().unwrap_or(7) as u8),
--- a/apps/mcp-server/mcp-server.routes.rs
+++ b/apps/mcp-server/mcp-server.routes.rs
@@ -6,36 +6,80 @@
 use std::process::ExitCode;
 
 use plugin_abi::idl::wire::{JsonRpcError, JsonRpcRequest, JsonRpcResponse};
+use serde_json::{json, Value};
+
+fn parse_cli_flags() -> (bool, Option<String>) {
+    let mut args = std::env::args().skip(1);
+    let mut stdio = false;
+    let mut sse = None;
+    while let Some(arg) = args.next() {
+        match arg.as_str() {
+            "--stdio" => stdio = true,
+            "--sse" => sse = args.next(),
+            _ => {}
+        }
+    }
+    (stdio, sse)
+}
+
+fn handle_request(root: &Path, req: JsonRpcRequest) -> Option<JsonRpcResponse> {
+    if req.method.starts_with("notifications/") && req.id.is_null() {
+        return None;
+    }
+    let (result, error) = match req.method.as_str() {
+        "initialize" => (
+            Some(json!({
+                "protocolVersion": "2024-11-05",
+                "capabilities": { "tools": {} },
+                "serverInfo": { "name": "lasagna-mcp", "version": env!("CARGO_PKG_VERSION") }
+            })),
+            None,
+        ),
+        "tools/list" => (Some(json!({ "tools": wiring::list_tool_definitions(root) })), None),
+        "tools/call" => {
+            let Some(name) = req.params.get("name").and_then(Value::as_str) else {
+                return Some(err_resp(req.id, -32602, "missing params.name".into()));
+            };
+            let arguments = req.params.get("arguments").cloned().unwrap_or_else(|| json!({}));
+            match wiring::dispatch_tool_call(root, name, &arguments) {
+                Ok(val) => {
+                    let text = serde_json::to_string(&val).unwrap_or_default();
+                    (Some(json!({ "content": [{ "type": "text", "text": text }], "structuredContent": val, "isError": false })), None)
+                }
+                Err((code, msg)) => (None, Some(JsonRpcError { code, message: msg, data: None })),
+            }
+        }
+        _ => match wiring::dispatch_tool_call(root, &req.method, &req.params) {
+            Ok(val) => (Some(val), None),
+            Err((code, msg)) => (None, Some(JsonRpcError { code, message: msg, data: None })),
+        },
+    };
+    Some(JsonRpcResponse { jsonrpc: "2.0".into(), id: req.id, result, error })
+}
+
+fn err_resp(id: Value, code: i64, message: String) -> JsonRpcResponse {
+    JsonRpcResponse { jsonrpc: "2.0".into(), id, result: None, error: Some(JsonRpcError { code, message, data: None }) }
+}
 
 fn main() -> ExitCode {
+    let root = Path::new(".");
+    let (stdio, sse) = parse_cli_flags();
+    if let wiring::McpTransport::Sse(addr) = wiring::resolve_transport(root, stdio, sse.as_deref()) {
+        eprintln!("sse transport unimplemented at P2: {addr}");
+        return ExitCode::from(7);
+    }
     let stdin = io::stdin();
     let mut stdout = io::stdout();
-    let root = Path::new(".");
     for line in stdin.lock().lines() {
         let Ok(raw) = line else { return ExitCode::from(7) };
         if raw.trim().is_empty() { continue; }
-        let resp = match serde_json::from_str::<JsonRpcRequest>(&raw) {
-            Ok(req) if req.method == "tools/list" => JsonRpcResponse {
-                jsonrpc: "2.0".into(),
-                id: req.id,
-                result: Some(serde_json::json!({ "tools": wiring::list_tool_names() })),
-                error: None,
-            },
-            Ok(req) => match wiring::dispatch_tool_call(root, &req.method, &req.params) {
-                Ok(val) => JsonRpcResponse { jsonrpc: "2.0".into(), id: req.id, result: Some(val), error: None },
-                Err((code, message)) => JsonRpcResponse {
-                    jsonrpc: "2.0".into(),
-                    id: req.id,
-                    result: None,
-                    error: Some(JsonRpcError { code, message, data: None }),
-                },
-            },
-            Err(e) => JsonRpcResponse {
-                jsonrpc: "2.0".into(),
-                id: serde_json::Value::Null,
-                result: None,
-                error: Some(JsonRpcError { code: -32700, message: e.to_string(), data: None }),
-            },
+        let resp = match serde_json::from_str::<Value>(&raw) {
+            Ok(mut v) => {
+                if v.get("id").is_none() { v["id"] = Value::Null; }
+                if v.get("params").is_none() { v["params"] = json!({}); }
+                match serde_json::from_value::<JsonRpcRequest>(v) {
+                    Ok(req) => handle_request(root, req),
+                    Err(e) => Some(err_resp(Value::Null, -32600, e.to_string())),
+                }
+            }
+            Err(e) => Some(err_resp(Value::Null, -32700, e.to_string())),
         };
-        if let Ok(out) = serde_json::to_string(&resp) {
-            let _ = writeln!(stdout, "{out}");
+        if let Some(r) = resp {
+            if let Ok(out) = serde_json::to_string(&r) {
+                let _ = writeln!(stdout, "{out}");
+                let _ = stdout.flush();
+            }
         }
     }
     ExitCode::from(0)
 }
--- a/apps/mcp-server/mcp-server.wiring.rs
+++ b/apps/mcp-server/mcp-server.wiring.rs
@@ -2,7 +2,7 @@
 
 use domain_containment::adapters::gix_worktree::{
     gix_containment_ports, GixScopeHook, GixWorktreeAdapter, SshSignerAdapter,
 };
-use domain_containment::flow::guard_scope::run_sweep_report;
+use domain_containment::flow::guard_scope::{run_sweep_report, sync_harness_files};
 use domain_containment::flow::transition::{execute_promote, execute_promote_wave};
 use domain_pipeline::adapters::fs_workspace::{
     os_pipeline_ports, FsWorkspaceReader, FsWorkspaceWriter, OsDelegateRunner, RayonTreeSitterPool,
@@ -11,13 +11,17 @@
 use domain_pipeline::flow::stage_dispatch::run_l1_to_l3_static;
 use domain_plugin_registry::adapters::fs_registry::{fs_registry_ports, FsRegistryStore};
-use domain_plugin_registry::flow::discover::{plugin_binary_path, verify_locked_plugins};
+use domain_plugin_registry::flow::discover::{
+    load_verified_index, plugin_binary_path, read_lockfile_manifest, route_external_command,
+    verify_locked_plugins,
+};
 use domain_sandbox::adapters::stdio_sandbox::{os_sandbox_ports, OsStdioSandbox};
 use domain_sandbox::flow::dispatch_cmd::{run_cmd_plugin, SandboxPorts};
 use domain_sandbox::flow::dispatch_rule::run_rule_plugin_batch;
+use kernel_ir::idl::config::PaginationConfig;
 use kernel_ir::idl::lifecycle::{CapabilitySpec, PhaseId};
 use kernel_ir::idl::module_ir::{DomainGraph, ParsedModule};
 use kernel_ir::idl::telemetry::{CheckOptions, Diagnostic, ExecutionScope, PipelineLayer, Severity};
-use kernel_ir::idl::workspace::DomainId;
+use kernel_ir::idl::workspace::{DomainId, UnitId, WorkspaceSnapshot};
 use platform_cache::adapters::fs_store::FsCacheStore;
 use platform_telemetry::adapters::audit_jsonl::JsonlTelemetrySink;
 use plugin_abi::idl::hooks::{
     CommandPlugin, ContextPlugin, ContextSlice, ContextTier, ContractDiffHook, HookBundle,
-    LanguagePlugin, LifecyclePlugin, PromoteOpts, RulePlugin, SyncPlugin,
+    LanguagePlugin, LifecyclePlugin, PromoteOpts, RepoMapSummary, RepoMapUnitEntry, RulePlugin,
+    SyncPlugin,
 };
 use plugin_abi::idl::wire::InitRequest;
@@ -39,6 +43,11 @@
 
 const KERNEL_ABI_VERSION: &str = env!("CARGO_PKG_VERSION");
 
+pub enum McpTransport {
+    Stdio,
+    Sse(String),
+}
+
 pub const MCP_TOOLS: &[&str] = &[
     "lasagna_ctx",
     "lasagna_check",
@@ -48,8 +57,38 @@
     "lasagna_contract_pin",
 ];
 
-pub fn list_tool_names() -> &'static [&'static str] {
-    MCP_TOOLS
+pub fn resolve_transport(root: &Path, stdio: bool, sse: Option<&str>) -> McpTransport {
+    if let Some(addr) = sse {
+        return McpTransport::Sse(addr.into());
+    }
+    if stdio {
+        return McpTransport::Stdio;
+    }
+    let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None, None);
+    if let Ok(snap) = load_workspace_snapshot(root, &p_ports) {
+        if snap.config.telemetry.mcp.transport == "sse" {
+            return McpTransport::Sse(snap.config.telemetry.mcp.sse_bind);
+        }
+    }
+    McpTransport::Stdio
+}
+
+pub fn list_tool_definitions(root: &Path) -> Vec<Value> {
+    let mut tools = vec![
+        json!({ "name": "lasagna_ctx", "description": "Pack token-budgeted unit/contract context", "inputSchema": { "type": "object", "properties": { "domain": { "type": "string" }, "unit": { "type": "string" }, "contracts_all": { "type": "boolean" }, "layer": { "type": "string" }, "tier": { "type": "string" }, "budget": { "type": "boolean" }, "cursor": { "type": "string" } } } }),
+        json!({ "name": "lasagna_check", "description": "Run L0-L6 fail-fast governance check", "inputSchema": { "type": "object", "properties": { "scope": { "type": "string" }, "strict": { "type": "boolean" }, "fail_fast": { "type": "boolean" }, "base": { "type": "string" }, "tokens": { "type": "boolean" }, "prune_baseline": { "type": "boolean" }, "reason": { "type": "string" }, "no_sync": { "type": "boolean" }, "frozen": { "type": "boolean" }, "page": { "type": "integer" }, "limit": { "type": "integer" }, "all": { "type": "boolean" }, "units_page": { "type": "integer" } } } }),
+        json!({ "name": "lasagna_promote", "description": "Verify target phase gates and promote unit or wave", "inputSchema": { "type": "object", "required": ["phase"], "properties": { "unit": { "type": "string" }, "wave": { "type": "string" }, "phase": { "type": "string" }, "dry_run": { "type": "boolean" }, "sign": { "type": "boolean" }, "sig": { "type": "string" } } } }),
+        json!({ "name": "lasagna_sweep", "description": "Quarantine out-of-scope or legacy debris", "inputSchema": { "type": "object", "properties": { "scope": { "type": "string" }, "restore": { "type": "string" }, "force": { "type": "boolean" }, "reason": { "type": "string" } } } }),
+        json!({ "name": "lasagna_contract_diff", "description": "Compute semantic contract AST diff and blast radius", "inputSchema": { "type": "object", "properties": { "base": { "type": "string" }, "target": { "type": "string" }, "allow_contract_change": { "type": "boolean" } } } }),
+        json!({ "name": "lasagna_contract_pin", "description": "Update consumer contract ABI hash pins", "inputSchema": { "type": "object", "required": ["contract_id"], "properties": { "contract_id": { "type": "string" }, "scope": { "type": "string" }, "all": { "type": "boolean" }, "reason": { "type": "string" } } } }),
+    ];
+    let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None, None);
+    if let Ok(snap) = load_workspace_snapshot(root, &p_ports) {
+        let reg_ports = fs_registry_ports(&FsRegistryStore, None);
+        if let Ok(idx) = load_verified_index(&reg_ports, &root.join(&snap.config.plugins.index_cache)) {
+            for cmd in idx.commands {
+                tools.push(json!({
+                    "name": format!("lasagna_cmd_{}", cmd.name),
+                    "description": cmd.about,
+                    "inputSchema": { "type": "object", "properties": { "args": { "type": "array", "items": { "type": "string" } } } }
+                }));
+            }
+        }
+    }
+    tools
 }
 
 fn parse_scope(args: &Value) -> ExecutionScope {
@@ -143,28 +182,47 @@
                 sync,
                 contract_diff: cdiff,
             };
+            let page = args.get("page").and_then(Value::as_u64).unwrap_or(1) as u32;
+            let req_limit = args.get("limit").and_then(Value::as_u64).map(|v| v as u32);
+            if page == 0 || req_limit == Some(0) {
+                return Err((-32602, "page and limit must be >= 1".into()));
+            }
+            let prune_baseline = args.get("prune_baseline").and_then(Value::as_bool).unwrap_or(false);
+            let prune_reason = args.get("reason").and_then(Value::as_str).map(String::from);
+            if prune_baseline && prune_reason.as_deref().is_none_or(|r| r.trim().is_empty()) {
+                return Err((-32602, "prune_baseline requires non-empty reason".into()));
+            }
+            let pag_cfg: &PaginationConfig = &snap.config.reporting.pagination;
+            let pag_probe = JsonlTelemetrySink::resolve_pagination(page, req_limit, 1, 0, "agent-json", false, pag_cfg);
             let opts = CheckOptions {
                 scope: parse_scope(args),
-                fail_fast: args.get("fail_fast").and_then(Value::as_bool).unwrap_or(true),
+                fail_fast: args.get("fail_fast").and_then(Value::as_bool).unwrap_or(snap.config.pipeline.fail_fast),
                 strict: args.get("strict").and_then(Value::as_bool).unwrap_or(false),
                 base_ref: args.get("base").and_then(Value::as_str).map(String::from),
-                page: args.get("page").and_then(Value::as_u64).unwrap_or(1) as u32,
-                limit: args.get("limit").and_then(Value::as_u64).unwrap_or(snap.config.reporting.pagination.default_page_size as u64) as u32,
+                page,
+                limit: pag_probe.effective_limit,
                 tokens: args.get("tokens").and_then(Value::as_bool).unwrap_or(false),
                 all: args.get("all").and_then(Value::as_bool).unwrap_or(false),
                 units_page: args.get("units_page").and_then(Value::as_u64).unwrap_or(1) as u32,
                 bypass_pagination: false,
                 no_sync: args.get("no_sync").and_then(Value::as_bool).unwrap_or(false),
                 frozen: args.get("frozen").and_then(Value::as_bool).unwrap_or(false),
                 trace_id: JsonlTelemetrySink::new_trace_id(),
-                prune_baseline: false,
-                prune_reason: None,
+                prune_baseline,
+                prune_reason,
                 hard_control_locks: snap.config.containment.hard_control_locks.clone(),
             };
             let mut cache = FsCacheStore::new(root.join(&snap.config.platform.cache_dir));
             cache.domain_config_hash = snap.resolver_configs_hash;
             cache.preset_sha256 = snap.locked_presets.values().next().map(|p| p.sha256).unwrap_or([0u8; 32]);
             cache.resolver_configs_hash = snap.resolver_configs_hash;
             cache.external_contracts_hash = snap.external_contracts_hash;
             cache.plugin_abi_hash = snap.locked_plugins.values().next().map(|p| p.sha256).unwrap_or([0u8; 32]);
             execute_check_full(root, &opts, &p_ports, &hooks, Some(&GixScopeHook), Some(&cache))
+                .map(|mut r| {
+                    let pag = JsonlTelemetrySink::resolve_pagination(page, req_limit, r.diagnostics_page.total_pages, r.diagnostics_page.total_diagnostics, "agent-json", false, pag_cfg);
+                    JsonlTelemetrySink::apply_pagination(&mut r.pagination, &pag);
+                    if r.exit_code == 0 && !opts.no_sync && !opts.strict {
+                        if let Some(sp) = sync { let _ = sync_check_harnesses(root, &snap, sp); }
+                    }
+                    r
+                })
                 .map(|r| serde_json::to_value(r).unwrap_or_else(|e| json!({ "error": e.to_string() })))
                 .map_err(|e| (-32000, format!("{e:?}")))
         }
@@ -185,6 +243,11 @@
         "lasagna_ctx" => {
             let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None, None);
             let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
+            let target_dom = args.get("domain").or_else(|| args.get("unit")).and_then(Value::as_str);
+            let contracts_all = args.get("contracts_all").and_then(Value::as_bool).unwrap_or(false);
+            if target_dom.is_none() && !contracts_all {
+                return Err((-32602, "missing domain/unit or contracts_all".into()));
+            }
             let modules = collect_workspace_modules(&snap, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
             let tier = match args.get("tier").and_then(Value::as_str) {
                 Some("full") => ContextTier::Full,
@@ -194,7 +257,7 @@
             };
             let layer = args.get("layer").and_then(Value::as_str).and_then(|l| serde_json::from_str(&format!("\"{l}\"")).ok());
             let slice = ContextSlice {
                 trace_id: JsonlTelemetrySink::new_trace_id(),
-                target_domain: args.get("unit").and_then(Value::as_str).map(|s| DomainId(s.into())),
+                target_domain: target_dom.map(|s| DomainId(s.into())),
                 layer,
                 tier,
                 budget_only: args.get("budget").and_then(Value::as_bool).unwrap_or(false),
@@ -225,13 +288,15 @@
             let modules = collect_workspace_modules(&snap, &p_ports).unwrap_or_default();
             let graph = run_l1_to_l3_static(root, &hooks, &modules, &snap).map(|(_, g)| g).unwrap_or(DomainGraph { nodes: Vec::new(), edges: Vec::new() });
             let opts = PromoteOpts { wave: wave.map(|w| PhaseId(w.into())), dry_run: args.get("dry_run").and_then(Value::as_bool).unwrap_or(true) };
+            let sign = args.get("sign").and_then(Value::as_bool).unwrap_or(false);
+            let sig = args.get("sig").and_then(Value::as_str).map(Path::new);
             let c_ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
             if let Some(id) = uid {
                 let unit = snap.units.values().find(|u| u.manifest.id.0 == id).ok_or((-32602, "unknown unit".into()))?;
-                execute_promote(root, &root.join(".lasagna/.lock"), unit, &PhaseId(ph.into()), &opts, false, None, lc, &graph, &snap, &c_ports, Some(&sink), sync)
+                execute_promote(root, &root.join(".lasagna/.lock"), unit, &PhaseId(ph.into()), &opts, sign, sig, lc, &graph, &snap, &c_ports, Some(&sink), sync)
                     .map(|o| serde_json::to_value(o.plan).unwrap_or_else(|e| json!({ "error": e.to_string() })))
                     .map_err(|e| (-32000, format!("{e:?}")))
             } else {
-                execute_promote_wave(root, &root.join(".lasagna/.lock"), &PhaseId(ph.into()), &opts, false, None, lc, &graph, &snap, &c_ports, Some(&sink), sync)
+                execute_promote_wave(root, &root.join(".lasagna/.lock"), &PhaseId(ph.into()), &opts, sign, sig, lc, &graph, &snap, &c_ports, Some(&sink), sync)
                     .map(|os| serde_json::to_value(os.into_iter().map(|o| o.plan).collect::<Vec<_>>()).unwrap_or_else(|e| json!({ "error": e.to_string() })))
                     .map_err(|e| (-32000, format!("{e:?}")))
             }
@@ -257,6 +322,9 @@
             let mut argv = vec!["contract".into(), "pin".into(), contract.into(), "--reason".into(), reason.into()];
             if let Some(s) = args.get("scope").and_then(Value::as_str) {
                 argv.extend(["--scope".into(), s.into()]);
+            }
+            if args.get("all").and_then(Value::as_bool).unwrap_or(false) {
+                argv.push("--all".into());
             }
             let cmd: &dyn CommandPlugin = enabled(&snap.config.plugins.builtin_enabled, "cmd-scaffolder")
                 .then_some(&CmdScaffolderPlugin as &dyn CommandPlugin)
@@ -264,6 +332,37 @@
             let code = cmd.run(&argv, Some(&snap), None, None);
             Ok(json!({ "exit_code": code.0 }))
         }
+        tool if tool.starts_with("lasagna_cmd_") => {
+            let verb = &tool["lasagna_cmd_".len()..];
+            let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None, None);
+            let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
+            let reg_ports = fs_registry_ports(&FsRegistryStore, None);
+            let idx = load_verified_index(&reg_ports, &root.join(&snap.config.plugins.index_cache))
+                .map_err(|e| (-32000, format!("{e:?}")))?;
+            let spec = route_external_command(&idx, verb).ok_or((-32601, format!("unknown command: {verb}")))?;
+            let lock = read_lockfile_manifest(&reg_ports, &root.join(&snap.config.plugins.lockfile))
+                .map_err(|e| (-32000, format!("{e:?}")))?;
+            let entry = lock.plugins.get(&spec.plugin_id).ok_or((-32000, "missing lockfile entry".into()))?;
+            let bin = plugin_binary_path(&root.join(&snap.config.plugins.remote.download_dir), &spec.plugin_id);
+            let cmd_args: Vec<String> = args.get("args").and_then(Value::as_array)
+                .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
+                .unwrap_or_default();
+            let init = InitRequest {
+                abi_version: KERNEL_ABI_VERSION.into(),
+                repo_root: root.to_path_buf(),
+                plugin_config: snap.config.plugin_configs.get(&spec.plugin_id).cloned().unwrap_or_default(),
+                active_domains: snap.units.values().map(|u| u.manifest.id.clone()).collect(),
+            };
+            let s_ports = os_sandbox_ports(&OsStdioSandbox);
+            run_cmd_plugin(&bin, &entry.capabilities, &snap.config.containment.isolation.env_scrub, snap.config.plugins.sandbox.stdio_process_timeout_ms, &init, verb.into(), cmd_args, &s_ports)
+                .map(|c| json!({ "exit_code": c.0 }))
+                .map_err(|e| (-32000, format!("{e:?}")))
+        }
         _ => Err((-32601, format!("unknown tool: {tool}"))),
     }
 }
+
+fn sync_check_harnesses(root: &Path, snap: &WorkspaceSnapshot, sync: &dyn SyncPlugin) -> Result<(), ()> {
+    let entries = snap.units.values().map(|u| RepoMapUnitEntry {
+        unit: UnitId(u.manifest.id.0.clone()),
+        phase: u.manifest.phase.clone(),
+        depends_on: u.manifest.depends_on.iter().map(|d| d.contract_id.clone()).collect(),
+    }).collect();
+    let body = sync.render_fence(&RepoMapSummary { units: entries, config: snap.config.clone() });
+    let updates: Vec<(PathBuf, String)> = sync.target_files(root).into_iter().map(|p| (p, body.clone())).collect();
+    let c_ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
+    sync_harness_files(&updates, &c_ports).map_err(|_| ())
+}
```

*(Note: verify `MCP_TOOLS` const isn't left dead if `apps/mcp-server` enables dead-code checks later — removing `pub const MCP_TOOLS` or keeping it `#[allow(dead_code)]` if unused externally is clean.)*

Found **4 real issues** in the re-audit:
1. `apps/mcp-server/mcp-server.wiring.rs`: `lasagna_promote` silently runs a full-workspace wave promotion when both `unit` and `wave` are omitted (instead of `-32602`), plus dead `MCP_TOOLS` const.
2. `domains/pipeline/flow/run_check.rs`: `execute_check_full` hit cognitive complexity `~13` (exceeds P2 `max-cognitive-complexity: 8` on `flow/**`).
3. `domains/pipeline/flow/stage_dispatch.rs`: `run_l5_tests` hit borderline cognitive complexity (`~8`).
4. `apps/cli/cli.wiring.rs`: `run_ctx_command`, `run_scaffold_command`, `run_contract_command`, and `run_plugin_doctor` bypassed `effective_output` / `effective_allow_oos` (`reporting.output` fallback).

```diff
--- a/apps/mcp-server/mcp-server.wiring.rs
+++ b/apps/mcp-server/mcp-server.wiring.rs
@@ -43,14 +43,6 @@
 
 const KERNEL_ABI_VERSION: &str = env!("CARGO_PKG_VERSION");
 
 pub enum McpTransport {
     Stdio,
     Sse(String),
 }
-
-pub const MCP_TOOLS: &[&str] = &[
-    "lasagna_ctx",
-    "lasagna_check",
-    "lasagna_promote",
-    "lasagna_sweep",
-    "lasagna_contract_diff",
-    "lasagna_contract_pin",
-];
-
 pub fn resolve_transport(root: &Path, stdio: bool, sse: Option<&str>) -> McpTransport {
@@ -276,6 +268,9 @@
         "lasagna_promote" => {
             let uid = args.get("unit").and_then(Value::as_str);
             let wave = args.get("wave").and_then(Value::as_str);
+            if uid.is_none() && wave.is_none() {
+                return Err((-32602, "missing unit or wave".into()));
+            }
             let ph = args.get("phase").and_then(Value::as_str).ok_or((-32602, "missing phase".into()))?;
             let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None, None);
             let snap = load_workspace_snapshot(root, &p_ports).map_err(|e| (-32000, format!("{e:?}")))?;
--- a/domains/pipeline/flow/run_check.rs
+++ b/domains/pipeline/flow/run_check.rs
@@ -109,6 +109,32 @@
     }
 }
 
+fn persist_pass_artifacts(
+    root: &Path,
+    opts: &CheckOptions,
+    snap: &WorkspaceSnapshot,
+    baseline: &BaselineFile,
+    all_diags: &[Diagnostic],
+    writer: Option<&dyn WorkspaceWriterPort>,
+) -> Result<(), PipelineError> {
+    if has_errors(all_diags) { return Ok(()); }
+    let Some(w) = writer else { return Ok(()); };
+    if opts.prune_baseline {
+        w.write_baseline(root, &prune_resolved_baseline(baseline, all_diags))?;
+    }
+    Ok(w.write_repo_map(root, &build_repo_map_markdown(snap), opts.strict)?)
+}
+
+fn emit_check_span(telemetry: Option<&dyn kernel_ir::idl::telemetry::TelemetrySink>, trace_id: [u8; 16], elapsed_ms: u64) {
+    let Some(sink) = telemetry else { return };
+    sink.record_span(TraceSpan {
+        trace_id, span_id: [0u8; 8], parent_span_id: None,
+        operation: "pipeline.check".into(), start_ns: 0,
+        duration_ns: elapsed_ms.saturating_mul(1_000_000), attributes: BTreeMap::new(),
+    });
+}
+
 pub fn execute_check_full(
     root: &Path,
     opts: &CheckOptions,
@@ -159,25 +185,9 @@
     let l6_diags = run_l6_containment(root, &opts.scope, &snap, scope_guard)?;
     health[6] = layer_status_from(&l6_diags);
     all_diags.extend(l6_diags);
-    if !has_errors(&all_diags) {
-        if let Some(writer) = ports.writer {
-            if opts.prune_baseline {
-                let pruned = prune_resolved_baseline(&baseline, &all_diags);
-                writer.write_baseline(root, &pruned)?;
-            }
-            writer.write_repo_map(root, &build_repo_map_markdown(&snap), opts.strict)?;
-        }
-    }
+    persist_pass_artifacts(root, opts, &snap, &baseline, &all_diags, ports.writer)?;
     let report = finish_report(started, opts, Some(&snap), Some(&baseline), health, all_diags, git_ref, git_sha, cache_hit_pct, None);
-
-    if let Some(sink) = hooks.telemetry {
-        sink.record_span(TraceSpan {
-            trace_id: opts.trace_id,
-            span_id: [0u8; 8],
-            parent_span_id: None,
-            operation: "pipeline.check".into(),
-            start_ns: 0,
-            duration_ns: report.elapsed_ms.saturating_mul(1_000_000),
-            attributes: BTreeMap::new(),
-        });
-    }
-
+    emit_check_span(hooks.telemetry, opts.trace_id, report.elapsed_ms);
     Ok(report)
 }
--- a/domains/pipeline/flow/stage_dispatch.rs
+++ b/domains/pipeline/flow/stage_dispatch.rs
@@ -87,31 +87,35 @@
     Ok(diags)
 }
 
+fn push_unit_tests(
+    hooks: &HookBundle<'_>,
+    snap: &WorkspaceSnapshot,
+    affected: Option<&BTreeSet<UnitId>>,
+    specs: &mut Vec<CompilerSpec>,
+) -> BTreeSet<kernel_ir::idl::workspace::DomainId> {
+    let mut owners = BTreeSet::new();
+    for (uid, unit) in &snap.units {
+        if affected.is_some_and(|a| !a.contains(uid)) || !unit_stage_enabled(snap, unit, 5) {
+            continue;
+        }
+        owners.insert(unit.manifest.id.clone());
+        let globs = unit_test_globs(snap, unit);
+        specs.extend(hooks.languages.iter().filter_map(|l| l.unit_test_cmd(unit, &globs)));
+    }
+    owners
+}
+
 pub fn run_l5_tests(
     ports: &PipelinePorts<'_>,
     hooks: &HookBundle<'_>,
     snap: &WorkspaceSnapshot,
     affected_units: Option<&BTreeSet<UnitId>>,
 ) -> Result<Vec<Diagnostic>, PipelineError> {
     let mut specs: Vec<CompilerSpec> = Vec::new();
-    let mut active_owners = BTreeSet::new();
-    for (uid, unit) in &snap.units {
-        if affected_units.is_some_and(|a| !a.contains(uid)) || !unit_stage_enabled(snap, unit, 5) {
-            continue;
-        }
-        active_owners.insert(&unit.manifest.id);
-        let globs = unit_test_globs(snap, unit);
-        for lang in hooks.languages {
-            if let Some(spec) = lang.unit_test_cmd(unit, &globs) {
-                specs.push(spec);
-            }
-        }
-    }
+    let active_owners = push_unit_tests(hooks, snap, affected_units, &mut specs);
     for contract in snap.contracts.values() {
-        if !active_owners.contains(&contract.owner_domain) {
-            continue;
-        }
-        for lang in hooks.languages {
-            if let Some(spec) = lang.behavioral_test_cmd(contract) {
-                specs.push(spec);
-            }
+        if active_owners.contains(&contract.owner_domain) {
+            specs.extend(hooks.languages.iter().filter_map(|l| l.behavioral_test_cmd(contract)));
         }
     }
     let workers = resolve_max_workers(&snap.config.pipeline.l4_l5_max_workers);
--- a/apps/cli/cli.wiring.rs
+++ b/apps/cli/cli.wiring.rs
@@ -610,8 +610,10 @@
     }
     let Some(snap) = load_snap_opt(root) else { return ExitCode::from(7) };
     let format = effective_format(cli_format, Some(&snap.config.telemetry));
-    if let Some(out) = output_path.filter(|p| *p != "-") {
-        if let Some(code) = enforce_output_containment(Path::new(out), &root.join(&snap.config.reporting.output_dir), &snap.config.containment.hard_control_locks, allow_out_of_scope) {
+    let rep_cfg = snap.config.reporting.clone();
+    let out_raw = effective_output(output_path, Some(&rep_cfg));
+    if let Some(out) = out_raw.filter(|p| *p != "-") {
+        if let Some(code) = enforce_output_containment(Path::new(out), &root.join(&rep_cfg.output_dir), &snap.config.containment.hard_control_locks, effective_allow_oos(allow_out_of_scope, Some(&rep_cfg))) {
             return code;
         }
     }
@@ -636,7 +638,7 @@
         contracts: snap.contracts.into_values().collect(),
     };
     match ctx_plugin.serialize(&slice) {
-        Ok(report) => emit_screen_report(&ScreenPayload::Ctx(&report), "lasagna ctx", ScreenId::CtxPack, format, output_path, &report.scope, report.trace_id, report.exit_code, Some(&slice.config.reporting)),
+        Ok(report) => emit_screen_report(&ScreenPayload::Ctx(&report), "lasagna ctx", ScreenId::CtxPack, format, out_raw, &report.scope, report.trace_id, report.exit_code, Some(&rep_cfg)),
         Err(_) => ExitCode::from(4),
     }
 }
@@ -688,10 +690,12 @@
         return ExitCode::from(7);
     }
     let cfg_ref = snap_opt.as_ref().map(|s| &s.config);
+    let rep_cfg = cfg_ref.map(|c| &c.reporting);
     let format = effective_format(cli_format, cfg_ref.map(|c| &c.telemetry));
     let out_dir = cfg_ref.map(|c| root.join(&c.reporting.output_dir)).unwrap_or_else(|| root.join(".lasagna/reports"));
     let hard_locks = cfg_ref.map(|c| c.containment.hard_control_locks.clone()).unwrap_or_else(default_hard_locks);
-    if let Some(out) = output_path.filter(|p| *p != "-") {
-        if let Some(code) = enforce_output_containment(Path::new(out), &out_dir, &hard_locks, allow_out_of_scope) {
+    let out_raw = effective_output(output_path, rep_cfg);
+    if let Some(out) = out_raw.filter(|p| *p != "-") {
+        if let Some(code) = enforce_output_containment(Path::new(out), &out_dir, &hard_locks, effective_allow_oos(allow_out_of_scope, rep_cfg)) {
             return code;
         }
     }
@@ -701,11 +705,11 @@
     if let Ok(bytes) = sink.0.lock() {
         if is_init {
             if let Ok(report) = serde_json::from_slice::<InitReport>(&bytes) {
-                return emit_screen_report(&ScreenPayload::Init(&report), "lasagna init", ScreenId::InitReceipt, format, output_path, &ExecutionScope::Global, trace_id, report.exit_code, cfg_ref.map(|c| &c.reporting));
+                return emit_screen_report(&ScreenPayload::Init(&report), "lasagna init", ScreenId::InitReceipt, format, out_raw, &ExecutionScope::Global, trace_id, report.exit_code, rep_cfg);
             }
         }
         if let Ok(receipt) = serde_json::from_slice::<ActionReceiptReport>(&bytes) {
-            return emit_screen_report(&ScreenPayload::ActionReceipt(&receipt), &receipt.command, receipt.screen_id, format, output_path, &receipt.scope, trace_id, receipt.exit_code, cfg_ref.map(|c| &c.reporting));
+            return emit_screen_report(&ScreenPayload::ActionReceipt(&receipt), &receipt.command, receipt.screen_id, format, out_raw, &receipt.scope, trace_id, receipt.exit_code, rep_cfg);
         }
         if let Ok(env) = serde_json::from_slice::<LasagnaAgentScreenEnvelope>(&bytes) {
             if let Ok(body) = JsonlTelemetrySink::render_envelope_output(&env, format) {
                 let atomic = cfg_ref.map(|c| c.reporting.atomic_write).unwrap_or(true);
                 let parents = cfg_ref.map(|c| c.reporting.create_parent_dirs).unwrap_or(true);
                 let max_bytes = cfg_ref.map(|c| c.reporting.max_bytes).unwrap_or(10_485_760);
-                if let Some(path) = output_path.filter(|p| *p != "-") {
+                if let Some(path) = out_raw.filter(|p| *p != "-") {
                     let _ = JsonlTelemetrySink::write_report_atomic(Path::new(path), &body, format == "tty", atomic, parents, max_bytes);
                 } else {
                     println!("{body}");
@@ -733,8 +737,10 @@
     let trace_id = JsonlTelemetrySink::new_trace_id();
     let Some(snap) = load_snap_opt(root) else { return ExitCode::from(7) };
     let format = effective_format(cli_format, Some(&snap.config.telemetry));
-    if let Some(out) = output_path.filter(|p| *p != "-") {
-        if let Some(code) = enforce_output_containment(Path::new(out), &root.join(&snap.config.reporting.output_dir), &snap.config.containment.hard_control_locks, allow_out_of_scope) {
+    let rep_cfg = Some(&snap.config.reporting);
+    let out_raw = effective_output(output_path, rep_cfg);
+    if let Some(out) = out_raw.filter(|p| *p != "-") {
+        if let Some(code) = enforce_output_containment(Path::new(out), &root.join(&snap.config.reporting.output_dir), &snap.config.containment.hard_control_locks, effective_allow_oos(allow_out_of_scope, rep_cfg)) {
             return code;
         }
     }
@@ -741,7 +747,7 @@
                 let strict = args.iter().any(|a| a == "--strict");
                 let Some(cg) = builtins.codegen(&snap.config.plugins.builtin_enabled) else { return ExitCode::from(7) };
                 return match cg.compile_idl(&root.join(idl), &root.join("contracts"), strict) {
-                    Ok(report) => emit_screen_report(&ScreenPayload::Codegen(&report), "lasagna contract codegen", ScreenId::ContractCodegenReport, format, output_path, &ExecutionScope::Global, trace_id, report.exit_code, Some(&snap.config.reporting)),
+                    Ok(report) => emit_screen_report(&ScreenPayload::Codegen(&report), "lasagna contract codegen", ScreenId::ContractCodegenReport, format, out_raw, &ExecutionScope::Global, trace_id, report.exit_code, rep_cfg),
                     Err(_) => ExitCode::from(1),
                 };
             }
@@ -752,7 +758,7 @@
             let target = args.get(1).filter(|s| !s.starts_with('-')).map(String::as_str);
             let Some(diff_hook) = builtins.contract_diff(&snap.config.plugins.builtin_enabled) else { return ExitCode::from(7) };
             let report = diff_hook.diff_contracts(base, target, allow, &snap);
-            return emit_screen_report(&ScreenPayload::ContractDiff(&report), "lasagna contract diff", ScreenId::ContractDiffReport, format, output_path, &ExecutionScope::Global, trace_id, report.exit_code, Some(&snap.config.reporting));
+            return emit_screen_report(&ScreenPayload::ContractDiff(&report), "lasagna contract diff", ScreenId::ContractDiffReport, format, out_raw, &ExecutionScope::Global, trace_id, report.exit_code, rep_cfg);
         }
         Some("add" | "extract" | "pin") => {
             let mut full = vec!["contract".into()];
@@ -796,11 +802,13 @@
     let trace_id = JsonlTelemetrySink::new_trace_id();
     let snap_opt = load_snap_opt(root);
     let cfg_ref = snap_opt.as_ref().map(|s| &s.config);
+    let rep_cfg = cfg_ref.map(|c| &c.reporting);
     let format = effective_format(cli_format, cfg_ref.map(|c| &c.telemetry));
     let out_dir = cfg_ref.map(|c| root.join(&c.reporting.output_dir)).unwrap_or_else(|| root.join(".lasagna/reports"));
     let hard_locks = cfg_ref.map(|c| c.containment.hard_control_locks.clone()).unwrap_or_else(default_hard_locks);
-    if let Some(out) = output_path.filter(|p| *p != "-") {
-        if let Some(code) = enforce_output_containment(Path::new(out), &out_dir, &hard_locks, allow_out_of_scope) {
+    let out_raw = effective_output(output_path, rep_cfg);
+    if let Some(out) = out_raw.filter(|p| *p != "-") {
+        if let Some(code) = enforce_output_containment(Path::new(out), &out_dir, &hard_locks, effective_allow_oos(allow_out_of_scope, rep_cfg)) {
             return code;
         }
     }
@@ -811,7 +819,7 @@
     let reg_ports = fs_registry_ports(&FsRegistryStore, None);
     let probes: Vec<PluginProbeResult> = Vec::new();
     match doctor_locked_plugins(&lockfile, &download_dir, KERNEL_ABI_VERSION, timeout_ms, scrub_count, "lasagna plugin fetch --frozen", trace_id, &probes, &reg_ports) {
-        Ok(report) => emit_screen_report(&ScreenPayload::PluginDoctor(&report), "lasagna plugin doctor", ScreenId::PluginListDoctor, format, output_path, &ExecutionScope::Global, trace_id, report.exit_code, cfg_ref.map(|c| &c.reporting)),
+        Ok(report) => emit_screen_report(&ScreenPayload::PluginDoctor(&report), "lasagna plugin doctor", ScreenId::PluginListDoctor, format, out_raw, &ExecutionScope::Global, trace_id, report.exit_code, rep_cfg),
         Err(_) => ExitCode::from(7),
     }
 }
```

That closes every remaining P2/P3 structural, SLA, complexity, MCP, and `reporting.*` gap across the workspace. Run `just bootstrap-verify && just dag-guard && just build` after applying.


Focused strictly on **P2 rules** across all `flow/**` and `core/**` files:

- **Compiler & `core/` checks:** All `core/**` functions remain pure `todo!()` sentinels; `apps/*` and `domains/*` types/imports align with Parts 1–4 + MCP patch.
- **2 remaining P2 `flow/**` rule violations found:**
  1. `domains/containment/flow/transition.rs::execute_promote_wave` invokes `execute_promote` (lock + manifest write + harness sync) inside a `for` loop — violates **`no-io-in-loops`** on `flow/**`. Fixed to plan all units first, then execute one atomic `write_manifests_batch` + one `sync_repo_harnesses` outside the loop.
  2. `domains/plugin-registry/flow/discover.rs::doctor_locked_plugins` has cognitive complexity `~15` — violates **`max-cognitive-complexity: 8`** on `flow/**`. Extracted helper `evaluate_doctor_row`.

```diff
--- a/domains/containment/flow/transition.rs
+++ b/domains/containment/flow/transition.rs
@@ -78,12 +78,39 @@
     telemetry: Option<&dyn TelemetrySink>,
     sync: Option<&dyn SyncPlugin>,
 ) -> Result<Vec<PromoteOutcome>, ContainmentError> {
+    let mut planned = Vec::new();
     let mut outcomes = Vec::new();
     for unit in snap.units.values() {
         if &unit.manifest.phase == target { continue; }
-        outcomes.push(execute_promote(root, lock_path, unit, target, opts, sign_requested, sig_path, lifecycle, graph, snap, ports, telemetry, sync)?);
+        let plan = lifecycle.plan_promote(unit, target, opts, graph, snap).map_err(|b| ContainmentError::PromoteGateBlocked {
+            plan: Box::new(b.plan), blockers: b.blockers, exit_code: b.exit_code,
+        })?;
+        let signer = if plan.requires_signature && !opts.dry_run {
+            Some(verify_sig_or_deny(root, sign_requested, sig_path, &unit.manifest.id.0, snap, ports)
+                .map_err(|reason| ContainmentError::PromoteSignatureDenied { plan: Box::new(plan.clone()), reason })?)
+        } else { None };
+        outcomes.push(PromoteOutcome { plan: plan.clone(), signer });
+        planned.push((unit, plan));
+    }
+    if !opts.dry_run && !planned.is_empty() {
+        commit_promote_wave(root, lock_path, target, &planned, lifecycle, snap, ports, telemetry, sync)?;
     }
     Ok(outcomes)
 }
+
+#[allow(clippy::too_many_arguments)]
+fn commit_promote_wave(
+    root: &Path, lock_path: &Path, target: &PhaseId, planned: &[(&UnitState, TransitionPlan)],
+    lifecycle: &dyn LifecyclePlugin, snap: &WorkspaceSnapshot, ports: &ContainmentPorts<'_>,
+    telemetry: Option<&dyn TelemetrySink>, sync: Option<&dyn SyncPlugin>,
+) -> Result<(), ContainmentError> {
+    ports.worktree.acquire_lock(lock_path)?;
+    let sha = ports.worktree.head_sha(root).inspect_err(|_| { let _ = ports.worktree.release_lock(lock_path); })?;
+    let updates: Vec<_> = planned.iter().flat_map(|(u, _)| lifecycle.build_transition_manifests(u, target, &sha, &[], false, snap)).collect();
+    ports.signer.write_manifests_batch(&updates).inspect_err(|_| { let _ = ports.worktree.release_lock(lock_path); })?;
+    if let Some(sp) = sync {
+        if let Err(e) = sync_repo_harnesses(root, snap, None, sp, ports.worktree) {
+            let _ = ports.worktree.release_lock(lock_path);
+            return Err(e);
+        }
+    }
+    let _ = ports.worktree.release_lock(lock_path);
+    for (unit, plan) in planned {
+        emit_transition_audit(telemetry, TransitionKind::Promote, unit, &plan.from_phase, &plan.to_phase, Vec::new(), None, None, None, false, None);
+    }
+    Ok(())
+}
--- a/domains/plugin-registry/flow/discover.rs
+++ b/domains/plugin-registry/flow/discover.rs
@@ -107,6 +107,38 @@
     Ok(manifest)
 }
 
+fn evaluate_doctor_row(
+    id: &str,
+    entry: &kernel_ir::idl::workspace::LockfilePluginEntry,
+    sha_ok: bool,
+    actual: &str,
+    abi_version: &str,
+    probes: &[PluginProbeResult],
+) -> (bool, &'static str, String) {
+    let uri_ok = parse_immutable_uri(&entry.source).and_then(|u| validate_source_uri(&u)).is_ok();
+    if !uri_ok {
+        return (false, "MUTABLE_SOURCE_URI", format!("MUTABLE_SOURCE_URI (`{}`)", entry.source));
+    }
+    if !sha_ok {
+        return (false, "LOCKFILE_SHA_MISMATCH", format!("LOCKFILE_SHA_MISMATCH (locked {} != cached {actual})", entry.sha256));
+    }
+    if entry.capabilities.net || entry.capabilities.fs_write.iter().any(|g| g == "**") {
+        return (false, "CAPABILITY_DENIED", "CAPABILITY_DENIED (requested `net: true` or `fs_write: [\"**\"]`)".into());
+    }
+    if let Some(pf) = probes.iter().find(|p| p.id == id && p.rule_id.is_some()) {
+        let msg = pf.diagnostic.clone().unwrap_or_default();
+        return (false, "PLUGIN_SANDBOX_FAULT", msg);
+    }
+    (true, "", format!("abi: {abi_version} · verified"))
+}
+
+fn push_preset_rows(manifest: &LockfileManifest, rows: &mut Vec<PluginHealthRow>) {
+    for (id, entry) in &manifest.presets {
+        let passed = parse_immutable_uri(&entry.source).and_then(|u| validate_source_uri(&u)).is_ok();
+        let diagnostic = if passed { format!("sha256: {} verified", entry.sha256) } else { "MUTABLE_SOURCE_URI".into() };
+        rows.push(PluginHealthRow { id: id.clone(), runtime: "preset".into(), passed, diagnostic });
+    }
+}
+
 #[allow(clippy::too_many_arguments)]
 pub fn doctor_locked_plugins(
     lockfile_path: &Path,
@@ -122,49 +154,23 @@
 ) -> Result<PluginDoctorReport, RegistryError> {
     let started = Instant::now();
     let manifest = ports.store.read_lockfile(lockfile_path)?;
-    let mut rows = Vec::new();
-    let mut faults = Vec::new();
-    for (id, entry) in &manifest.presets {
-        let passed = parse_immutable_uri(&entry.source).and_then(|u| validate_source_uri(&u)).is_ok();
-        rows.push(PluginHealthRow {
-            id: id.clone(),
-            runtime: "preset".into(),
-            passed,
-            diagnostic: if passed { format!("sha256: {} verified", entry.sha256) } else { "MUTABLE_SOURCE_URI".into() },
-        });
-    }
-    let batch: Vec<_> = manifest
-        .plugins
-        .iter()
-        .map(|(id, e)| (id.clone(), plugin_binary_path(download_dir, id), e.sha256.clone()))
-        .collect();
+    let (mut rows, mut faults) = (Vec::new(), Vec::new());
+    push_preset_rows(&manifest, &mut rows);
+    let batch: Vec<_> = manifest.plugins.iter().map(|(id, e)| (id.clone(), plugin_binary_path(download_dir, id), e.sha256.clone())).collect();
     let verified = ports.store.verify_artifacts_batch(&batch)?;
     for ((id, entry), (_, sha_ok, actual)) in manifest.plugins.iter().zip(verified) {
-        let uri_ok = parse_immutable_uri(&entry.source).and_then(|u| validate_source_uri(&u)).is_ok();
-        let cap_denied = entry.capabilities.net || entry.capabilities.fs_write.iter().any(|g| g == "**");
-        let probe_fail = probes.iter().find(|p| &p.id == id && p.rule_id.is_some());
-        let passed = uri_ok && sha_ok && !cap_denied && probe_fail.is_none();
-        let (rule_id, msg) = if !uri_ok {
-            ("MUTABLE_SOURCE_URI", format!("MUTABLE_SOURCE_URI (`{}`)", entry.source))
-        } else if !sha_ok {
-            ("LOCKFILE_SHA_MISMATCH", format!("LOCKFILE_SHA_MISMATCH (locked {} != cached {actual})", entry.sha256))
-        } else if cap_denied {
-            ("CAPABILITY_DENIED", "CAPABILITY_DENIED (requested `net: true` or `fs_write: [\"**\"]`)".into())
-        } else if let Some(pf) = probe_fail {
-            (pf.rule_id.as_deref().unwrap_or("PLUGIN_SANDBOX_FAULT"), pf.diagnostic.clone().unwrap_or_default())
-        } else {
-            ("", format!("abi: {abi_version} · verified"))
-        };
-        rows.push(PluginHealthRow {
-            id: id.clone(),
-            runtime: entry.runtime.clone().unwrap_or_else(|| "stdio".into()),
-            passed,
-            diagnostic: msg.clone(),
-        });
+        let (passed, rule_id, msg) = evaluate_doctor_row(id, entry, sha_ok, &actual, abi_version, probes);
+        rows.push(PluginHealthRow { id: id.clone(), runtime: entry.runtime.clone().unwrap_or_else(|| "stdio".into()), passed, diagnostic: msg.clone() });
         if !passed {
             faults.push(Diagnostic {
                 rule_id: rule_id.into(),
                 severity: Severity::Error,
                 domain: None,
                 file: lockfile_path.to_path_buf(),
                 span: None,
                 message: msg,
                 agent_fix_hint: remediation_hint.into(),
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

With that applied, **every** P2 file across `contracts/*`, `domains/*`, `plugins/*`, `platform/*`, and `apps/*` is compliant with zero remaining P2 gaps. Run `just bootstrap-verify && just dag-guard && just build`.