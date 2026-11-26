### 1. Architecture Spec vs. Codebase Drift

- **Zero Tree-Sitter at Runtime (`domains/pipeline`):** Spec §0.2/§8.4 mandates thread-local `tree-sitter::Parser` + single-pass `.scm` `QueryCursor`. `RayonTreeSitterPool::parse_with_grammars` in `domains/pipeline/adapters/fs_workspace.rs` ignores the passed grammars completely and just calls `stage_module()` (byte-length `/ 4` + line-by-line string scan). `ParsedModule.captures`, `exports`, `raw_imports`, and `has_impl_bodies` are dead weight at runtime unless injected by tests.
- **Fake BLAKE3 & Dead Contract Diff (`plugins/rule-dag-purity/core/dag.rs`):**
  - `blake3_of` isn't BLAKE3—it's a hand-rolled FNV-1a/SplitMix loop (`0x100000001b3` / `0x517cc1b727220a95`).
  - `read_live_blob(_snap, _path)` unconditionally ignores its args and returns `None`. `compute_contract_diff` flags every base file as `REMOVED` and hashes empty bytes for `new_abi_hash`.
- **Sandbox Bypassed (`apps/cli/cli.wiring.rs`):** Spec §7.3–7.5 requires `domains/sandbox` (JSON-RPC stdio, capability guard, `env_scrub`, OS containment, `SIGKILL` timeout). `run_external_command` spawns `std::process::Command` directly on the binary—zero env scrub, zero capability check, zero timeout.
- **L0 Hard-Lock & Snapshot Order Inverted (`apps/cli/cli.wiring.rs`, `domains/containment`):**
  - Spec §6.1 requires L0 pre-cache integrity *before* touching `.lasagna/cache/*`. `cli.wiring.rs::prepare()` runs `load_config` → `assemble_snapshot` → `persist_snapshot` (mutating `.lasagna/`) *before* `execute_check_full` runs L0.
  - `evaluate_hard_locks` (`domains/containment/core/scope_guard.rs`) treats any dirty byte in `AGENTS.md` as `HARD_LOCK_TAMPER`, breaking Spec §0.3/§6.1/§8.2 which exempts kernel-managed `<!-- lasagna:begin -->...<!-- lasagna:end -->` fence updates.
- **Base Ref Ignored in `--base` Pruning (`domains/containment/lib.rs`):** `ScopeVerifyHook::dirty_paths(root, _base_ref)` drops `_base_ref` and returns unstaged/untracked worktree paths instead of `git diff --name-only <base>...HEAD` (Spec §6.4).
- **Inline Pragma Syntax Mismatch:** Spec §5.2 specifies `// lasagna-ignore: <rule_id> (reason: <text>, until: P<n>)`. `domains/pipeline/adapters/file_stage.rs::scan_inline_pragmas` parses `lasagna:waive <rule_id> until:<P> reason:<text> approved_by:<user>`.
- **Report Sink Guard Ignored (`apps/cli/cli.wiring.rs`):** `domains/containment/flow/guard_scope.rs::check_out_of_scope_output` implements the full §4.0.3/§9.3 guard (`filename_template`, live-source rejection, `.lasagna/**` lock, `allow_out_of_scope`), yet `cli.wiring.rs::write_report` ignores it and does a naive `starts_with` check vulnerable to `..` traversal. Also drops `stderr` `CheckStateFooter` emission on `--output` / `--format agent-json` (Spec §4.0.3).
- **Unwired Built-in Plugins (`apps/cli/cli.wiring.rs`):** `apps/cli/Cargo.toml` pulls all 11 plugins, yet `mounted_hooks` only mounts `LangRustPlugin` (drops `LangTypeScript`, `LangGo`, `LangPython`), never mounts `CtxBpePlugin` as an L2 `RulePlugin`, and never mounts `SyncHarnessesPlugin` (so `persist_pass_artifacts` skips `AGENTS.md` syncing).
- **Rule Layer & Identifier Drift (`plugins/rule-dag-purity`, `plugins/rule-topology`):**
  - Spec §5.1 & `SCN-RULE-STEM-FN-GO-004` expect `SEMANTIC_STEM_EVASION` on AST identifiers (`SessionManager`) and `lasagna.yaml` to ban `manager`, `constants`, `consts`. `lasagna.yaml` omits those 3 stems, and `plugins/rule-topology/core/whitelist.rs` only checks filenames, never AST `@banned_stem` identifiers.
  - `RuleDagPurityPlugin::target_layer()` is hardcoded to `L3`, while Spec §6.1/§9.3 and `docs/test-plan/scenarios/rules.json` put `SILENT_SLOP_DETECTED` in `L2` (Exit `4`).
  - `proxy_hop` (`purity.rs`) greps for literal words `"delegate"`, `"forward"`, `"pass-through"` instead of single-statement parameter-forwarding ASTs (Spec §5.3).
  - `FsWorkspaceReader` / `OsDelegateRunner` emits `"pipeline/compiler-delegate-fault"` instead of `COMPILER_DELEGATE_FAULT` (`SCN-PIPE-COMPILER-TP-RS-005`).

