Current codebase claims **P3** across 13 units, but fails its own P3 gates, drops core spec mechanics, and carries heavy duplication.

---

### 1. P3 Manifest Claims vs. Unfinished / Broken Reality
- **Missing P3 Test Suites (`Cargo.toml` fails `just test`):**
  - `contracts/kernel-ir/manifest.yaml` and `contracts/plugin-abi/manifest.yaml` declare `phase: P3`, yet neither has `contracts/*/tests/`. `rule-dag-purity` (`require-behavioral-contract-pass`) flags both with `BEHAVIORAL_CONTRACT_FAILED`.
  - `apps/cli/Cargo.toml` declares `tests/usage.smoke.rs` and `platform/telemetry/Cargo.toml` declares `tests/screen_parity.rs` — **neither file exists** in the repo. `docs/lasagna-cli.architecture.md` §10.1 `catalogue.smoke.rs` doesn't exist either.
- **Premature Lock Anchor:** `contracts/plugin-abi/manifest.yaml` is `P3` yet sets `published_anchor` (Spec §3.1/§5.4/§9.1: `None` until `P4`).
- **P3 `apps/cli` Mounted on P2 `todo!()` Crates:** `apps/cli` depends on `domain-sandbox` (`P2`), `lang-ts/go/py` (`P2`), `sync-harnesses` (`P2`). `init`, `scaffold`, `domain`, `preset`, and `mcp` unconditionally bail with `p2_refusal()` (Exit `7`). `apps/mcp-server`, `plugins/cmd-scaffolder`, and `plugins/codegen-idl` remain 100% `todo!()`.

---

### 2. Spec vs. Implementation Drift

#### Pipeline, L0 & Reporting (`apps/cli`, `domains/pipeline`, `platform/telemetry`)
- **L0 Aborts Before `--no-fail-fast` (`apps/cli/cli.wiring.rs`):** `prepare(root)` executes `verify_l0_hard_locks` + `verify_l0_lockfiles` and exits via `prep_die` **before** `execute_check_full`. Tampered lockfiles abort before L1/L2 ever run, breaking `--no-fail-fast` precedence (`SCN-PIPE-PREC-TP-RS-001`).
- **CLI Flag Drift (`apps/cli/cli.routes.rs` vs Spec §4.1–4.2 & `docs/test-plan`):**
  - `--allow-out-of-scope` instead of `--allow-out-of-scope-write`
  - `--base-ref` instead of `--base`
  - `--forced` instead of `--force`
  - `--prune-reason` instead of `--reason`
  - `ctx --unit` instead of positional `<dom>`
  - `demote` **completely omits `--restore`** (`cli.wiring.rs` hardcodes `DemoteMode::Soft`).
- **Broken Output & Pagination (`apps/cli/cli.wiring.rs`):**
  - `write_report` calls `format_str(cfg, None)` instead of using `cli_format`, mis-naming directory-synthesized files (`.txt` instead of `.json`/`.sarif`).
  - `run_check_command` never calls `JsonlTelemetrySink::resolve_pagination` or `apply_pagination` — ignoring `bypass_on_file_output` / `bypass_for_sarif` config flags and emitting **zero** clamp/bypass `WARN`s.
  - `run_check_command` ignores `cfg.reporting.output` when deciding `opts.bypass_pagination`.
- **Conflicting `FooterStatus` Maps:** `domains/pipeline/core/report_plan.rs::footer_status_for_exit` maps `1|2|3 => GateBlocked`. `platform/telemetry/core/footer.rs::status_for_exit_code` maps `1 => ScopeViolation`, `3 => BreakingContractDrift` (contradicting Spec §9.3 where `ScopeViolation` is Exit `6`).
- **Hollow `HygieneReport` (`domains/pipeline/core/report_plan.rs`):** `token_warn_files`, `active_pragmas`, and `dirty_files_count` are hardcoded empty/`0`. `footer_token_estimate` still uses `bytes / 4` instead of `tiktoken-rs`.
- **Cache Read Order & Single-Pass Miss (`domains/pipeline/adapters/fs_workspace.rs`):**
  - `parse_with_grammars` reads every file **2–3 times** (`stage_all`, `parse_file`, `file_bytes_of`) *before* querying `ModuleCacheHook`.
  - `parse_file` executes **11 separate `QueryCursor::matches` passes** per file instead of Spec §8.4's merged single-pass cursor.
  - `raw_imports` leaves `imported_symbols: Vec::new()`, causing `dag.rs::zero-dead-exports` to flag every P4 export as `DEAD_EXPORT`.

