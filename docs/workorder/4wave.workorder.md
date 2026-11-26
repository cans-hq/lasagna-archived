```markdown
# workorder.md — P3 Stabilization, Option B (Drop Sandbox) & All-P3 Cutover

**Target:** Zero `P2` stubs, zero silent-green L1–L3 blind spots, `domains/sandbox` removed (Option B), all active Rust units at `P3`.  
**Non-goals:** `frontend/web` and `infra/runtime` stay `P0` until code is authored.

---

## Wave 0 — Option B (Kill `domains/sandbox`) & Fix Broken CI/Test Targets

- [ ] **0.1 Delete `domains/sandbox/`**
  - Remove `domains/sandbox/**` from disk.
  - Remove `"domains/sandbox"` from root `Cargo.toml#workspace.members`, `apps/cli/Cargo.toml`, and `REPO_MAP.md`.
- [ ] **0.2 Strip sandbox/stdio wire from `contracts/*`, `lasagna.yaml`, `justfile`, spec**
  - `contracts/plugin-abi/idl/wire.rs`: drop stdio plugin RPC structs (`InitRequest`, `PluginManifest`, `BatchRuleEval*`, `CommandExec*`, `SemanticEval*`, `LifecycleEval*`, `ContextSerialize*`, `SyncRender*`, `CodegenCompile*`, `ResolveImports*`).
  - `contracts/kernel-ir/idl/{config,workspace}.rs`: remove `SandboxConfig`, `ExternalPluginConfig`, `PlatformTriple`, `platform_binaries`, `CapabilitySpec`.
  - `lasagna.yaml` & `docs/examples/lasagna.yaml`: remove `plugins.sandbox`, `plugins.external_enabled`, and leftover allowlist clutter (`workorder.md`, `11-20.workorder.md`, `ROADMAP.md`, `repomix.config.json`, `patch/**` unless actively retained).
  - `apps/cli/cli.wiring.rs`: remove `OsStdioSandbox` / `SandboxPorts`; route `run_external_command` to built-in `CommandPlugin`s only.
  - `domains/plugin-registry`: keep preset URI/SHA pinning (`lasagna.lock#presets`) + built-in command index (`plugins.idx`); remove `platform_binaries`, `CapabilitySpec` enforcement, and stdio binary download/doctor checks.
  - `docs/lasagna-cli.architecture.md` & `justfile`: remove `domains/sandbox` (§2.1), `Hostile / Buggy Plugin` (§0.3), `Plugin Sandbox`/`Timeout Termination` (§0.4), §7.3B, §7.4, §7.5, `hostile_buggy_plugin`, `PLUGIN_PROCESS_TIMEOUT`.
- [ ] **0.3 Fix missing Cargo test targets & `docs/test-plan/`**
  - Author `apps/cli/tests/usage.smoke.rs` and `platform/telemetry/tests/screen_parity.rs` (both declared in `Cargo.toml`, currently missing on disk).
  - Create `docs/test-plan/harness.json` and `docs/test-plan/scenarios/*.json` covering all rules, quadrants (`TP`, `TN`, `FP_guard`, `FN_evasion`), threat vectors, exits `0..7`, and 4 languages so `just test-plan-lint` and `just bootstrap-verify` pass.

---

## Wave 1 — Fix Silent-Green L1–L3 Pipeline & Rule Engine Bugs

- [ ] **1.1 Fix L1/L2 blind spots on unparsed `light` modules (`domains/pipeline/flow/run_check.rs`, `plugins/rule-*`)**
  - Stop running CST-dependent rules on `light` modules (which have empty `captures`, `exports`, `raw_imports`).
  - Move `RuleDagPurityPlugin` (`evaluate_purity`) to `PipelineLayer::L3` (or run `collect_cst_modules` prior to CST purity/topology checks), and split `RuleTopologyPlugin` lexical/FS checks (`L1`) from CST checks (`semantic-stem-evasion`, `rule-of-three-clones`, `zero-phantom-ownership`, `nested-barrel` -> `L3`).
- [ ] **1.2 Fix `plugins/rule-topology`**
  - Compile real regexes for `topology.banned_patterns` in `whitelist.rs` (fixes `_v\d+` literal string bug on both filenames and AST identifiers).
  - Implement normalized AST-subtree hashing (`>= 40` nodes) in `rule_of_three_clones` (replaces whitespace-split text diffing) and gate per unit `PhaseSpec` instead of workspace-wide `max(phase) >= P4`.
  - Enforce `DomainManifest.layer_caps` (`max_loc_per_unit`, `max_files_per_layer`) in `spatial_units.rs` / `layout_rules.rs`.
  - Scope `phantom_ownership_claims` to verified sink literals in `adapters/` and `contracts/` instead of substring grep across all captures/imports.
  - Implement git-tracked symlink, hardlink, and `CASE_COLLISION_FORBIDDEN` checks via `gix` tree/index in Rust (Spec §0.3, §5.1).
  - Enforce L1 `CONFIG_RELAXATION_DENIED` (Exit 1): validate `state_footer != none`, `default_page_size > 0`, `max_page_size >= default_page_size`, `filename_template` vars, `lasagna.lock` `enforce_yaml_strict`, and clamp `manifest.token_budget.per_file <= global_per_file * token_multiplier`.
- [ ] **1.3 Fix `plugins/rule-dag-purity` & `plugins/lang-*/assets/*.scm`**
  - **`flow_math` queries:** match `binary_expression` inside `let_declaration`, `return_expression`, `if`/loop blocks — not just direct children of top-level function `block`.
  - **`loop_io` queries:** match any port/adapter/client call inside loops, not hardcoded identifier `"ports"`.
  - **`no_error_erasure`:** capture enclosing `let_declaration` / `assignment_expression` for `let _ = <fallible>` (`erased_underscore` / `erased_named` are currently dead code).
  - **`expand_contract_ddl`:** flag standalone destructive DDL (`DROP TABLE` / `DROP COLUMN` without additive expand), not only when `CREATE` + `DROP` share one file.
  - **`zero-dead-exports`:** resolve module/glob/qualified paths and exempt binary/app entrypoints and trait impls.
  - **Structural `abi_hash` & `compute_contract_diff` (`cli.wiring.rs`, `dag.rs`):** hash canonical `ExportedSymbol` (`normalized_sig_hash`, `transitive_type_hash`) instead of raw file bytes; emit AST symbol deltas instead of per-byte offset lines.
- [ ] **1.4 Deduplicate token-budget checks & wire cache/SARIF (`pipeline`, `cache`, `telemetry`)**
  - Remove duplicate un-multiplied token check in `stage_plan.rs::build_token_budget_diagnostics` OR apply per-language `plugins_config.lang-*.token_multiplier` uniformly across Rust/TS/Go/Python.
  - Wire `FsCacheStore::with_invalidation_triggers(root, &cfg.platform.invalidation_triggers)` in `cli.wiring.rs`.
  - Wire `ModuleCacheStore::get_lifecycle` / `put_lifecycle` (`.lasagna/cache/lifecycle/<blake3>.bin`) in `pipeline` / `cli.wiring.rs`.
  - Route `platform/telemetry/adapters/audit_jsonl.rs::render_screen_output` `"sarif"` branch through `core::sarif::render_sarif_2_1_0` so `taxa` and `driver.rules` aren't dropped.
  - Enforce `token_budget.caps.state_footer` (`<= 250` tokens) by trimming `next_actions` in `report_plan.rs`.

---

## Wave 2 — Fix Core CLI Commands (`check`, `ctx`, `promote`, `demote`, `sweep`)

- [ ] **2.1 `lasagna check` (`cli.wiring.rs`, `domains/pipeline`)**
  - Emit structured `CheckReport` JSON/SARIF on `prepare_for_check` / L0 / config faults when `--format agent-json|sarif` is set (instead of raw `prep_die()` stderr).
  - Fix `collect_unmapped_files` so stray files sitting directly under macro-roots (`domains/stray.rs`) are flagged unmapped.
  - Update `compute_affected_units` (`stage_plan.rs`) to traverse `DomainGraph` `ImportEdge`s alongside `depends_on`/`implements`.
  - Honor `--no-sync` in `persist_pass_artifacts`.
- [ ] **2.2 `lasagna ctx` (`cli.wiring.rs`, `plugins/ctx-bpe`)**
  - Load real source content into `ContextFileEntry` for `Full` and `Used` tiers (`packer.rs` currently sets `snippet: None`).
  - Add `tree-sitter` to `plugins/ctx-bpe/Cargo.toml`; implement Tier B → Tier C body stripping + in-memory CST syntax re-parse fallback.
  - Gate `tests/` inclusion in slices strictly on `phase >= P4`.
  - Reject `--page` / `--limit` at parse time (Exit 1) on `ctx` instead of ignoring them (`cli.routes.rs` / `cli.wiring.rs`).
- [ ] **2.3 `lasagna promote` (`domains/containment`, `plugins/lifecycle-sdd`)**
  - Enforce `phase_escalates_signed` per unit inside `execute_promote_wave` (`transition.rs`).
  - Refine `has_signed_escalation` (`scope_guard.rs`) to inspect unit-scoped `contracts/<unit>` and actual `ExportedSymbol` AST changes.
  - Roll back `REPO_MAP.md` and `AGENTS.md` if `commit_promote` fails post-manifest write.
  - Verify `manifest.published_anchor` is stamped on `P4` promotion.
- [ ] **2.4 `lasagna demote` (`domains/containment`, `plugins/lifecycle-sdd`)**
  - Include `implements` edges in `cascade_consumers` (`planner.rs`).
  - Reject empty `--reason` in `plan_demote_unit`.
  - Fix `execute_restore_checkout` (`transition.rs`): stop running `git checkout` + `git clean -fdx` over entire shared `apps/*` directories (scope restoration to the demoted unit's files/mounts only).
- [ ] **2.5 `lasagna sweep` & L0 Containment (`domains/containment`)**
  - Pass actual workspace `units` (not `&[]`) into `plan_sweep_targets` → `scope_allowed_roots` so `platform/*`, `crates/*`, `packages/*` units aren't self-quarantined under `--scope <id>`.
  - Require `--force` in `restore_from_quarantine` when target paths already exist on disk.
  - Add L0 integrity check for `.lasagna/baseline.json` / `.lasagna/plugins.idx` (gitignored files currently invisible to `dirty_state()`).
- [ ] **2.6 Reporting & CLI Parsing (`cli.routes.rs`, `cli.wiring.rs`)**
  - Enforce parse-time Exit 1 for `--output`/`--page`/`--limit` on `mcp` and `--page`/`--limit` on `ctx` / non-paginated commands.
  - Fix `--output -` so `state_footer: auto` routes TTY footer to `stdout` instead of `stderr`.

---

## Wave 3 — Finish & Promote All 8 `P2` Units to `P3`

- [ ] **3.1 `plugins/lang-typescript`, `plugins/lang-go`, `plugins/lang-python` (`P2 -> P3`)**
  - Implement cross-unit & alias `resolve_imports`: `tsconfig.json` `paths` + `package.json` workspace names (TS), `go.mod` module/`replace` paths (Go), workspace package roots (Python).
  - Fix `lang-go` `unpinned_dependency_gate` to parse multi-line `require ( ... )` blocks; fix `lang-python` to parse PEP 621 `[project] dependencies = [...]` arrays.
  - Add `unused_dependency`, `stale_feature_flag`, and stub escalation parity with `lang-rust`.
  - Populate `adapters/fakes/` and promote manifests `P2 -> P3`.
- [ ] **3.2 `plugins/sync-harnesses` (`P2 -> P3`)**
  - Fix `FsHarnessTargetAdapter::probe_existing_targets` so missing default `AGENTS.md` can be created cleanly instead of returning empty; promote manifest `P2 -> P3`.
- [ ] **3.3 `plugins/cmd-scaffolder` (`P2 -> P3`) + `apps/cli` Wiring**
  - Add `minijinja` to `Cargo.toml`; implement `templates.rs` (`domain_agent.md.tmpl` full protocol), `repo_map.rs` (`build_init_report`, `plan_scaffold`, `plan_domain_add`, `plan_contract_cmd`, `plan_preset_cmd`), `fs_scaffolder.rs` (`.lasagna/.lock` + `.lasagna/tmp/init/` 2PC), and `fake_scaffolder.rs`.
  - Add `plugin-cmd-scaffolder` to `apps/cli/Cargo.toml` and wire `lasagna init` (auto-sniff, `<5000` LOC warning, Day-1 `baseline.json`, optional TTY wizard), `lasagna domain add`, `lasagna scaffold`, `lasagna contract add|extract`, `lasagna preset add|update|list|validate`.
  - Promote `cmd-scaffolder` manifest `P2 -> P3`.
- [ ] **3.4 `plugins/codegen-idl` (`P2 -> P3`) + `apps/cli` Wiring**
  - Implement `core/registry.rs`, `core/compiler.rs`, `adapters/os_idl_compiler.rs` (proto/openapi/jsonschema + `blake3(idl || gen)` parity), `adapters/fakes/fake_idl_compiler.rs`.
  - Add `plugin-codegen-idl` to `apps/cli/Cargo.toml`, wire `lasagna contract codegen <id> [--strict]`, promote manifest `P2 -> P3`.
- [ ] **3.5 `plugins/lifecycle-sdd` & `domains/plugin-registry` (`P3` Completion)**
  - Add `lean-4.json` and `lib-3.json` presets to `plugins/lifecycle-sdd/assets/`.
  - Wire standalone `lasagna contract pin <id> --scope <dom>|--all --reason <txt>` updating consumer `pinned_abi_hash` + diamond parity check.
  - Add `write_lockfile` + real `RemoteFetchPort` (preset `github:`/`git+https:`/`https:` fetch) to `domains/plugin-registry`; wire `list`/`doctor` pagination.
- [ ] **3.6 `apps/mcp-server` (`P2 -> P3`) + `lasagna mcp` Wiring**
  - Add `kernel-ir`, `plugin-abi`, `domain-*`, `plugin-*`, `platform-*` dependencies to `apps/mcp-server/Cargo.toml`.
  - Implement JSON-RPC stdio + SSE (`127.0.0.1:7420`) transport in `mcp-server.routes.rs` and `mcp-server.wiring.rs`.
  - Bind tools: `lasagna_check`, `lasagna_ctx`, `lasagna_promote`, `lasagna_sweep`, `lasagna_contract_diff`, `lasagna_contract_pin`, plus built-in `cmd-*` tools.
  - Wire `Commands::Mcp` in `apps/cli/cli.wiring.rs`; promote `apps/mcp-server` manifest `P2 -> P3`.

---

## Wave 4 — Self-Hosted `P3` Exit Gate

- [ ] `just bootstrap-verify` passes (0 test-plan lint failures, 0 `P2` units remaining except `P0` shells `web`/`runtime`).
- [ ] `just dag-guard` & `cargo tree --workspace --depth 2` confirm zero cross-domain / cross-plugin deps and zero `domains/sandbox`.
- [ ] `cargo test --workspace --profile min-res` passes green (`usage_smoke`, `screen_parity`, unit/contract suites).
- [ ] `./target/min-res/lasagna check --scope global --strict` exits `0` with real CST L3 rules active and `REPO_MAP.md` showing all active Rust units at `P3`.
```