---

### 2. "P3" Manifest Claims vs. Stubbed / Missing Reality

`REPO_MAP.md` and 13 `manifest.yaml`s declare **`phase: P3`** (which requires zero stubs, complete `core/`/`adapters/`, `contracts/*/tests/**`, and `apps/*/tests/*.smoke.*`), contradicting `AGENTS.md` (`Active Phase: P2`):

- **Zero Tests in P3 Units:** `contracts/kernel-ir`, `contracts/plugin-abi`, and `apps/cli` are all `phase: P3`, yet **none** have `tests/` suites (`require-behavioral-contract-pass` / L5 `*.smoke.*` fail immediately if actually evaluated).
- **Declared Rules with Zero Implementation:**
  - `plugins/rule-dag-purity` (`P3`) registers ~37 rules in `assets/rules.json` & `core/context.rs`, but `purity.rs` + `dag.rs` **never implement** `enforce-namespace-ownership` (`CROSS_DOMAIN_TABLE_ACCESS`), `require-valid-port-boundaries`, `require-bounded-io`, `no-unbounded-queries`, `require-idempotent-mutations`, `no-high-cardinality-labels`, `no-insecure-dev-shortcuts`, `enforce-expand-and-contract-ddl`, `no-premature-caching`, `zero-unused-deps`, `require-pinned-dependencies`, `no-stale-feature-flags`, or `no-premature-domain-tests`.
  - `plugins/rule-topology` (`P3`) declares 6 rules in `assets/rules.json`, but `whitelist.rs` **never implements** 5 of them (`freeze-baseline`, `rule-of-three-clones`, `zero-baselined-debt`, `zero-phantom-ownership`, `strict-single-file-dir`).
- **P3 `apps/cli` Depends on P2 Crates:** `apps/cli` (`P3`) wires `domain-sandbox` (`P2`), `lang-ts/go/py` (`P2`), `cmd-scaffolder` (`P2`), `sync-harnesses` (`P2`), and `codegen-idl` (`P2`), forcing `p2_refusal()` errors for `init`, `scaffold`, `domain`, `preset`, and `mcp`. At `P3`, upstream `allow_fake_fallback` is `false`.

---

### 3. Self-Hosted Governance Violations (LASAGNA Failing Its Own Rules)

- **0-LOC Empty File:** `plugins/codegen-idl/core/registry.rs` is completely empty (`0` bytes) → violates L1 `ZERO_LOC_FILE_FORBIDDEN` (`just bootstrap-verify` fails).
- **Kernel Visibility Leak:** `domains/pipeline/lib.rs` exports `pub mod ports;` directly violating `domains/pipeline/AGENT.md` and Spec §2.3 (*"Keep `core/` and `ports/` crate-private"*), solely so `apps/cli/cli.wiring.rs` can import `WorkspaceReaderPort`.
- **Windows vs. Unix CI Gate Asymmetry (`justfile`):** `[unix] bootstrap-verify` runs `test-plan-lint`, hardlink checks (`-links +1`), and YAML anchor/alias checks. `[windows] bootstrap-verify` silently skips all three.

---

### 4. Redundancies & Duplicated Code

