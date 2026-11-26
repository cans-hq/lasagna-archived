Here’s the surgical audit. Zero fluff.

---

### 1. Unwired & Dead Surfaces (`todo!()` / P2 Refusals)
* **5 core CLI commands are hardcoded refusals:** `apps/cli/cli.wiring.rs` returns `p2_refusal()` for `init`, `scaffold`, `domain`, `preset`, and `mcp`. `contract` only implements `diff` (`pin` refuses; `add`, `extract`, `codegen` don't exist).
* **Empty / stubbed plugins:**
  * `plugins/codegen-idl`: `core/registry.rs` is **0 bytes** (breaks compilation of `registry::SUPPORTED` in `codegen-idl.flow.rs` AND violates `ZERO_LOC_FILE_FORBIDDEN`). `compiler.rs`, `os_idl_compiler.rs`, `fake_idl_compiler.rs` are all `todo!()`.
  * `plugins/cmd-scaffolder`: all 6 planner fns in `repo_map.rs`, `templates.rs`, `fs_scaffolder.rs`, `fake_scaffolder.rs` are `todo!()`. `apps/cli/Cargo.toml` doesn't even depend on `cmd-scaffolder` or `codegen-idl` despite `lasagna.yaml` enabling both.
  * `apps/mcp-server`: `main()`, `resolve_transport`, `list_tool_definitions`, `dispatch_tool_call` are all `todo!()`. `Cargo.toml` lacks `kernel-ir` and `plugin-abi` deps pinned in its `manifest.yaml`.
  * `domains/sandbox/adapters/fakes/fake_sandbox.rs`: all 3 methods are `todo!()`.
* **External plugin hooks are dead wires:** `dispatch_rule.rs` (`run_rule_plugin_batch`) and `dispatch_hook.rs` (all 5 typed hooks) are never called by `domains/pipeline` or `apps/cli`. External `RulePlugin`s in `lasagna.yaml` do nothing.
* **Offline trap in `plugin fetch`:** `apps/cli/cli.wiring.rs` wires `OfflineBlockedFetcher` into `run_plugin_command` unconditionally—so `lasagna plugin fetch` always dies with `OfflineNetworkForbidden`. `add|update|remove` aren't wired at all.
* **Missing E2E test harness:** `apps/cli/Cargo.toml` has no `catalogue.smoke.rs` test target and no `deslopify-mutants` feature (`ARCH §10.1/10.3`).

---

### 2. Fakes & Spec Violations (Self-Hosting + Security)
* **OS Sandbox is completely fake:** `domains/sandbox/adapters/stdio_sandbox.rs` spawns raw `Command::new(bin_path)` with **zero** Landlock, seccomp-bpf, Seatbelt, or Win32 Job Object / Restricted Token enforcement. `_caps` is ignored at the OS boundary. Timeout only calls `child.kill()` (no `setpgid`/`-pgid` tree kill—grandchild processes leak).
* **Self-hosting `P2` lie (`IMPL_FORBIDDEN_IN_P2`):** `lang-go`, `lang-typescript`, `lang-python`, `sync-harnesses`, and `domains/sandbox` are all stamped **`phase: P2`** in `manifest.yaml`/`REPO_MAP.md`, yet contain full implementations in `core/` and `adapters/` instead of `todo!()` stubs. Meanwhile `cli.wiring.rs` is **`phase: P3`** yet still has `p2_refusal` stubs.
* **`core/` purity violation in `rule-dag-purity`:** `plugins/rule-dag-purity/core/dag.rs` calls `.expect("rule registered")`—explicitly banned in `core/` at `P3` (`lasagna.yaml#purity_banned_in_core`).
* **Contract diff is byte-level, not semantic AST:** `dag.rs::compute_contract_diff` hashes raw file bytes and diffs byte lines (`"semantic AST diff (byte-level evidence at P3)"`), instead of comparing `ExportedSymbol.normalized_sig_hash` / `transitive_type_hash`. Non-breaking whitespace/comment edits trigger `CONTRACT_DRIFT_DETECTED`.
* **Single-pass CST claim is false:** `FsWorkspaceReader` / `RayonTreeSitterPool::parse_file` (`fs_workspace.rs`) runs 11 separate `QueryCursor::matches` loops per file instead of a unified `.scm` query pass (`ARCH §8.4`).
* **`RuleOfThree` clone detector is string equality:** `plugins/rule-topology/core/whitelist.rs::rule_of_three_clones` compares whitespace-collapsed raw source strings. Renaming any local variable (`SCN-CMP-FNEVASION-RULE_OF_THREE_CLONE-RS`) bypasses it completely.

---

### 3. Pipeline, Containment & Detection Bugs
* **Double file I/O + L3 runs before L1/L2:** `domains/pipeline/flow/run_check.rs::run_static_stages` calls `ports.reader.collect_modules()` (reads + hashes every file), then immediately calls `collect_cst_modules()` which calls `stage_all()` (reads + hashes every file **a second time**) AND runs tree-sitter parsing *before* L1/L2 fail-fast!
* **L0 tamper breaks spec order:**
  * `cli.wiring.rs::prepare_inner` calls `load_config` *before* `verify_l0_hard_locks` (tampering `lasagna.yaml` syntax exits `1` instead of `6`) and persists `.lasagna/cache/snapshot.bin` *before* L0 aborts.
  * Under `--no-fail-fast`, `run_check.rs` still reads `.lasagna/cache` in L3 and still runs L3–L6 even when L0 failed (contradicting `SCN-PIPE-PREC-TP-RS-001` expecting L3–L6 `Skip`).
* **Unmapped files never checked:** `cli.wiring.rs::assemble_snapshot` only walks `macro_roots_of(cfg)` and never walks the repo root to populate `WorkspaceSnapshot.unmapped_files`. `OUT_OF_ALLOWLIST` / `UNMAPPED_FILE_ERROR` is unreachable.
* **Windows lock leak:** `domains/containment/adapters/gix_worktree.rs::acquire_lock` uses `LockFileEx`-less `create_new(true)` on Windows. With `panic = "abort"`, any crash leaves `.lasagna/.lock` wedged permanently.
* **YAML duplicate check bypass:** `cli.wiring.rs::find_duplicate_key` skips all `-` list lines (`if anchor.starts_with('-') { continue; }`) and is a brittle hand-rolled indent parser.
* **Tree-sitter `.scm` & `purity.rs` blind spots (scenarios will fail):**
  * **Rust implicit returns:** `rust.scm` `slop` only matches `return_expression`; `pub fn charge() -> bool { true }` (no `return`) is missed (`SCN-CMP-TP-SILENT_SLOP_DETECTED-RS`). `rust.scm` `slop` proxy-hop only matches `;`-terminated `expression_statement`; `{ port.submit(id, qty) }` is missed (`SCN-RULE-PROXY-FN-RS-003`).
  * **Rust `pub use ... as ...`:** `export_aliasing` only scans `exports` captures, but `rust.scm` captures `use_declaration` under `imports`, never `exports`.
  * **P2 stub smuggling:** `stub_rules` checks `m.has_impl_bodies && stub_count == 0`. Adding a single `todo!()` in a P2 `core/` file hides unlimited real implementation bodies in the same file.
  * **`error_erasure`:** only scans `slop` and `flow_math` captures, missing `let _result = std::fs::read_to_string("x");`.
  * **`bounded_io`:** `!text.contains(".take(")` lets `stream.take(1 << 20)` pass (`SCN-CMP-FNEVASION-UNBOUNDED_IO-RS`).
  * **`lang-python` unpinned deps:** `delegate.rs::unpinned_dependency_gate` splits *every* `=` line in `pyproject.toml`, falsely flagging `name = "pkg"` as `UNPINNED_DEPENDENCY_ERROR`.
* **Test-plan self-contradictions (`docs/test-plan/`):**
  * `OUT_OF_SCOPE_WRITE_FORBIDDEN` expects Exit `6` in `cli.json` (`SCN-CLI-OUT-OF-SCOPE-TP-AG-003`) vs Exit `1` in `completeness.json`.
  * `SCOPE_MUTATION_ESCAPE` expects `ScopeViolation` in `adversarial.json` vs `ContainmentFault` in `completeness.json`.
  * `COMPILER_DELEGATE_FAULT` expects `CompilerFault` in `pipeline.json` vs `InternalFault` in `completeness.json`.
  * `SCN-ADV-TIMEOUT-TP-AG-004` expects `local:builtin/test-stub-hang` with `sha256: "0000..."` to run and timeout, while `uri_guard` / `discover.rs` has no `test-stub-hang` binary and rejects plugins missing from `lasagna.yaml#external_enabled`.

---

### 4. Redundancies & Bloat
* **4× copy-pasted atomic write/backoff:** `rename_with_backoff`, `rename_retryable`, and `atomic_write` are duplicated verbatim in `domains/pipeline/adapters/file_stage.rs`, `domains/plugin-registry/adapters/fs_registry.rs`, `domains/containment/adapters/gix_worktree.rs`, and `platform/telemetry/adapters/audit_jsonl.rs`.
* **3× copy-pasted manifest walker:** `read_bounded` + `walk_manifests` are duplicated verbatim in `plugins/lang-go/adapters/fs_gomod.rs`, `plugins/lang-python/adapters/fs_pyproject.rs`, and `plugins/lang-typescript/adapters/fs_tsconfig.rs`.
* **2× telemetry screen engines:** `platform/telemetry/core/screens.rs` (`render_screen`) and `platform/telemetry/core/footer.rs` (`render_tty_envelope`) duplicate TTY rendering and `exit_precedence_rank` (also duplicated as `exit_priority` in `domains/pipeline/core/precedence.rs`).
* **Scattered mini-helpers:** `hex` encoding (`kernel-ir`, `report_plan.rs`, `planner.rs`, `dag.rs`, `screens.rs`, `footer.rs`, `cli.wiring.rs`), `phase_rank`, `layer_of_segment`, and `scope_label` (`cli.wiring.rs::scope_label` literally just wraps `scope_label_of`) are copy-pasted across crates.
* **Spec-mandated crates unused / bypassed:** `ARCH §1.2` specifies `petgraph`, `minijinja`, and `ignore`; none of the consuming `Cargo.toml`s import them (hand-rolled Tarjan SCC in `dag.rs`, `todo!()` in `cmd-scaffolder`, manual `read_dir` loops in `lang-*`).
* **`rules.json` schema drift:** `plugins/rule-topology/assets/rules.json` is a bare list of 7 strings, forcing `justfile` to hardcode a 39-item `KERNEL_CODES` whitelist while `plugins/rule-dag-purity/assets/rules.json` uses structured rule metadata objects.