#### Rules, Grammars & Resolvers (`plugins/rule-*`, `plugins/lang-*`)
- **Cross-Domain Imports Silently Dropped (`plugins/lang-rust/core/resolver.rs`):** `resolve_specifier` returns `None` if `!is_contract_dir(&entry.dir)` — dropping all `domains/A` -> `domains/B` and `plugins/A` -> `plugins/B` edges. `resolve_cargo_imports` still splits on `'{'`, breaking `use crate::{core, ports};`. TS/Go/Python resolvers only handle `./`/`../` and never populate `dst_domain`/`dst_layer`.
- **Dead / Mismatched AST Rules (`plugins/rule-dag-purity/core/purity.rs` & `.scm`):**
  - **`rust.scm` `@exports`:** requires `body: (block)` on `function_item`, skipping trait signatures (`function_signature_item`) in contracts.
  - **`SILENT_SLOP_DETECTED`:** `@slop` only matches `return` statements; misses Rust implicit tail returns (`pub fn charge() -> bool { true }`) and TS empty `catch {}`.
  - **`ERROR_ERASURE` / `SILENT_RESILIENCE`:** query `slop`/`flow_math`/`error`, yet **no** `.scm` file captures `@error`, `let _ =`, `.ok()`, or `unwrap_or*`.
  - **`UNTYPED_ESCAPE_HATCH`:** queries `primitives`/`exports` for `"dyn Any"` / `"Box<dyn Any>"`, which aren't `type_identifier`s and are never captured by `@primitives`.
  - **`CONTRACT_BRANCH_FORBIDDEN`:** queries `flow_math`/`slop` for `if`/`match`/`?`, which neither query captures.
  - **`COGNITIVE_COMPLEXITY_EXCEEDED`:** counts `flow_math` arithmetic (`+ - * / %`) instead of branch nesting depth (`if`, `match`, loops).
  - **`LOSSY_PRIMITIVE_TYPE`:** gated to `layer == Core` (skipping `contracts/**` and `ports/**`), and bans `u8/u16/u32/i8/i16` instead of `f32/f64`/`String` per Spec §5.3.
  - **`PROXY_HOP_SLOP`:** `rust.scm` matches `expression_statement` (trailing `;`), missing Rust single-expression return forwarders (`{ port.ping() }`), and `purity.rs` never checks parameter forwarding equivalence.
- **Dead `rule_of_three_clones` & Missing `freeze-baseline` (`plugins/rule-topology/core/whitelist.rs`):** `rule_of_three_clones` gates on `cfg.get("current_phase")` / `"phase"`, which `stage_plan.rs::global_rule_config` never sets (`rank` is always `None`). `rules.json` declares `freeze-baseline`, which `whitelist.rs` never implements.