- **3x Glob Matchers:** `globset` is a workspace dependency used in `domains/containment/core/scope_guard.rs`, yet `plugins/rule-dag-purity/core/context.rs` and `plugins/rule-topology/core/whitelist.rs` each copy-paste a custom 40-line `glob_match`/`seg_match`/`seg_lit_match`/`lit_go` (even though `rule-topology/Cargo.toml` already imports `globset`!).
- **4x `atomic_write` Implementations:** Duplicated independently in `domains/pipeline/adapters/file_stage.rs`, `domains/containment/adapters/gix_worktree.rs`, `domains/plugin-registry/adapters/fs_registry.rs`, and `platform/telemetry/adapters/audit_jsonl.rs`—none with the Windows lock-retry backoff required by Spec §0.4/§9.2.
- **8x Hex Encoders & 10x `phase_rank` Parsers:** `hex_encode`/`hex32`/`hex_string`/`hex_id`/`decode_hex` and `phase_rank`/`rank_of`/`phase_rank_of` are re-implemented in nearly every crate instead of living in `kernel-ir` or `platform`.
- **Dual L2 Token Accounting:** `domains/pipeline/adapters/file_stage.rs::estimate_bpe_tokens` (`bytes / 4`) feeds `stage_plan.rs::build_token_budget_diagnostics`, duplicating `plugins/ctx-bpe/core/counter.rs::evaluate_token_budgets` (`tiktoken-rs`). Meanwhile `report_plan.rs::footer_token_estimate` still uses `bytes / 4`.
- **Hardcoded Rule Metadata Duplication:** `plugins/rule-dag-purity/core/context.rs` embeds a second hardcoded schedule (`RuleDef` macro table + `DEFAULT_NON_SUPPRESSIBLE` + `Gate::AtLeast`), duplicating `lasagna.yaml` and `plugins/lifecycle-sdd/core/schema.rs`.
- **Dead / Duplicate Helpers:**
  - `domains/pipeline/flow/stage_dispatch.rs`: `collect_compiler_specs`, `unit_in_scope`, and `eval_unit_semantics` duplicate `collect_l4_specs`, `unit_active_for_stage`, and inline eval inside `run_l4_compiler`.
  - `apps/cli/cli.wiring.rs::containment_exit`: `LiveSourceOutputForbidden` and `LiveSourceOutputTarget` are duplicate error variants.
  - `plugins/lang-rust/core/delegate.rs::eval_rust_semantics` re-checks `purity`, `stubs`, and `loop_io` in L4 on top of `rule-dag-purity` in L3.

---

### 5. Test Plan vs. Spec & Harness Drift

- **Wrong Directory & Filenames:** Spec §2.1/§10.1/§10.3 reference `docs/examples/test-plan/`, `scenarios.*.json`, and `deslopify-harness.json`. Repo uses `docs/test-plan/`, `scenarios/*.json`, and `harness.json`.
- **Fake Linter in `justfile`:** `test-plan-lint` claims *"Validates scenario schemas and snippet syntax"* against `catalogue.schema.json`, `rules.json`, and tree-sitter—actually just checks `schema_version == '1.0.0'` and 3 JSON keys.
- **Failing Completeness Gate (`docs/test-plan/harness.json`):**
  - Requires 4 quadrants (`TP`, `TN`, `FP_guard`, `FN_evasion`) *per rule* and all 11 `threat_vector`s. Current 33 scenarios cover neither: 5 threat vectors (`forged_unsigned_approval`, `unchecked_demotion_wipe`, `locked_contract_bypass`, `floating_remote_dep`, `silent_slop_insertion`) have **0** tagged scenarios; `e2e` tier and `lasagna-mcp` binary have **0** scenarios.
- **Unrunnable / Self-Contradictory Scenarios:**
  - `SCN-ADV-TIMEOUT-TP-AG-004` writes `.lasagna/plugins.idx` directly without `lasagna.yaml`/`lasagna.lock` entries (which `reconcile_plugin_registry` rejects before spawn).
  - `SCN-LIFE-PROMOTE-TN-RS-002` passes `--sign` without `--sig` in an isolated `TempDir` expecting `ssh-agent` to hold a key matching a hardcoded dummy `allowed_signers` pubkey.
  - `SCN-ADV-NAMESPACE-FN-RS-006` sets `subsystem: "L4"` (matching Spec §5.3) while asserting `exit_code: 3` and `layer_health[3] = Fail` (L3).
  - `SCN-PIPE-PREC-TP-RS-001` asserts `layer_health: ["Fail", "Fail", "Pass", "Fail", "Skip", "Skip", "Skip"]`, which expects L1–L3 to run *after* L0 already failed (`Fail`), even though `--no-fail-fast` is passed; yet L0 `execute_check_full` still skips L4–L6 without explanation (`Skip`).



