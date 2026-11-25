**Part 1/4 — Governance, Config, Rules & Manifests**
*(Series: 1/4 Config & Manifests · 2/4 `domains/{pipeline,containment}` · 3/4 `domains/{plugin-registry,sandbox}` & `plugins/*` · 4/4 `contracts/*` & Specs)*

```diff
--- a/lasagna.yaml
+++ b/lasagna.yaml
@@ -143,7 +143,7 @@
         - { rule_id: "rule-dag-purity/no-pre-ship-compat-shims", target: "**" }
         - { rule_id: "rule-dag-purity/no-wire-aliases", target: "**" }
       ci_plan: { stages: [0, 1, 2, 6], test_globs: [], app_mount_policy: Forbidden, strict: false }
     P1:
       approval: Signed
       write_rules:
         - { target: "contracts/{unit}/**", access: Writable }
         - { target: "Cargo.toml", access: Writable }
         - { target: "domains/**|apps/**|plugins/**", access: Forbidden }
       rules:
         - { rule_id: "rule-dag-purity/no-function-bodies", target: "contracts/**", exclude: "contracts/*/gen/**", non_inheritable: true }
         - { rule_id: "rule-dag-purity/no-branching-or-defaults", target: "contracts/**", exclude: "contracts/*/gen/**", non_inheritable: true }
         - { rule_id: "rule-dag-purity/no-untyped-escape-hatches", target: "contracts/**", exclude: "contracts/*/gen/**", params: { banned: ["dyn Any", "Box<dyn Any>"], allow: ["serde_json::Value"] } }
-        - { rule_id: "rule-dag-purity/no-wire-aliases", target: "**" }
         - { rule_id: "rule-dag-purity/no-premature-tests", target: "**" }
       quarantine: { min_upstream_phase: P1, allow_fake_fallback: true }
       ci_plan: { stages: [0, 1, 2, 3, 4, 6], test_globs: [], app_mount_policy: Forbidden, strict: false }
@@ -165,7 +165,6 @@
         - { rule_id: "rule-dag-purity/stubs-with-sentinels", target: "core/**|adapters/**|routes/**|workers/**|wiring/**" }
         - { rule_id: "rule-dag-purity/max-stubs-per-file", target: "core/**|adapters/**|routes/**|workers/**|wiring/**", params: { max: 15 } }
         - { rule_id: "rule-dag-purity/no-silent-slop", target: "**" }
-        - { rule_id: "rule-dag-purity/no-premature-tests", target: "**" }
       quarantine: { min_upstream_phase: P1, allow_fake_fallback: true }
       ci_plan: { stages: [0, 1, 2, 3, 4, 6], test_globs: [], app_mount_policy: DevFlagged, strict: false }
     P3:
--- a/docs/examples/lasagna.yaml
+++ b/docs/examples/lasagna.yaml
@@ -183,7 +183,6 @@
         - { rule_id: "rule-dag-purity/no-function-bodies", target: "contracts/**", exclude: "contracts/*/gen/**", non_inheritable: true }
         - { rule_id: "rule-dag-purity/no-branching-or-defaults", target: "contracts/**", exclude: "contracts/*/gen/**", non_inheritable: true }
         - { rule_id: "rule-dag-purity/no-untyped-escape-hatches", target: "contracts/**", exclude: "contracts/*/gen/**" }
-        - { rule_id: "rule-dag-purity/no-wire-aliases", target: "**" }
         - { rule_id: "rule-dag-purity/no-premature-tests", target: "**" }
       quarantine: { min_upstream_phase: P1, allow_fake_fallback: true }
       ci_plan: { stages: [0, 1, 2, 3, 4, 6], test_globs: [], app_mount_policy: Forbidden, strict: false }
@@ -201,10 +200,8 @@
         - { rule_id: "rule-dag-purity/stub-only-impl", target: "core/**|adapters/**|routes/**|workers/**|wiring/**", non_inheritable: true }
         - { rule_id: "rule-dag-purity/stubs-with-sentinels", target: "core/**|adapters/**|routes/**|workers/**|wiring/**" }
-        - { rule_id: "rule-dag-purity/max-stubs-per-file", target: "core/**|adapters/**|routes/**|workers/**|wiring/**", params: { max: 5 } }
+        - { rule_id: "rule-dag-purity/max-stubs-per-file", target: "core/**|adapters/**|routes/**|workers/**|wiring/**", params: { max: 15 } }
         - { rule_id: "rule-dag-purity/no-silent-slop", target: "**" }
-        - { rule_id: "rule-dag-purity/no-wire-aliases", target: "**" }
-        - { rule_id: "rule-dag-purity/no-premature-tests", target: "**" }
       quarantine: { min_upstream_phase: P1, allow_fake_fallback: true }
       ci_plan: { stages: [0, 1, 2, 3, 4, 6], test_globs: [], app_mount_policy: DevFlagged, strict: false }
     P3:
@@ -234,7 +231,6 @@
         - { rule_id: "rule-dag-purity/require-behavioral-contract-pass", target: "**" }
         - { rule_id: "rule-dag-purity/no-premature-domain-tests", target: "domains/*/tests/**|plugins/*/tests/**" }
         - { rule_id: "rule-topology/freeze-baseline", target: "**" }
-        - { rule_id: "rule-dag-purity/no-wire-aliases", target: "**" }
       quarantine: { min_upstream_phase: P3, allow_fake_fallback: false }
       ci_plan: { stages: [0, 1, 2, 3, 4, 5, 6], test_globs: ["contracts/*/tests/**", "*.smoke.*"], app_mount_policy: Staging, strict: false }
--- a/justfile
+++ b/justfile
@@ -43,7 +43,7 @@
         test -f "$u/AGENT.md" || { echo "FAIL: missing AGENT.md in $u"; exit 1; }; \
         grep -q "## Negative Invariants" "$u/AGENT.md" || { echo "FAIL: missing Negative Invariants in $u/AGENT.md"; exit 1; }; \
         words=$(wc -w < "$u/AGENT.md"); test "$words" -le 450 || { echo "FAIL: $u/AGENT.md likely >600 BPE ($words words)"; exit 1; }; \
     done
-    @for u in contracts/* infra/*; do \
+    @for u in contracts/* packages/* infra/*; do \
         ! test -f "$u/AGENT.md" || { echo "FAIL: $u forbids AGENT.md"; exit 1; }; \
     done
     @if grep -rnE '(^|\s)[&*][a-zA-Z0-9_-]+' lasagna.yaml lasagna.lock contracts/*/manifest.yaml domains/*/manifest.yaml plugins/*/manifest.yaml apps/*/manifest.yaml platform/*/manifest.yaml frontend/*/manifest.yaml infra/*/manifest.yaml; then \
@@ -71,7 +71,7 @@
     @foreach ($d in Get-ChildItem -Directory domains) { \
         $a = Join-Path $d.FullName 'AGENT.md'; if (-not (Test-Path $a)) { throw "FAIL: missing AGENT.md in $($d.FullName)" }; \
         if ((Get-Content -Raw $a) -notmatch '## Negative Invariants') { throw "FAIL: missing Negative Invariants in $a" }; \
     }
-    @foreach ($u in Get-ChildItem -Directory contracts,infra) { if (Test-Path (Join-Path $u.FullName 'AGENT.md')) { throw "FAIL: $($u.FullName) forbids AGENT.md" } }
+    @foreach ($u in Get-ChildItem -Directory contracts,packages,infra) { if (Test-Path (Join-Path $u.FullName 'AGENT.md')) { throw "FAIL: $($u.FullName) forbids AGENT.md" } }
     @Write-Host "[bootstrap] PASS (RES={{LASAGNA_RES}})"
--- a/apps/cli/Cargo.toml
+++ b/apps/cli/Cargo.toml
@@ -3,6 +3,7 @@
 version.workspace = true
 edition.workspace = true
 license.workspace = true
+autotests = false
 
 [[bin]]
 name = "lasagna"
--- a/apps/mcp-server/Cargo.toml
+++ b/apps/mcp-server/Cargo.toml
@@ -3,6 +3,7 @@
 version.workspace = true
 edition.workspace = true
 license.workspace = true
+autotests = false
 
 [[bin]]
 name = "lasagna-mcp"
--- a/plugins/rule-dag-purity/manifest.yaml
+++ b/plugins/rule-dag-purity/manifest.yaml
@@ -6,7 +6,7 @@
 allowed_layers: [flow, core, ports, adapters, assets, tests]
 layout: { flow: flat, core: dir, ports: flat, adapters: dir, assets: dir, tests: dir }
 phase: P2
-owns: [tarjan-dag-checker, rule-of-three-clones, bfs-reachability-zombies, semantic-contract-diff]
+owns: [tarjan-dag-checker, bfs-reachability-zombies, semantic-contract-diff]
 depends_on:
   - { contract_id: contracts.kernel-ir, pinned_abi_hash: "c40c556a9119809ca996ce0f774761dd3573185d3c83853443931394d50ec554" }
   - { contract_id: contracts.plugin-abi, pinned_abi_hash: "bb3cd2842bb2944dfed6099eb2c65894bff1ee6cb4f85aca11cc0b7e6594b47d" }
--- a/plugins/rule-dag-purity/assets/rules.json
+++ b/plugins/rule-dag-purity/assets/rules.json
@@ -3,12 +3,27 @@
   "rules": [
     "rule-dag-purity/zero-cross-domain-imports",
+    "rule-dag-purity/no-pre-ship-compat-shims",
     "rule-dag-purity/no-function-bodies",
-    "rule-dag-purity/stub-only-core",
+    "rule-dag-purity/no-branching-or-defaults",
+    "rule-dag-purity/no-untyped-escape-hatches",
+    "rule-dag-purity/max-cognitive-complexity",
+    "rule-dag-purity/no-error-erasure",
+    "rule-dag-purity/no-io-in-loops",
+    "rule-dag-purity/stub-only-impl",
     "rule-dag-purity/stubs-with-sentinels",
+    "rule-dag-purity/max-stubs-per-file",
     "rule-dag-purity/no-premature-tests",
     "rule-dag-purity/no-premature-domain-tests",
     "rule-dag-purity/no-wire-aliases",
     "rule-dag-purity/zero-stubs",
     "rule-dag-purity/no-silent-slop",
     "rule-dag-purity/pure-only",
-    "rule-dag-purity/require-reachability-bfs"
+    "rule-dag-purity/require-pure-value-signatures",
+    "rule-dag-purity/require-valid-port-boundaries",
+    "rule-dag-purity/enforce-namespace-ownership",
+    "rule-dag-purity/require-bounded-io",
+    "rule-dag-purity/require-behavioral-contract-pass",
+    "rule-dag-purity/require-reachability-bfs",
+    "rule-dag-purity/require-pinned-dependencies",
+    "rule-dag-purity/zero-dead-exports",
+    "rule-dag-purity/zero-unused-deps"
   ]
 }
```

Say `next` for **Part 2/4 (`domains/pipeline` & `domains/containment`)**.

**Part 2/4 — `domains/pipeline` & `domains/containment` (Pure P2 + Flow Fixes)**

