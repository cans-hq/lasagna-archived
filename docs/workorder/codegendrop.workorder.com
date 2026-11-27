
# `workorder.md` — Parallel Architectural Cleanup & De-Overengineering (4 Agents)

> **Zero-Context Rules (Read First — Every Agent):**
> 1. This is a Rust Cargo workspace (`lasagna-cli`). Crates use `[lib] path = "lib.rs"` directly at unit root (NO `src/`).
> 2. **Hard DAG Law:** `domains/*` and `plugins/*` MUST NEVER depend on each other (`just dag-guard` enforces this). All cross-unit types/traits live in `contracts/kernel-ir` and `contracts/plugin-abi`.
> 3. **Module Visibility:** `domains/*/lib.rs` exports `pub mod flow;` and `pub mod adapters;` ONLY (`core/` and `ports/` stay crate-private).
> 4. **Hard Bans:** Zero `0-LOC` files, zero `.gitkeep`, zero YAML anchors/aliases (`&`/`*`), zero `sh -c`/`bash -c`/`cmd /c`, zero `std::fs`/`std::net`/`std::env`/`unsafe`/`unwrap()` in `core/`.
> 5. **Strict File Fence:** Edit **ONLY** paths listed under your Agent section. Do **NOT** touch another agent's files.
> 6. **Verification (after all 4 agents complete):** `just dag-guard && just build && just test` (profile `min-res`).

---

## Shared Target ABI / IR Contract (All 4 Agents Code Against This)

Agent 1 implements these exact signatures in `contracts/*`; Agents 2, 3, and 4 program against them immediately without waiting:

1. **Removed from `contracts/plugin-abi/idl/hooks.rs` & `lib.rs`:**
   - Remove `CodegenPlugin` trait.
   - Remove `pub mod lang_text;` from `contracts/plugin-abi/lib.rs` and delete `contracts/plugin-abi/idl/lang_text.rs`.
   - Remove `DemoteMode::Restore` and `DemoteOpts { forced: bool }` restore fields if unused; keep `pub enum DemoteMode { Soft { cascade: bool } }`.

2. **Typed `RulePlugin` in `contracts/plugin-abi/idl/hooks.rs` (replaces untyped `serde_json::Value`):**
   ```rust
   pub struct RuleEvalInput<'a> {
       pub snapshot: &'a WorkspaceSnapshot,
       pub graph: &'a DomainGraph,
       pub import_edges: &'a [ImportEdge],
   }

   pub trait RulePlugin: Send + Sync {
       fn target_layer(&self) -> PipelineLayer;
       fn evaluate(&self, batch: &[ParsedModule], input: &RuleEvalInput<'_>) -> Vec<Diagnostic>;
   }
   ```

3. **Language-agnostic pragma & import hooks on `LanguagePlugin` (`contracts/plugin-abi/idl/hooks.rs`):**
   - `symbol_kind_of_decl`, `import_specifier_of`, `imported_symbols_of` are required trait methods (no default `lang_text` impls in `plugin-abi`).
   - Add:
     ```rust
     fn extract_inline_pragmas(&self, source: &str, fallback_until: &PhaseId) -> Vec<InlinePragma>;
     ```

4. **Canonical `SyncPlugin` (`contracts/plugin-abi/idl/hooks.rs`):**
   - `SyncPlugin` owns both `render_fence(&self, map: &RepoMapSummary) -> String` and `render_repo_map(&self, map: &RepoMapSummary) -> String` and `inject_fence(&self, existing: &str, body: &str) -> String`.

5. **Removed from `contracts/kernel-ir/idl/`:**
   - Remove `CodegenViolationRow`, `CodegenReport`, `ScreenPayload::Codegen`, `CodegenExemptionConfig`, `ExemptionsConfig`, `RemotePluginsConfig` from `kernel-ir/idl/{reports,config}.rs`.
   - Remove `PluginIndex`, `IndexedCommandSpec`, `LockfilePluginEntry` from `kernel-ir/idl/workspace.rs` (keep `LockedPreset` / `LockfilePresetEntry` / `LockfileManifest` without `plugins` fetch fields).
   - Add `pub fn phase_rank(&self, id: &PhaseId) -> Option<u32>` on `LifecycleSchema` (already `rank_of`) and `pub fn initial_phase(&self) -> &PhaseId`. Remove `schema_phase_rank` JSON walking helper.