#### Containment, Lifecycle & Sandbox (`domains/containment`, `domains/sandbox`, `plugins/lifecycle-sdd`)
- **Broken `demote --restore` Cleanup (`domains/containment/flow/transition.rs`):** In `execute_restore_checkout`, the `leftovers` quarantine move is nested **inside `for app in snap.units.values()`** — skipped completely if no apps mount the unit, or run repeatedly per app.
- **`--scope wave:<P>` Unchecked (`domains/containment/core/scope_guard.rs`):** `scope_allowed_roots` returns `Vec::new()` for `ExecutionScope::Wave`, letting mutations outside the target wave pass L6. `evaluate_scope_and_write_rules_units` skips `write_rules` checks whenever `owning_unit` is `None`.
- **`promote` Skips Target Verification & Harness Sync (`apps/cli/cli.wiring.rs`, `plugins/lifecycle-sdd/core/planner.rs`):**
  - `run_promote_command` passes `sync: None` to `execute_promote`/`execute_promote_wave` and `execute_demote` — never syncing `AGENTS.md` or `REPO_MAP.md`.
  - `verify_unit_before_promote` checks the *current* phase only; `TransitionPlan.stages` and `test_globs` for the *target* phase are never executed before commit (Spec §9.2 step 3).
  - `promote_report` hardcodes `dry_run: false`.
  - `write_manifests_batch` (`gix_worktree.rs`) writes JSON (`serde_json::to_vec_pretty`) into `manifest.yaml`.
  - `SshSignerAdapter::sign_via_agent_then_verify` writes keys to `std::env::temp_dir()` and invokes bare `"ssh-keygen"` instead of `ssh_keygen_program()`.
- **Sandbox Has Zero Containment & Deadlocks on Hang (`domains/sandbox/adapters/stdio_sandbox.rs`):**
  - Zero Landlock, `seccomp-bpf`, Seatbelt, Win32 Job Object/Restricted Token, or `setpgid` process-tree kills.
  - `Session::recv()` does a blocking `read_line()` *before* `finish()` enforces `timeout_ms` — a hanging plugin blocks `lasagna` indefinitely instead of exiting `7`.
- **Registry & URI Gaps (`domains/plugin-registry`, `apps/cli/cli.wiring.rs`):**
  - `split_git_pin` accepts `@<sha>` (Spec §7.3 requires `#<sha>` only).
  - `CodegenPlugin` `fs_write` guard allows any `contracts/*` instead of `contracts/*/gen/**` (`fs_read`: `contracts/*/idl/**`).
  - `run_external_command`, `verify_locked_plugins`, and `doctor_locked_plugins` ignore `plugin_binary_path_from_entry` (missing platform-specific filenames from `platform_binaries`).
  - `run_plugin_command` hardcodes `OfflineBlockedFetcher` and refuses `add`/`update`/`remove`; `fetch_locked_batch` is unreachable for real downloads.

#### Context Packer & Telemetry (`plugins/ctx-bpe`, `platform/telemetry`)
- **Fake Tier C & Empty `ctx --tier sigs` (`plugins/ctx-bpe`, `cli.wiring.rs`):** `run_ctx_command` calls `reader.collect_modules` instead of `RayonTreeSitterPool`, feeding empty `exports`/`captures` into `CtxBpePlugin` so `sigs` renders empty. `module_signature_text` splits naively on `{` instead of CST body stripping + `<5ms` re-parse fallback (Spec §5.5).
- **Destructive Report Truncation (`platform/telemetry/adapters/audit_jsonl.rs`):** `write_report_atomic` replaces an oversized JSON/SARIF report with a 4-field stub `{"truncated": true, ...}`, destroying the actual report payload.

#### Test Plan & CI (`docs/test-plan/`, `justfile`)
- **Schema vs. Fixtures Mismatch:** `catalogue.schema.json` `base_hull` enum rejects `p4_shipped` and `self_host_repo` used in `fixtures.json` and `completeness.json`; `justfile` `test-plan-lint` doesn't run JSON Schema or tree-sitter validation; `harness.json` `detector_mutation_kill_switches` / `deslopify-mutants` feature doesn't exist.
- **Scenario Contradictions:** `SCN-LIFE-DEMOTE-DIRTY-FN-RS-004` expects `exit_code: 2` while `SCN-CMP-TP-DIRTY_TREE_REQUIRES_FORC-RU` expects `6` for the same rule; `SCN-CLI-SARIF-BYPASS-TN-AG-005` asserts `"--format sarif bypasses pagination"` while `footer.rs` emits `"--page/--limit ignored under --format sarif (full report emitted)"`.
- **CI Asymmetry (`justfile`):** `[windows] check` skips `bootstrap-verify`, whereas `[unix] check` runs it.