### 6. Control-Plane Config & Reporting Gaps

- **`filename_template` & `reporting.output` Dead Config (`apps/cli/cli.wiring.rs`):** Spec §4.0.3 requires `CLI > reporting.output > stdout` precedence and synthesizing `{command}-{scope}-{trace_id}.{ext}` when `--output` is a directory or ends in `/`. `write_report` ignores `cfg.reporting.output` completely and passes `output_path` raw to `write_report_atomic` with zero directory/template expansion.
- **Pagination Clamps & `WARN`s Unwired (`apps/cli/cli.wiring.rs`):** `platform/telemetry/adapters/audit_jsonl.rs` exposes `resolve_pagination`, yet `run_check_command` never calls it. Consequently `--limit > max_page_size`, `--page > total_pages`, `--format sarif`, and file sinks emit **zero** stderr `WARN`s—breaking `SCN-CLI-SARIF-BYPASS-TN-AG-005` (which also expects `"--format sarif bypasses pagination"`, whereas `footer.rs` formats `"--page/--limit ignored under --format sarif (full report emitted)"`).
- **Hardcoded Language Config Ignoring `lasagna.yaml` (`plugins/rule-dag-purity/core/purity.rs`):** `pure_only` checks a hardcoded Rust-centric `BANNED_PURE_CALLS` array instead of reading `plugins_config.<lang>.purity_banned_in_core` from `cfg`, violating Spec §7.1 ("zero hardcoded language syntax").

---

### 7. `.scm` Capture Keys & Grammar Contract Drift

- **Singular vs. Plural Capture Key Mismatch (`plugins/lang-*/assets/*.scm` vs `plugins/rule-dag-purity/core/purity.rs`):**
  - Spec §7.2 defines 11 canonical keys (`exports`, `imports`, `stubs`, `sql_tables`, `tests`, `purity`, `flow_math`, `loop_io`, `primitives`, `slop`, `stems`).
  - All 4 `.scm` files emit `@lossy_primitive` (singular), `@export_sym` / `@export_alias`, `@stub_macro` / `@stub_ctor`, `@test_attr` / `@test_fn`.
  - `purity.rs` queries `qid_hits(m, &["primitives"])` and `qid_hits(m, &["exports"])` (plural)—matching **zero** `@lossy_primitive` or `@export_sym` hits. `error_erasure` queries `"error"` when **no** `.scm` file defines an `@error` capture.
- **11x Monolithic `.scm` Duplication (`plugins/lang-*/lang-*.flow.rs`):** `grammar()` inserts the **entire** `.scm` file under all 11 keys of `queries_scm` (`queries_scm.insert((*key).into(), scm.into())`). Merging `queries_scm` per Spec §8.4 compiles and runs the exact same patterns 11 times per file.
- **Broken Query Coverage:**
  - `rust.scm` lacks `#[cfg(test)]` (only catches `#[test]`) and has **no** `@purity_call` query (only `@banned_unsafe`), missing `SystemTime`, `rand`, `std::env`.
  - `typescript.scm` `@loop_io` only matches `for_statement`, missing `Promise.all(ids.map(...))` required by `SCN-RULE-LOOP-FN-TS-006`.

---

### 8. Lifecycle, Quarantine & Demote Defects

- **`promote` Skips Current-Phase Completion & Verification (`plugins/lifecycle-sdd/core/planner.rs`, `apps/cli/cli.wiring.rs`):**
  - Spec §5.4 Gate 1 requires 0 errors and 0 unsuppressed warnings under the current phase (`PROMOTE_REQUIRES_CURRENT_COMPLETE`). `plan_promote_unit` only checks `unit.manifest.phase_anchors.contains_key(current)`—broken/stubbed units pass Gate 1.
  - `run_promote_command` never executes the verification `stages` or `test_globs` returned in `TransitionPlan` (Spec §9.2 step 3) before writing manifests.
