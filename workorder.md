Snapshot audited against `docs/lasagna-cli.architecture.md`. We are **P3 in name only** on several fronts—multiple P3-critical paths still drop into P2 stubs, L0/L2/L3 stages are miswired, and key security/topology invariants only exist in `justfile` shell scripts, not the binary.

---

### 1. Unfinished / Stubbed / Empty
* **0-LOC file in tree:** `plugins/codegen-idl/core/registry.rs` is empty (passes `bootstrap-verify` only if non-zero bytes or skipped, fails the 0-LOC invariant).
* **Hard `P2` refusals (`Exit 7`):** `apps/mcp-server` (`mcp-server.routes.rs`, `mcp-server.wiring.rs`) and `plugins/cmd-scaffolder` (`core/repo_map.rs`, `core/templates.rs`, `fs_scaffolder.rs`, `fake_scaffolder.rs`) are pure `todo!()`. `lasagna init|scaffold|domain|preset|mcp` all bail with `p2_refusal()`.
* **`codegen-idl` (P2):** `core/compiler.rs`, `os_idl_compiler.rs`, `fake_idl_compiler.rs` are `todo!()`.
* **`lasagna contract` & `lasagna plugin` incomplete (`cli.wiring.rs`):**
  * `contract` only runs `diff`; `add`, `extract`, `codegen` don't exist; `pin` bails unconditionally.
  * `plugin add|update|remove` bail unconditionally; `plugin fetch` **returns `Exit 7` even on `Ok(_)`** (`"plugin fetch completed; re-run lasagna plugin doctor"`).
* **`domains/sandbox` (P2):** `fake_sandbox.rs` is `todo!()`. Zero OS-level sandboxing (`landlock`, `seccomp-bpf`, `sandbox-exec`, Win32 Job Objects + Restricted Tokens) anywhere in `stdio_sandbox.rs` (`ARCH §0.4`, `§7.3`, `§7.4`).

---

### 2. Critical Spec Drift & Broken Runtime Invariants

* **L0 short-circuits `--no-fail-fast` (`apps/cli/cli.wiring.rs`):** `prepare()` runs `verify_l0_hard_locks` + `verify_l0_lockfiles` and exits via `prep_die` before `execute_check_full` starts. Precedence `7 > 6 > 3 > 2 > 1 > 5 > 4 > 0` (`§9.3`) never runs L1–L2 when L0 trips.
* **Symlink, hardlink, and case-collision checks missing from binary (`ARCH §0.3`, `§5.1`):** Only `justfile` (`bootstrap-verify`) checks these. Neither `rule-topology` nor `domains/pipeline` inspects `gix` tree/index for case collisions, symlinks, or hardlinks—`lasagna check` misses them completely.
* **L2 vs L3 stage split backwards (`plugins/rule-dag-purity/lib.rs`):** `RuleDagPurityPlugin` (`target_layer = L2`) runs `evaluate_purity`, executing L3 AST rules (`CORE_IMPURE_CALL`, `IO_IN_LOOP_DETECTED`, `EXPORT_ALIASING_FORBIDDEN`, `CONTRACT_FUNCTION_BODY`, etc.) inside **L2**. L2 fails and skips L3, breaking `layer_health` (`ARCH §6.1`).
* **Sandbox timeout leaves orphan process trees (`domains/sandbox/adapters/stdio_sandbox.rs`):** Uses `self.child.kill()` without `setpgid` / `-pgid` or Windows Job Objects (`ARCH §0.4`, `§7.3`). Child spawns survive `SIGKILL`.
* **External plugins never wired & wrong binary path (`cli.wiring.rs`):**
  * `mounted_hooks` ignores `cfg.plugins.external_enabled` (external `RulePlugin` / `LifecyclePlugin` never run).
  * `run_external_command` looks for `download_dir/<verb>` instead of `plugin_binary_path_from_entry` (`platform_binaries` + `EXE_SUFFIX`), and hardcodes `abi_version: "1.0.0"`.
* **Microkernel law violated (`ARCH §7.1`):**
  * `domains/pipeline/adapters/fs_workspace.rs` hardcodes `"sdd-5"`, `"contracts.plugin-abi"`, and `rust|typescript|go|python` instead of resolving dynamically via plugins.
  * `cli.wiring.rs::assemble_snapshot` and `rule-topology::macro_root` ignore `topology.units.unit_roots` globs (e.g., `crates/*`, `packages/*`) and omit `packages`.
