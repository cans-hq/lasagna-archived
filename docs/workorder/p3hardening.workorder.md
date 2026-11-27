Parallel Remediation Fan-Out (P3 Hardening)

**Target:** `lasagna-cli` (Rust Cargo workspace, multi-crate LASAGNA topology).  
**Execution Model:** 4 independent parallel agents in isolated worktrees/branches, followed by a single Wave-2 integration pass.

## Global Rules for All Agents (Zero-Context Brief)
1. **Architecture Law (`AGENTS.md` / `justfile`):**
   - `domains/*` and `plugins/*` MUST have **zero** dependencies on sibling `domains/*` or `plugins/*` crates (`just dag-guard` enforces this). Bind ONLY via `contracts/kernel-ir` and `contracts/plugin-abi`.
   - `domains/*/lib.rs` exports `pub mod flow;` and `pub mod adapters;` ONLY (`core/` and `ports/` stay crate-private).
   - `core/` modules MUST be pure: NO `std::fs`, `std::net`, `std::env`, `unsafe`, or `unwrap()`.
   - Never invoke `sh -c`, `bash -c`, or `cmd /c`.
   - Never create `0-LOC` empty files or `.gitkeep`.
   - Never write unit tests inside `domains/*` below `P4` (`apps/*/tests/*.smoke.*`, `contracts/*/tests/**`, and `plugins/*/tests/**` are legal at `P3`).
2. **Parallel Safety Lock (DO NOT BREAK):**
   - **DO NOT** modify `contracts/kernel-ir/**`, `contracts/plugin-abi/**`, or root `Cargo.toml` / `lasagna.yaml` / `lasagna.lock` / `AGENTS.md` during Wave 1. Keep existing public trait signatures in `contracts/plugin-abi` backwards-compatible (add helper functions or default methods only if strictly inside your own crate).
   - Edit **ONLY** paths listed in your **Owned Scope**. Touching any file outside your Owned Scope is a merge conflict.
3. **Baseline Check Commands:**
   ```bash
   just dag-guard
   cargo check --workspace --profile min-res
   ```

---

## Agent 1 — Containment, Plugin Registry & Platform

**Owned Scope:**
- `domains/containment/**`
- `domains/plugin-registry/**`
- `platform/cache/**`
- `platform/telemetry/**`

**Forbidden:** Do not edit `contracts/**`, `domains/pipeline/**`, `plugins/**`, `apps/**`, or root control files.

### Tasks

1. **Close `REPO_MAP.md` L6 bypass (`domains/containment/core/scope_guard.rs`):**
   - `is_kernel_sync_exempt` currently exempts `REPO_MAP.md` by path alone.
   - Change it to compare the working-tree BLAKE3 digest of `REPO_MAP.md` against `.lasagna/cache/repo_map.blake3` (pass digest/bytes via `WorktreePort` in `flow/guard_scope.rs` into `core/scope_guard.rs`). Reject hand-edited `REPO_MAP.md` with Exit `6`.

2. **Replace `create_new` lockfiles with OS-kernel locks (`domains/containment/adapters/gix_worktree.rs`):**
   - `GixWorktreeAdapter::acquire_lock` falls back to `create_new(true)`. Because `Cargo.toml` sets `panic = "abort"`, a crash leaves `.lasagna/.lock` wedged forever.
   - Enforce real OS-kernel `flock` (Unix) / `LockFileEx` (Windows) so the kernel auto-releases on process death.
   - Consolidate `atomic_write` in `gix_worktree.rs` to use `tempfile::NamedTempFile::persist` with Windows retry backoff cleanly (no hand-rolled temp naming).