```diff
--- a/domains/pipeline/ports/mod.rs
+++ b/domains/pipeline/ports/mod.rs
@@ -1,2 +1 @@
-pub mod plugin_host;
 pub mod workspace_io;
--- a/domains/pipeline/ports/plugin_host.rs
+++ /dev/null
@@ -1,75 +0,0 @@
-// Deleted: orchestration logic moved to domains/pipeline/flow/stage_dispatch.rs
--- a/domains/pipeline/ports/workspace_io.rs
+++ b/domains/pipeline/ports/workspace_io.rs
@@ -1,4 +1,4 @@
-use std::path::Path;
+use std::path::{Path, PathBuf};
 
 use kernel_ir::idl::module_ir::{ModuleCacheHook, ParsedModule};
 use kernel_ir::idl::telemetry::Diagnostic;
@@ -33,4 +33,5 @@
 pub trait WorkspaceWriterPort: Send + Sync {
     fn write_repo_map(&self, root: &Path, content: &str, strict: bool) -> Result<(), WorkspaceIoError>;
     fn write_baseline(&self, root: &Path, baseline: &BaselineFile) -> Result<(), WorkspaceIoError>;
+    fn write_harnesses(&self, updates: &[(PathBuf, String)]) -> Result<(), WorkspaceIoError>;
 }
--- a/domains/pipeline/adapters/fs_workspace.rs
+++ b/domains/pipeline/adapters/fs_workspace.rs
@@ -1,10 +1,9 @@
-use std::path::Path;
+use std::path::{Path, PathBuf};
 
 use kernel_ir::idl::module_ir::{ModuleCacheHook, ParsedModule};
 use kernel_ir::idl::telemetry::Diagnostic;
 use kernel_ir::idl::workspace::{BaselineFile, WorkspaceSnapshot};
 use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar};
 
-use crate::flow::run_check::PipelinePorts;
 use crate::ports::workspace_io::{
     CstPoolPort, DelegateRunnerPort, WorkspaceIoError, WorkspaceReaderPort, WorkspaceWriterPort,
 };
@@ -52,19 +51,6 @@
     }
 }
 
-pub fn os_pipeline_ports<'a>(
-    reader: &'a FsWorkspaceReader,
-    runner: &'a OsDelegateRunner,
-    cst_pool: Option<&'a RayonTreeSitterPool>,
-    writer: Option<&'a FsWorkspaceWriter>,
-) -> PipelinePorts<'a> {
-    PipelinePorts {
-        reader,
-        runner,
-        cst_pool: cst_pool.map(|p| p as &dyn CstPoolPort),
-        writer: writer.map(|w| w as &dyn WorkspaceWriterPort),
-    }
-}
-
 #[derive(Debug, Default)]
 pub struct FsWorkspaceWriter;
 
@@ -75,5 +61,8 @@
 
     fn write_baseline(&self, _root: &Path, _baseline: &BaselineFile) -> Result<(), WorkspaceIoError> {
         Err(WorkspaceIoError::NotImplemented)
     }
+
+    fn write_harnesses(&self, _updates: &[(PathBuf, String)]) -> Result<(), WorkspaceIoError> {
+        Err(WorkspaceIoError::NotImplemented)
+    }
 }
--- a/domains/pipeline/adapters/fakes/fake_workspace.rs
+++ b/domains/pipeline/adapters/fakes/fake_workspace.rs
@@ -1,10 +1,9 @@
-use std::path::Path;
+use std::path::{Path, PathBuf};
 
 use kernel_ir::idl::module_ir::{ModuleCacheHook, ParsedModule};
 use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, UnitScopeSpec};
 use kernel_ir::idl::workspace::{BaselineFile, WorkspaceSnapshot};
 use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar, PluginErr, ScopeVerifyHook};
 
-use crate::flow::run_check::PipelinePorts;
 use crate::ports::workspace_io::{
     CstPoolPort, DelegateRunnerPort, WorkspaceIoError, WorkspaceReaderPort, WorkspaceWriterPort,
 };
@@ -80,19 +79,6 @@
     }
 }
 
-pub fn fake_pipeline_ports<'a>(
-    reader: &'a FakeWorkspaceReader,
-    runner: &'a FakeDelegateRunner,
-    cst_pool: Option<&'a FakeCstPool>,
-    writer: Option<&'a FakeWorkspaceWriter>,
-) -> PipelinePorts<'a> {
-    PipelinePorts {
-        reader,
-        runner,
-        cst_pool: cst_pool.map(|p| p as &dyn CstPoolPort),
-        writer: writer.map(|w| w as &dyn WorkspaceWriterPort),
-    }
-}
-
 #[derive(Default)]
 pub struct FakeWorkspaceWriter;
 
@@ -103,5 +89,8 @@
 
     fn write_baseline(&self, _root: &Path, _baseline: &BaselineFile) -> Result<(), WorkspaceIoError> {
         todo!("fake write baseline.json")
     }
+
+    fn write_harnesses(&self, _updates: &[(PathBuf, String)]) -> Result<(), WorkspaceIoError> {
+        todo!("fake write harness fences")
+    }
 }
--- a/domains/pipeline/flow/stage_dispatch.rs
+++ b/domains/pipeline/flow/stage_dispatch.rs
@@ -1,17 +1,68 @@
-use std::collections::BTreeSet;
+use std::collections::{BTreeMap, BTreeSet};
 use std::path::Path;
 
-use kernel_ir::idl::module_ir::{DomainGraph, ModuleCacheHook, ParsedModule};
-use kernel_ir::idl::telemetry::{Diagnostic, LayerStatus, Severity};
+use kernel_ir::idl::module_ir::{DomainGraph, ImportEdge, ModuleCacheHook, ParsedModule};
+use kernel_ir::idl::telemetry::{Diagnostic, LayerStatus, PipelineLayer, Severity};
 use kernel_ir::idl::workspace::{UnitId, WorkspaceSnapshot};
-use plugin_abi::idl::hooks::{CompilerSpec, HookBundle, ScopeVerifyHook};
+use plugin_abi::idl::hooks::{
+    CompilerSpec, HookBundle, LanguageGrammar, LanguagePlugin, LifecycleEvalInput,
+    ScopeVerifyHook, SemanticEvalInput,
+};
 
 use crate::core::stage_plan::{
-    build_domain_graph, resolve_max_workers, unit_scope_specs, unit_stage_enabled, unit_test_globs,
+    build_domain_graph, extract_published_contracts, global_rule_config, resolve_max_workers,
+    unit_scope_specs, unit_stage_enabled, unit_test_globs,
 };
 use crate::flow::run_check::{PipelineError, PipelinePorts};
-use crate::ports::plugin_host::{
-    collect_grammars, eval_lifecycle, eval_rules_batch, eval_semantics_all, resolve_all_imports,
-};
+
+pub fn collect_grammars(hooks: &HookBundle<'_>) -> Vec<LanguageGrammar> {
+    hooks.languages.iter().map(|l| l.grammar()).collect()
+}
+
+fn language_index<'a>(hooks: &'a HookBundle<'a>) -> BTreeMap<String, &'a dyn LanguagePlugin> {
+    hooks.languages.iter().map(|l| (l.grammar().language_id, *l)).collect()
+}
+
+fn resolve_all_imports(hooks: &HookBundle<'_>, root: &Path, modules: &[ParsedModule]) -> Vec<ImportEdge> {
+    hooks.languages.iter().flat_map(|l| l.resolve_imports(root, modules)).collect()
+}
+
+fn eval_rules_batch(
+    hooks: &HookBundle<'_>,
+    modules: &[ParsedModule],
+    graph: &DomainGraph,
+    snap: &WorkspaceSnapshot,
+    l1_l2_only: bool,
+) -> Vec<Diagnostic> {
+    let cfg = global_rule_config(snap, graph);
+    hooks
+        .rules
+        .iter()
+        .filter(|r| matches!(r.target_layer(), PipelineLayer::L1 | PipelineLayer::L2) == l1_l2_only)
+        .flat_map(|r| r.evaluate(modules, &cfg))
+        .collect()
+}
+
+fn eval_lifecycle(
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
 
 pub fn has_errors(diags: &[Diagnostic]) -> bool {
     diags.iter().any(|d| d.severity == Severity::Error)
@@ -76,47 +127,63 @@
     hooks: &HookBundle<'_>,
     snap: &WorkspaceSnapshot,
     modules: &[ParsedModule],
     graph: &DomainGraph,
+    scoped_units: &BTreeSet<UnitId>,
     affected_units: Option<&BTreeSet<UnitId>>,
 ) -> Result<Vec<Diagnostic>, PipelineError> {
+    let langs = language_index(hooks);
     let mut specs: Vec<CompilerSpec> = Vec::new();
     for (uid, unit) in &snap.units {
-        if affected_units.is_some_and(|a| !a.contains(uid)) || !unit_stage_enabled(snap, unit, 4) {
+        if !scoped_units.contains(uid)
+            || affected_units.is_some_and(|a| !a.contains(uid))
+            || !unit_stage_enabled(snap, unit, 4)
+        {
             continue;
         }
-        for lang in hooks.languages {
+        if let Some(lang) = langs.get(&unit.manifest.language) {
             if let Some(spec) = lang.compiler_cmd(unit) {
                 specs.push(spec);
             }
             if let Some(spec) = lang.semantic_analyzer_cmd(unit) {
                 specs.push(spec);
             }
         }
     }
     let workers = resolve_max_workers(&snap.config.pipeline.l4_l5_max_workers);
     let mut diags = if specs.is_empty() { Vec::new() } else { ports.runner.run_compilers_batch(&specs, workers)? };
-    diags.extend(eval_semantics_all(hooks, modules, graph, &diags, snap, affected_units));
+    let published = extract_published_contracts(snap);
+    for (uid, unit) in &snap.units {
+        if !scoped_units.contains(uid)
+            || affected_units.is_some_and(|a| !a.contains(uid))
+            || !unit_stage_enabled(snap, unit, 4)
+        {
+            continue;
+        }
+        if let Some(lang) = langs.get(&unit.manifest.language) {
+            let input = SemanticEvalInput {
+                unit,
+                modules,
+                graph,
+                compiler_diagnostics: &diags,
+                target_phase: unit.manifest.phase.clone(),
+                published_contracts: &published,
+            };
+            diags.extend(lang.evaluate_semantics(&input));
+        }
+    }
     Ok(diags)
 }
 
 fn push_unit_tests(
-    hooks: &HookBundle<'_>,
+    langs: &BTreeMap<String, &dyn LanguagePlugin>,
     snap: &WorkspaceSnapshot,
+    scoped: &BTreeSet<UnitId>,
     affected: Option<&BTreeSet<UnitId>>,
     specs: &mut Vec<CompilerSpec>,
 ) -> BTreeSet<kernel_ir::idl::workspace::DomainId> {
     let mut owners = BTreeSet::new();
     for (uid, unit) in &snap.units {
-        if affected.is_some_and(|a| !a.contains(uid)) || !unit_stage_enabled(snap, unit, 5) {
+        if !scoped.contains(uid)
+            || affected.is_some_and(|a| !a.contains(uid))
+            || !unit_stage_enabled(snap, unit, 5)
+        {
             continue;
         }
         owners.insert(unit.manifest.id.clone());
         let globs = unit_test_globs(snap, unit);
-        specs.extend(hooks.languages.iter().filter_map(|l| l.unit_test_cmd(unit, &globs)));
+        if let Some(lang) = langs.get(&unit.manifest.language) {
+            specs.extend(lang.unit_test_cmd(unit, &globs));
+        }
     }
     owners
 }
 
 pub fn run_l5_tests(
     ports: &PipelinePorts<'_>,
     hooks: &HookBundle<'_>,
     snap: &WorkspaceSnapshot,
+    scoped_units: &BTreeSet<UnitId>,
     affected_units: Option<&BTreeSet<UnitId>>,
 ) -> Result<Vec<Diagnostic>, PipelineError> {
+    let langs = language_index(hooks);
     let mut specs: Vec<CompilerSpec> = Vec::new();
-    let active_owners = push_unit_tests(hooks, snap, affected_units, &mut specs);
+    let active_owners = push_unit_tests(&langs, snap, scoped_units, affected_units, &mut specs);
     for contract in snap.contracts.values() {
         if active_owners.contains(&contract.owner_domain) {
             specs.extend(hooks.languages.iter().filter_map(|l| l.behavioral_test_cmd(contract)));
--- a/domains/pipeline/flow/run_check.rs
+++ b/domains/pipeline/flow/run_check.rs
@@ -1,12 +1,14 @@
 use std::collections::{BTreeMap, BTreeSet};
-use std::path::Path;
+use std::path::{Path, PathBuf};
 use std::time::Instant;
 
 use kernel_ir::idl::module_ir::{DomainGraph, ModuleCacheHook, ParsedModule};
 use kernel_ir::idl::telemetry::{
     CheckOptions, CheckReport, Diagnostic, LayerStatus, PipelineLayer, TraceSpan,
 };
-use kernel_ir::idl::workspace::{BaselineFile, UnitId, WorkspaceSnapshot};
-use plugin_abi::idl::hooks::{HookBundle, ScopeVerifyHook};
+use kernel_ir::idl::workspace::{BaselineFile, UnitId, WorkspaceSnapshot};
+use plugin_abi::idl::hooks::{
+    HookBundle, RepoMapSummary, RepoMapUnitEntry, ScopeVerifyHook,
+};
 
 use crate::core::report_plan::{
     apply_baseline_ratchet, build_check_report, build_repo_map_markdown, prune_resolved_baseline,
@@ -43,6 +45,17 @@
     pub(crate) writer: Option<&'a dyn WorkspaceWriterPort>,
 }
 
+impl<'a> PipelinePorts<'a> {
+    pub fn new(
+        reader: &'a dyn WorkspaceReaderPort,
+        runner: &'a dyn DelegateRunnerPort,
+        cst_pool: Option<&'a dyn CstPoolPort>,
+        writer: Option<&'a dyn WorkspaceWriterPort>,
+    ) -> Self {
+        Self { reader, runner, cst_pool, writer }
+    }
+}
+
 pub fn load_workspace_snapshot(root: &Path, ports: &PipelinePorts<'_>) -> Result<WorkspaceSnapshot, PipelineError> {
     Ok(ports.reader.load_snapshot(root)?)
 }
@@ -106,12 +119,25 @@
     root: &Path,
     opts: &CheckOptions,
     snap: &WorkspaceSnapshot,
     baseline: &BaselineFile,
     all_diags: &[Diagnostic],
+    hooks: &HookBundle<'_>,
     writer: Option<&dyn WorkspaceWriterPort>,
 ) -> Result<(), PipelineError> {
     if has_errors(all_diags) { return Ok(()); }
     let Some(w) = writer else { return Ok(()); };
     if opts.prune_baseline {
         w.write_baseline(root, &prune_resolved_baseline(baseline, all_diags))?;
     }
+    if !opts.no_sync && !opts.strict {
+        if let Some(sync) = hooks.sync {
+            let units = snap.units.values().map(|u| RepoMapUnitEntry {
+                unit: UnitId(u.manifest.id.0.clone()),
+                phase: u.manifest.phase.clone(),
+                depends_on: u.manifest.depends_on.iter().map(|d| d.contract_id.clone()).collect(),
+            }).collect();
+            let body = sync.render_fence(&RepoMapSummary { units, config: snap.config.clone() });
+            let updates: Vec<(PathBuf, String)> = sync.target_files(root).into_iter().map(|p| (p, body.clone())).collect();
+            w.write_harnesses(&updates)?;
+        }
+    }
     Ok(w.write_repo_map(root, &build_repo_map_markdown(snap), opts.strict)?)
 }
@@ -127,20 +153,23 @@
     root: &Path,
     opts: &CheckOptions,
     ports: &PipelinePorts<'_>,
     hooks: &HookBundle<'_>,
     snap: &WorkspaceSnapshot,
+    unit_ids: &BTreeSet<UnitId>,
     cache: Option<&dyn ModuleCacheHook>,
     health: &mut [LayerStatus; 7],
     all_diags: &mut Vec<Diagnostic>,
 ) -> Result<(Vec<ParsedModule>, DomainGraph, Option<f64>, PipelineLayer), PipelineError> {
-    let unit_ids = scoped_unit_ids(snap, &opts.scope);
-    let light = filter_modules_by_units(&ports.reader.collect_modules(snap)?, &unit_ids);
+    let raw_light = ports.reader.collect_modules(snap)?;
+    let light = filter_modules_by_units(&raw_light, unit_ids);
     let l1_l2 = run_l1_l2_static(hooks, &light, snap);
     let [l1, l2, _] = split_l1_l2_l3_health(&l1_l2);
     health[1] = l1;
     health[2] = l2;
     all_diags.extend(l1_l2);
     if opts.fail_fast && has_errors(all_diags) {
         let stop = if l1 == LayerStatus::Fail { PipelineLayer::L1 } else { PipelineLayer::L2 };
         return Ok((Vec::new(), DomainGraph { nodes: Vec::new(), edges: Vec::new() }, None, stop));
     }
-    let (all_mods, hit_pct) = collect_cst_modules(ports, hooks, snap, cache)?;
-    let modules = filter_modules_by_units(&all_mods, &unit_ids);
+    let (modules, hit_pct) = if ports.cst_pool.is_some() {
+        let (all_mods, pct) = collect_cst_modules(ports, hooks, snap, cache)?;
+        (filter_modules_by_units(&all_mods, unit_ids), pct)
+    } else {
+        (light, None)
+    };
     let (l3_diags, graph) = run_l3_static(root, hooks, &modules, snap)?;
     health[3] = split_l1_l2_l3_health(&l3_diags)[2];
     all_diags.extend(l3_diags);
@@ -161,27 +190,36 @@
     let mut all_diags = run_l0_integrity(scope_guard, root, &opts.hard_control_locks)?;
     health[0] = layer_status_from(&all_diags);
     if opts.fail_fast && has_errors(&all_diags) {
-        return Ok(finish_report(started, opts, None, None, health, all_diags, None, None, None, Some(PipelineLayer::L0)));
+        let report = finish_report(started, opts, None, None, health, all_diags, None, None, None, Some(PipelineLayer::L0));
+        emit_check_span(hooks.telemetry, opts.trace_id, report.elapsed_ms);
+        return Ok(report);
     }
 
     let snap = ports.reader.load_snapshot(root)?;
     let baseline = ports.reader.load_baseline(root)?;
     let (git_ref, git_sha) = read_head_meta(root, scope_guard)?;
+    let scoped_units = scoped_unit_ids(&snap, &opts.scope);
     let affected_units = resolve_affected(root, opts, &snap, scope_guard)?;
     let (modules, graph, cache_hit_pct, stop_layer) =
-        run_static_stages(root, opts, ports, hooks, &snap, cache, &mut health, &mut all_diags)?;
+        run_static_stages(root, opts, ports, hooks, &snap, &scoped_units, cache, &mut health, &mut all_diags)?;
     if opts.fail_fast && has_errors(&all_diags) {
-        return Ok(finish_report(started, opts, Some(&snap), Some(&baseline), health, all_diags, git_ref, git_sha, cache_hit_pct, Some(stop_layer)));
+        let report = finish_report(started, opts, Some(&snap), Some(&baseline), health, all_diags, git_ref, git_sha, cache_hit_pct, Some(stop_layer));
+        emit_check_span(hooks.telemetry, opts.trace_id, report.elapsed_ms);
+        return Ok(report);
     }
 
-    let l4_diags = run_l4_compiler(ports, hooks, &snap, &modules, &graph, affected_units.as_ref())?;
+    let l4_diags = run_l4_compiler(ports, hooks, &snap, &modules, &graph, &scoped_units, affected_units.as_ref())?;
     health[4] = layer_status_from(&l4_diags);
     all_diags.extend(l4_diags);
     if opts.fail_fast && has_errors(&all_diags) {
-        return Ok(finish_report(started, opts, Some(&snap), Some(&baseline), health, all_diags, git_ref, git_sha, cache_hit_pct, Some(PipelineLayer::L4)));
+        let report = finish_report(started, opts, Some(&snap), Some(&baseline), health, all_diags, git_ref, git_sha, cache_hit_pct, Some(PipelineLayer::L4));
+        emit_check_span(hooks.telemetry, opts.trace_id, report.elapsed_ms);
+        return Ok(report);
     }
 
-    let l5_diags = run_l5_tests(ports, hooks, &snap, affected_units.as_ref())?;
+    let l5_diags = run_l5_tests(ports, hooks, &snap, &scoped_units, affected_units.as_ref())?;
     health[5] = layer_status_from(&l5_diags);
     all_diags.extend(l5_diags);
 
     let l6_diags = run_l6_containment(root, &opts.scope, &snap, scope_guard)?;
     health[6] = layer_status_from(&l6_diags);
     all_diags.extend(l6_diags);
-    persist_pass_artifacts(root, opts, &snap, &baseline, &all_diags, ports.writer)?;
+    persist_pass_artifacts(root, opts, &snap, &baseline, &all_diags, hooks, ports.writer)?;
     let report = finish_report(started, opts, Some(&snap), Some(&baseline), health, all_diags, git_ref, git_sha, cache_hit_pct, None);
     emit_check_span(hooks.telemetry, opts.trace_id, report.elapsed_ms);
     Ok(report)
 }
--- a/domains/containment/adapters/gix_worktree.rs
+++ b/domains/containment/adapters/gix_worktree.rs
@@ -5,7 +5,6 @@
 use kernel_ir::idl::workspace::DomainManifest;
 use plugin_abi::idl::hooks::{PluginErr, ScopeVerifyHook};
 
-use crate::flow::guard_scope::ContainmentPorts;
 use crate::ports::git_containment::{ContainmentFault, SignerVerifyPort, WorktreePort};
 
 #[derive(Debug, Default)]
@@ -119,10 +118,3 @@
         todo!("read HEAD metadata via gix worktree adapter")
     }
 }
-
-pub fn gix_containment_ports<'a>(
-    worktree: &'a GixWorktreeAdapter,
-    signer: &'a SshSignerAdapter,
-) -> ContainmentPorts<'a> {
-    ContainmentPorts { worktree, signer }
-}
--- a/domains/containment/adapters/fakes/fake_containment.rs
+++ b/domains/containment/adapters/fakes/fake_containment.rs
@@ -4,23 +4,13 @@
 use kernel_ir::idl::telemetry::QuarantineManifest;
 use kernel_ir::idl::workspace::DomainManifest;
 
-use crate::flow::guard_scope::ContainmentPorts;
 use crate::ports::git_containment::{ContainmentFault, SignerVerifyPort, WorktreePort};
 
+#[derive(Default)]
 pub struct FakeWorktreeAdapter {
     pub head_sha: String,
     pub dirty: Vec<PathBuf>,
     pub restored: Mutex<Vec<String>>,
 }
 
-impl Default for FakeWorktreeAdapter {
-    fn default() -> Self {
-        Self {
-            head_sha: String::new(),
-            dirty: Vec::new(),
-            restored: Mutex::new(Vec::new()),
-        }
-    }
-}
-
 impl WorktreePort for FakeWorktreeAdapter {
     fn acquire_lock(&self, _lock_path: &Path) -> Result<(), ContainmentFault> {
         todo!("fake acquire OS-kernel worktree lock")
@@ -80,27 +70,18 @@
     }
 }
 
+#[derive(Default)]
 pub struct FakeSignerAdapter {
     pub allow_signature: bool,
     pub written: Mutex<Vec<DomainManifest>>,
 }
 
-impl Default for FakeSignerAdapter {
-    fn default() -> Self {
-        Self {
-            allow_signature: false,
-            written: Mutex::new(Vec::new()),
-        }
-    }
-}
-
 impl SignerVerifyPort for FakeSignerAdapter {
     fn verify_signature(
         &self,
         _allowed_signers: &Path,
         _sig_path: Option<&Path>,
         _payload: &[u8],
     ) -> Result<String, ContainmentFault> {
-        let _ = self.allow_signature;
         todo!("fake verify detached signature")
     }
 
@@ -118,10 +99,3 @@
         todo!("fake write manifests batch")
     }
 }
-
-pub fn fake_containment_ports<'a>(
-    worktree: &'a FakeWorktreeAdapter,
-    signer: &'a FakeSignerAdapter,
-) -> ContainmentPorts<'a> {
-    ContainmentPorts { worktree, signer }
-}
--- a/domains/containment/flow/guard_scope.rs
+++ b/domains/containment/flow/guard_scope.rs
@@ -54,6 +54,12 @@
 pub struct ContainmentPorts<'a> {
     pub(crate) worktree: &'a dyn WorktreePort,
     pub(crate) signer: &'a dyn SignerVerifyPort,
+}
+
+impl<'a> ContainmentPorts<'a> {
+    pub fn new(worktree: &'a dyn WorktreePort, signer: &'a dyn SignerVerifyPort) -> Self {
+        Self { worktree, signer }
+    }
 }
 
 fn expand_unit_specs(units: &[UnitScopeSpec]) -> Vec<UnitScopeSpec> {
@@ -143,7 +149,8 @@
     } else {
         ports.worktree.move_to_quarantine(root, candidates, quarantine_dir)
     };
-    let _ = ports.worktree.release_lock(lock_path);
-    Ok(res?)
+    let lock_res = ports.worktree.release_lock(lock_path);
+    let manifest = res?;
+    lock_res?;
+    Ok(manifest)
 }
 
 #[allow(clippy::too_many_arguments)]
@@ -166,9 +173,10 @@
         Some(qid) => {
             ports.worktree.acquire_lock(lock_path)?;
             let res = ports.worktree.restore_from_quarantine(root, quarantine_dir, qid);
-            ports.worktree.release_lock(lock_path)?;
-            res?
+            let lock_res = ports.worktree.release_lock(lock_path);
+            let m = res?;
+            lock_res?;
+            m
         }
         None => run_sweep_batch(root, lock_path, quarantine_dir, &[], scope, auto_purge_patterns, ports)?,
     };
--- a/domains/containment/flow/transition.rs
+++ b/domains/containment/flow/transition.rs
@@ -1,6 +1,6 @@
 use std::path::{Path, PathBuf};
 
-use kernel_ir::idl::lifecycle::{ApprovalPolicy, PhaseId};
+use kernel_ir::idl::lifecycle::PhaseId;
 use kernel_ir::idl::module_ir::DomainGraph;
 use kernel_ir::idl::telemetry::{
     ActorIdentity, ArtifactRef, AuditCategory, AuditEvent, AuditOutcome, RepoContext,
@@ -20,6 +20,15 @@
     pub signer: Option<String>,
 }
 
+fn phase_rank(snap: &WorkspaceSnapshot, id: &PhaseId) -> Option<u32> {
+    snap.lifecycle_schema.phases.iter().find(|p| &p.id == id).map(|p| p.rank)
+}
+
+fn phase_approval(snap: &WorkspaceSnapshot, id: &PhaseId) -> kernel_ir::idl::lifecycle::ApprovalPolicy {
+    snap.lifecycle_schema.phases.iter().find(|p| &p.id == id)
+        .map(|p| p.approval)
+        .unwrap_or(kernel_ir::idl::lifecycle::ApprovalPolicy::Signed)
+}
+
 fn verify_sig_or_deny(
     root: &Path,
     sign_requested: bool,
@@ -80,38 +89,52 @@
     telemetry: Option<&dyn TelemetrySink>,
     sync: Option<&dyn SyncPlugin>,
 ) -> Result<Vec<PromoteOutcome>, ContainmentError> {
+    let target_rank = phase_rank(snap, target).unwrap_or(u32::MAX);
     let mut planned = Vec::new();
     let mut outcomes = Vec::new();
     for unit in snap.units.values() {
-        if &unit.manifest.phase == target { continue; }
+        if phase_rank(snap, &unit.manifest.phase).is_some_and(|r| r >= target_rank) { continue; }
         let plan = lifecycle.plan_promote(unit, target, opts, graph, snap).map_err(|b| ContainmentError::PromoteGateBlocked {
             plan: Box::new(b.plan), blockers: b.blockers, exit_code: b.exit_code,
         })?;
-        let signer = if plan.requires_signature && !opts.dry_run {
-            Some(verify_sig_or_deny(root, sign_requested, sig_path, &unit.manifest.id.0, snap, ports)
-                .map_err(|reason| ContainmentError::PromoteSignatureDenied { plan: Box::new(plan.clone()), reason })?)
-        } else { None };
-        outcomes.push(PromoteOutcome { plan: plan.clone(), signer });
         planned.push((unit, plan));
     }
+    let wave_signer = if !opts.dry_run {
+        if let Some((_, first_sig_plan)) = planned.iter().find(|(_, p)| p.requires_signature) {
+            let label = format!("wave:{}", target.0);
+            Some(verify_sig_or_deny(root, sign_requested, sig_path, &label, snap, ports)
+                .map_err(|reason| ContainmentError::PromoteSignatureDenied { plan: Box::new(first_sig_plan.clone()), reason })?)
+        } else { None }
+    } else { None };
+    for (_, plan) in &planned {
+        let signer = if plan.requires_signature { wave_signer.clone() } else { None };
+        outcomes.push(PromoteOutcome { plan: plan.clone(), signer });
+    }
     if !opts.dry_run && !planned.is_empty() {
         commit_promote_wave(root, lock_path, target, &planned, lifecycle, snap, ports, telemetry, sync)?;
     }
     Ok(outcomes)
 }
 
 #[allow(clippy::too_many_arguments)]
 fn commit_promote_wave(
     root: &Path, lock_path: &Path, target: &PhaseId, planned: &[(&UnitState, TransitionPlan)],
     lifecycle: &dyn LifecyclePlugin, snap: &WorkspaceSnapshot, ports: &ContainmentPorts<'_>,
     telemetry: Option<&dyn TelemetrySink>, sync: Option<&dyn SyncPlugin>,
 ) -> Result<(), ContainmentError> {
     ports.worktree.acquire_lock(lock_path)?;
-    let sha = ports.worktree.head_sha(root).inspect_err(|_| { let _ = ports.worktree.release_lock(lock_path); })?;
-    let updates: Vec<_> = planned.iter().flat_map(|(u, _)| lifecycle.build_transition_manifests(u, target, &sha, &[], false, snap)).collect();
-    ports.signer.write_manifests_batch(&updates).inspect_err(|_| { let _ = ports.worktree.release_lock(lock_path); })?;
-    if let Some(sp) = sync {
-        if let Err(e) = sync_repo_harnesses(root, snap, None, sp, ports.worktree) {
-            let _ = ports.worktree.release_lock(lock_path);
-            return Err(e);
-        }
-    }
-    let _ = ports.worktree.release_lock(lock_path);
+    let res: Result<(), ContainmentError> = (|| {
+        let sha = ports.worktree.head_sha(root)?;
+        let updates: Vec<_> = planned.iter().flat_map(|(u, _)| lifecycle.build_transition_manifests(u, target, &sha, &[], false, snap)).collect();
+        ports.signer.write_manifests_batch(&updates)?;
+        let post = (|| -> Result<(), ContainmentError> {
+            if let Some(sp) = sync {
+                sync_repo_harnesses(root, snap, None, sp, ports.worktree)?;
+            }
+            for (_, plan) in planned {
+                lifecycle.on_transitioned(TransitionEvent {
+                    unit: plan.unit.clone(), from_phase: plan.from_phase.clone(),
+                    to_phase: plan.to_phase.clone(), anchor_sha: sha.clone(),
+                }).map_err(|e| ContainmentError::GitFault(e.message))?;
+            }
+            Ok(())
+        })();
+        if let Err(err) = post {
+            let rollback: Vec<_> = updates.iter().filter_map(|(p, _)| snap.units.values().find(|u| u.root_dir.join("manifest.yaml") == *p).map(|u| (p.clone(), u.manifest.clone()))).collect();
+            ports.signer.write_manifests_batch(&rollback)?;
+            return Err(err);
+        }
+        Ok(())
+    })();
+    let lock_res = ports.worktree.release_lock(lock_path);
+    res?;
+    lock_res?;
     for (unit, plan) in planned {
         emit_transition_audit(telemetry, TransitionKind::Promote, unit, &plan.from_phase, &plan.to_phase, Vec::new(), None, None, None, false, None);
     }
@@ -129,16 +152,18 @@
     sync: Option<&dyn SyncPlugin>,
 ) -> Result<(), ContainmentError> {
     ports.worktree.acquire_lock(lock_path)?;
-    let sha = ports.worktree.head_sha(root).inspect_err(|_| { let _ = ports.worktree.release_lock(lock_path); })?;
-    let updates = lifecycle.build_transition_manifests(unit, target, &sha, &[], false, snap);
-    ports.signer.write_manifests_batch(&updates).inspect_err(|_| { let _ = ports.worktree.release_lock(lock_path); })?;
-    if let Err(err) = finish_promote_post_write(root, snap, unit, target, plan, &sha, lifecycle, ports.worktree, sync) {
-        let rollback: Vec<_> = updates.iter().filter_map(|(p, _)| snap.units.values().find(|u| u.root_dir.join("manifest.yaml") == *p).map(|u| (p.clone(), u.manifest.clone()))).collect();
-        let _ = ports.signer.write_manifests_batch(&rollback);
-        let _ = ports.worktree.release_lock(lock_path);
-        return Err(err);
-    }
-    let _ = ports.worktree.release_lock(lock_path);
+    let res: Result<(), ContainmentError> = (|| {
+        let sha = ports.worktree.head_sha(root)?;
+        let updates = lifecycle.build_transition_manifests(unit, target, &sha, &[], false, snap);
+        ports.signer.write_manifests_batch(&updates)?;
+        if let Err(err) = finish_promote_post_write(root, snap, unit, target, plan, &sha, lifecycle, ports.worktree, sync) {
+            let rollback: Vec<_> = updates.iter().filter_map(|(p, _)| snap.units.values().find(|u| u.root_dir.join("manifest.yaml") == *p).map(|u| (p.clone(), u.manifest.clone()))).collect();
+            ports.signer.write_manifests_batch(&rollback)?;
+            return Err(err);
+        }
+        Ok(())
+    })();
+    let lock_res = ports.worktree.release_lock(lock_path);
+    res?;
+    lock_res?;
     emit_transition_audit(telemetry, TransitionKind::Promote, unit, &plan.from_phase, &plan.to_phase, Vec::new(), None, None, None, false, None);
     Ok(())
 }
@@ -170,8 +195,6 @@
     unit: &UnitState,
     target: &PhaseId,
     opts: &DemoteOpts,
-    current_approval: ApprovalPolicy,
-    target_approval: ApprovalPolicy,
     sign_requested: bool,
     sig_path: Option<&Path>,
     lifecycle: &dyn LifecyclePlugin,
@@ -187,8 +210,9 @@
             blockers: b.blockers,
             exit_code: b.exit_code,
         })?;
+    let current_approval = phase_approval(snap, &unit.manifest.phase);
+    let target_approval = phase_approval(snap, target);
     let needs_sig = plan.requires_signature
-        || required_demote_approval(current_approval, target_approval) == ApprovalPolicy::Signed;
+        || required_demote_approval(current_approval, target_approval) == kernel_ir::idl::lifecycle::ApprovalPolicy::Signed;
     let signer = if needs_sig {
         Some(verify_sig_or_deny(root, sign_requested, sig_path, &unit.manifest.id.0, snap, ports)
             .map_err(|reason| ContainmentError::DemoteSignatureDenied {
@@ -199,13 +223,9 @@
         None
     };
     ports.worktree.acquire_lock(lock_path)?;
-    let (kind, pre_hash, cascade) = match run_demote_locked(root, lock_path, unit, target, opts, &plan, lifecycle, snap, ports, sync) {
-        Ok(res) => res,
-        Err(e) => {
-            let _ = ports.worktree.release_lock(lock_path);
-            return Err(e);
-        }
-    };
-    let _ = ports.worktree.release_lock(lock_path);
+    let res = run_demote_locked(root, unit, target, opts, &plan, lifecycle, snap, ports, sync);
+    let lock_res = ports.worktree.release_lock(lock_path);
+    let (kind, pre_hash, cascade) = res?;
+    lock_res?;
     emit_transition_audit(
         telemetry, kind, unit, &plan.from_phase, &plan.to_phase, plan.cascaded_domains.clone(),
         plan.restore_anchor_sha.clone(), pre_hash, Some(opts.reason.clone()), opts.forced, signer,
@@ -216,7 +236,6 @@
 #[allow(clippy::too_many_arguments)]
 fn run_demote_locked(
     root: &Path,
-    lock_path: &Path,
     unit: &UnitState,
     target: &PhaseId,
     opts: &DemoteOpts,
@@ -228,7 +247,7 @@
 ) -> Result<(TransitionKind, Option<[u8; 32]>, bool), ContainmentError> {
     let (kind, pre_hash, cascade) = match opts.mode {
         DemoteMode::Restore => {
-            let hash = execute_restore_checkout(root, unit, opts, plan, ports.worktree, lock_path)?;
+            let hash = execute_restore_checkout(root, unit, opts, plan, ports.worktree)?;
             (TransitionKind::DemoteRestore, hash, false)
         }
         DemoteMode::Soft { cascade } => (TransitionKind::DemoteSoft, None, cascade),
@@ -276,10 +295,8 @@
     opts: &DemoteOpts,
     plan: &DemotionPlan,
     worktree: &dyn WorktreePort,
-    lock: &Path,
 ) -> Result<Option<[u8; 32]>, ContainmentError> {
     if !opts.forced && !worktree.is_clean(root)? {
-        worktree.release_lock(lock)?;
         return Err(ContainmentError::DirtyTreeRequiresForce);
     }
     let Some(sha) = &plan.restore_anchor_sha else {
```