* **Single-pass CST cursor violated (`ARCH §8.4`):** `fs_workspace.rs::parse_file` loops `QueryCursor::matches` 11 times per file instead of merging `.scm` blocks into one cursor pass.
* **`ctx` runs without CST parsing (`cli.wiring.rs::run_ctx_command`):**
  * Calls `reader.collect_modules` instead of the CST pool, leaving `captures`/`exports` empty—`--tier sigs` strips nothing / emits empty bodies.
  * `packer.rs::module_signature_text` naively splits on `{` instead of using `signature_span`/`body_span` and never re-parses CST syntax parity (`ARCH §5.5`).
  * `dom.or(app)` silently drops `--app` if `<dom>` is supplied; `--contracts-all` without `<dom>` hits the missing-target error in `run_ctx_command`.
* **BPE token counts faked (`file_stage.rs`, `report_plan.rs`):** Both use `bytes_len / 4` instead of `tiktoken-rs` (`ARCH §1.2`, `§5.5`).
* **Promote/Demote gaps (`lifecycle-sdd`, `domains/containment`):**
  * `plan_promote_unit` never verifies target-phase AST rules, target test globs (`P4` `*.unit.*`), or `pragma.until <= target` expiries (`ARCH §5.4`, `§9.1`).
  * `checkout_restore` (`gix_worktree.rs`) overwrites files from `anchor_sha` and quarantines dirty files, but leaves files **committed** between `anchor_sha` and `HEAD` behind on disk.
  * `head_metadata` (`domains/containment/lib.rs`) always returns an empty git branch string.
  * `scope_guard.rs::scope_allowed_roots` treats `ExecutionScope::Wave { target }` as a domain ID (`domains/P3`), breaking `sweep --scope wave:P3`. Root files (`Cargo.toml`, `lasagna.yaml`) bypass `unit_write_access` at L6.
* **Telemetry & Report Sink drift (`platform/telemetry`, `domains/pipeline`):**
  * `HygieneReport` leaves `token_warn_files`, `active_pragmas`, and `dirty_files_count` unpopulated in `build_check_report`.
  * Dual exit-to-footer mapping: `report_plan.rs::footer_status_for_exit` conflicts with canonical `footer.rs::status_for_exit_code`.
  * `audit_jsonl.rs::write_report_atomic` replaces oversized JSON/SARIF reports with a 4-field stub instead of truncating payloads (`ARCH §9.3`), and `render_screen_output("sarif")` bypasses `sarif.rs::render_sarif_2_1_0` (dropping `tool.driver.taxa`).

---

### 3. Rule & Detector Misalignments

* **Rule-of-Three dead (`rule-topology/core/whitelist.rs`):** `rule_of_three_clones` reads root `cfg["current_phase"]`/`cfg["phase"]`, which `global_rule_config` never sets (phases are per-unit).
* **Unimplemented `rule-topology` rules:** `PHANTOM_OWNERSHIP_CLAIM` (`zero-phantom-ownership`), `zero-baselined-debt`, `TOPOLOGY_SINGLE_FILE_DIR` (`strict-single-file-dir` min=2 check), and L1 `LEGACY_EXPANSION_FORBIDDEN` (`legacy_paths` addition check only runs at L6).
* **Blind `DEAD_EXPORT` (`fs_workspace.rs`, `rust.scm`):** `RawImport.imported_symbols` is always `vec![]`; `rust.scm` `@exports` requires `body: (block)` so trait method declarations are invisible.
* **Broken `contract diff` (`rule-dag-purity`):** `compute_contract_diff` is a raw byte diff—ignores `published_anchor == None` pre-ship branch mutability (`ARCH §5.4`). `diff_contracts` uses `env::current_dir()` instead of `snap.repo_root`.
* **Precision bugs in `purity.rs`:**
  * `cognitive_complexity` counts `flow_math` arithmetic (`+ - * / %`) module-wide instead of per-function branching complexity.
  * `lossy_primitives` gates on `core/` (missing `contracts/` and `ports/` tested in `completeness.json`) and flags fields in `core/` that `rules.json` targets vs `ARCH §5.3` (`contracts/` + `ports/`).
  * `test_state_guards` (`SHARED_MUTABLE_TEST_STATE`) only scans `LayerKind::Tests`, missing `static mut` in `contracts/`/`core/`.
  * `silent_slop` only matches `return` / `pass`, missing empty `catch (e) {}` blocks (`SCN-RULE-SLOP-TP-TS-001`).
  * `proxy_hop` fires on any single-call function without verifying forwarded parameter equivalence.
* **Polyglot P2 stubs (`lang-typescript`, `lang-go`, `lang-python`):** Resolvers only handle `./`/`../` relative paths (no `tsconfig` paths, `go.mod` packages, `pyproject` roots, or cross-domain edge detection). `unused_dependency_gate` only exists in `lang-rust` via compiler stderr grep.