---

### 3. Redundancies & Dead Code
- **4x `atomic_write` + `rename_with_backoff`:** Copy-pasted in `domains/pipeline/adapters/file_stage.rs`, `domains/containment/adapters/gix_worktree.rs`, `domains/plugin-registry/adapters/fs_registry.rs`, and `platform/telemetry/adapters/audit_jsonl.rs`.
- **6x Hex Encoders / Decoders:** `kernel_ir::hex_encode` exists, yet `cli.wiring.rs` (`hex_trace`, `decode_hex32`), `report_plan.rs` (`blake3_hex`), `screens.rs` (`hex_id`, `trace_short`), `dag.rs` (`hex`), and `abi_verifier.rs` (`decode_hex`) re-implement it.
- **10x `phase_rank` Parsers:** `kernel_ir::lifecycle::phase_rank_of` exists, yet `screens.rs`, `stage_plan.rs`, `planner.rs`, `packer.rs`, and all four `lang-*/core/delegate.rs` roll their own.
- **4x `walk_manifests` & `tier_filter`:** Duplicated across `lang-rust`, `lang-typescript`, `lang-go`, `lang-python` (`adapters/fs_*.rs` and `core/delegate.rs`), ignoring `.gitignore` (`ignore` crate unused/missing).
- **2x L2 Token Counting:** `file_stage.rs::estimate_bpe_tokens` (`bytes / 4`) + `stage_plan.rs::build_token_budget_diagnostics` duplicate `ctx-bpe::evaluate_token_budgets` (`tiktoken-rs`).
- **Duplicate L4 Stub Escalation:** `plugins/lang-rust/core/delegate.rs::eval_rust_semantics` re-escalates `"todo"`/`"unimplemented"` compiler diagnostics at `P3+` on top of L3 `zero-stubs`.
- **Unused Dependencies & Dead Surfaces:** `tree-sitter-language` in `domains/pipeline/Cargo.toml` unused; `petgraph`, `ignore`, and `minijinja` (mandated by Spec §1.2) absent from `Cargo.toml` while `dag.rs` hand-rolls Tarjan SCC/BFS; `FsCacheStore::{get,put}_lifecycle` and `discover::plugin_binary_path_from_entry` never called; `raw_emit` in `rule-dag-purity/core/context.rs` duplicates `emit_with_code`.

### 1. Structural Lies & P3 Gate Inversions

* **Fake P3 Phase Across Contracts & Apps:** `contracts/kernel-ir`, `contracts/plugin-abi`, and `apps/cli` claim `phase: P3` in `manifest.yaml`. Not a single one has a `tests/` directory. Zero behavioral contract tests exist. `require-behavioral-contract-pass` fails on all of them immediately.
* **Premature P4 Anchor Freezing:** `contracts/plugin-abi/manifest.yaml` already hardcodes `published_anchor: "13496185994271083d2fff43097489de43a95835"` while still declared at `P3`. Spec §3.1/§5.4/§9.1 mandates `published_anchor: None` until P4 promotion.
* **P2 Mock Shells Backing P3 CLI:** `apps/cli` wires `domain-sandbox` (`P2`), `lang-ts/go/py` (`P2`), `sync-harnesses` (`P2`), `cmd-scaffolder` (`P2`), `codegen-idl` (`P2`). Running `init`, `scaffold`, `domain`, `preset`, or `mcp` unconditionally bails with `p2_refusal()` (Exit 7). 
* **Entire Crates are 100% `todo!()`:**
  * `apps/mcp-server`: `mcp-server.routes.rs` and `wiring.rs` have zero executable lines (`todo!()` transport, tool listings, tool dispatches).
  * `plugins/cmd-scaffolder`: `repo_map.rs`, `templates.rs`, and `fs_scaffolder.rs` are all `todo!()`.
  * `plugins/codegen-idl`: `compiler.rs` and `os_idl_compiler.rs` are all `todo!()`.