---

## Agent 1 — Contracts, Root Config, CI & Dead-Subsystem Pruning

**Owned Paths (WRITE ONLY HERE):**
- `Cargo.toml`
- `justfile`
- `.github/workflows/ci.yml`
- `lasagna.yaml`
- `lasagna.lock`
- `REPO_MAP.md`
- `docs/lasagna-cli.architecture.md`
- `contracts/kernel-ir/**`
- `contracts/plugin-abi/**`
- `plugins/codegen-idl/**` *(DELETE entire directory)*
- `domains/plugin-registry/**` *(DELETE entire directory)*

**Tasks:**
1. **Delete `plugins/codegen-idl` and `domains/plugin-registry`:**
   - Remove both directories completely.
   - Remove `"plugins/codegen-idl"` and `"domains/plugin-registry"` from root `Cargo.toml` `[workspace].members`.
   - Remove `codegen-idl` and `plugin-registry` rows from `REPO_MAP.md` (and `lasagna.yaml#plugins.builtin_enabled`).
2. **Apply Shared Target ABI/IR Changes:**
   - Update `contracts/kernel-ir/**` and `contracts/plugin-abi/**` to match the Shared Target Contract above.
   - Remove `codegen` exemption block from `lasagna.yaml` (`topology.exemptions`) and `plugins.remote` / `plugins.index_cache` / `plugins.builtin_enabled` entries for `codegen-idl`.
3. **Fix `justfile` and `.github/workflows/ci.yml`:**
   - Delete `test-plan-lint`, `lint_py`, `test-plan-index`, `index_py` from `justfile` (they reference nonexistent `docs/test-plan/` and block `bootstrap-verify` + CI).
   - Keep `bootstrap-verify` checking symlinks, hardlinks, `.gitkeep`, 0-LOC files, case collisions, `AGENTS.md` fences, `manifest.yaml` validity, and YAML strict anchors.
   - Remove `P0-P2` test bans / `unit tests/ forbidden below P4` shell checks from `bootstrap-verify` (tests belong wherever suites live, without artificial phase bans).
4. **Simplify `lasagna.yaml` Lifecycle Rules:**
   - Remove deleted/heuristic rules from `lifecycle.phase_overrides`: `stub-only-impl`, `stubs-with-sentinels`, `max-stubs-per-file`, `no-premature-tests`, `no-premature-domain-tests`, `rule-of-three-clones`, `no-unbounded-queries`, `require-bounded-io`, `require-idempotent-mutations`, `no-high-cardinality-labels`, `no-insecure-dev-shortcuts`, `no-silent-resilience`, `require-pinned-dependencies`.
   - Fix `plugins_config`: remove `max_pragma_horizon_phases` / `non_suppressible_rules` split ambiguity by placing a single clean `plugins_config.rules` or matching `rule-dag-purity` + `rule-topology` identically.
   - Fix `bootstrap-verify` / `lasagna.yaml` `P3` `PhaseSpec` so `lasagna check` on this repo passes clean.

**Negative Invariants:**
- Do NOT edit `domains/pipeline/**`, `domains/containment/**`, `platform/**`, `plugins/*` (other than deleting `plugins/codegen-idl`), or `apps/**`.

Hand this to **Agent 1**. Add `docs/lasagna-cli.architecture.md` to Agent 1's owned paths.

Here are the exact surgical cuts and replacements for `docs/lasagna-cli.architecture.md`:

---

### 1. Section 2.1 — Full Repository Tree
* **Delete:**
  ```text
  │   ├── codegen-idl/             # Strict IDL codegen for Protobuf/OpenAPI/JSON Schema
  ```

### 2. Section 3.1 — `WorkspaceSnapshot` & IR
* **In `LayerKind` enum:** Delete `Gen`. Contract layers become `[idl, tests]`.
* **In `TopologyConfig`:** Delete `pub exemptions: Option<ExemptionsConfig>,`. Delete `ExemptionsConfig` and `CodegenExemptionConfig` structs.
* **In `contracts/manifest.yaml` rules:** Delete:
  > *"Generated contract code (`contracts/*/gen/**`) MUST NEVER be hand-edited; regenerate via `lasagna contract codegen <id> --strict`."*