Say `next` for **Part 3/4 (`domains/plugin-registry`, `domains/sandbox`, & `plugins/*`)**.


**Part 3/4 — `domains/{plugin-registry,sandbox}` & `plugins/*` (Pure P2 + Flow Fixes)**

```diff
--- a/domains/plugin-registry/adapters/fs_registry.rs
+++ b/domains/plugin-registry/adapters/fs_registry.rs
@@ -3,7 +3,6 @@
 use kernel_ir::idl::workspace::{LockfileManifest, PluginIndex, SourceUri};
 
 use crate::core::uri_guard::RegistryFault;
-use crate::flow::discover::RegistryPorts;
 use crate::ports::registry_io::{LockfileStorePort, RemoteFetchPort};
 
 #[derive(Debug, Default)]
@@ -38,18 +37,8 @@
 impl RemoteFetchPort for OfflineBlockedFetcher {
     fn fetch_batch(
         &self,
         _uris: &[SourceUri],
         _download_dir: &Path,
-        offline_enforced: bool,
+        _offline_enforced: bool,
     ) -> Result<Vec<[u8; 32]>, RegistryFault> {
-        let _ = offline_enforced;
-        Err(RegistryFault::OfflineNetworkForbidden)
+        Err(RegistryFault::NotImplemented)
     }
 }
-
-pub fn fs_registry_ports<'a>(
-    store: &'a FsRegistryStore,
-    fetcher: Option<&'a OfflineBlockedFetcher>,
-) -> RegistryPorts<'a> {
-    RegistryPorts {
-        store,
-        fetcher: fetcher.map(|f| f as &dyn RemoteFetchPort),
-    }
-}
--- a/domains/plugin-registry/adapters/fakes/fake_registry.rs
+++ b/domains/plugin-registry/adapters/fakes/fake_registry.rs
@@ -1,33 +1,16 @@
-use std::collections::BTreeMap;
 use std::path::{Path, PathBuf};
 use std::sync::Mutex;
 
 use kernel_ir::idl::workspace::{LockfileManifest, PluginIndex, SourceUri};
 
 use crate::core::uri_guard::RegistryFault;
-use crate::flow::discover::RegistryPorts;
 use crate::ports::registry_io::{LockfileStorePort, RemoteFetchPort};
 
 pub struct FakeRegistryStore {
     pub lockfile: LockfileManifest,
     pub index: Mutex<PluginIndex>,
 }
 
-impl Default for FakeRegistryStore {
-    fn default() -> Self {
-        Self {
-            lockfile: LockfileManifest {
-                schema_version: 1,
-                presets: BTreeMap::new(),
-                plugins: BTreeMap::new(),
-            },
-            index: Mutex::new(PluginIndex {
-                schema_version: 1,
-                commands: Vec::new(),
-            }),
-        }
-    }
-}
-
 impl LockfileStorePort for FakeRegistryStore {
     fn read_lockfile(&self, _path: &Path) -> Result<LockfileManifest, RegistryFault> {
         todo!("fake read lockfile manifest")
@@ -66,13 +49,3 @@
         todo!("fake fetch plugin sources batch")
     }
 }
-
-pub fn fake_registry_ports<'a>(
-    store: &'a FakeRegistryStore,
-    fetcher: Option<&'a FakeRemoteFetcher>,
-) -> RegistryPorts<'a> {
-    RegistryPorts {
-        store,
-        fetcher: fetcher.map(|f| f as &dyn RemoteFetchPort),
-    }
-}
--- a/domains/plugin-registry/flow/discover.rs
+++ b/domains/plugin-registry/flow/discover.rs
@@ -1,3 +1,4 @@
+use std::collections::BTreeMap;
 use std::path::{Path, PathBuf};
 use std::time::Instant;
 
@@ -43,6 +44,12 @@
 pub struct RegistryPorts<'a> {
     pub(crate) store: &'a dyn LockfileStorePort,
     pub(crate) fetcher: Option<&'a dyn RemoteFetchPort>,
+}
+
+impl<'a> RegistryPorts<'a> {
+    pub fn new(store: &'a dyn LockfileStorePort, fetcher: Option<&'a dyn RemoteFetchPort>) -> Self {
+        Self { store, fetcher }
+    }
 }
 
 pub fn read_lockfile_manifest(
@@ -134,8 +141,11 @@
     let (mut rows, mut faults) = (Vec::new(), Vec::new());
     push_preset_rows(&manifest, &mut rows);
     let batch: Vec<_> = manifest.plugins.iter().map(|(id, e)| (id.clone(), plugin_binary_path(download_dir, id), e.sha256.clone())).collect();
-    let verified = ports.store.verify_artifacts_batch(&batch)?;
-    for ((id, entry), (_, sha_ok, actual)) in manifest.plugins.iter().zip(verified) {
+    let verified: BTreeMap<String, (bool, String)> = ports.store.verify_artifacts_batch(&batch)?
+        .into_iter()
+        .map(|(id, ok, actual)| (id, (ok, actual)))
+        .collect();
+    for (id, entry) in &manifest.plugins {
+        let (sha_ok, actual) = verified.get(id).cloned().unwrap_or((false, String::from("missing")));
         let (passed, rule_id, msg) = evaluate_doctor_row(id, entry, sha_ok, &actual, abi_version, probes);
         rows.push(PluginHealthRow { id: id.clone(), runtime: entry.runtime.clone().unwrap_or_else(|| "stdio".into()), passed, diagnostic: msg.clone() });
         if !passed {
--- a/domains/plugin-registry/flow/fetch.rs
+++ b/domains/plugin-registry/flow/fetch.rs
@@ -29,9 +29,19 @@
     }
     let manifest = ports.store.read_lockfile(lockfile_path)?;
     let digests = fetcher.fetch_batch(uris, download_dir, offline_runtime)?;
-    for ((id, entry), digest) in manifest.plugins.iter().zip(digests.iter()) {
-        if !verify_digest_hex(digest, &entry.sha256) {
-            return Err(RegistryError::DigestMismatch { plugin_id: id.clone() });
+    for (uri, digest) in uris.iter().zip(digests.iter()) {
+        for (id, entry) in &manifest.plugins {
+            if parse_immutable_uri(&entry.source).is_ok_and(|u| &u == uri)
+                && !verify_digest_hex(digest, &entry.sha256)
+            {
+                return Err(RegistryError::DigestMismatch { plugin_id: id.clone() });
+            }
+        }
+        for (id, entry) in &manifest.presets {
+            if parse_immutable_uri(&entry.source).is_ok_and(|u| &u == uri)
+                && !verify_digest_hex(digest, &entry.sha256)
+            {
+                return Err(RegistryError::DigestMismatch { plugin_id: id.clone() });
+            }
         }
     }
     Ok(manifest)
--- a/domains/sandbox/core/capability_guard.rs
+++ b/domains/sandbox/core/capability_guard.rs
@@ -16,6 +16,13 @@
     todo!("enforce default-deny CapabilitySpec per PluginHookKind")
 }
 
+pub(crate) fn validate_caps_subset(
+    _requested: &CapabilitySpec,
+    _granted: &CapabilitySpec,
+) -> Result<(), SandboxFault> {
+    todo!("verify requested_caps are within granted_caps")
+}
+
 pub fn filter_scrubbed_env_keys(_env_keys: &[String], _env_scrub: &[String]) -> Vec<String> {
     todo!("match env_scrub glob patterns against provided key list")
 }
--- a/domains/sandbox/adapters/stdio_sandbox.rs
+++ b/domains/sandbox/adapters/stdio_sandbox.rs
@@ -6,7 +6,6 @@
 };
 
 use crate::core::capability_guard::SandboxFault;
-use crate::flow::dispatch_cmd::SandboxPorts;
 use crate::ports::process_sandbox::StdioProcessPort;
 
 #[derive(Debug, Default)]
@@ -33,7 +32,3 @@
         Err(SandboxFault::NotImplemented)
     }
 }
-
-pub fn os_sandbox_ports<'a>(process: &'a OsStdioSandbox) -> SandboxPorts<'a> {
-    SandboxPorts { process }
-}
--- a/domains/sandbox/adapters/fakes/fake_sandbox.rs
+++ b/domains/sandbox/adapters/fakes/fake_sandbox.rs
@@ -1,42 +1,19 @@
 use std::path::Path;
 
-use kernel_ir::idl::lifecycle::CapabilitySpec;
 use kernel_ir::idl::telemetry::Diagnostic;
-use kernel_ir::idl::workspace::PluginHookKind;
 use plugin_abi::idl::wire::{
     BatchRuleEvalRequest, BatchRuleEvalResponse, CommandExecRequest, CommandExecResponse,
     InitRequest, PluginManifest,
 };
 
 use crate::core::capability_guard::SandboxFault;
-use crate::flow::dispatch_cmd::SandboxPorts;
 use crate::ports::process_sandbox::StdioProcessPort;
 
 pub struct FakeStdioSandbox {
     pub manifest: PluginManifest,
     pub diagnostics: Vec<Diagnostic>,
     pub exit_code: u8,
 }
 
-impl Default for FakeStdioSandbox {
-    fn default() -> Self {
-        Self {
-            manifest: PluginManifest {
-                id: String::new(),
-                abi_version: String::new(),
-                hooks: Vec::new(),
-                commands: Vec::new(),
-                requested_caps: CapabilitySpec {
-                    fs_read: Vec::new(),
-                    fs_write: Vec::new(),
-                    exec: Vec::new(),
-                    net: false,
-                },
-            },
-            diagnostics: Vec::new(),
-            exit_code: 0,
-        }
-    }
-}
-
 impl StdioProcessPort for FakeStdioSandbox {
     fn dispatch_rule_batch(
         &self,
@@ -59,7 +36,3 @@
         todo!("fake dispatch command execution over stdio")
     }
 }
-
-pub fn fake_sandbox_ports<'a>(process: &'a FakeStdioSandbox) -> SandboxPorts<'a> {
-    SandboxPorts { process }
-}
--- a/domains/sandbox/flow/dispatch_cmd.rs
+++ b/domains/sandbox/flow/dispatch_cmd.rs
@@ -5,7 +5,7 @@
 use plugin_abi::idl::hooks::ExitCode;
 use plugin_abi::idl::wire::{CommandExecRequest, InitRequest};
 
-use crate::core::capability_guard::{validate_hook_capabilities, SandboxFault};
+use crate::core::capability_guard::{validate_caps_subset, validate_hook_capabilities, SandboxFault};
 use crate::ports::process_sandbox::StdioProcessPort;
 
 #[derive(Debug, Clone, PartialEq, Eq)]
@@ -33,6 +33,12 @@
 pub struct SandboxPorts<'a> {
     pub(crate) process: &'a dyn StdioProcessPort,
 }
+
+impl<'a> SandboxPorts<'a> {
+    pub fn new(process: &'a dyn StdioProcessPort) -> Self {
+        Self { process }
+    }
+}
 
 #[allow(clippy::too_many_arguments)]
 pub fn run_cmd_plugin(
@@ -59,5 +65,6 @@
         });
     }
     validate_hook_capabilities(&manifest.hooks, &manifest.requested_caps)?;
+    validate_caps_subset(&manifest.requested_caps, granted_caps)?;
     Ok(ExitCode(resp.exit_code))
 }
--- a/domains/sandbox/flow/dispatch_rule.rs
+++ b/domains/sandbox/flow/dispatch_rule.rs
@@ -6,7 +6,7 @@
 use kernel_ir::idl::workspace::PluginHookKind;
 use plugin_abi::idl::wire::{BatchRuleEvalRequest, InitRequest};
 
-use crate::core::capability_guard::validate_hook_capabilities;
+use crate::core::capability_guard::{validate_caps_subset, validate_hook_capabilities};
 use crate::flow::dispatch_cmd::{SandboxError, SandboxPorts};
 
 #[allow(clippy::too_many_arguments)]
@@ -36,5 +36,6 @@
         });
     }
     validate_hook_capabilities(&manifest.hooks, &manifest.requested_caps)?;
+    validate_caps_subset(&manifest.requested_caps, granted_caps)?;
     Ok(resp.diagnostics)
 }
--- a/plugins/cmd-scaffolder/core/repo_map.rs
+++ b/plugins/cmd-scaffolder/core/repo_map.rs
@@ -1,3 +1,5 @@
+use std::path::PathBuf;
+
 use kernel_ir::idl::telemetry::InitReport;
 use kernel_ir::idl::workspace::WorkspaceSnapshot;
 use plugin_abi::idl::hooks::{ExitCode, PluginErr};
@@ -10,6 +12,6 @@
     todo!("run transactional 2PC init sequence and produce InitReport")
 }
 
-pub fn execute_scaffold(_args: &[String], _snapshot: &WorkspaceSnapshot) -> ExitCode {
-    todo!("dispatch init/domain/contract scaffolding")
+pub fn plan_scaffold(_args: &[String], _snapshot: &WorkspaceSnapshot) -> Result<Vec<(PathBuf, String)>, ExitCode> {
+    todo!("build scaffold writes for domain/contract")
 }
--- a/plugins/cmd-scaffolder/cmd-scaffolder.flow.rs
+++ b/plugins/cmd-scaffolder/cmd-scaffolder.flow.rs
@@ -1,5 +1,3 @@
-use std::path::Path;
-
 use kernel_ir::idl::telemetry::ExecutionScope;
 use kernel_ir::idl::workspace::WorkspaceSnapshot;
 use plugin_abi::idl::hooks::{CommandSpec, ExitCode, ReportSink};
@@ -26,15 +24,25 @@
     if args.first().map(String::as_str) == Some("init") {
         if port.acquire_lock(&snap.repo_root).is_err() { return ExitCode(7); }
-        if let Ok(report) = repo_map::build_init_report(args, snap) {
-            if let (Some(sink), Ok(bytes)) = (report_sink, serde_json::to_vec(&report)) {
-                let _ = sink.write_report(&bytes);
-            }
-            port.release_lock(&snap.repo_root);
-            return if report.aborted { ExitCode(1) } else { ExitCode(0) };
-        }
-        port.release_lock(&snap.repo_root);
-        return ExitCode(1);
+        let code = match repo_map::build_init_report(args, snap) {
+            Ok(report) => {
+                if let Some(sink) = report_sink {
+                    match serde_json::to_vec(&report) {
+                        Ok(bytes) if sink.write_report(&bytes).is_ok() => {}
+                        _ => {
+                            port.release_lock(&snap.repo_root);
+                            return ExitCode(7);
+                        }
+                    }
+                }
+                if report.aborted { ExitCode(1) } else { ExitCode(0) }
+            }
+            Err(_) => ExitCode(1),
+        };
+        port.release_lock(&snap.repo_root);
+        return code;
     }
-    let _ = port.stage_and_commit(Path::new(&snap.repo_root), &[]);
-    repo_map::execute_scaffold(args, snap)
+    let writes = match repo_map::plan_scaffold(args, snap) {
+        Ok(w) => w,
+        Err(code) => return code,
+    };
+    if port.acquire_lock(&snap.repo_root).is_err() { return ExitCode(7); }
+    let res = port.stage_and_commit(&snap.repo_root, &writes);
+    port.release_lock(&snap.repo_root);
+    if res.is_err() { ExitCode(7) } else { ExitCode(0) }
 }
--- a/plugins/lang-rust/lang-rust.flow.rs
+++ b/plugins/lang-rust/lang-rust.flow.rs
@@ -13,15 +13,17 @@
 pub fn grammar() -> LanguageGrammar {
     let scm = include_str!("assets/rust.scm");
     let mut queries_scm = BTreeMap::new();
-    for key in ["exports", "imports", "stubs", "sql_tables", "tests", "purity", "flow_math", "loop_io", "primitives", "slop", "stems"] {
+    for key in ["imports", "stubs", "purity"] {
         queries_scm.insert(key.into(), scm.into());
     }
     LanguageGrammar { language_id: "rust".into(), grammar_source: GrammarSource::BuiltIn, queries_scm }
 }
 
 pub fn resolve_imports(root: &Path, modules: &[ParsedModule], port: &dyn RustWorkspacePort) -> Vec<ImportEdge> {
-    let manifests = port.read_manifests(root).unwrap_or_default();
+    let Ok(manifests) = port.read_manifests(root) else {
+        return Vec::new();
+    };
     resolver::resolve_cargo_imports(&manifests, modules)
 }
--- a/plugins/lang-go/lang-go.flow.rs
+++ b/plugins/lang-go/lang-go.flow.rs
@@ -11,15 +11,15 @@
 pub fn grammar() -> LanguageGrammar {
     let scm = include_str!("assets/go.scm");
     let mut queries_scm = BTreeMap::new();
-    for key in ["exports", "imports", "stubs", "sql_tables", "tests", "purity", "flow_math", "loop_io", "primitives", "slop", "stems"] {
-        queries_scm.insert(key.into(), scm.into());
-    }
+    queries_scm.insert("imports".into(), scm.into());
     LanguageGrammar { language_id: "go".into(), grammar_source: GrammarSource::BuiltIn, queries_scm }
 }
 
 pub fn resolve_imports(root: &Path, modules: &[ParsedModule], port: &dyn GoWorkspacePort) -> Vec<ImportEdge> {
-    let mods = port.read_gomods(root).unwrap_or_default();
+    let Ok(mods) = port.read_gomods(root) else {
+        return Vec::new();
+    };
     resolver::resolve_gomod_imports(&mods, modules)
 }
 
@@ -27,8 +27,8 @@
     port.has_gomod(&unit.root_dir).then(|| delegate::go_vet_spec(unit)).flatten()
 }
 
-pub fn semantic_analyzer_cmd(unit: &UnitState, port: &dyn GoWorkspacePort) -> Option<CompilerSpec> {
-    port.has_gomod(&unit.root_dir).then(|| delegate::go_vet_spec(unit)).flatten()
+pub fn semantic_analyzer_cmd(_unit: &UnitState, _port: &dyn GoWorkspacePort) -> Option<CompilerSpec> {
+    None
 }
--- a/plugins/lang-python/lang-python.flow.rs
+++ b/plugins/lang-python/lang-python.flow.rs
@@ -11,15 +11,17 @@
 pub fn grammar() -> LanguageGrammar {
     let scm = include_str!("assets/python.scm");
     let mut queries_scm = BTreeMap::new();
-    for key in ["exports", "imports", "stubs", "sql_tables", "tests", "purity", "flow_math", "loop_io", "primitives", "slop", "stems"] {
+    for key in ["imports", "slop"] {
         queries_scm.insert(key.into(), scm.into());
     }
     LanguageGrammar { language_id: "python".into(), grammar_source: GrammarSource::BuiltIn, queries_scm }
 }
 
 pub fn resolve_imports(root: &Path, modules: &[ParsedModule], port: &dyn PyWorkspacePort) -> Vec<ImportEdge> {
-    let cfgs = port.read_pyprojects(root).unwrap_or_default();
+    let Ok(cfgs) = port.read_pyprojects(root) else {
+        return Vec::new();
+    };
     resolver::resolve_pyproject_imports(&cfgs, modules)
 }
 
@@ -27,8 +29,8 @@
     port.has_pyproject(&unit.root_dir).then(|| delegate::mypy_spec(unit)).flatten()
 }
 
-pub fn semantic_analyzer_cmd(unit: &UnitState, port: &dyn PyWorkspacePort) -> Option<CompilerSpec> {
-    port.has_pyproject(&unit.root_dir).then(|| delegate::mypy_spec(unit)).flatten()
+pub fn semantic_analyzer_cmd(_unit: &UnitState, _port: &dyn PyWorkspacePort) -> Option<CompilerSpec> {
+    None
 }
--- a/plugins/lang-typescript/lang-typescript.flow.rs
+++ b/plugins/lang-typescript/lang-typescript.flow.rs
@@ -11,15 +11,17 @@
 pub fn grammar() -> LanguageGrammar {
     let scm = include_str!("assets/typescript.scm");
     let mut queries_scm = BTreeMap::new();
-    for key in ["exports", "imports", "stubs", "sql_tables", "tests", "purity", "flow_math", "loop_io", "primitives", "slop", "stems"] {
+    for key in ["imports", "exports"] {
         queries_scm.insert(key.into(), scm.into());
     }
     LanguageGrammar { language_id: "typescript".into(), grammar_source: GrammarSource::BuiltIn, queries_scm }
 }
 
 pub fn resolve_imports(root: &Path, modules: &[ParsedModule], port: &dyn TsWorkspacePort) -> Vec<ImportEdge> {
-    let cfgs = port.read_tsconfigs(root).unwrap_or_default();
+    let Ok(cfgs) = port.read_tsconfigs(root) else {
+        return Vec::new();
+    };
     resolver::resolve_tsconfig_imports(&cfgs, modules)
 }
 
@@ -27,8 +29,8 @@
     port.has_tsconfig(&unit.root_dir).then(|| delegate::tsc_spec(unit)).flatten()
 }
 
-pub fn semantic_analyzer_cmd(unit: &UnitState, port: &dyn TsWorkspacePort) -> Option<CompilerSpec> {
-    port.has_tsconfig(&unit.root_dir).then(|| delegate::tsc_spec(unit)).flatten()
+pub fn semantic_analyzer_cmd(_unit: &UnitState, _port: &dyn TsWorkspacePort) -> Option<CompilerSpec> {
+    None
 }
--- a/plugins/rule-dag-purity/core/dag.rs
+++ b/plugins/rule-dag-purity/core/dag.rs
@@ -1,3 +1,5 @@
+use std::path::PathBuf;
+
 use kernel_ir::idl::module_ir::{DomainGraph, ParsedModule};
 use kernel_ir::idl::telemetry::{ContractDiffReport, Diagnostic};
 use kernel_ir::idl::workspace::WorkspaceSnapshot;
@@ -14,7 +16,8 @@
 pub fn compute_contract_diff(
     _base_ref: &str,
     _target: Option<&str>,
     _allow_contract_change: bool,
     _snap: &WorkspaceSnapshot,
+    _base_blobs: Result<Vec<(PathBuf, Vec<u8>)>, String>,
 ) -> ContractDiffReport {
     todo!("compute semantic AST diff and consumer blast radius")
 }
--- a/plugins/rule-dag-purity/rule-dag-purity.flow.rs
+++ b/plugins/rule-dag-purity/rule-dag-purity.flow.rs
@@ -1,3 +1,5 @@
+use std::path::PathBuf;
+
 use kernel_ir::idl::module_ir::ParsedModule;
 use kernel_ir::idl::telemetry::{ContractDiffReport, Diagnostic};
 use kernel_ir::idl::workspace::WorkspaceSnapshot;
@@ -9,11 +11,16 @@
 pub fn diff_contracts(
     base_ref: &str, target: Option<&str>, allow_contract_change: bool, snap: &WorkspaceSnapshot, port: &dyn ContractDiffGitPort,
 ) -> ContractDiffReport {
-    let _blobs = port.read_base_blobs(base_ref, &[]).unwrap_or_default();
-    dag::compute_contract_diff(base_ref, target, allow_contract_change, snap)
+    let paths: Vec<PathBuf> = snap.units.values()
+        .filter(|u| u.manifest.kind == Some(kernel_ir::idl::workspace::UnitKind::Contract))
+        .flat_map(|u| u.layers.values().flatten().cloned())
+        .collect();
+    let blobs = port.read_base_blobs(base_ref, &paths);
+    dag::compute_contract_diff(base_ref, target, allow_contract_change, snap, blobs)
 }
 
-pub fn evaluate(batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
+pub fn evaluate_batch(batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
     let mut diags = dag::evaluate_batch(batch, cfg);
     for m in batch {
         diags.extend(purity::evaluate_core_purity(m));
--- a/plugins/rule-dag-purity/lib.rs
+++ b/plugins/rule-dag-purity/lib.rs
@@ -22,5 +22,5 @@
 
 impl RulePlugin for RuleDagPurityPlugin {
     fn target_layer(&self) -> PipelineLayer { PipelineLayer::L3 }
-    fn evaluate(&self, batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> { flow::evaluate(batch, cfg) }
+    fn evaluate(&self, batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> { flow::evaluate_batch(batch, cfg) }
 }
```