* **Missing Declared Smoke Tests:** `apps/cli/Cargo.toml` declares `[[test]] name = "usage_smoke" path = "tests/usage.smoke.rs"`. `platform/telemetry/Cargo.toml` declares `[[test]] name = "screen_parity" path = "tests/screen_parity.rs"`. Neither test file exists on disk. `cargo test` fails to compile out of the box.

---

### 2. Pipeline Execution Inversions & Broken Flow

* **L0 Hard-Lock Check Bypasses `--no-fail-fast` (`cli.wiring.rs`):** `prepare()` runs `verify_l0_hard_locks` and exits via `prep_die()` **before** `execute_check_full()` is ever called. A tampered lockfile aborts execution instantly; L1–L6 never run, completely breaking `--no-fail-fast` precedence testing (`SCN-PIPE-PREC-TP-RS-001`).
* **Inverted Cache: Parse-Before-Cache (`fs_workspace.rs`):** In `RayonTreeSitterPool::parse_with_grammars`, `staged.par_iter().map(parse_file)` parses **every single file with Tree-Sitter first**, and *only then* queries `hook.cached_modules_batch()`. The cache saves zero parsing CPU time.
* **Single-Pass Parser Mandate Ignored (`fs_workspace.rs`):** Spec §0.2/§8.4 mandates a single-pass `QueryCursor` compiling all `.scm` patterns together. `parse_file` runs **11 separate sequential `QueryCursor::matches` iterations** per file.
* **Three File Reads Per Module (`fs_workspace.rs`):** Each file is read from disk 3 times during staging and parsing: once in `stage_all` (`read_and_hash`), once in `parse_file` (`read_to_string`), and once in `file_bytes_of` (`read_and_hash`) to calculate cache keys.
* **Layer 2 / Layer 3 Execution Level Collision:**
  * `RuleDagPurityPlugin::target_layer()` returns `PipelineLayer::L2` (`plugins/rule-dag-purity/lib.rs:67`).
  * `RuleDagPurityPlugin`'s internal constants emit `PipelineLayer::L3` (`core/context.rs:10`).
  * Because `target_layer()` returns `L2`, **all 37 purity and DAG rules execute in Layer 2**. When `CROSS_DOMAIN_IMPORT` or `DAG_CYCLE_DETECTED` fires, it fails **Layer 2** (`layer_health[2] = Fail`), skipping L3 entirely. Every test scenario expecting `layer_health[3] = Fail` fails.
* **Double L2 Token Evaluation:** If `--tokens` is passed, token budgets evaluate twice: once via `CtxBpePlugin` (mounted in `rules` at L2) and once via `build_token_budget_diagnostics()` hardcoded in `run_l1_l2_stages()`.
* **Conflicting `FooterStatus` Enums (`report_plan.rs` vs `footer.rs`):**
  * `report_plan.rs::footer_status_for_exit`: `1 | 2 | 3 => FooterStatus::GateBlocked`.
  * `footer.rs::status_for_exit_code`: `1 => ScopeViolation`, `3 => BreakingContractDrift`.
  * Exit 1 on topology returns `ScopeViolation` in footer formatters instead of `GateBlocked`.

---

### 3. Broken AST Rules, Grammars & Resolvers

* **All Rust `pub fn`s Misclassified as `SymbolKind::Type` (`fs_workspace.rs`):**
  `symbol_kind_of_decl()` splits declaration text on whitespace and inspects the first token. For any `pub fn`, `pub struct`, or `pub trait`, the token is `"pub"`. The match falls through to `_ => SymbolKind::Type`. **No public Rust function is ever categorized as `SymbolKind::Function`**.
* **Re-Exports Truncate and Fail Specifiers (`fs_workspace.rs`):**
  `import_specifier_of()` strips `"use "` but not `"pub use "`. Any `pub use crate::foo` passes down as `"pub use crate::foo"`, failing `strip_prefix("crate::")` in resolvers.