- **`demote --restore` Leaves Untracked Files Behind (`domains/containment/flow/transition.rs`):** `checkout_restore` explicitly leaves worktree-only files on disk for the sweeper, and `execute_demote` never invokes `sweep`. `SCN-LIFE-DEMOTE-RESTORE-TN-RS-005` (`uncommitted.rs` must be `absent` post-restore) fails. Also `plan_demote_unit` never rejects upward/no-op `target_rank >= current_rank`.
- **Incomplete `sweep` Rules (`domains/containment/core/quarantine.rs`, `gix_worktree.rs`):** `plan_sweep_targets` hardcodes `LEGACY_ROOT` (`"legacy"`) instead of `config.topology.legacy_paths`, and ignores `hard_control_locks` and `PhaseSpec.write_rules` (Spec §4.0.1/§8.3). `restore_from_quarantine` doesn't acquire `.lasagna/.lock` or verify `pre_blake3`.
- **`non_inheritable` Ignored in Pipeline (`domains/pipeline/core/stage_plan.rs`, `contracts/kernel-ir/idl/lifecycle.rs`):** `ConfiguredRule` in Spec §3.1/IDL omits `non_inheritable: bool`, and `effective_phase_spec` merges all lower-phase `rules` unconditionally—leaking `P1` `no-function-bodies` and `P2` `stub-only-impl` into `P3`/`P4`.

---

### 9. Cache, Telemetry & Context Packer Gaps

- **Cache Key Formula Dead (`domains/pipeline/adapters/fs_workspace.rs` vs `platform/cache`):**
  - `platform/cache/core/cache_key.rs::compute_module_key` implements the Spec §6.3 8-input BLAKE3 key, but `RayonTreeSitterPool` never calls it—using `cached_modules_batch` keyed strictly by `(domain, file_blake3)`. Editing `lasagna.yaml`, `lasagna.lock`, `baseline.json`, `Cargo.toml`, or ABI pins **never invalidates** `.lasagna/cache/content/`.
  - `get_lifecycle` / `put_lifecycle` are unused; `LifecyclePlugin::describe` runs uncached every invocation.
- **Broken Truncation & Missing SARIF Taxa (`platform/telemetry`):**
  - `write_report_atomic` (`audit_jsonl.rs`) slices raw strings at `max_bytes` (`rendered.truncate(cut)`), producing **invalid JSON/SARIF** instead of setting `"truncated": true` (Spec §9.3).
  - `sarif.rs` never emits `tool.driver.taxa` (`CWE`, `SOC2`, `ISO27001` per Spec §6.5).
  - `render_screen_output` returns `Err(TelemetryError::NotImplemented)` for `"sarif"`.
- **Fake Tier C Stripping (`plugins/ctx-bpe/core/packer.rs`):** Spec §5.5 requires syntax-preserving CST body stripping with `<5ms` re-parse fallback. `module_signature_text` only prints `fn <name>` (no params, return types, or fields—and returns `""` anyway since `exports` are empty without tree-sitter). `write_boundary` reads `phase_overrides` raw, skipping inherited rules and `{unit}` substitution.

---

### 10. Lockfile Poisoning, Registry & Dead CLI Surfaces

- **Self-Hosted `lasagna.lock` Fails Own Check (`lasagna.lock` vs `domains/pipeline/flow/run_check.rs`):** `execute_check_full` unconditionally runs `validate_frozen_snapshot(&snap)`, which emits a diagnostic whenever `preset.sha256 == [0u8; 32]`. `lasagna.lock` pins `sdd-5` at `"0000...0000"`, so `lasagna check` flags its own lockfile.
- **Unreachable `fetch` / `add` & Broken Binary Path Resolution (`apps/cli/cli.wiring.rs`, `domains/plugin-registry`):**
  - `run_plugin_command` rejects `add` and doesn't route `fetch`, `update`, or `remove`, leaving `domains/plugin-registry/flow/fetch.rs` (`fetch_locked_batch`) dead code.
  - `discover.rs::plugin_binary_path` looks up `<download_dir>/<plugin_id>` directly, ignoring the actual binary filename/URL inside `platform_binaries` (e.g., `sql-lint-linux-x64` in `docs/examples/lasagna.lock`).
- **Unused Heavy Dependencies (`apps/cli/Cargo.toml`, `apps/mcp-server`):** `apps/cli` compiles `ratatui`, `crossterm`, and all 11 plugins while `init` and `mcp` unconditionally bail with `p2_refusal()`. `apps/mcp-server` is a 100% `todo!()` binary.



 ### 11. Containment Scope & Legacy Guard Bugs (`domains/containment/core/scope_guard.rs`)