Say `next` for **Part 4/4 (`contracts/*` & Spec Sync)**.


**Part 4/4 — `docs/` Spec Sync (`AGENTS.md.tmpl` & `lasagna-cli.architecture.md`)**

```diff
--- a/docs/examples/AGENTS.md.tmpl
+++ b/docs/examples/AGENTS.md.tmpl
@@ -65,7 +65,7 @@
 ### Unit Control Metadata
 - **`AGENT.md` Placement:** Mandatory on `domain` and `kernel` units (`<= {{ token_budget.caps.agent_spec }}` BPE, requires `## Negative Invariants`); optional on `app`, `plugin`, and `platform` (`<= {{ token_budget.caps.agent_spec_slim }}` BPE); **strictly forbidden** on `contract`, `package`, and `infra` units (`Exit 1: REDUNDANT_AGENT_SPEC`).
-- **`manifest.yaml` on Contracts:** Owned contracts (`domains/<id>` with `contract_mode: owned`) **MUST NOT** contain a local `manifest.yaml` (`Exit 1: OWNED_CONTRACT_MANIFEST_FORBIDDEN`); all state and phase anchors derive from the domain. Only standalone shared contracts (`kind: contract`) carry a minimal 5-field manifest.
+- **`manifest.yaml` on Contracts:** Domain-owned contracts (`domains/<id>` with `contract_mode: owned`) **MUST NOT** contain a local `contracts/<id>/manifest.yaml` (`Exit 1: OWNED_CONTRACT_MANIFEST_FORBIDDEN`); all state and phase anchors derive from the domain. Only standalone contract units (`kind: contract` under `contracts/*`) carry a `manifest.yaml`.
 - Generated contract code (`contracts/*/gen/**`) MUST NEVER be hand-edited; regenerate via `lasagna contract codegen <id> --strict`.
 
 ---
