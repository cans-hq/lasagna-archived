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