3. **Harden `demote --restore` and wave signatures (`domains/containment/flow/transition.rs`, `adapters/gix_worktree.rs`):**
   - `execute_restore_checkout` currently checks out the entire `unit.root_dir`, clobbering `manifest.yaml` before `write_manifests_batch` runs. Exclude `manifest.yaml` from `checkout_restore` so an interrupted restore never reverts `manifest.yaml` to the old anchor.
   - Expand cascade restore beyond `UnitKind::App | UnitKind::Frontend` to cover all dependent units in `snap.units` (`Domain`, `Plugin`, `Platform`) that pin `contracts.<id>`.
   - `execute_promote_wave` currently verifies a signature once against the first signed unit (`sig_plan`). Verify signatures covering **every** signed unit in the wave (or a combined wave payload).
   - In `SshSignerAdapter::sign_via_agent_then_verify` (`gix_worktree.rs`), block silent unattended `ssh-agent` auto-signing unless explicitly opted in (e.g., detached `--sig <path>` or explicit interactive/env gate), so autonomous agents cannot self-approve `P1`/`P4` transitions.

4. **Purge hardcoded config/topology leaks in `domains/containment`:**
   - `flow/guard_scope.rs` (`verify_l0_hard_locks`): check all targets in `containment.sync.targets`, not hardcoded `"AGENTS.md"`.
   - `core/scope_guard.rs`: remove hardcoded `MACRO_UNIT_ROOTS`, `"contracts"`, `"idl"`, `"schema"`, `"sql"`, `"infra"`, `"ports"`, `"manifest.yaml"` in `has_signed_escalation` and `resolve_unit_contract_dir`; pass configured roots/unit metadata instead. Normalize Windows `\` to `/` consistently.
   - `core/quarantine.rs` (`classify_quarantine_reason`, `is_residue_stem`, `is_kernel_hard_lock`): evaluate configured `containment.sweep.auto_purge_patterns`, `topology.legacy_paths`, and `containment.hard_control_locks` rather than hardcoded `.bak`/`.tmp`/`_vN`/`"legacy"`.

5. **Expose unified L0 registry verification (`domains/plugin-registry/flow/discover.rs`):**
   - Expose a clean flow entrypoint (e.g. `verify_l0_registry_state(root, lockfile_rel, index_rel)`) that validates `lasagna.lock` SHA-256 hex pins and `.lasagna/plugins.idx` schema/reserved-verb integrity so `pipeline` and `apps/cli` don't duplicate lockfile checks.

6. **Fix `platform/cache` & `platform/telemetry` gaps:**
   - `platform/cache/adapters/fs_store.rs`: make `write_record` atomic using `tempfile::NamedTempFile` + `sync_all` + `persist` (not raw `std::fs::write`); ensure `store_modules_batch` and `put_module` use consistent directory indexing.
   - `platform/telemetry/core/sarif.rs`: add support for per-rule `CWE`, `SOC2`, and `ISO27001` taxonomy mappings in `tool.driver.taxa` and `results[].taxa` driven by rule metadata.
   - `platform/telemetry/core/footer.rs`: enforce the `token_budget.caps.state_footer` (250) ceiling by trimming `next_actions` cleanly if exceeded.

**Acceptance Check:**
```bash
cargo check -p domain-containment -p domain-plugin-registry -p platform-cache -p platform-telemetry --profile min-res
cargo test -p platform-telemetry --profile min-res
```

---

## Agent 2 — Pipeline, CLI & MCP Control Plane

**Owned Scope:**
- `domains/pipeline/**`
- `apps/cli/**`
- `apps/mcp-server/**`

**Forbidden:** Do not edit `contracts/**`, `domains/containment/**`, `domains/plugin-registry/**`, `platform/**`, `plugins/**`, or root control files. (Note: `domains/pipeline/Cargo.toml` may add `wait-timeout.workspace = true` since it's already in root `[workspace.dependencies]`).

### Tasks

1. **Purge microkernel leaks in `domains/pipeline`:**
   - `core/report_plan.rs`: remove hardcoded `"rule-topology/freeze-baseline"`, `ZERO_BASELINED_DEBT_RULE_ID`, rule-substring families (`"HARD_LOCK"`, `"ZERO_LOC"`, `"SCOPE"`), and `phase_rank >= 3` (`lock_badge`). Drive freeze/debt/badge behavior from `PhaseSpec` and diagnostic `rule_id`/metadata.
   - `adapters/fs_snapshot.rs`: stop hardcoding `PhaseId("P0")` (use `snap.lifecycle_schema.initial_phase` or config), stop hardcoding `"## Negative Invariants"` (read `cfg.containment.negative_invariants.anchor`), and stop hardcoding `".lasagna/cache/snapshot.json"` (use `cfg.platform.cache_dir`).
   - `flow/run_check.rs`: stop hardcoding `matches!(branch, "main" | "master" | "development")` in `persist_pass_artifacts`; derive main-branch behavior from config/repo policy.
   - `adapters/fs_workspace.rs`: remove duplicate `verify_l0_lockfiles` (`lasagna.lock` / `plugins.idx` inspection belongs to `domain-plugin-registry` invoked by `apps/cli`, not `pipeline`).
   - `adapters/fs_workspace.rs` (`parse_file`): compute real transitive type hashes across referenced contract symbols rather than hashing only local declaration text.

2. **Enforce `env_scrub` & subprocess timeouts (`domains/pipeline/adapters/fs_workspace.rs`, `Cargo.toml`):**
   - `OsDelegateRunner::run_one_spec` currently calls `Command::output()` with zero timeout and zero environment scrubbing.
   - Add `wait-timeout.workspace = true` to `domains/pipeline/Cargo.toml`. Spawn child delegates with process-group/timeout termination (`wait_timeout` + `kill()`).
   - Scrub every env var matching `containment.isolation.env_scrub` globs (`LD_*`, `DYLD_*`, `NODE_OPTIONS`, `PYTHONPATH`, `RUSTFLAGS`) before spawning L4/L5 subprocesses.

3. **Fix baseline pruning, affected pruning & pagination warnings (`domains/pipeline`, `apps/cli`):**
   - `domains/pipeline/flow/run_check.rs` (`persist_pass_artifacts`): only call `write_baseline(&prune_resolved_baseline(...))` when `--prune-baseline` (`opts.prune_baseline`) is explicitly set with `--reason` (`emit_prune_audit`).
   - Wire `affected_pruning` (`opts.base_ref` or `--affected` dirty-worktree mode) in `resolve_affected`.
   - `apps/cli/cli.wiring.rs` (`run_check_command`): stop pre-clamping `--limit` before calling `execute_check_full` so `resolve_pagination_policy` emits the mandatory stderr `WARN` when `--limit > max_page_size`.
   - `domains/pipeline/core/report_plan.rs` (`paginate_diagnostics`): emit/propagate the stderr `WARN` when `--page > total_pages`.

4. **Fix `promote` target-phase gate & CLI wiring (`apps/cli/cli.wiring.rs`):**
   - `verify_unit_before_promote` currently runs `execute_check_full` against the unit's **current** phase, then calls `lifecycle.evaluate_target_phase_entry` (which only checks metadata/filenames). A broken unit can promote to `P4` without passing `P4` AST/topology/DAG/test rules.
   - Fix `verify_unit_before_promote` to simulate the target phase (`cloned_snap` with `unit.manifest.phase = target`) and execute the full L1–L5 target-phase verification (including `TransitionPlan.test_globs`) before committing `promote`.
   - For `--wave`, run the global/wave verification pass once rather than re-running `execute_check_full` *N* times.
   - Remove redundant L0 runs in `prepare_inner` vs `execute_check_full` (run L0 once per invocation).
   - Wire `domain-plugin-registry` (`load_verified_index` / `reconcile_plugin_registry`) and `lasagna x <plugin_id> <args>` routing in `run_external_command`.
   - Ensure `CheckStateFooter` is emitted per spec §4.0.3 (`stderr` on file sink or structured stdout).

5. **Bring `apps/mcp-server` to full CLI parity (`apps/mcp-server/`):**
   - `mcp-server.workers.rs`:
     - `tool_ctx`: resolve `lifecycle_schema` via `LifecycleSddPlugin.describe` before calling `CtxBpePlugin.serialize` (currently leaves `lifecycle_schema` empty so `writable_now`/`locked` are blank).
     - `tool_promote`: run the same target-phase verification as CLI (`verify_unit_before_promote`), accept `sign`/`sig` arguments, and sync harnesses + `REPO_MAP.md` (add `plugin-sync-harnesses` to `apps/mcp-server/Cargo.toml`).
     - `tool_contract_diff`: expose `allow_contract_change` boolean parameter instead of hardcoding `false`.
     - `tool_contract_pin`: require/forward `--reason` and record an `AuditEvent` via `JsonlTelemetrySink`.
     - `tool_check`: wire `JsonlTelemetrySink` and `SyncHarnessesPlugin` into `mounted_hooks()` / `PipelinePorts`.
   - `mcp-server.routes.rs`: replace the fake raw-TCP `--sse` loop (`run_sse`) with real HTTP + `text/event-stream` SSE framing (or rename/document transport cleanly if keeping JSON-RPC stdio primary).
   - `mcp-server.wiring.rs`: read `.lasagna/plugins.idx` through `domain-plugin-registry` instead of raw `std::fs::read_to_string`.

**Acceptance Check:**
```bash
cargo check -p domain-pipeline -p app-cli -p app-mcp-server --profile min-res
cargo test -p app-cli --profile min-res
```

---

## Agent 3 — Language Plugins, `.scm` Queries & Static Rule Engines

**Owned Scope:**
- `plugins/lang-rust/**`
- `plugins/lang-typescript/**`
- `plugins/lang-go/**`
- `plugins/lang-python/**`
- `plugins/rule-dag-purity/**`
- `plugins/rule-topology/**`

**Forbidden:** Do not edit `contracts/**`, `domains/**`, `apps/**`, `platform/**`, other `plugins/*`, or root files.

### Tasks

1. **Fix Tree-Sitter `.scm` queries & polyglot parity (`plugins/lang-*/assets/*.scm`):**
   - `plugins/lang-rust/assets/rust.scm`: add `function_signature_item` to `@lasagna-query exports` so bodyless trait methods in `contracts/` are captured.
   - `plugins/lang-typescript/assets/typescript.scm`: capture `method_signature`, `function_signature`, `export default`, and `export { a as b }` in `exports`.
   - Fix `slop` early-return false positives in `go.scm`, `python.scm`, `typescript.scm`: match `rust.scm` (flag whole-body literal stubs, NOT early `return false;`, `return 0;`, `return nil`, `return "";`, or empty Python `Exception`/`Protocol` classes).
   - Add `@lasagna-query erasure` to `go.scm`, `typescript.scm`, and `python.scm` (currently Rust-only).

2. **Fix language resolver & dependency gate bugs (`plugins/lang-*/core/`):**
   - `plugins/lang-go/core/resolver.rs`: `module_go_file` picks `.min()` file per package directory. Fix Go import resolution so importing a package creates edges to all `.go` files in that package (preventing false `RESIDUAL_ZOMBIE_FILE` on multi-file Go packages).
   - `plugins/lang-rust/core/delegate.rs`: `unpinned_dependency_gate` misses bare Cargo SemVer requirements (`"1.5.5"` = implicit `^1.5.5`). Require `=` prefix for exact pins.
   - `plugins/lang-typescript/core/dep_gates.rs`: `stale_feature_flag_gate` must use `name.ends_with("package.json")` and filter `input.modules` via `module_in_unit`.
   - `plugins/lang-go/core/delegate.rs`: remove/fix the bogus `// +build` vs `//go:build` `stale_feature_flag_gate` heuristic.