@@ -94,7 +94,7 @@
   - `lasagna promote <dom> <P> | --wave <P> [--dry-run] [--sign]`
   - `lasagna demote <dom> <P> --soft [--cascade] | --restore [--force] --reason <text> [--sign]`
   - `lasagna sweep [--scope <dom>] [--restore <quarantine-id>]`
-- **Output & Scope Rules:** `check`/`sweep` default to `global` when `--scope` is omitted. Writing `--output` outside `reporting.output_dir`/`.lasagna/**` requires `--allow-out-of-scope-write` (else **Exit 6**). File sinks bypass pagination and print `CheckStateFooter` to `stderr`.
+- **Output & Scope Rules:** `check`/`sweep` default to `global` when `--scope` is omitted. Writing `--output` outside `reporting.output_dir` requires `--allow-out-of-scope-write` (else **Exit 6**); `.lasagna/**` outside `reporting.output_dir` remains hard-locked (`HARD_LOCK_TAMPER`). File sinks bypass pagination and print `CheckStateFooter` to `stderr`.
 
 ---
--- a/docs/lasagna-cli.architecture.md
+++ b/docs/lasagna-cli.architecture.md
@@ -115,7 +115,6 @@
 ├── Cargo.toml          # Depends strictly on `contracts/plugin-abi` and `contracts/kernel-ir`
 ├── manifest.yaml       # id: lang-rust | kind: plugin | contract_mode: consumer | implements: contracts/plugin-abi