### 3. Section 4.1 — Core Reserved Commands
* **In `lasagna contract` row:**
  * **Change title/flags:** From `lasagna contract <add|extract|diff|codegen|pin>` to `lasagna contract <add|extract|diff|pin>`.
  * **Delete:** `codegen <id> [--strict];` and the words `run strict IDL codegen (contracts/*/gen/),`.
  * **Remove from Orchestrated Domains:** `codegen-idl`.

### 4. Section 5.1 — Topology & Whitelist Engine
* **File caps:** Strip `contracts/*/gen/**` and `codegen.paths` exemptions:
  * Change: *"contract_max (8 non-generated files, excluding contracts/\*/tests/\*\*, contracts/\*/gen/\*\*, and topology.exemptions.codegen.paths)"*  
    To: *"contract_max (8 specification files in `contracts/<id>/idl/`, excluding `contracts/<id>/tests/**`)"*.
* **Delete paragraph completely:**
  > ~~*Codegen Exemption & Tamper Parity: Paths matching `topology.exemptions.codegen.paths` are exempt from AST cyclomatic, token caps, and (when `bypass_depth: true`) `max_depth`; verified by `blake3(idl_bytes || gen_bytes)` parity and clean temp-dir `codegen` diff in L4/CI.*~~

### 5. Section 7.1 & 7.2 — Plugin ABI & Hooks
* **Section 7.1:** Remove `plugins/codegen-idl` from built-in list.
* **Section 7.2:** Delete trait `CodegenPlugin`:
  ```rust
  // DELETE:
  pub trait CodegenPlugin {
      fn compile_idl(&self, idl_path: &Path, out_dir: &Path, strict: bool) -> Result<CodegenReport, PluginErr>;
      fn supported_idls(&self) -> Vec<String>;
  }
  ```
  Reduce the *"Seven Extension Hooks"* to **Six Extension Hooks** (`LanguagePlugin`, `RulePlugin`, `ContractDiffHook`, `LifecyclePlugin`, `ContextPlugin`, `SyncPlugin`, `CommandPlugin`).
* **Section 7.3:** In Step 3 (`EXECUTE`), delete `codegen-*` from the hook dispatch list.

### 6. Section 9.1 — Lifecycle SDD Table
* **`P1` and `P2` rules column:** Remove `exclude: "contracts/*/gen/**"` from `no-function-bodies`, `no-branching-or-defaults`, and `no-untyped-escape-hatches`. Target is cleanly `contracts/**` (excluding `contracts/*/tests/**`).

---

### Workorder Update
In `workorder.md`, add `docs/lasagna-cli.architecture.md` to **Agent 1**'s file ownership:

## Agent 1 — Contracts, Root Config, Spec, CI & Dead-Subsystem Pruning