- **Legal Legacy Edits Blocked:** `is_legacy_expansion` runs over *all* `dirty_files` (which include modified tracked files) and trims `/**` / `/*` for prefix matching. Editing an existing tracked file inside `legacy/**` wrongly triggers `LEGACY_EXPANSION_FORBIDDEN` (Spec §0.3/§5.1 allow edits, banning only net-new additions), and non-prefix globs like `**/legacy/**` break.
- **`--scope wave:<P>` Always Fails L6:** `scope_allowed_roots` filters `units` by `unit.unit.0 == *target` (single unit ID) and falls back to `[domains/<target>, plugins/<target>, ...]`. Passing `--scope wave:P3` resolves `allowed_roots` to `["domains/P3", ...]` and flags every unit in the wave as an out-of-scope escape.
- **`WriteRule` First-Match Shadowing:** `unit_write_access` returns on the first matching rule. In `lasagna.yaml` `P4`, `contracts/**` (`Locked`) precedes `{unit_root}/**` (`Writable`), and `verify_l6_scope_batch` receives no `root_allowlist`, leaving dirty root files (`Cargo.toml`, `README.md`) unexempted when `owning_unit` is `None`.

---

### 12. Exit Code & `CheckStateFooter` Violations

- **Missing Footer on Early Errors (`apps/cli/cli.wiring.rs`):** Spec §6.1 mandates emitting `CheckStateFooter` on **every** exit path regardless of stage failure. Every `die(...)` call across `run_check_command`, `run_ctx_command`, `run_promote_command`, `run_demote_command`, `run_sweep_command`, `run_plugin_command`, and `run_contract_command` prints `eprintln!("lasagna: {message}")` and exits without a footer or JSON envelope.
- **Wrong Exit Codes vs. Spec §9.3 & Test Plan:**
  - `plugins/rule-dag-purity/core/dag.rs::compute_contract_diff` sets `exit_code: 3` on violations (`CONTRACT_DRIFT_DETECTED`), whereas Spec §9.3 and `SCN-LIFE-DRIFT-TP-RS-003` require **`2`** (`BreakingContractDrift`).
  - `apps/cli/cli.wiring.rs::containment_exit` maps `DirtyTreeRequiresForce` to exit **`6`**, whereas `SCN-LIFE-DEMOTE-DIRTY-FN-RS-004` expects **`2`** (`GateBlocked`).
- **Redundant Health Splitter (`domains/pipeline/core/report_plan.rs`):** `split_l1_l2_l3_health(diags)` returns `[status, status, status]` (three identical copies), and `run_check.rs` indexes `[0]`, `[1]`, `[2]` across separate L1/L2/L3 calls.

---

### 13. Broken 2-Phase Import Resolution & Language Coupling

- **Non-Contract Cross-Domain Edges Silently Dropped (`plugins/lang-rust/core/resolver.rs`):** `resolve_specifier` returns `None` if `!is_contract_dir(&entry.dir)`, and `lang-typescript` / `lang-go` / `lang-python` resolvers are `todo!()`. Consequently, `DomainGraph` passed from `pipeline::run_l3_static` contains **zero** illegal domain-to-domain or plugin-to-plugin edges.
- **Brittle Rust Workaround in `rule-dag-purity` (`plugins/rule-dag-purity/core/dag.rs`):** To compensate, `batch_cross_edges` ignores `ImportEdge`s, re-parses `raw_imports` with `spec.split("::")`, and hardcodes Cargo crate prefixes (`domain_`, `plugin_`, `app_`, `platform_`)—violating Spec §7.1 (zero hardcoded syntax) and missing TS/Go/Python cross-domain imports completely.
- **Unscoped Legacy Import Check (`dag.rs::evaluate_batch`):** `no-legacy-imports` checks `spec.contains(g.trim_matches('*').trim_matches('/'))` across *every* module instead of scoping to `flow/**|core/**` (blocking legal `adapters/` legacy bridges).

---

### 14. `lang-rust` Resolver & Delegate Mismatches (`plugins/lang-rust`)