* **Cross-Domain Imports Never Detectable (`plugins/lang-rust/core/resolver.rs`):**
  * `resolve_specifier()` drops any non-contract import: `if !is_contract_dir(&entry.dir) { return None; }`.
  * For local relative imports (`crate::other_domain`), `relative = true` yields `dst_domain = None`.
  * `batch_cross_edges()` in `dag.rs` requires `let Some(dst_unit) = edge.dst_domain`.
  * Result: Cross-domain imports in Rust can **never** populate `dst_domain`. `CROSS_DOMAIN_IMPORT` cannot fire on Rust code.
* **Intra-Domain Cycles Physically Impossible to Detect (`plugins/rule-dag-purity/core/dag.rs`):**
  * `build_domain_graph()` explicitly drops intra-domain edges: `if from == to { continue; }`.
  * `has_domain_cycles()` runs Tarjan SCC only on `DomainGraph` (domain-level nodes).
  * File-level cyclic dependencies inside a domain (`core/a.rs` $\leftrightarrow$ `core/b.rs`) never enter the graph. `SCN-RULE-DAG-TP-RS-010` and `SCN-CMP-TP-DAG_CYCLE_DETECTED-RS` will never trigger.
* **`DEAD_EXPORT` Flags Every Single P4 Export (`plugins/rule-dag-purity/core/dag.rs`):**
  `zero-dead-exports` checks if `exp.name` is in `imported`. `imported` is populated from `imp.imported_symbols`. In `fs_workspace.rs`, `RawImport.imported_symbols` is **permanently hardcoded to `Vec::new()`**. Every export in every P4 unit is flagged as dead code.
* **`PRE_SHIP_WIRE_ALIAS` Does Not Exist (`plugins/rule-dag-purity/core/purity.rs`):**
  `rule-dag-purity/no-wire-aliases` delegates directly to `compat_shims()`, which only scans for string literals containing `"compat"`, `"_old"`, or `"deprecated"`. It never checks for `#[serde(alias)]`, `@JsonAlias`, or `rename`.
* **`COGNITIVE_COMPLEXITY_EXCEEDED` Counts Basic Math Instead of Branching (`purity.rs`):**
  `cognitive_complexity()` counts `flow_math` hits (`+`, `-`, `*`, `/`). A deeply nested function with 6 nested `if` statements and no math operations yields a count of `0` and passes.
* **`IN_MEMORY_PORT_FORBIDDEN` Never Detects Struct Fields (`purity.rs`):**
  `in_memory_ports()` scans `qid_hits(m, &["purity"])` for `"Mutex::new"`. Struct fields like `state: Mutex<Vec<u8>>` are type signatures, not call expressions, and are omitted from `@purity`.
* **`DEBUG_NOISE` Cannot Detect `println!` (`purity.rs`):**
  `tty_noise()` searches captures `"slop"`, `"stubs"`, and `"stems"`. `println!` and `eprintln!` are macro invocations, not captured by any of those three query blocks.
* **`SHARED_MUTABLE_TEST_STATE` Gated to Wrong Layer (`purity.rs`):**
  `test_state_guards()` aborts if `m.layer != Some(LayerKind::Tests)`. Contract test files live under `contracts/<id>/idl/` or `tests/`. Running it against contract definitions returns zero hits.
* **`LOSSY_PRIMITIVE_TYPE` Gated to Wrong Layer (`purity.rs`):**
  `lossy_primitives()` aborts if `m.layer != Some(LayerKind::Core)`. Contracts (`contracts/**`) and ports (`ports/**`) are skipped entirely.
* **Banned Stem False Positives on Valid ASTs (`plugins/rule-topology/core/whitelist.rs`):**
  `semantic_stem_evasion()` splits identifier names into word parts. Any identifier containing `"common"`, `"debug"`, or `"shared"` (such as `shared_memory`, `debug_repr`, `common_err`) is flagged, blocking valid domain models.