**Owned Paths (WRITE ONLY HERE):**
- `Cargo.toml`
- `justfile`
- `.github/workflows/ci.yml`
- `lasagna.yaml`
- `lasagna.lock`
- `REPO_MAP.md`
- `docs/lasagna-cli.architecture.md`   <-- ADDED
- `contracts/kernel-ir/**`
- `contracts/plugin-abi/**`
- `plugins/codegen-idl/**` (DELETE)
- `domains/plugin-registry/**` (DELETE)
```

---

## Agent 2 — Microkernel Domains (`pipeline`, `containment`) & `platform/*`

**Owned Paths (WRITE ONLY HERE):**
- `domains/pipeline/**`
- `domains/containment/**`
- `platform/cache/**`
- `platform/telemetry/**`

**Tasks:**
1. **Purge Microkernel Leaks in `domains/pipeline`:**
   - `adapters/fs_snapshot.rs`: Stop parsing `P<digits>` (`phase_rank_of`) or hardcoding `"P0"` / `EXTERNAL_CONTRACT_PHASE`. Use `LifecycleSchema::initial_phase` and `schema.rank_of(&phase)` from `contracts/kernel-ir`. Remove `Command::new("git")` (`git_inventory_files`)—accept inventory via `ScopeVerifyHook::tracked_paths` or `ignore::WalkBuilder` without shelling out to `git`.
   - `adapters/file_stage.rs`: Remove hardcoded `//` / `#` comment scanning (`is_comment_line`, `scan_inline_pragmas`, `phase_like`). Delegate pragma extraction to `LanguagePlugin::extract_inline_pragmas`.
   - `adapters/fs_workspace.rs`: Remove hardcoded `./`, `mod.rs`, `index.ts` import resolution (`resolve_relative_import`, `module_closure_hash`) from `RayonTreeSitterPool`; resolve transitive hashes using `ImportEdge`s returned by `LanguagePlugin::resolve_imports`.
   - `flow/run_check.rs`: Remove `std::fs::metadata(root.join(".git"))` in `is_main_worktree`; query via `ScopeVerifyHook`.
   - `flow/stage_dispatch.rs`: Replace `global_rule_config` JSON serialization with `RuleEvalInput { snapshot, graph, import_edges }` passed directly to `RulePlugin::evaluate`.
   - `core/report_plan.rs`: Remove hardcoded `"zero-baselined-debt"` / `"freeze-baseline"` / `"HARD_LOCK"` / `"ZERO_LOC"` / `"stub"` string matching; read rule/exit metadata from `Diagnostic` and `PhaseSpec` cleanly. Remove `build_repo_map_markdown` duplication (rely on `SyncPlugin::render_repo_map`).
2. **Consolidate `verify_target_phase` for Wave Promote:**
   - Extend `domains/pipeline/flow/verify_promote.rs` with `verify_wave_target_phase(...)` so `apps/cli` no longer duplicates simulation logic.
3. **Strip Overengineering in `domains/containment`:**
   - `adapters/gix_worktree.rs` & `flow/transition.rs`:
     - Delete `SshSignerAdapter` (`ssh-add -L`, `ssh-keygen -Y sign/verify` temp-file ceremony). Keep `SignerVerifyPort` minimal (manifest atomic batch write + optional explicit signature file presence check if configured, no subprocess `ssh-keygen` theater).
     - Delete `demote --restore` destructive code-wiping (`checkout_restore`, `purge_post_anchor_files`, `git checkout`/`git rm`/`git clean` chains). `execute_demote` performs `--soft` phase/anchor transitions only.
     - Remove duplicate `inject_fence` logic from `gix_worktree.rs` (`sync_harnesses_batch` writes pre-rendered bodies passed from `SyncPlugin`).
     - Replace hand-rolled `atomic_write` loops with `tempfile::NamedTempFile::persist` (in both `pipeline` and `containment`).
     - Keep `.lasagna/.lock` strictly on `File::try_lock()` without unlinking the lockfile.
4. **Fix `platform/telemetry` & Gut `platform/cache`:**
   - `platform/telemetry/adapters/audit_jsonl.rs`: Fix `write_report_atomic` `max_bytes` overflow—never wrap JSON/SARIF in `{"truncated": true, "payload": "..."}` (which breaks SARIF 2.1.0 and `CheckReport` schemas). Truncate diagnostic items array cleanly or truncate text output only.
   - `platform/telemetry/core/footer.rs`: Ensure `CheckReport.footer` always enforces the 250-token budget before serialization (`agent-json` included), not only inside `LasagnaAgentScreenEnvelope`.
   - `platform/cache`: Remove unused `ParsedModule` `bincode` disk cache machinery; keep only lightweight in-memory / lifecycle schema caching if needed (or minimal no-op `ModuleCacheHook` until benchmarks justify disk IR).

**Negative Invariants:**
- Do NOT import `plugins/*` or another `domains/*` crate.
- Do NOT edit `contracts/*`, `plugins/*`, `apps/*`, or root config files.

---

## Agent 3 — Plugins Consolidation & Heuristic/Choreography Purge

**Owned Paths (WRITE ONLY HERE):**
- `plugins/rule-topology/**`
- `plugins/rule-dag-purity/**`
- `plugins/lang-rust/**`
- `plugins/lang-typescript/**`
- `plugins/lang-go/**`
- `plugins/lang-python/**`
- `plugins/lifecycle-sdd/**`
- `plugins/ctx-bpe/**`
- `plugins/cmd-scaffolder/**`
- `plugins/sync-harnesses/**`

**Tasks:**
1. **Migrate `RulePlugin` Impls to Typed `RuleEvalInput`:**
   - Update `plugins/rule-topology/lib.rs`, `plugins/rule-dag-purity/lib.rs`, and `plugins/ctx-bpe/lib.rs` to implement `evaluate(&self, batch: &[ParsedModule], input: &RuleEvalInput<'_>)`.
   - Delete all untyped `serde_json::Value` config-walking (`cfg.get("units")...`, `schema_phase_rank`) from `rule-topology/core/*`, `rule-dag-purity/core/*`, and `ctx-bpe/core/*`. Read directly from `input.snapshot`, `input.graph`, and `input.import_edges`.
2. **Purge Heuristic Lints & Clone Hashing (`rule-dag-purity` & `rule-topology`):**
   - In `plugins/rule-dag-purity/core/purity.rs` & `assets/rules.json`: Delete `unbounded_queries`, `bounded_io`, `idempotent_mutations`, `high_cardinality_labels`, `insecure_dev_shortcuts`, `silent_resilience`, `stub_rules` (`stub-only-impl`, `max-stubs-per-file`), `premature_tests`, `premature_test_asts`. Keep structural boundary rules: cross-domain imports, Tarjan SCC cycles, legacy import contagion, core purity (`CORE_IMPURE_CALL`, `CORE_IMPURE_SIGNATURE`), SQL table ownership, `NO_SILENT_SLOP`, `EXPORT_ALIASING_FORBIDDEN`, `FLOW_PURITY_LEAK`, `ERROR_ERASURE`, `IO_IN_LOOP_DETECTED`, `REACHABILITY_BFS`, `DEAD_EXPORT`.
   - In `plugins/rule-topology/core/whitelist.rs`: Delete `rule_of_three_clones` (FNV alpha-normalizer). Unify `plugins_config` lookup and validate all inline pragmas cleanly.
3. **Fix Language Plugins (`lang-{rust,typescript,go,python}`):**
   - Implement `symbol_kind_of_decl`, `import_specifier_of`, `imported_symbols_of`, and `extract_inline_pragmas` locally in each `lang-*` plugin (migrating language-specific logic out of deleted `contracts/plugin-abi/idl/lang_text.rs`).
   - `lang-*/core/delegate.rs`: Gate `unused_dependency_gate` and `stale_feature_flag_gate` strictly on whether `PhaseSpec.rules` activates them (not hardcoded rank). Remove `=` exact-SemVer requirement from `lang-rust` (`unpinned_dependency_gate`)—standard Cargo SemVer pins (`"1.10.0"`) are valid when `Cargo.lock` exists.
   - Deduplicate `Cargo.toml` / `pyproject.toml` parsing using `cargo_toml` crate (for Rust) and one shared module parser per language crate.
4. **Simplify `plugins/lifecycle-sdd`:**
   - Remove `stub-only-impl`, `no-premature-tests`, `no-premature-domain-tests`, and `DemoteMode::Restore` code paths in `core/schema.rs` and `core/planner.rs`. Allow unit tests at any phase (`>= P0` or `>= P3` without blocking `P3` domain unit tests).
5. **Fix `plugins/ctx-bpe`:**
   - `core/packer.rs`: Fix `ContextTier::Auto` degradation order (`full -> used -> sigs`). Fix `tier_c_signature` to strip Python colon-indented function bodies (`def ...:` -> `pass`) using `tree-sitter-python` instead of failing whenever `{` is absent. Honor `context_packing` booleans (`strip_unreferenced_symbols`, `strip_private_impls`, `tier_fallback`).
6. **Consolidate `sync-harnesses` & Fix `cmd-scaffolder` `init`:**
   - `plugins/sync-harnesses`: Implement `render_repo_map`, `render_fence`, `inject_fence` cleanly—rendering active phase matrix + `REPO_MAP.md` table + `lasagna check` loop (`ARCH §8.2`).
   - `plugins/cmd-scaffolder`: Delete duplicate `render_repo_map`, `render_init_fence_body`, and `inject_fence` (call or match canonical format; never duplicate). Fix `build_init_report` / `run_init_flow` so `lasagna init` generates a valid `lasagna.yaml`, `lasagna.lock`, and `.lasagna/baseline.json` on an **empty repo with no prior `lasagna.yaml`**. Replace `unsafe { libc::flock }` + `fs::remove_file(LOCK_REL)` in `fs_scaffolder.rs` with `File::try_lock()` (no unlink) and `tempfile::NamedTempFile::persist`.

**Negative Invariants:**
- Do NOT import `domains/*` or another `plugins/*` crate.
- Do NOT edit `contracts/*`, `domains/*`, `platform/*`, `apps/*`, or root config files.

---

## Agent 4 — Applications (`apps/cli` & `apps/mcp-server`)

**Owned Paths (WRITE ONLY HERE):**
- `apps/cli/**`
- `apps/mcp-server/**`

**Tasks:**
1. **Unwire Deleted Crates (`codegen-idl`, `plugin-registry`):**
   - Remove `plugin-codegen-idl` and `domain-plugin-registry` from `apps/cli/Cargo.toml` and `apps/mcp-server/Cargo.toml`.
   - Remove `codegen` subcommand arm from `apps/cli/cli.wiring.rs` (`run_contract_command`).
   - Remove `verify_l0_registry`, `run_plugin_command` (`add/update/remove/fetch/doctor`), and the dead `lasagna x` external plugin dispatch stub (`run_plugin_external_command`) from `cli.wiring.rs` and `cli.routes.rs` (plus `Plugins` / `Mcp` cleanup where applicable).
   - Remove `.lasagna/plugins.idx` lookup and `parse_locked_source_uri` from `apps/mcp-server/mcp-server.{wiring,workers}.rs`.
2. **Fix `lasagna init` Bootstrap Flow (`apps/cli`):**
   - `run_init_command` in `cli.wiring.rs` MUST NOT require `prepare(root)` / existing `lasagna.yaml` to run. When `lasagna.yaml` is absent, pass `None` / synthesized default `WorkspaceSnapshot` with `repo_root = root` into `CmdScaffolderPlugin::run`, then run a verification `check` post-commit (`ARCH §8.7` step 7).
3. **Deduplicate & Align `apps/cli` Commands:**
   - Replace inline `verify_wave_before_promote` in `cli.wiring.rs` with a call to `domain_pipeline::flow::verify_promote::verify_wave_target_phase` (owned by Agent 2).
   - Update `run_demote_command` / `cli.routes.rs` to remove `--restore` flag (soft phase demotion only).
   - Wire `--page` and `--limit` cleanly across list/diagnostic commands or reject them consistently where not supported.
   - Pass `FsCacheStore` (if retained) or remove dead `None` cache inconsistency between `check` and `ctx`.
4. **Fix `apps/mcp-server` Concurrency & Feature Parity:**
   - **Fix SSE deadlock (`mcp-server.routes.rs`):** Spawn a dedicated `std::thread::spawn` for `handle_sse_stream` (and `handle_message`) in `run_sse` so a connected `GET /sse` client never blocks `TcpListener::incoming()` from accepting `POST /message`.
   - **Wire `FsWorkspaceWriter` into `tool_check` (`mcp-server.workers.rs`):** Pass `Some(&writer)` into `PipelinePorts::new` so MCP `lasagna_check` refreshes `REPO_MAP.md` / syncs harnesses / validates `--strict` identically to CLI `lasagna check`.
   - **Support `wave` in `tool_promote` (`mcp-server.promote.rs`):** Call `verify_wave_target_phase` + `execute_promote_wave` when `wave` arg is supplied, and return structured `PromoteReport` JSON instead of flat error strings.
   - Update `apps/cli/tests/*.smoke.rs` if any smoke test references removed `codegen`, `plugin`, `--restore`, or `RulePlugin` signatures.

**Negative Invariants:**
- Do NOT edit `contracts/*`, `domains/*`, `platform/*`, `plugins/*`, or root config files.
- Keep `apps/cli` and `apps/mcp-server` as thin composition/transport roots—zero business logic in `routes`/`wiring`.

---

## Merge & Post-Run Checklist (Orchestrator)
Once all 4 agents finish:
1. Run `just dag-guard` — confirm zero cross-domain or cross-plugin dependencies.
2. Run `just build` (`cargo check --workspace --profile min-res`) — resolve any minor signature mismatches between agents.
3. Run `just test` (`cargo test --workspace --profile min-res`).
4. Run `cargo run --profile min-res -p app-cli -- check --strict` against this repository.
