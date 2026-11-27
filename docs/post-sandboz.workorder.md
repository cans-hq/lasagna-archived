```markdown
# WORKORDER — `lasagna-cli` P3 Stabilization & Microkernel Decoupling

**Execution Law:**
- **1 agent = 1 `--scope` = 1 git worktree.** Zero overlapping writes across parallel agents.
- **Wave barriers are hard.** Do not start Wave `N+1` until Wave `N` passes `just bootstrap-verify && just dag-guard && just build`.
- **DAG Law:** `domains/*` and `plugins/*` NEVER import each other. Bind strictly through `contracts/kernel-ir` and `contracts/plugin-abi`.
- **Test Law:** `domains/*/tests/` and `plugins/*/tests/` are **FORBIDDEN** at P3 (`PREMATURE_DOMAIN_TESTS`). Author behavioral tests only in `contracts/*/tests/` and `apps/cli/tests/*.smoke.*`.

---

## Wave 0 — Contracts & Shared ABI (Sequential · Single Owner)
*Must merge first; unblocks Waves 1–2 without breaking workspace compilation.*

### WO-0.1: `contracts/kernel-ir` & `contracts/plugin-abi` (`--scope kernel-ir`, `--scope plugin-abi`)
- **Targets:** `contracts/kernel-ir/lib.rs`, `contracts/kernel-ir/idl/module_ir.rs`, `contracts/kernel-ir/idl/config.rs`, `contracts/plugin-abi/idl/hooks.rs`, `contracts/*/tests/`
- **Tasks:**
  1. Remove `std::fs::read_to_string` from `contracts/kernel-ir/lib.rs::current_branch` (pure IR only; branch comes from `ScopeVerifyHook::head_metadata` / `WorktreePort::head_branch`).
  2. Move `evaluate_target_phase_entry` onto `LifecyclePlugin` trait in `contracts/plugin-abi/idl/hooks.rs`.
  3. Update `ModuleCacheHook::store_modules_batch` signature to accept `(&[(ModuleCacheKey, ParsedModule)])` (or embed key in hook input) so `platform/cache` and `domains/pipeline` use identical cache keys.
  4. Extend `LanguagePlugin` trait so CST parsing / symbol & import extraction live in `lang-*` (or expose `language_id` + `file_extensions` + syntax hooks) rather than `domains/pipeline` hardcoding grammars.
  5. Align `UnitRootRule.from_manifest: bool` with Arch §3.1 (or update `lasagna.yaml` / `cli.wiring.rs` consistently).
  6. Add `contracts/kernel-ir/tests/` and `contracts/plugin-abi/tests/` behavioral suites (required at P3 by `require-behavioral-contract-pass`; zero mocks/fakes).
- **Exit Gate:** `cargo test -p kernel-ir -p plugin-abi --profile min-res` green.

---

## Wave 1 — Kernel & Platform (Parallel · 4 Agents)
*Disjoint crates. Run concurrently in separate worktrees after Wave 0 merges.*

### WO-1.1: `domains/pipeline` (`--scope pipeline`)
- **Targets:** `domains/pipeline/Cargo.toml`, `domains/pipeline/adapters/*`, `domains/pipeline/core/*`, `domains/pipeline/flow/*`
- **Tasks:**
  1. **Strip language/tokenizer leaks:** Remove `tree-sitter-rust`, `tree-sitter-typescript`, `tree-sitter-go`, `tree-sitter-python`, and `tiktoken-rs` from `domains/pipeline/Cargo.toml`. Delete `builtin_language`, `language_of`, `symbol_kind_of_decl`, `import_specifier_of`, `imported_symbols_of`, `expand_use_leaf` from `adapters/fs_workspace.rs`; delegate via `LanguagePlugin`. Delete `footer_token_estimate` `cl100k_base` hardcode and duplicate `build_token_budget_diagnostics` / `build_pragma_fault_diagnostics` (delegate to `ctx-bpe` / `rule-dag-purity`).
  2. **Fix L1/L2 empty-CST bug:** In `flow/run_check.rs::run_static_stages`, stop running CST-capture rules (`RuleTopologyPlugin` stem/clone/phantom rules, `RuleDagPurityPlugin` AST rules) on unparsed `light` modules. Run cheap FS/header/token rules pre-CST, then run all CST-dependent `RulePlugin`s after `collect_cst_modules`.
  3. **Fix `DomainGraph` node/edge mismatch:** In `core/stage_plan.rs::build_domain_graph`, normalize contract nodes (`contracts.<id>` ↔ `<id>`) so contract edges are not silently dropped.
  4. **Remove direct FS I/O in `flow/`:** Replace `std::fs::read_to_string` in `flow/run_check.rs::persist_pass_artifacts` with `WorkspaceReaderPort`.
  5. **Fix baseline & phase hardcodes:** In `core/report_plan.rs::apply_baseline_ratchet`, check `effective_phase_spec` for `rule-topology/freeze-baseline` instead of `phase_rank >= 3`. Include body/capture digests in `normalized_ast_hash` so net-new body slop cannot hide behind unchanged export/import hashes.
  6. **Fix `merged_phase_spec`:** In `core/stage_plan.rs`, merge `phase_overrides` (`max` approval/floor, stricter `write_rules`, union `rules`/`lexical_bans`/`escalate_signed_if`) instead of overwriting.
  7. **Fix `verify_l0_lockfiles`:** Validate `.lasagna/plugins.idx` and SHA-256/lockfile consistency, not just non-empty file size.
- **Negative Invariants:** Zero `std::fs`/`std::env` in `core/` or `flow/`. Zero hardcoded language syntax or phase names.

### WO-1.2: `domains/containment` (`--scope containment`)
- **Targets:** `domains/containment/lib.rs`, `domains/containment/core/*`, `domains/containment/flow/*`, `domains/containment/adapters/*`
- **Tasks:**
  1. **Remove direct `std::fs` from `lib.rs` & `flow/`:** Move `lasagna.yaml` fence reading (`lib.rs::fence_markers`) and `AGENTS.md` reading (`flow/guard_scope.rs::verify_l0_hard_locks`) behind `WorktreePort`.
  2. **Fix wave escalation gap:** Call `phase_escalates_signed` per unit inside `flow/transition.rs::execute_promote_wave`.
  3. **Fix `SchemaChanged` trigger:** Extend `core/scope_guard.rs::has_signed_escalation` to catch `*.sql`, `infra/**`, and `manifest.yaml` `owns_tables`/`reads_tables` diffs.
  4. **Stop wiping ignored files on `demote --restore`:** Replace `git clean -fdx` in `adapters/gix_worktree.rs::checkout_restore` with `git clean -fd` (preserve `.gitignore`d artifacts).
  5. **Remove hardcoded fallback roots:** Derive `scope_allowed_roots` from `UnitScopeSpec` / configured `unit_roots` instead of static `APP_SCOPE_ROOTS`/`DOMAIN_SCOPE_ROOTS`.
- **Negative Invariants:** Never hard-delete violating files; always quarantine via `.lasagna/quarantine/` with `pre_blake3`.

### WO-1.3: `domains/plugin-registry` (`--scope plugin-registry`)
- **Targets:** `domains/plugin-registry/flow/*`, `domains/plugin-registry/core/*`, `domains/plugin-registry/adapters/*`
- **Tasks:**
  1. **Fix `doctor_locked_plugins`:** In `flow/discover.rs::evaluate_doctor_row`, actually invoke `LockfileStorePort::verify_artifact_sha256` / `verify_artifacts_batch` and `check_plugin_abi` (ABI SemVer major match) before reporting `verified`.
  2. **Unblock `plugin fetch`:** Decouple `plugin fetch` from `enforce_offline_runtime` (Arch §7.3: network allowed ONLY in `plugin add|fetch` and `preset add|update`; verification commands stay offline) and implement a real `RemoteFetchPort` adapter alongside `OfflineBlockedFetcher`.
- **Negative Invariants:** Zero `std::fs`/`std::net` in `core/`. Exit `7` on any mutable URI, SHA mismatch, or ABI major mismatch.

### WO-1.4: `platform/cache` & `platform/telemetry` (`--scope cache`, `--scope telemetry`)
*(Can be run as 2 sub-agents: `--scope cache` and `--scope telemetry`)*
- **WO-1.4a (`--scope cache`):**
  - **Targets:** `platform/cache/adapters/fs_store.rs`, `platform/cache/adapters/memory_store.rs`
  - **Tasks:** Wire `ModuleCacheHook::store_modules_batch` to persist under the exact `ModuleCacheKey` passed by `domains/pipeline`; eliminate redundant triple-hashing of `invalidation_triggers`.
- **WO-1.4b (`--scope telemetry`):**
  - **Targets:** `platform/telemetry/adapters/audit_jsonl.rs`, `platform/telemetry/core/sarif.rs`, `platform/telemetry/core/screens.rs`, `platform/telemetry/core/footer.rs`
  - **Tasks:** Route `render_screen_output` / `render_envelope_output` SARIF format through `core/sarif.rs::render_sarif_2_1_0` so `CWE`/`SOC2`/`ISO27001` taxonomies are emitted (delete `collect_sarif_results` ad-hoc JSON builder). Deduplicate `exit_precedence_rank` and `hex_id` across `screens.rs` and `footer.rs`.

---

## Wave 2 — Built-In Plugins (Parallel · 6 Agents)
*All plugins are mutually independent (`plugins/*` DAG law). Run concurrently after Wave 0 merges.*

### WO-2.1: `plugins/lifecycle-sdd` (`--scope lifecycle-sdd`)
- **Targets:** `plugins/lifecycle-sdd/lib.rs`, `plugins/lifecycle-sdd/core/schema.rs`, `plugins/lifecycle-sdd/lifecycle-sdd.flow.rs`
- **Tasks:**
  1. Implement `evaluate_target_phase_entry` via the `LifecyclePlugin` trait (remove inherent-method bypass).
  2. Fix `core/schema.rs::merge_sdd_5_schema` to merge `phase_overrides` per Arch §5.2 (`max` approval & `min_upstream_phase`, stricter `write_rules`, set union for `rules`/`lexical_bans`/`escalate_signed_if`) instead of overwriting preset defaults.
  3. Enforce monotonic tightening on `rules` and `write_rules` when `enforce_monotonic_tightening: true` (`CONFIG_RELAXATION_DENIED`).

### WO-2.2: `plugins/rule-topology` (`--scope rule-topology`)
- **Targets:** `plugins/rule-topology/core/*`, `plugins/rule-topology/assets/rules.json`
- **Tasks:**
  1. Implement `namespaces.forbidden_targets` (`source`, `pattern`, `except`, `severity`) evaluator.
  2. Implement `reject_symlinks_and_hardlinks`, `case_insensitive_collision_check`, and `PREMATURE_TESTS` / `PREMATURE_DOMAIN_TESTS` L1 file-path checks (not just in `justfile`).
  3. Fix `rule_of_three_clones` to honor `plugins_config.rule-topology.rule_of_three` (`enabled`, `min_domains`, `min_ast_nodes`), strip `#` and `/* */` comments, and exclude trivial constructors/error propagation.
  4. Fix `phantom_ownership_claims` to match flat-layout adapters (`*.adapters.*`) and use `UnitCtx` instead of raw `cfg.get("units")`.
  5. Fix `ZERO_LOC_FILE_FORBIDDEN` to detect 0-LOC comment-only/empty files across all mapped files.

### WO-2.3: `plugins/rule-dag-purity` (`--scope rule-dag-purity`)
- **Targets:** `plugins/rule-dag-purity/lib.rs`, `plugins/rule-dag-purity/core/dag.rs`, `plugins/rule-dag-purity/core/purity.rs`
- **Tasks:**
  1. Fix `is_test_root` in `core/dag.rs` (`trim_end_matches("/**")` after `trim_start_matches("*/")` so `"*/tests/**"` actually matches `*/tests/*`).
  2. Implement `PhaseSpec.lexical_bans` evaluation.
  3. Fix `untyped_escape_hatches` to honor `params.banned` / `params.allow` and detect TS `any` / `as any`, Python `Any`, Go `any`/`interface{}`.
  4. Fix `transparent_alias` for TS (`type`/`export type`) and `stub_rules` for Go `panic(...)` + non-hardcoded layer matching via `active.target`.
  5. Fix `RuleDagPurityPlugin::target_layer()` / pipeline registration so AST purity rules execute post-CST (`L3`) rather than on empty `light` modules at `L2`.

### WO-2.4: `plugins/ctx-bpe` (`--scope ctx-bpe`)
- **Targets:** `plugins/ctx-bpe/core/packer.rs`, `plugins/ctx-bpe/core/counter.rs`, `plugins/ctx-bpe/lib.rs`
- **Tasks:**
  1. Fix `referenced_crates` in `core/packer.rs` to match TS/Go/Python import specifiers (`.`, `/`, `@pkg`), not only Rust `::`.
  2. Fix `write_boundary` to iterate `slice.lifecycle_schema.phases` by `rank` instead of synthesizing `PhaseId(format!("P{step}"))`.
  3. Ensure `CtxBpePlugin` is the single source of truth for L2 token-budget diagnostics (eliminating duplication with `domains/pipeline`).

### WO-2.5: Language Plugins (`--scope lang-rust`, `--scope lang-typescript`, `--scope lang-go`, `--scope lang-python`)
*(Can run as 1 agent or 4 parallel per-plugin agents)*
- **Targets:** `plugins/lang-*/core/*`, `plugins/lang-*/adapters/*`, `plugins/lang-*/assets/*.scm`
- **Tasks:**
  1. Deduplicate the 4 ad-hoc YAML/filesystem walkers (`fs_gomod.rs`, `fs_pyproject.rs`, `fs_tsconfig.rs`, `fs_cargo.rs`) — read `.lasagna/cache/snapshot.json` via shared `WorkspaceSnapshot` schema with `ignore`-backed bounded fallback.
  2. Add `mod_item` / `#[path = "..."]` capture + resolution in `lang-rust/assets/rust.scm` and `lang-rust/core/resolver.rs` so `flat` Rust units (`{unit}.{layer}.rs`) resolve edges in `DomainGraph` and reachability BFS.
  3. Implement `LanguagePlugin` CST/import parsing hooks defined in `WO-0.1` inside each `lang-*` plugin.
  4. Fix `lang-go` `stale_feature_flag_gate` and `lang-rust` `unused_dependency_gate` parity with `Cargo.toml` / `go.mod`.
  5. Add `any` / `interface{}` / `type_alias_declaration` captures to `typescript.scm`, `python.scm`, `go.scm` for `no-untyped-escape-hatches` and `no-transparent-alias`.

---

## Wave 3 — P2→P3 Feature Completion & CLI Thinning (Parallel · 3 Agents)
*Run after Waves 1 & 2 merge.*

### WO-3.1: `plugins/cmd-scaffolder` (`--scope cmd-scaffolder`)
- **Targets:** `plugins/cmd-scaffolder/Cargo.toml`, `plugins/cmd-scaffolder/core/*`, `plugins/cmd-scaffolder/adapters/*`, `plugins/cmd-scaffolder/cmd-scaffolder.flow.rs`, `plugins/cmd-scaffolder/manifest.yaml`
- **Tasks:**
  1. Add `minijinja` to workspace `Cargo.toml` and `plugins/cmd-scaffolder/Cargo.toml`.
  2. Implement `repo_map::render_repo_map`, `build_init_report` (2PC `init` per Arch §8.7), `plan_domain_add`, `plan_contract_cmd` (`add`, `extract`), and `plan_preset_cmd` (`add`, `update`, `list`, `validate`).
  3. Implement `FsScaffolderAdapter` (`.lasagna/.lock` + `.lasagna/tmp/` atomic staging) and `FakeScaffolderAdapter` (for P4 unit tests).
  4. Promote `cmd-scaffolder` `P2 -> P3` once green.

### WO-3.2: `apps/mcp-server` (`--scope mcp-server`)
- **Targets:** `apps/mcp-server/Cargo.toml`, `apps/mcp-server/mcp-server.routes.rs`, `apps/mcp-server/mcp-server.wiring.rs`, `apps/mcp-server/manifest.yaml`
- **Tasks:**
  1. Wire `contracts/kernel-ir`, `contracts/plugin-abi`, `domains/*`, `platform/*`, and `plugins/*` in `Cargo.toml`.
  2. Implement `resolve_transport` (`--stdio` / `--sse <addr>`), `list_tool_definitions` (core + dynamic `cmd-*`), and `dispatch_tool_call` (`lasagna_check`, `lasagna_ctx`, `lasagna_promote`, `lasagna_sweep`, `lasagna_contract_diff`, `lasagna_contract_pin`).
  3. Promote `mcp-server` `P2 -> P3` once green.

### WO-3.3: `apps/cli` (`--scope cli`)
- **Targets:** `apps/cli/Cargo.toml`, `apps/cli/cli.routes.rs`, `apps/cli/cli.wiring.rs`, `apps/cli/tests/*.smoke.rs`
- **Tasks:**
  1. Move `assemble_snapshot`, `git_inventory_files`, `enforce_yaml_strict`, and `ControlFiles` scanning out of `cli.wiring.rs` into `domains/pipeline` / `domains/containment` adapters.
  2. Make `persist_snapshot` atomic (`tempfile` + `sync_all` + `persist`).
  3. Mount `CtxBpePlugin` and `CmdScaffolderPlugin`; remove all `p2_refusal` stubs; wire `init`, `scaffold`, `domain`, `preset`, `mcp`, `dispatch_builtin_command`, `contract <add|extract|pin>`, `plugin <add|update|remove|fetch>`, and `check --tokens/--all/--frozen`.
  4. Update `lasagna.yaml` to include `"packages/*"` in `topology.units.unit_roots` and resolve `platform/telemetry/tests/screen_parity.rs` phase placement.
  5. Add real-binary E2E smoke tests in `apps/cli/tests/usage.smoke.rs` covering every fixed invariant (`L1/L2` CST rules, `DomainGraph` contract edges, `phase_overrides` merge, `forbidden_targets`, SARIF taxonomies, `plugin doctor`).

---

## Global Merge Verification (After Wave 3)
```bash
just bootstrap-verify
just dag-guard
just build
just test
cargo run --profile min-res -p app-cli -- check --scope global --strict
```
```