-├── AGENT.md            # <= 300 tokens operational spec
 ├── lib.rs              # Thin ABI wrapper wiring `flow` + `adapters` into `LanguagePlugin` (zero logic/stubs)
 ├── lang-rust.flow.rs   # Flat `flow` layer: hook orchestration (complete at P2)
 ├── lang-rust.ports.rs  # Flat `ports` layer: WorkspaceManifestPort, CompilerProbePort
@@ -221,7 +220,7 @@
 pub struct ContractEpochPin {
     pub contract_id: ContractId,
     pub external_root: Option<String>, // Matches `reachability.external_roots` alias when external
-    pub pinned_abi_hash: [u8; 32],   // Evaluated over breaking exported signatures only
+    pub pinned_abi_hash: String,     // Hex digest evaluated over breaking exported signatures only
     pub min_phase: Option<PhaseId>,  // Overrides PhaseSpec.quarantine.min_upstream_rank per edge
 }
 
@@ -247,6 +246,7 @@
     pub allowed_layers: Option<Vec<LayerKind>>,
     pub layout: Option<LayoutOverride>,
     pub phase: PhaseId,
+    pub published_anchor: Option<String>,
     // Serde: All collections below default to empty when omitted (e.g. plugins / kernels)
     pub token_budget: Option<TokenBudgetOverride>,
     pub layer_caps: Option<LayerCapSpec>,