3. **Upgrade `plugins/rule-dag-purity/core/dag.rs`:**
   - `compute_contract_diff`: replace byte-level diff with semantic AST diff comparing `ExportedSymbol.normalized_sig_hash` and `transitive_type_hash` (so whitespace/comment edits in `P4` contracts do not fire `CONTRACT_DRIFT_DETECTED`).
   - `zero-dead-exports`: scope imported symbol tracking by resolved `ImportEdge` destination files instead of global bare symbol names (preventing name collisions like `new` from masking dead exports).
   - `require-behavioral-contract-pass`: check actual contract test coverage/results beyond empty directory file count.

4. **Upgrade `plugins/rule-dag-purity/core/purity.rs` & `context.rs`:**
   - `cognitive_complexity`: count real control-flow branching and nesting depth (`if`/`match`/loops) rather than arithmetic operators (`flow_math`).
   - `error_erasure`: inspect full capture text in `hit.metadata` (e.g. `erased_call`) rather than the 80-char line-1 `payload` truncated by `parse_file`.
   - `expand_contract_ddl`: flag standalone destructive `DROP TABLE` / `DROP COLUMN` statements (not only when paired with `CREATE` in the same file).
   - Extend `idempotent_mutations`, `bounded_io`, `error_erasure`, and `export_aliasing` beyond Rust syntax to cover TypeScript, Go, and Python.
   - `namespace_ownership`: enforce `owns_cache_prefixes`, `owns_events`, `owns_routes`, `owns_env`, and SQL table alias masking (`NoSqlAliasMasking`).
   - `context.rs` (`RuleCtx::unit_of`, `target_applies`): normalize `\` to `/` so unit lookup works on Windows.

5. **Upgrade `plugins/rule-topology/core/whitelist.rs`:**
   - `rule_of_three_clones`: replace exact whitespace-string equality and `split_whitespace().count()` with alpha-normalized AST/token subtree hashing and real AST node counting; read units via `section(cfg, "units")`.
   - `agent_md_rules`: apply `token_budget.caps.agent_spec_slim` (300) to `app`/`plugin`/`platform` units and honor per-manifest `token_budget.agent_spec`.
   - `phantom_ownership_claims`: include `owns_cache_prefixes` and `subscribes_events`, and match sink/emitter AST hits instead of loose `.contains()` substring matching.
   - Deduplicate `premature-tests` / `zero-loc-files` rules with `rule-dag-purity` so violations aren't double-counted.

6. **Populate SARIF taxonomy mappings (`plugins/rule-*/assets/rules.json`):**
   - Add `taxonomies` (`CWE`, `SOC2`, `ISO27001`) metadata fields on rules in `plugins/rule-topology/assets/rules.json` and `plugins/rule-dag-purity/assets/rules.json`.

**Acceptance Check:**
```bash
cargo check -p plugin-lang-rust -p plugin-lang-typescript -p plugin-lang-go -p plugin-lang-python -p plugin-rule-dag-purity -p plugin-rule-topology --profile min-res
```

---

## Agent 4 — Lifecycle, Context Packer, Scaffolder, Codegen, Sync & Repo Hygiene

**Owned Scope:**
- `plugins/lifecycle-sdd/**`
- `plugins/ctx-bpe/**`
- `plugins/sync-harnesses/**`
- `plugins/cmd-scaffolder/**`
- `plugins/codegen-idl/**`
- `REPO_MAP.md`
- `justfile`
- `.github/workflows/ci.yml`

**Forbidden:** Do not edit `contracts/**`, `domains/**`, `apps/**`, `platform/**`, `plugins/lang-*`, `plugins/rule-*`, `lasagna.yaml`, `lasagna.lock`, or `AGENTS.md`.

### Tasks

1. **Fix `plugins/ctx-bpe` (`core/packer.rs`, `core/counter.rs`):**
   - Replace naive string slicing in `module_signature_text` (`decl[..decl.len() - body.len()]`) with syntax-preserving Tier C stripping: insert language-valid no-op sentinels, re-parse in-memory with `tree-sitter` to verify syntax, and fall back to Tier B on parse errors.
   - Implement symbol-level focus tree-shaking (`strip_unreferenced_symbols`) for `ContextTier::Used` rather than coarse crate-level filtering.
   - In `counter.rs`: reject `manifest.token_budget.per_file > global_per_file * token_multiplier` (`CONFIG_RELAXATION_DENIED`, Exit `1`).

2. **Fix `plugins/cmd-scaffolder`:**
   - `core/repo_map.rs` & `cmd-scaffolder.flow.rs`: implement the full `lasagna init` 2PC pipeline: auto-sniff `Cargo.toml`/`package.json`/`go.work`, synthesize `lasagna.yaml`, adopt existing units at `P3`, run L1–L3 static checks in-memory to populate real `.lasagna/baseline.json` entries (replacing empty `render_day1_baseline()`), and sync `AGENTS.md` fences.
   - `core/scaffold_plan.rs`: wire `--layout <flat|dir>` in `plan_domain_add` and `--idl <type>` in `plan_contract_cmd`.
   - `core/contract_pin.rs`: replace fragile line-substring `splice_pinned_hash` with YAML-aware editing (handles quoted `contract_id` and flow-map entries); compute real content/signature hash in `extracted_contract_abi`.
   - `adapters/fs_scaffolder.rs`: replace `create_new` `.lasagna/.lock` with OS `flock`/`LockFileEx` so aborted processes don't wedge the lock; fix `rollback()` to match backups by full target path rather than `file_name()` alone (which corrupts multi-`manifest.yaml` rollbacks).

3. **Fix `plugins/codegen-idl` (`adapters/os_idl_compiler.rs`):**
   - Fix `committed_gen_hash`: it looks at `idl_path.with_file_name("gen")` (`contracts/<unit>/idl/gen`) instead of `contracts/<unit>/gen`.
   - Fix OpenAPI / JSONSchema handling in `run_generator`: currently only runs `spectral`/`ajv validate` and leaves `out_dir` empty, hashing empty bytes as `gen_blake3`. Emit deterministic generated artifacts or fail explicitly when a generator isn't configured.

4. **Align `plugins/lifecycle-sdd` (`core/planner.rs`, `assets/rules.json`):**
   - Reconcile `canonical_target_rules` with the full `P4` rule set configured in `lasagna.yaml`.
   - Add `CWE`/`SOC2`/`ISO27001` taxonomy bindings in `assets/rules.json`.

5. **Fix `REPO_MAP.md`, `justfile`, and `.github/workflows/ci.yml`:**
   - Regenerate `REPO_MAP.md` so `cmd-scaffolder` and `mcp-server` reflect `P3` (unbreaking `lasagna check --strict`).
   - Fix `justfile` `bootstrap-verify`: exempt `contracts/<id>` owned by `contract_mode: owned` domains from requiring `contracts/<id>/manifest.yaml` (aligning with `OWNED_CONTRACT_MANIFEST_FORBIDDEN`).
   - Reconcile `justfile` `test-plan-lint` and `.github/workflows/ci.yml` with the actual test targets (`apps/cli/tests/*.smoke.rs`, `app-mcp-server` smoke/unit coverage, and benchmark / mutant gates).

**Acceptance Check:**
```bash
cargo check -p plugin-lifecycle-sdd -p plugin-ctx-bpe -p plugin-sync-harnesses -p plugin-cmd-scaffolder -p plugin-codegen-idl --profile min-res
just bootstrap-verify
```

---

## Wave-2 Sequential Integration (Run After Merging Agents 1–4)

Once Agents 1–4 merge cleanly, run one brief sequential pass touching `contracts/` + callers:
1. **Evict I/O and parsing from `contracts/plugin-abi`:**
   - Remove `std::fs` / `ignore::WalkBuilder` from `contracts/plugin-abi/idl/workspace_source.rs` (`ignore` out of `contracts/plugin-abi/Cargo.toml`).
   - Pass pre-indexed workspace metadata (`WorkspaceIndex`) from `domains/pipeline` into `LanguagePlugin::resolve_imports`, and deduplicate the 4 copy-pasted `WorkspaceIndex` / `layer_for_file` / `semantic_diag` modules across `plugins/lang-*` into pure shared helpers.
2. **Remove `P<n>` hardcoding from `contracts/kernel-ir/idl/lifecycle.rs`:**
   - Replace `PhaseId::rank` (`strip_prefix('P')`) with rank lookup via `LifecycleSchema`.
3. **Final Verification Gate:**
   ```bash
   just dag-guard
   just bootstrap-verify
   cargo test --workspace --profile min-res -- --test-threads=1
   cargo run --profile min-res -p app-cli -- check --scope global --strict
   ```

---

## Completion Status (converge branch `temp/wo-p3h-converge`, HEAD `49a495d`, 2026-11-27)

Base `8b70e20`. Merges in order A1 `f550a92`, A2 `f882bd7`, A3 `9634229`, A4 `70abae4` — all clean, zero conflicts (64 files, +4789/−1198 vs base). Converge commits: gate fixes `df07393`, Wave-2 `7775936`, converge fixes `36984fe`, re-pin `49a495d`. Never pushed; main agent owns the squash+push.

- **Agent 1 — DONE** (`temp/wo-p3h-a1` `fe8fb3a`, 14 files +907/−316). All 6 tasks. Proof: `domains/containment/core/scope_guard.rs` (`repo_map_digest_matches`, `REPO_MAP_TAMPER` L6 Exit 6), `domains/containment/adapters/gix_worktree.rs` (`flock` locks, stamp write, agent-sign gate), `domains/plugin-registry/flow/discover.rs:105,121` (`verify_l0_registry_state`), `platform/cache/adapters/fs_store.rs` (atomic writes), `platform/telemetry/core/footer.rs` (`STATE_FOOTER_TOKEN_CAP = 250`). Gates on lane: `cargo +stable check` on its 4 crates exit 0; telemetry tests 19 passed / 0 failed; `just dag-guard` PASS.
- **Agent 2 — DONE** (`temp/wo-p3h-a2` `d52db92`, 15 files +1571/−359). Tasks 1–5 with recorded deviations: `paginate_diagnostics` WARN stays CLI-layer (core cannot emit stderr — would corrupt MCP stdio JSON-RPC; `DiagnosticPage` has no warnings field, contracts frozen); `initial_phase` is config-derived (min-rank `phase_overrides` key); shared `domains/pipeline/flow/verify_promote.rs:40` `verify_target_phase()` used by CLI and MCP. Gates on lane: check on its 3 crates exit 0; `cargo +stable test -p app-cli` 4 passed / 0 failed incl. `self_host_check_is_green`; `just dag-guard` PASS. Live-verified: `--prune-baseline` without `--reason` exits 1; `promote ctx-bpe P4 --dry-run` exits 2 DENIED, no state mutated; MCP SSE round-trip (`GET /sse` 200, `POST initialize` 202).
- **Agent 3 — DONE** (`temp/wo-p3h-a3` `7c68bab`, 15 files +1258/−321). All 6 tasks with documented partials: `compute_contract_diff` is whitespace/comment-normalized byte diff, NOT full AST symbol diff (full AST diff stays P4 per `docs/workorder/4wave.workorder.md:38,125`); `zero-dead-exports` multi-file attribution gap remains (`RawImport` carries no resolved destination). Gates on lane: check on its 6 crates exit 0; `just dag-guard` PASS; all 46 `.scm` sections compile via real `tree_sitter::Query::new`. SARIF taxonomies use flat positional arrays in `lasagna.yaml:326` order, not labeled objects.
- **Agent 4 — DONE except one item** (`temp/wo-p3h-a4` `5c6f0ac`, 22 files +1053/−202). Tasks 1, 3, 4 DONE; Task 5 REPO_MAP regen DONE (byte-identical to the tool-written map), justfile/CI reconciliation ALREADY-DONE/STALE. **Task 2 `lasagna.yaml` synthesis NOT-DONE** (blocked): CLI `prepare()` (`apps/cli/cli.wiring.rs:77-81`, `load_config` hard-errors when `lasagna.yaml` is unreadable) runs before the scaffolder flow, so `lasagna init` cannot run in a repo without one; needs a CLI-side pre-config init path. Gates on lane: check on its 5 crates PASS; `just bootstrap-verify` PASS; `just dag-guard` PASS; `lasagna check --scope global --strict` on its tree EXIT 0, 0E/0W, 22/22 units OK.
- **Wave-2 item 1 — DONE** (`7775936`). `contracts/plugin-abi/idl/workspace_source.rs` deleted (`ignore` + `serde_yml` out of `contracts/plugin-abi/Cargo.toml`); new pure `contracts/plugin-abi/idl/workspace_index.rs` holds the single `WorkspaceIndex` / `layer_for_file` / `layer_of_segment` / `semantic_diag`; `domains/pipeline/adapters/manifest_walk.rs` owns the one bounded walk + index build from the snapshot; `LanguagePlugin::resolve_imports` now takes `(&WorkspaceIndex, &[(PathBuf, String)], &[ParsedModule])`. All 4 lang resolvers/delegates/ports/adapters/fakes deduped (fakes keep canned manifests only for `has_*` / `resolve_package_name`).
- **Wave-2 item 2 — DONE with two documented exceptions** (`7775936` + `49a495d`). `PhaseId::rank` / `rank_or_zero` / `phase_rank_of` deleted from `contracts/kernel-ir/idl/lifecycle.rs`; added `LifecycleSchema::rank_of`, `PhaseId::rank_in`, `schema_phase_rank` (JSON-config lookup). All ~70 call sites migrated to schema lookups except: (a) `domains/pipeline/adapters/fs_snapshot.rs` local `phase_rank_of` — no schema exists at assembly time (placeholder built with empty phases; config carries no rank data); (b) `plugins/cmd-scaffolder/core/scaffold_plan.rs` `schema_rank` falls back to the `P<n>` spelling only when the schema has no entry — scaffolder flows run on the assembled placeholder schema, and without the fallback `render_repo_map` titled the map P0 (caught live by the re-pin run, fixed, map re-rendered byte-identical at P3). Out of scope, left as-is: `platform/telemetry/core/screens.rs` own local `phase_rank_of` (display-only, no schema threaded there).
- **Converge fixes** (`df07393` + `36984fe`): 9 `COGNITIVE_COMPLEXITY_EXCEEDED` functions refactored to ≤8 (verified with an independent Python replica of the scorer); pipeline `CheckReport.footer` now calls `enforce_state_footer_budget` (`domains/pipeline/core/report_plan.rs`); `contract pin --reason` parsed and surfaced in the 2PC log (`plugins/cmd-scaffolder/cmd-scaffolder.flow.rs`); `repo_map.rs` brought back under the token-budget warn line via the `schema_rank` helper.
- **Re-pin** (`49a495d`, via the tool itself): Wave-2 changed both contracts' ABI, so all consumer pins went stale (`invariants.smoke` `contract_edges_normalize_and_pin_drift_fires` failed live with `ABI_PIN_MISMATCH`). `lasagna contract pin kernel-ir --all` + `lasagna contract pin plugin-abi --all` (20 manifests). New pins: kernel-ir `a44a7d48977eee957c8d13c87db1f574bdb8773a7a5530e99b643c44c12f5ede`, plugin-abi `cd0ebf0b6b902709f534329cce5cebfb0db30cb4b8ee22a9bd1fd53551a5f743`; zero old pins remain.

**Final gates (live, committed tree `49a495d`):** `just dag-guard` PASS; `just bootstrap-verify` PASS (283 scenarios across 61 rules); `cargo +stable check --workspace --profile min-res` exit 0; `cargo +stable test --workspace --profile min-res -- --test-threads=1` exit 0 — 30 binaries, **78 passed / 0 failed** (incl. `self_host_check_is_green` and `contract_edges_normalize_and_pin_drift_fires`); `cargo run --profile min-res -p app-cli -- check --scope global --strict` **exit 0, 0W, 62 baselined debt**, 0 dirty files.

**Left open (with evidence, not done):**
- `lasagna.yaml` synthesis (A4 Task 2) — blocked on CLI `prepare()` as above; fix is a CLI pre-config init path.
- `topology.legacy_paths: []` narrowing — A1's documented decision stands (`domains/containment/core/quarantine.rs:76-81`: empty means none; fix is config `legacy_paths: ["legacy/**"]` per arch §8.3 line 1189, not a code default); hand-editing `lasagna.yaml` is forbidden, so this needs a config change, not code.
- A3 partials: AST `compute_contract_diff` stays P4; `zero-dead-exports` multi-file attribution gap.
- A4 limits: Windows `LockFileEx` FFI implemented, untested on Linux (CI windows-latest is the backstop); OpenAPI/JSONSchema codegen emits a labelled validate-only `GENERATED.json`, fails explicitly with no validator on PATH; `strip_unreferenced_symbols` follows named imports only.
- A2 limit: dead-peer MCP SSE thread lingers until the next frame.