- **Grouped `use` Statements Broken (`core/resolver.rs`):** `resolve_cargo_imports` splits `import.specifier` on `'{'` and discards everything after it—turning `use crate::{core, ports};` into `crate::` (`lib.rs`) and losing both edges.
- **Test Globs Treated as Test-Name Filters (`core/delegate.rs`):** `cargo_unit_test_spec` extracts `"smoke"`/`"unit"` from `*.smoke.*` globs and passes it as a `cargo test` name filter, while every `Cargo.toml` in the repo sets `autotests = false` (so standalone `tests/*.smoke.rs` files aren't even compiled by Cargo unless manually declared).
- **Redundant Disk Walk (`adapters/fs_cargo.rs`):** `read_manifests` walks the entire filesystem from repo root on every `resolve_imports` call instead of reading from `WorkspaceSnapshot`.
- **Duplicate L4 Stub Escalation (`core/delegate.rs`):** `eval_rust_semantics` clones and re-emits compiler diagnostics containing `"todo"`/`"unimplemented"`/`"stub"` at `P3+`, duplicating L3 `zero-stubs` hits.

---

### 15. Baseline Ratchet & Freeze Gaps (`domains/pipeline`, `plugins/rule-topology`)

- **AST Hash Completely Ignored (`domains/pipeline/core/report_plan.rs`):** Spec §6.3/§8.7 keys `.lasagna/baseline.json` by `(rule_id, file, normalized_ast_hash)`. `apply_baseline_ratchet` and `prune_resolved_baseline` match solely on `(rule_id, file)`—so net-new violations of an already-baselined rule inside the same file silently pass as pre-existing debt.
- **`rule_id` Format Mismatch:** `SCN-PIPE-BASE-TP-RS-002` puts `"rule_id": "SEMANTIC_STEM_EVASION"` in `.lasagna/baseline.json`, while `rule-topology` and `rule-dag-purity` emit kebab IDs (`"rule-dag-purity/..."`), breaking equality matching.
- **`BASELINE_FROZEN_ERROR` Never Emitted:** `apply_baseline_ratchet` computes `is_baseline_frozen` (`frozen`), sets a boolean on `HygieneReport`, and never emits `BASELINE_FROZEN_ERROR` (`Exit 2`) for `SCN-PIPE-BASE-FROZEN-TP-RS-003`.

---

### 16. Lockfile URI Parsing & Capability Guard Gaps (`apps/cli`, `domains/plugin-registry`)

- **Fake URI Parser in CLI (`apps/cli/cli.wiring.rs`):** `source_uri_of` only checks `strip_prefix("local:")` and turns everything else (including `github:` and `git+https://`) into `SourceUri::Https { url, sha256: [0u8; 32] }`, ignoring `domains/plugin-registry/core/uri_guard.rs::parse_immutable_uri`.
- **`CodegenPlugin` Write Guard Too Loose (`domains/plugin-registry/core/uri_guard.rs`):** `validate_entry_capabilities` only checks `pattern.starts_with("contracts/")` for `CodegenPlugin` `fs_write`, failing Spec §7.4 which restricts `codegen-*` strictly to `contracts/*/idl/**` (`fs_read`) and `contracts/*/gen/**` (`fs_write`).
- **Git URI Grammar Drift (`uri_guard.rs`):** `parse_github` / `parse_git_https` accept `@<sha>` via `rfind('@')`, whereas Spec §7.3 grammar strictly requires `#<40-char-sha>`.
- **Hand-Rolled SHA-256 (`domains/plugin-registry/core/abi_verifier.rs`):** Implements a custom 70-line `sha256_digest` loop plus custom hex encoder/decoder duplicated again in `cli.wiring.rs`.
- **Plugin `supports_report` / `supports_scope` Unchecked (`cli.wiring.rs`):** Spec §4.2 requires rejecting `--output`/`--scope` at parse time (Exit `1`) when `CommandSpec` doesn't opt in; `run_external_command` never inspects `IndexedCommandSpec` for capability flags.

---

### 17. SSH Signer, Worktree Restore & Cross-Volume Bugs (`domains/containment/adapters/gix_worktree.rs`)

- **Signer Verification Mutates & Probes `ssh-agent` (`SshSignerAdapter`):** When `--sig` is omitted, `verify_signature` shells out to `ssh-add -L`, writes public keys into `std::env::temp_dir()` (instead of `.lasagna/tmp/`), and invokes `ssh-keygen -Y sign` inside a *read-only verification* port (`SignerVerifyPort`).
- **Partial `checkout_restore`:** `write_tree_to_worktree` writes blobs directly to disk without updating the Git index, skips `apps/*` mounts (Spec §8.3), and does not fail-safe rollback multi-manifest writes in `write_manifests_batch` on mid-batch rename failure.
- **POSIX-Only `EXDEV` Fallback:** `move_file` checks `err.raw_os_error() == Some(18)` (Linux/macOS `EXDEV`). On Windows, cross-volume rename fails with `ERROR_NOT_SAME_DEVICE` (`17`), bypassing the copy+delete fallback.

---

### 18. Premature `published_anchor`, Stale `AGENTS.md` & YAML Strictness

- **P3 Contracts Locked as P4 Published (`contracts/*/manifest.yaml`):** Both `contracts/kernel-ir/manifest.yaml` and `contracts/plugin-abi/manifest.yaml` are `phase: P3`, yet both already set `published_anchor: "13496185994271083d2fff43097489de43a95835"` (Spec §3.1/§5.4/§9.1 mandate `published_anchor: None` until `P4`), prematurely freezing pre-ship branch iteration. Also every unit across the repo stamps the identical dummy `phase_anchors.P3` (`134961...`).
- **Stale `AGENTS.md` Fence:** `AGENTS.md` still says `Active Phase: P2` while `REPO_MAP.md` and 13 manifests are `P3`.
- **Snapshot Double-Hop & Missing `yaml_strict` (`apps/cli/cli.wiring.rs`):** `cli.wiring.rs` assembles `WorkspaceSnapshot` itself, serializes it to `.lasagna/cache/snapshot.json`, and `FsWorkspaceReader::load_snapshot` immediately deserializes it back. Neither `load_config` nor `read_manifest` enforces `yaml_strict` (`reject_duplicate_keys`, `reject_anchors_aliases`)—that check only exists in `justfile`'s Unix `grep`.

---

### 19. Missing OS Sandboxing & Windows Resilience (`domains/sandbox`, `platform/*`)

- **Zero OS-Native Containment (`domains/sandbox`):** Spec §0.4 & §7.3–7.4 mandate Landlock ABI ≥ 1 + `seccomp-bpf` (Linux), Seatbelt `sandbox-exec` (macOS), and Win32 Job Objects + Restricted Tokens (Windows) plus `setpgid`+`SIGKILL` process-tree kills. `OsStdioSandbox` returns `Err(SandboxFault::NotImplemented)`, and zero OS sandbox crates/syscalls exist in any `Cargo.toml`.
- **Zero Windows Lock-Retry Backoff:** Spec §0.4 & §9.2 require exponential backoff on Windows `PermissionDenied` during atomic `rename`—all 4 `atomic_write` implementations (`file_stage.rs`, `gix_worktree.rs`, `fs_registry.rs`, `audit_jsonl.rs`) fail immediately on the first `rename` error.
- **No `System32\OpenSSH` Resolution:** `gix_worktree.rs` spawns `"ssh-keygen"` / `"ssh-add"` bare instead of resolving system OpenSSH paths per Spec §9.2 step 4.

---

### 20. Unused Workspace Dependencies & Binary Bloat

- **`petgraph` Unused:** Imported in root `Cargo.toml` and `plugins/rule-dag-purity/Cargo.toml`, yet `core/dag.rs` hand-rolls both Tarjan SCC (`has_domain_cycles`) and BFS reachability.
- **`ignore` Unused:** Imported in `domains/pipeline/Cargo.toml`, yet `cli.wiring.rs::collect_unit_files` walks directories with raw `std::fs::read_dir`, ignoring `.gitignore` rules inside units (Spec §1.2).
- **`which` Unused in Sandbox:** Imported in `domains/sandbox/Cargo.toml` with zero call sites.
- **Dead TUI & Unmounted Plugin Bloat (`apps/cli/Cargo.toml`):** Compiles `ratatui`, `crossterm`, `domain-sandbox`, and 6 `P2` plugins (`lang-ts/go/py`, `cmd-scaffolder`, `sync-harnesses`, `codegen-idl`) directly into `lasagna` despite `init`/`mcp` returning `p2_refusal()` and `mounted_hooks` never registering them—hurting the `LASAGNA_RES=min` RAM/build budget. 