---

### 4. Containment, Scope & Security Levers Disconnected

* **`demote --restore` Quarantines Leftovers Only If App Exists (`transition.rs`):**
  In `execute_restore_checkout()`, the cleanup step that moves untracked files into `.lasagna/quarantine/` is accidentally indented **inside the `for app in snap.units.values()` block**. If demoting a domain with no dependent apps, untracked debris is never moved.
* **`--scope wave:<P>` Completely Disables Scope Checking (`scope_guard.rs`):**
  `scope_allowed_roots()` returns `Vec::new()` when given `ExecutionScope::Wave`. `out_of_scope()` returns `false` if `allowed_roots.is_empty()`. Wave-scoped checks allow out-of-scope modifications to pass freely.
* **Unowned Root File Mutations Bypass Layer 6 (`scope_guard.rs`):**
  `evaluate_scope_and_write_rules_units()` checks `unit_write_access` only if `owning_unit` matches. Files modified at root (`Cargo.toml`, scripts) have `owning_unit == None` and skip all `write_rules` evaluation.
* **Manifests Overwritten With JSON (`gix_worktree.rs`):**
  `SshSignerAdapter::write_manifests_batch()` serializes `DomainManifest` using `serde_json::to_vec_pretty`. When promoting or demoting, `manifest.yaml` is overwritten with raw JSON text.
* **Promote Verification Checks the Past, Not the Future (`cli.wiring.rs`):**
  `verify_unit_before_promote()` runs `execute_check_full()` using the unit's **current phase**. Promoting a P2 unit to P3 simply verifies that P2 passes, never validating P3 rules, compiler gates, or target-phase constraints.
* **Harness Sync Dropped on Promote/Demote (`cli.wiring.rs`):**
  `run_promote_command()` and `run_demote_command()` pass `sync: None` into `execute_promote()`, `execute_promote_wave()`, and `execute_demote()`. `REPO_MAP.md` and `AGENTS.md` fences are never updated on transition.
* **Hostile Plugin Execution Hangs Indefinitely (`domains/sandbox/adapters/stdio_sandbox.rs`):**
  `run_session()` executes `session.send(&request)` followed by a synchronous, blocking `session.recv()`. `session.finish(timeout_ms)` is placed **after** `recv()`. If an external plugin hangs or loops, `lasagna` deadlocks on `read_line()`.

---

### 5. Config, Cache & Telemetry Violations

* **Broke CLI Flags Across Core Interfaces (`cli.routes.rs`):**
  * `--allow-out-of-scope` in CLI vs `--allow-out-of-scope-write` in Spec §4.0.3, §4.2.
  * `--base-ref` in CLI vs `--base` in Spec §4.1.
  * `--forced` in CLI vs `--force` in Spec §4.1.
  * `--prune-reason` in CLI vs `--reason` in Spec §4.1.
  * `ctx --unit <id>` in CLI vs positional `ctx <dom>` in Spec §4.1.
  * `demote` subcommand **does not declare `--restore`**, preventing restore demotions from the CLI.
* **Directory Reports Default to `.txt` (`cli.wiring.rs`):**
  `write_report()` resolves output format by calling `format_str(cfg, None)`, completely ignoring the CLI `--format` argument. Directory outputs default to `.txt` extensions instead of `.json` or `.sarif`.
* **Destructive Report Truncation (`audit_jsonl.rs`):**
  When a report exceeds `max_bytes`, `write_report_atomic()` truncates the string, detects JSON, and replaces the content with `{"truncated": true, "format": "json", ...}`. The actual findings and footer are wiped.
* **Zero Landlock / Seatbelt / Job Object Implementation (`stdio_sandbox.rs`):**
  `OsStdioSandbox` spawns `std::process::Command` directly with scrubbed environment variables. No OS-level syscall filtering (`seccomp`), filesystem sandboxing (`landlock`/Seatbelt), or Windows Job Object containment exists.