@@ -378,9 +378,10 @@
     pub blake3_hash: [u8; 32],
     pub bpe_tokens: u32,
+    pub has_impl_bodies: bool,        // True if executable branching/bodies exist (forbidden in P1)
+    pub is_fake_adapter: bool,
     pub exports: Vec<ExportedSymbol>,
     pub raw_imports: Vec<RawImport>,  // Unresolved specifiers; resolved post-cache via ImportResolver
-    pub has_impl_bodies: bool,        // True if executable branching/bodies exist (forbidden in P1)
     pub pragmas: Vec<InlinePragma>,   // e.g., `// lasagna-ignore: purity (reason: ...)`
     pub captures: BTreeMap<String, Vec<AstCaptureHit>>, // Named plugin query hits; rule semantics live in plugins
 }
@@ -413,13 +414,20 @@
 
 ```rust
 pub struct Diagnostic {
-    pub rule_id: &'static str,        // e.g. "DAG001", "PHASE_P1_BODY", "TOKEN_CAP"
+    pub rule_id: String,              // e.g. "DAG001", "PHASE_P1_BODY", "TOKEN_CAP"
     pub severity: Severity,           // Error | Warning | Info
     pub domain: Option<DomainId>,
     pub file: PathBuf,
     pub span: Option<LineColSpan>,
     pub message: String,
     pub agent_fix_hint: String,       // Imperative 1-line remediation instruction
+    pub exit_code: u8,
+    pub pipeline_layer: PipelineLayer,
+    pub unit: Option<String>,
+    pub phase: Option<PhaseId>,
+    pub symbol: Option<String>,
+    pub snippet: Option<String>,
+    pub actions: Vec<AgentAction>,
 }
 
 pub struct CheckStateFooter {
@@ -453,10 +461,10 @@
 #[derive(Debug, Clone, Serialize, Deserialize)]
 pub enum ExecutionScope {
     Global,
-    Wave(PhaseId),
-    Domain(DomainId),
-    App(String),
+    Wave { target: String },
+    Domain { target: String },
+    App { target: String },
 }
 
 #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
 pub enum LayerStatus { Pass, Warn, Fail, Skip }
@@ -466,18 +474,17 @@
     pub unit: UnitId,
     pub kind: UnitKind,
     pub current_phase: PhaseId,
     pub phase_status: PhaseStatus,
+    pub errors: Option<u32>,
+    pub warnings: Option<u32>,
     pub layer_health: BTreeMap<LayerKind, LayerHealth>,
     pub boundary_locks: Vec<String>,
-    pub stubs: (u32, u32), // (allowed_stubs, illegal_stubs)
-    pub max_tokens: (u32, u32), // (current_file_peak, cap)
-    pub dirty_files: u32,
+    pub stubs_allowed: Option<u32>,
+    pub stubs_illegal: Option<u32>,
+    pub drill_down: Option<AgentAction>,
 }
 
 #[derive(Debug, Clone, Serialize, Deserialize)]
-pub enum PhaseStatus { Complete, Incomplete { errors: u32, warnings: u32 }, DriftWarn(u32) }
+pub enum PhaseStatus { Complete, Incomplete, DriftWarn }
 
 #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
 pub enum LayerHealth {
     Complete,
-    Stubbed { count: u32 },
-    Blocked { errors: u32 },
+    Stubbed,
+    Blocked,
 }
@@ -499,10 +506,10 @@
 
 #[derive(Debug, Clone, Serialize, Deserialize)]
 pub struct HygieneReport {
-    pub token_warn_files: Vec<(PathBuf, u32, u32)>,
+    pub token_warn_files: Vec<TokenWarnEntry>,
     pub active_pragmas: Vec<PragmaStatus>,
     pub baseline_debt_count: u32,
     pub is_baseline_frozen: bool,
-    pub dirty_files: Vec<PathBuf>,
+    pub dirty_files_count: u32,
     pub hard_lock_violations: u32,
     pub zero_loc_violations: u32,
     pub scope_violations: u32,
@@ -591,7 +598,7 @@
 ```
 CLI flag  >  reporting.{output,format}  >  stdout ("-") / telemetry.default_format
 ```
-`--output` targeting an existing dir (or path ending `/`) synthesizes the filename from `reporting.filename_template`. Absolute paths bypass `output_dir` prefixing but still require `allow_out_of_scope` (config) or `--allow-out-of-scope-write` (CLI) when landing outside `output_dir`/`.lasagna/**` — else Exit 6.
+`--output` targeting an existing dir (or path ending `/`) synthesizes the filename from `reporting.filename_template`. Absolute paths bypass `output_dir` prefixing but still require `allow_out_of_scope` (config) or `--allow-out-of-scope-write` (CLI) when landing outside `output_dir` — else Exit 6. Paths inside `.lasagna/**` outside `output_dir` are hard-locked (`HARD_LOCK_TAMPER`, Exit 6).
 
 `state_footer` (`Auto`) sinks `CheckStateFooter` (`§3.4`) to **stderr** whenever `--output` is a file OR `--format` is `agent-json`/`sarif` on stdout (with `CheckReport.footer` embedded in `agent-json`), and to **stdout** for `tty` stdout. `state_footer: none` is a parse-time config error at L1 (`CONFIG_RELAXATION_DENIED`).
@@ -719,8 +726,8 @@
 - **ABI Pin & Diamond Parity Check:** Enforces `pin.pinned_abi_hash == contract.abi_hash` and consumer diamond parity for every `depends_on` targeting a published contract (`published_anchor.is_some()`). Pre-ship contracts (`published_anchor: None`) waive pin checks in favor of L4 branch compilation.
-- **Stub Density Ceiling:** Enforces the `rule-dag-purity/max-stubs-per-file` plugin rule (`params.max: 5`) across named stub capture hits (`ParsedModule.captures`).
-- **Technical Rule-of-Three:** Hashes normalized AST function subtrees in `domains/*/core/*` and `plugins/*/core/*`. Non-business utility subtrees appearing across $\ge 3$ units with node count $\ge 40$ (excluding trivial constructors/error propagation) emit `RULE_OF_THREE_CLONE`.
+- **Stub Density Ceiling:** Enforces the `rule-dag-purity/max-stubs-per-file` plugin rule (`params.max: 15`) across named stub capture hits (`ParsedModule.captures`).
+- **Technical Rule-of-Three (`plugins/rule-topology`):** Hashes normalized AST function subtrees in `domains/*/core/*` and `plugins/*/core/*`. Non-business utility subtrees appearing across $\ge 3$ units with node count $\ge 40$ (excluding trivial constructors/error propagation) emit `RULE_OF_THREE_CLONE` (`rule-topology/rule-of-three-clones`).
 - **Schema Table Isolation:** Compares `ParsedModule.sql_tables` in `adapters/`: table reads must be declared in `manifest.owns_tables` or `manifest.reads_tables`; table mutations (`INSERT`, `UPDATE`, `DELETE`) on foreign tables or undeclared tables emit `CROSS_DOMAIN_TABLE_ACCESS`.
@@ -835,6 +842,7 @@
     fn semantic_analyzer_cmd(&self, unit: &UnitState) -> Option<CompilerSpec>;
     fn evaluate_semantics(&self, input: &SemanticEvalInput) -> Vec<Diagnostic>;
     fn behavioral_test_cmd(&self, contract: &ContractState) -> Option<CompilerSpec>;
+    fn unit_test_cmd(&self, unit: &UnitState, globs: &[String]) -> Option<CompilerSpec>;
 }
 
 pub struct SemanticEvalInput<'a> {
@@ -846,6 +854,7 @@
     pub published_contracts: &'a BTreeSet<ContractId>,
 }
 pub trait RulePlugin {
+    fn target_layer(&self) -> PipelineLayer;
     fn evaluate(&self, batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic>;
 }
 pub trait ContractDiffHook {
@@ -867,10 +876,13 @@
     fn evaluate_domain(&self, input: &LifecycleEvalInput) -> Vec<Diagnostic>;
     fn plan_promote(
         &self, unit: &UnitState, target: &PhaseId, opts: &PromoteOpts, graph: &DomainGraph, snap: &WorkspaceSnapshot,
-    ) -> Result<TransitionPlan, Vec<Diagnostic>>;
+    ) -> Result<TransitionPlan, PromoteBlocked>;
     fn plan_demote(
         &self, unit: &UnitState, target: &PhaseId, opts: &DemoteOpts, graph: &DomainGraph, snap: &WorkspaceSnapshot,
-    ) -> Result<DemotionPlan, Vec<Diagnostic>>;
+    ) -> Result<DemotionPlan, DemoteBlocked>;
+    fn build_transition_manifests(
+        &self, unit: &UnitState, target: &PhaseId, anchor_sha: &str, cascaded_domains: &[DomainId], cascade: bool, snap: &WorkspaceSnapshot,
+    ) -> Vec<(PathBuf, DomainManifest)>;
     fn on_transitioned(&self, event: TransitionEvent) -> Result<(), PluginErr>;
 }
 pub struct PromoteOpts { pub wave: Option<PhaseId>, pub dry_run: bool }
@@ -887,7 +899,14 @@
 }
 pub trait CommandPlugin {
     fn spec(&self) -> CommandSpec;
-    fn run(&self, args: &[String], snapshot: &WorkspaceSnapshot, scope: Option<ExecutionScope>, report_sink: Option<&dyn ReportSink>) -> ExitCode;
+    fn run(&self, args: &[String], snapshot: Option<&WorkspaceSnapshot>, scope: Option<ExecutionScope>, report_sink: Option<&dyn ReportSink>) -> ExitCode;
+}
+
+pub trait ScopeVerifyHook: Send + Sync {
+    fn verify_l0_hard_locks(&self, root: &Path, hard_locks: &[String]) -> Result<Vec<Diagnostic>, PluginErr>;
+    fn verify_l6_scope_batch(&self, root: &Path, scope: &ExecutionScope, units: &[UnitScopeSpec], legacy_paths: &[PathBuf]) -> Result<Vec<Diagnostic>, PluginErr>;
+    fn dirty_paths(&self, root: &Path, base_ref: Option<&str>) -> Result<Vec<String>, PluginErr>;
+    fn head_metadata(&self, root: &Path) -> Result<(String, String), PluginErr>;
 }
 ```
@@ -916,7 +935,7 @@
 1. **`DISCOVER`:** Resolve enabled plugins from `lasagna.yaml` + `.lasagna/plugins.idx`.
 2. **`VERIFY`:** Assert binary SHA-256 against `lasagna.lock` and check `abi_version` SemVer major equality. Mismatch aborts immediately (Exit `7`).
-3. **`HANDSHAKE`:** Send `InitRequest { repo_root, resolved_config, active_domains }` → receive `PluginHandshakeResponse { hooks, commands, requested_caps }`.
+3. **`HANDSHAKE`:** Send `InitRequest { abi_version, repo_root, plugin_config, active_domains }` → receive `PluginManifest { id, abi_version, hooks, commands, requested_caps }`.
 4. **`CAPABILITY_SANDBOX`:** Enforce `§7.4` permissions via OS-native containment; abort with Exit `7` if unsupported or denied:
@@ -1061,8 +1080,8 @@
 | Condition | Exit | Priority | Subsystem |
 |---|---|---|---|
-| `--output` resolves outside `reporting.output_dir` / `.lasagna/**` without `allow_out_of_scope` or `--allow-out-of-scope-write` | **`6`** | 2 | `containment` |
-| `--output` resolves to a governance lock (`.git/**`, `lasagna.yaml`, `lasagna.lock`, unfenced `AGENTS.md`) | **`1`** | 5 | `rule-topology` |
+| `--output` resolves outside `reporting.output_dir` without `allow_out_of_scope` or `--allow-out-of-scope-write`, or hits `.lasagna/**` outside `output_dir` | **`6`** | 2 | `containment` |
+| `--output` resolves to a governance lock (`.git/**`, `lasagna.yaml`, `lasagna.lock`, unfenced `AGENTS.md`) | **`6`** | 2 | `containment` |
```

Series complete (`4/4`). Run `just bootstrap-verify && just dag-guard && just build` after applying.
No—missed 5 concrete defects across `flow/`:

1. **Missing fail-fast gate after L5** (`domains/pipeline/flow/run_check.rs`): `execute_check_full` executes `run_l6_containment` even when `opts.fail_fast == true` and L5 fails, skipping early telemetry flush.
2. **Unfiltered language loop in L5** (`domains/pipeline/flow/stage_dispatch.rs`): `run_l5_tests` still invokes `behavioral_test_cmd` across every `LanguagePlugin` for every contract instead of matching the contract's `owner_domain` language.
3. **Stale harness sync on wave promote & cascade demote** (`domains/containment/flow/transition.rs`): `sync_repo_harnesses` takes a single `override_unit`, leaving `commit_promote_wave` and `demote --cascade` writing pre-transition phases into `AGENTS.md` / harnesses.
4. **Dead `budget_only` discard** (`plugins/ctx-bpe/ctx-bpe.flow.rs`): `let _ = counter::count_bpe_tokens(..., "");` discards the BPE count on an empty string.
5. **Zero-hash placeholder in `lasagna.lock`**: `presets.sdd-5.sha256` is all zeros (`0000...`); fine while `local:builtin/sdd-5` is unverified in P2, must be replaced with the digest of `plugins/lifecycle-sdd/assets/sdd-5.json` before `P3` `plugin doctor`.

Patch for 1–4:

```diff
--- a/domains/pipeline/flow/stage_dispatch.rs
+++ b/domains/pipeline/flow/stage_dispatch.rs
@@ -200,9 +200,15 @@
     let langs = language_index(hooks);
     let mut specs: Vec<CompilerSpec> = Vec::new();
     let active_owners = push_unit_tests(&langs, snap, scoped_units, affected_units, &mut specs);
+    let owner_langs: BTreeMap<_, _> = snap.units.values()
+        .map(|u| (&u.manifest.id, u.manifest.language.as_str()))
+        .collect();
     for contract in snap.contracts.values() {
         if active_owners.contains(&contract.owner_domain) {
-            specs.extend(hooks.languages.iter().filter_map(|l| l.behavioral_test_cmd(contract)));
+            if let Some(lang_id) = owner_langs.get(&contract.owner_domain) {
+                if let Some(lang) = langs.get(*lang_id) {
+                    specs.extend(lang.behavioral_test_cmd(contract));
+                }
+            }
         }
     }
     let workers = resolve_max_workers(&snap.config.pipeline.l4_l5_max_workers);
--- a/domains/pipeline/flow/run_check.rs
+++ b/domains/pipeline/flow/run_check.rs
@@ -220,6 +220,11 @@
     let l5_diags = run_l5_tests(ports, hooks, &snap, &scoped_units, affected_units.as_ref())?;
     health[5] = layer_status_from(&l5_diags);
     all_diags.extend(l5_diags);
+    if opts.fail_fast && has_errors(&all_diags) {
+        let report = finish_report(started, opts, Some(&snap), Some(&baseline), health, all_diags, git_ref, git_sha, cache_hit_pct, Some(PipelineLayer::L5));
+        emit_check_span(hooks.telemetry, opts.trace_id, report.elapsed_ms);
+        return Ok(report);
+    }
 
     let l6_diags = run_l6_containment(root, &opts.scope, &snap, scope_guard)?;
     health[6] = layer_status_from(&l6_diags);
--- a/domains/containment/flow/transition.rs
+++ b/domains/containment/flow/transition.rs
@@ -1,4 +1,5 @@
+use std::collections::BTreeMap;
 use std::path::{Path, PathBuf};
 
 use kernel_ir::idl::lifecycle::PhaseId;
@@ -126,10 +127,13 @@
     let res: Result<(), ContainmentError> = (|| {
         let sha = ports.worktree.head_sha(root)?;
         let updates: Vec<_> = planned.iter().flat_map(|(u, _)| lifecycle.build_transition_manifests(u, target, &sha, &[], false, snap)).collect();
         ports.signer.write_manifests_batch(&updates)?;
         let post = (|| -> Result<(), ContainmentError> {
             if let Some(sp) = sync {
-                sync_repo_harnesses(root, snap, None, sp, ports.worktree)?;
+                let overrides: BTreeMap<_, _> = planned.iter()
+                    .map(|(u, _)| (u.manifest.id.clone(), target.clone()))
+                    .collect();
+                sync_repo_harnesses(root, snap, &overrides, sp, ports.worktree)?;
             }
             for (_, plan) in planned {
                 lifecycle.on_transitioned(TransitionEvent {
@@ -181,7 +185,9 @@
     sync: Option<&dyn SyncPlugin>,
 ) -> Result<(), ContainmentError> {
     if let Some(sp) = sync {
-        sync_repo_harnesses(root, snap, Some((&unit.manifest.id, target)), sp, ports.worktree)?;
+        let mut overrides = BTreeMap::new();
+        overrides.insert(unit.manifest.id.clone(), target.clone());
+        sync_repo_harnesses(root, snap, &overrides, sp, ports.worktree)?;
     }
     lifecycle
         .on_transitioned(TransitionEvent {
@@ -257,7 +263,13 @@
     let updates = lifecycle.build_transition_manifests(unit, target, &sha, &plan.cascaded_domains, cascade, snap);
     ports.signer.write_manifests_batch(&updates)?;
     if let Some(sp) = sync {
-        sync_repo_harnesses(root, snap, Some((&unit.manifest.id, target)), sp, ports.worktree)?;
+        let mut overrides = BTreeMap::new();
+        overrides.insert(unit.manifest.id.clone(), target.clone());
+        if cascade {
+            for dep in &plan.cascaded_domains {
+                overrides.insert(dep.clone(), target.clone());
+            }
+        }
+        sync_repo_harnesses(root, snap, &overrides, sp, ports.worktree)?;
     }
     lifecycle.on_transitioned(TransitionEvent {
         unit: plan.unit.clone(),
@@ -271,19 +283,16 @@
 fn sync_repo_harnesses(
     root: &Path,
     snap: &WorkspaceSnapshot,
-    override_unit: Option<(&kernel_ir::idl::workspace::DomainId, &PhaseId)>,
+    overrides: &BTreeMap<kernel_ir::idl::workspace::DomainId, PhaseId>,
     sync: &dyn SyncPlugin,
     worktree: &dyn WorktreePort,
 ) -> Result<(), ContainmentError> {
     let entries = snap
         .units
         .values()
         .map(|u| {
-            let phase = match override_unit {
-                Some((id, next)) if id == &u.manifest.id => next.clone(),
-                _ => u.manifest.phase.clone(),
-            };
+            let phase = overrides.get(&u.manifest.id).cloned().unwrap_or_else(|| u.manifest.phase.clone());
             RepoMapUnitEntry {
                 unit: UnitId(u.manifest.id.0.clone()),
                 phase,
                 depends_on: u.manifest.depends_on.iter().map(|d| d.contract_id.clone()).collect(),
             }
         })
         .collect();
     let body = sync.render_fence(&RepoMapSummary { units: entries, config: snap.config.clone() });
     let updates: Vec<(PathBuf, String)> = sync.target_files(root).into_iter().map(|p| (p, body.clone())).collect();
     Ok(worktree.sync_harnesses_batch(&updates)?)
 }
--- a/plugins/ctx-bpe/ctx-bpe.flow.rs
+++ b/plugins/ctx-bpe/ctx-bpe.flow.rs
@@ -1,10 +1,7 @@
 use kernel_ir::idl::telemetry::ContextPackReport;
 use plugin_abi::idl::hooks::{ContextSlice, PluginErr};
 
-use crate::core::{counter, packer};
+use crate::core::packer;
 
 pub fn serialize_context(slice: &ContextSlice) -> Result<ContextPackReport, PluginErr> {
-    if slice.budget_only {
-        let _ = counter::count_bpe_tokens(&slice.config.token_budget.tokenizer, "");
-    }
     packer::pack_context_slice(slice)
 }
```