---

### 4. Test Plan & CI Contradictions

* **Catalogue vs Spec paths:** Spec names `docs/examples/test-plan/` + `deslopify-harness.json`; repo uses `docs/test-plan/` + `harness.json`.
* **Missing test harnesses (`ARCH §10.1–10.3`):** `apps/cli/tests/catalogue.smoke.rs` (`WorkspaceBuilder`), `--features deslopify-mutants` kill-switches, and `criterion` 10k/50k/100k LOC benchmarks do not exist.
* **Internal catalogue conflicts:**
  * `DIRTY_TREE_REQUIRES_FORCE`: `lifecycle.json` expects Exit `2`; `completeness.json` expects Exit `6`.
  * `BASELINE_FROZEN_ERROR`: `pipeline.json` and `e2e` expect Exit `2`; `completeness.json` expects Exit `4`.
  * `SCN-CLI-SARIF-BYPASS-TN-AG-005` asserts stderr `"--format sarif bypasses pagination"`; `footer.rs` emits `"--page/--limit ignored under --format sarif (full report emitted)"`.
* **`justfile` drift:** `[windows] check` skips `bootstrap-verify`; `lint_py` `KERNEL_CODES` retains stale codes (`ZERO_LOC_FILE`, `BANNED_STEM`, `BANNED_PATTERN`, `OUT_OF_ALLOWLIST`).

---

### 5. Redundancies & Unused Spec Crates

* **`atomic_write` + Windows backoff:** Copy-pasted 4× (`file_stage.rs`, `gix_worktree.rs`, `fs_registry.rs`, `audit_jsonl.rs`).
* **Hex formatters:** 6 separate implementations (`kernel_ir::hex_encode`, `screens.rs::hex_id`, `report_plan.rs::blake3_hex`, `planner.rs::hex32`, `dag.rs::hex`, `cli.wiring.rs::hex_trace`).
* **`phase_rank` parsers:** Copy-pasted ~10× across `kernel_ir`, `pipeline`, `rule-dag-purity`, `lifecycle-sdd`, `ctx-bpe`, `screens.rs`, and all 4 `lang-*` crates.
* **`cfg_section` lookup:** Duplicated in `ctx-bpe`, `rule-dag-purity`, and `rule-topology`.
* **Snapshot/Config loading duplicated:** `apps/cli/cli.wiring.rs` re-implements YAML strictness, manifest loading, and file walking instead of delegating to `domains/pipeline` / `domains/plugin-registry`.
* **Dual cache indexing (`platform/cache/adapters/fs_store.rs`):** Maintains separate `modules/` (`ModuleCacheKey`) and `content/` (`(DomainId, [u8; 32])`) stores; `get_module`/`put_module` are dead code relative to `ModuleCacheHook`.
* **Spec crates absent from `Cargo.toml`:** `petgraph` (Tarjan SCC hand-rolled in `dag.rs`), `ignore` (manual `fs::read_dir` walkers in 5 crates), `minijinja` (`cmd-scaffolder` still `todo!()`).

Continuing from 1–5:

### 6. Enforcement Blind Spots (Configured in `lasagna.yaml` / `ARCH`, Unimplemented in Code)
* **`sql_verb_table` parses SQL wrong (`plugins/rule-dag-purity/core/purity.rs`):** Grabs the 2nd whitespace token as the table name. `"SELECT id FROM orders"` resolves table = `"id"`; `"INSERT INTO orders"` resolves table = `"into"`; `"DELETE FROM orders"` resolves `"from"`. `CROSS_DOMAIN_TABLE_ACCESS` is blind to everything except `UPDATE <table>` and `CREATE/DROP`. No SQL alias resolution (`NoSqlAliasMasking`).
* **Namespace locks & `forbidden_targets` missing (`ARCH §5.2–5.3`):** Only `owns_tables`/`reads_tables` is checked. `owns_cache_prefixes`, `owns_events`, `subscribes_events`, `owns_routes`, `owns_env`, `reject_phantom_claims`, and `namespaces.forbidden_targets` (e.g., `flow/` importing `adapters/fakes/*`) have zero detectors.
* **Topology size, depth exemption & `AGENT.md` rules missing (`plugins/rule-topology/core/whitelist.rs`):**
  * `flat_max_loc` (`500`), `dir_required_loc` (`800` / `RECOMMEND_DIR_LAYOUT`), `max_loc_per_unit` (`8000`), `file_limits.contract_max` (`8`), `file_limits.tests_max` (`20`), `barrel_policy: domain_root_only`, and `exemptions.codegen` (`contracts/*/gen/**` `bypass_depth`) are never evaluated.
  * `AGENT.md` BPE caps (`600` / `300`), mandatory `## Negative Invariants` check, and `REDUNDANT_AGENT_SPEC` (forbidding `AGENT.md` on `contract`/`package`/`infra`) exist only in `justfile`, not in `rule-topology`.