---

### 6. Test Suite and Fixture Desynchronization

* **Schema Rejects Valid Base Hulls (`docs/test-plan/catalogue.schema.json`):**
  `catalogue.schema.json` defines `base_hull` as `["p1_empty_contract", "p2_flow_stubbed", "p3_full_domain", "polyglot_workspace", "custom"]`. `fixtures.json` and `completeness.json` use `"p4_shipped"` and `"self_host_repo"`. Any strict schema validator fails.
* **Contradictory Exit Codes in Test Plan:**
  * `docs/test-plan/scenarios/lifecycle.json` (`SCN-LIFE-DEMOTE-DIRTY-FN-RS-004`): asserts `DIRTY_TREE_REQUIRES_FORCE` exits with **`2`**.
  * `docs/test-plan/scenarios/completeness.json` (`SCN-CMP-TP-DIRTY_TREE_REQUIRES_FORC-RU`): asserts `DIRTY_TREE_REQUIRES_FORCE` exits with **`6`**.
* **Contradictory String Assertions:**
  `SCN-CLI-SARIF-BYPASS-TN-AG-005` requires `stderr_contains: ["--format sarif bypasses pagination"]`. `footer.rs` emits `"--page/--limit ignored under --format sarif (full report emitted)"`.
* **Linter Incompleteness Masked by Fake Script:**
  `justfile` implements `test-plan-lint` using an inline Python script that checks key existence and quadrant coverage in JSON files, but **does not run Tree-Sitter against snippet mutations** or execute the scenarios against the `lasagna` binary.

---

### 7. Concrete Remediation Priority Order

| Priority | Component | Exact Action Required |
|---|---|---|
| **P0** | `apps/cli/cli.routes.rs` | Align CLI flags to Spec §4.1: add `--restore`, rename `--allow-out-of-scope`, `--base-ref`, `--forced`, `--prune-reason`. |
| **P0** | `domains/sandbox` | Move `timeout_ms` kill supervision to a background thread before calling `session.recv()`. |
| **P0** | `domains/pipeline` | Fix `RuleDagPurityPlugin::target_layer()` to dispatch rules dynamically across L2 and L3 instead of clumping all 37 into L2. |
| **P0** | `plugins/lang-rust` | Fix `symbol_kind_of_decl()` to account for `pub` / `pub(crate)` visibility modifiers so functions aren't parsed as Types. |
| **P0** | `plugins/lang-rust` | Fix `resolve_specifier()` to track cross-domain imports instead of discarding any path that does not begin with `contracts/`. |
| **P1** | `domains/containment` | Move the quarantine sweep in `execute_restore_checkout()` outside the `for app in ...` loop. |
| **P1** | `domains/containment` | Change `write_manifests_batch()` to serialize YAML via `serde_yml`, not JSON via `serde_json`. |
| **P1** | `domains/pipeline` | Reorder `RayonTreeSitterPool::parse_with_grammars()` to query cache keys *before* invoking `parse_file()`. |
| **P1** | `plugins/rule-topology` | Fix `whitelist.rs` to emit correct canonical rule IDs (`ZERO_LOC_FILE_FORBIDDEN`, `SEMANTIC_STEM_EVASION`) instead of misassigning `zero-phantom-ownership`. |
| **P1** | `plugins/rule-dag-purity` | Implement AST inspection for `PRE_SHIP_WIRE_ALIAS`, `IN_MEMORY_PORT_FORBIDDEN`, and `debug_assert!` macros. |
| **P2** | `contracts/*` | Author behavioral test suites in `contracts/kernel-ir/tests/` and `contracts/plugin-abi/tests/` to satisfy P3 requirements. |
| **P2** | `apps/cli` | Fix `write_report()` to pass active `cli_format` and evaluate `resolve_pagination()` clamps on output sinks. |
| **P2** | `docs/test-plan` | Update `catalogue.schema.json` to include `p4_shipped` and `self_host_repo` in `base_hull`. |