* **`FLOW_PURITY_LEAK` missing (`plugins/rule-dag-purity/core/purity.rs`):** `flow_math` captures exist in all 4 `.scm` grammars, but `purity.rs` only uses them inside `cognitive_complexity` / `error_erasure`—never enforces `FLOW_PURITY_LEAK` (arithmetic on non-literals or `Regex::new` in `flow/`).
* **`TRANSPARENT_PRIMITIVE_ALIAS` missing (`ARCH §5.3`):** `type UserId = string;` in `contracts/` or `ports/` is never captured or flagged.
* **Contract blast radius & diamond parity unimplemented (`ARCH §5.3`):** `contracts.default_max_dependents`, `consumer_driven` (`4`), `hub_and_spoke` (`require_additive_only`), `CONTRACT_BLAST_RADIUS_EXCEEDED`, and `DIAMOND_CONFLICT` (`enforce_consumer_parity`) are parsed into structs/reports but never block anything.
* **`RequireReachabilityBfs` (`dag.rs`) is backwards (`ARCH §5.3`):** Does not seed `production_unit_kinds` (`app`, `frontend`, `contract`) or `extra_production_roots` (`legacy/**`) separately from `test_roots` (`*/tests/**`), so files reachable only from tests pass as live. Also lacks the P2–P3 `core/` exemption.
* **`RequireDeterministicTests` missing (`ARCH §5.3`, `§10.1`):** Zero detection of `#[ignore]`, `test.skip`, `t.Skip`, `@pytest.mark.skip`, or `adapters/fakes/*` imports inside `*.integration.*` and `contracts/*/tests/**`.

---

### 7. Containment, Signing & Locking Defects
* **Non-releasing lockfile (`domains/containment/adapters/gix_worktree.rs`):** `acquire_lock` uses `OpenOptions::create_new(true)` on `.lasagna/.lock` instead of OS-kernel `flock` / `LockFileEx` (`ARCH §0.4`, `§9.2`). Because `Cargo.toml` sets `panic = "abort"` in `min-res`, any crash or `SIGKILL` leaves `.lasagna/.lock` orphaned on disk, deadlocking future transitions (`LockBusy`).
* **Auto-signing defeats approval separation (`gix_worktree.rs::verify_signature`):** When `--sig` is omitted, `sign_via_agent_then_verify` writes temp keys/payloads to `std::env::temp_dir()` and invokes `ssh-keygen -Y sign` against the ambient `ssh-agent`, then verifies its own signature. An autonomous agent running in a session with an unlocked `ssh-agent` can self-authorize `Signed` gates (`P1`/`P4`/`demote --cascade`). Also invokes bare `"ssh-keygen"` on Unix instead of system paths (`ARCH §9.2`).
* **Promote pre-check bypasses L0 & L6 (`cli.wiring.rs::verify_unit_before_promote`):** Calls `execute_check_full` with `scope_hook = None` and `cache = None`, skipping L0 lock verification, L6 scope/write checks, and incremental cache during `promote`.
* **Hardcoded containment strings ignoring config (`domains/containment`):** `guard_scope.rs` and `gix_worktree.rs` hardcode `<!-- lasagna:begin -->`, `<!-- lasagna:end -->`, `.lasagna/quarantine`, and `"manifest.json"` instead of reading `containment.sync.fence_*` and `containment.sweep.quarantine_dir`.

---

### 8. Sandbox & Registry Gaps
* **Inverted `CommandPlugin` / `CodegenPlugin` capability check (`domains/sandbox/core/capability_guard.rs`):**
  * `validate_hook_capabilities` treats `CommandPlugin => caps.exec.is_empty()` and `CodegenPlugin => caps.fs_write.is_empty()` as errors—meaning a pure-stdio `cmd-*` plugin with `exec: []` or a read-only/dry-run `codegen-*` plugin is **rejected** with `CapabilityDenied`.
  * `RulePlugin` and `ContextPlugin` write/exec/net denial isn't enforced in the visible `match` arms if not explicitly guarded.
* **Stdio protocol & env drift (`domains/sandbox/adapters/stdio_sandbox.rs`):**
  * `finish()` never sends a JSON-RPC `shutdown` notification (`ARCH §7.3` step 6), never captures/bounds `stderr` (`Stdio::inherit()`), never injects W3C `traceparent` (`§7.3` step 5), and never resolves `bin_path` via `which`.
* **Registry URI & Codegen glob drift (`domains/plugin-registry/core/uri_guard.rs`):**
  * `split_git_pin` accepts `@<sha>`, violating `ARCH §7.3` (`#<40-char-sha>` only).
  * `validate_entry_capabilities` allows `CodegenPlugin` to write anywhere under `contracts/` (including `contracts/*/tests/**` and `manifest.yaml`) instead of strictly `contracts/*/idl/**` / `contracts/*/gen/**` (`ARCH §7.4`).
* **Dead binary resolver & missing fetcher (`domains/plugin-registry`):**
  * `verify_locked_plugins` and `doctor_locked_plugins` call `plugin_binary_path(download_dir, id)`, ignoring `platform_binaries` target filenames even though `plugin_binary_path_from_entry` is defined right above them.
  * `OfflineBlockedFetcher` is the only fetcher adapter—`fetch_locked_batch` has no real HTTPS/Git download implementation.

---

### 9. Cache, Lifecycle & Worktree Plumbing Drift
* **Lifecycle cache & invalidation triggers unwired (`platform/cache`, `domains/pipeline`):**
  * `FsCacheStore::{get_lifecycle, put_lifecycle}` exists, but `pipeline` and `lifecycle-sdd` never cache `LifecycleSchema` into `.lasagna/cache/lifecycle/` (`ARCH §6.3`).
  * `platform.invalidation_triggers` (`lasagna.yaml`, `lasagna.lock`, `.lasagna/baseline.json`, `Cargo.lock`, etc.) are never hashed or checked by `platform/cache`.
* **`REPO_MAP.md` dirtying in feature worktrees (`cli.wiring.rs`, `pipeline`):** `persist_pass_artifacts` writes `REPO_MAP.md` directly to repo root on every passing `lasagna check` regardless of branch/worktree (`ARCH §6.3` requires `.lasagna/cache/REPO_MAP.md` in non-main worktrees to prevent merge conflicts). `run_check_command` also passes `SyncHarnessesPlugin` unconditionally without honoring `--no-sync`, and ignores `--tokens` / `--frozen`.
* **Monotonic tightening half-implemented (`plugins/lifecycle-sdd/core/schema.rs`):** `merge_sdd_5_schema` checks `quarantine.min_upstream_phase` monotonicity, but never rejects `phase_overrides` or `manifest.token_budget` relaxations on `approval`, `write_rules`, `rules`, or `per_file` (`CONFIG_RELAXATION_DENIED`, `ARCH §5.2`).
* **Hardcoded `sdd-5` schema in Rust (`lifecycle-sdd/core/schema.rs`):** `sdd-5.json` only holds `["P0".."P4"]`; the entire phase matrix, rules, and globs are hardcoded in `canonical_phase()` in Rust, duplicating `lasagna.yaml#lifecycle.phase_overrides`.

---

### 10. Self-Hosting & Workspace Consistency Drift
* **`platform/telemetry` tests at `P3`:** `platform/telemetry/Cargo.toml` compiles `tests/screen_parity.rs` while at `phase: P3`. Per `ARCH §5.1` / `§9.1`, only `contracts/*/tests/**` and `apps/**` smoke suites open at `P3`; `lasagna.yaml` only prevents `domains/*/tests/**|plugins/*/tests/**` (`no-premature-domain-tests`), letting `platform/*` slip through.
* **`lasagna.yaml` vs `docs/examples/lasagna.yaml` & `ARCH`:**
  * `lasagna.yaml` pins `pipeline.l4_l5_max_workers: "1"` (serializing L4/L5) instead of `"num_cpus/2"` (`ARCH §6.2`).
  * `lasagna.yaml` sets `plugins.external_enabled: []` and omits `lang-typescript`/`lang-go`/`lang-python` config blocks (`stub_sentinels`, `token_multiplier`, `purity_banned_in_core`), leaving non-Rust stacks without language-specific purity defaults.
* **Duplicate `fs_store` / `memory_store` cache API (`platform/cache`):** `ModuleCacheStore` (`get_module`/`put_module` keyed by `ModuleCacheKey`) and `ModuleCacheHook` (`cached_modules_batch`/`store_modules_batch` keyed by `(Option<DomainId>, [u8; 32])`) maintain parallel directories (`modules/` vs `content/`), with `get_module`/`put_module` dead in production.
* **`fs_registry.rs` temp collision risk:** Uses `pid`-only `.tmp` naming instead of `pid + nanos` (`gix_worktree.rs`), risking temp-file races under parallel runs.
