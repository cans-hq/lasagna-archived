
# `workorder.md` — P3 Stabilization & Remediation (4 Parallel Zero-Context Agents)

**Repository:** `lasagna-cli` (Rust Cargo workspace, self-hosted architectural governance kernel).  
**Current Phase:** `P3` (`REPO_MAP.md`: all kernel domains, plugins, platform crates, and apps are at `P3`; `frontend/web` and `infra/runtime` are `P0`).  
**Mandate:** Execute all 4 workstreams in parallel with **zero file conflicts** and **zero cross-agent compile dependencies**.

---

## 0. Mandatory Protocol for ALL Agents (Zero-Context Rules)

Read and obey these invariants literally before writing a single line:

1. **Frozen Contracts (CRITICAL):** `contracts/kernel-ir/**` and `contracts/plugin-abi/**` are **READ-ONLY** during this wave. Do NOT modify any public struct, enum, or trait signature in `contracts/*`, `domains/*/lib.rs`, `domains/*/flow/**`, or `plugins/*/lib.rs`. All 4 agents compile against the existing `contracts/*` ABI.
2. **DAG Law (`just dag-guard`):**
   - `domains/*` and `plugins/*` MUST NEVER import each other (`Cargo.toml` deps are strictly `contracts/kernel-ir`, `contracts/plugin-abi`, and for `domains/pipeline` only, `platform/telemetry`).
   - `domains/*/lib.rs` exports `pub mod flow;` and `pub mod adapters;` ONLY (`core/` and `ports/` stay private `mod`).
   - `plugins/*/lib.rs` exports ONLY its `*Plugin` struct(s).
3. **Pure `core/` Law:** Zero `std::fs`, `std::net`, `std::env`, `std::process`, `std::time`, `unsafe`, or `.unwrap()` inside any `core/` module. All I/O lives in `adapters/` behind `ports/` traits.
4. **No `P3` Domain/Plugin Tests (CRITICAL):** All `domains/*` and `plugins/*` units are at `P3`. **NEVER create `tests/**`, `*.unit.*`, `*.smoke.*`, or `#[test]` inside `domains/*` or `plugins/*`** (triggers `PREMATURE_DOMAIN_TESTS`, Exit `3`). Integration/smoke tests at `P3` are permitted ONLY in `apps/cli/tests/*.smoke.rs`, `apps/mcp-server/tests/*.smoke.rs`, and `contracts/*/tests/**`.
5. **No Slop, No Stubs, No Banned Names:**
   - Zero `todo!()`, `unimplemented!()`, dummy `return true`/`Ok(())`, `let _ = fallible_call()`, or empty `catch {}`.
   - Zero `sh -c` / `bash -c` / `cmd /c` subprocess calls; resolve binaries via `which` and execute directly.
   - Banned file stems: `utils`, `helpers`, `common`, `misc`, `shared`, `temp`, `scratch`, `debug`, `manager`, `constants`, `consts`. Banned suffixes: `_v2`, `_old`, `_copy`, `.bak`, `.tmp`.
   - Banned files: `.gitkeep`, 0-LOC empty files, YAML anchors/aliases (`&`/`*`).
6. **Topology & File Size Caps:**
   - `domains/*`: `dir` layout (`flow/`, `core/`, `ports/`, `adapters/`), max depth `3`, `dir` layers hold `2..=8` files (`ports` and `adapters` min-exempt).
   - `plugins/*`: `flow` is flat (`{unit}.flow.rs`), `ports` is flat (`{unit}.ports.rs`), `core` and `adapters` are `dir` (`core/` requires `>= 2` and `<= 8` files).
   - `apps/*`: `flat` layout (`{unit}.{layer}.rs`, allowed layers: `routes`, `workers`, `wiring`, `tests`).
   - File BPE cap: `<= 3000` (`* 1.4 = 4200` tokens for Rust), `flat_max_loc: 500`, `max_loc_per_unit: 8000`.
7. **Verification Gate (Run before finishing your branch):**
   ```bash
   just bootstrap-verify
   just dag-guard
   cargo check --workspace --profile min-res
   just test
   ```

---

## Disjoint Ownership Matrix

| Agent | Exclusive Write Scope | Strictly Off-Limits |
|---|---|---|
| **Agent 1** | `Cargo.toml`, `domains/containment/**`, `domains/pipeline/**`, `platform/cache/**`, `platform/telemetry/**` | `contracts/*`, `plugins/*`, `apps/*`, `lasagna.yaml` |
| **Agent 2** | `plugins/rule-dag-purity/**`, `plugins/rule-topology/**`, `plugins/ctx-bpe/**` | `contracts/*`, `domains/*`, `platform/*`, `plugins/lang-*`, `apps/*` |
| **Agent 3** | `plugins/lang-rust/**`, `plugins/lang-typescript/**`, `plugins/lang-go/**`, `plugins/lang-python/**` | `contracts/*`, `domains/*`, `platform/*`, `plugins/rule-*`, `apps/*` |
| **Agent 4** | `plugins/lifecycle-sdd/**`, `plugins/cmd-scaffolder/**`, `plugins/sync-harnesses/**`, `apps/cli/**`, `apps/mcp-server/**`, `lasagna.yaml` | `contracts/*`, `domains/*`, `platform/*`, `plugins/lang-*`, `plugins/rule-*`, `plugins/ctx-bpe/**`, root `Cargo.toml` |

**Read-Only for all agents:** `contracts/kernel-ir/**`, `contracts/plugin-abi/**`, `lasagna.lock`, `AGENTS.md`, `REPO_MAP.md`, `justfile`, `docs/**`.

---

## Agent 1 — Kernel Containment, Auth, Cache & Pipeline Runtime

**Owned Paths:** `Cargo.toml`, `domains/containment/**`, `domains/pipeline/**`, `platform/cache/**`, `platform/telemetry/**`  
**Context:** You own the microkernel execution engine, git containment, persistent IR cache, and telemetry sinks. Keep all public signatures in `domains/*/lib.rs`, `domains/*/flow/*`, `platform/*/lib.rs` backward-compatible with `apps/*` callers.

### Tasks
1. **Replace Fake Signature Verification (`domains/containment/adapters/gix_worktree.rs`):**
   - `DetachedSignerAdapter::verify_signature` currently accepts any non-empty file without cryptographic verification.
   - Replace with real `ssh-keygen -Y verify` execution against `.lasagna/allowed_signers` (`-f <allowed_signers> -n lasagna -I <principal> -s <sig_path>` or detached signature check via `which::which("ssh-keygen")` + `wait-timeout` bounded wait, zero shell). Fail closed (`SignatureInvalid` / `SignatureRequired`) if `ssh-keygen` fails, `.lasagna/allowed_signers` is missing/empty, or verification exits non-zero.
2. **Implement `demote --restore` Containment Adapter & Flow (`domains/containment`):**
   - In `domains/containment/ports/git_containment.rs`, `adapters/gix_worktree.rs`, and `flow/transition.rs`: implement `DemoteMode::Restore` end-to-end:
     - Verify clean unit working tree unless `opts.forced == true` (`DirtyTreeRequiresForce`).
     - Compute `pre_restore_diff_hash` and `ArtifactRef` hashes prior to mutation.
     - Read `phase_anchors.<target>` SHA from `manifest.yaml`; abort if missing.
     - Execute `git checkout <sha> -- <unit_root>` (excluding `manifest.yaml`) via system `git` resolved with `which` + `wait-timeout`.
     - Diff `<sha>..HEAD` under `<unit_root>` and delete zombie files added after `<sha>` (both disk and git index), then prune emptied directories.
     - Write updated `manifest.yaml` post-checkout (preserving historical `phase_anchors.<target>`, stamping `phase_anchors.<from_phase>` with pre-demote `HEAD`).
3. **Fix Containment Lock, Rollback & Quarantine Hazards (`domains/containment`):**
   - `gix_worktree.rs::acquire_lock`: Fix `HELD_TRANSITION_LOCK` re-entrant bug where concurrent threads (e.g. `lasagna-mcp`) requesting the same `lock_path` both get `Ok(())`. Return `ContainmentFault::LockBusy` if already held in-process.
   - `gix_worktree.rs::write_manifests_batch`: Stage tempfiles inside `.lasagna/tmp/` (not unit dirs) and propagate/report rollback errors instead of `drop(fs::write(...))`.
   - `gix_worktree.rs::quarantine_tree`: Prune emptied directories after moving children to `.lasagna/quarantine/<id>/`.
   - `core/scope_guard.rs` & `flow/guard_scope.rs::target_is_fence_only_update`: Handle repos with no `HEAD` commit yet cleanly so newly initialized fenced `AGENTS.md` does not trigger `HARD_LOCK_TAMPER`.
4. **Purge Microkernel Abstraction Leaks (`domains/pipeline`, `domains/containment`):**
   - `domains/pipeline/core/report_plan.rs`: Stop hardcoding plugin rule IDs (`"zero-baselined-debt"`, `"freeze-baseline"`, `SCOPE_KERNEL_CODES`, `"STUB"`, `"ZERO_STUBS"`, `"HARD_LOCK"`, `"LOCK_TAMPER"`, `"LOCKFILE"`, `"ZERO_LOC"`). Classify via `Diagnostic.pipeline_layer`, `Diagnostic.exit_code`, and `PhaseSpec` rule metadata rather than string matching specific plugin leaf names.
   - `domains/pipeline/flow/verify_promote.rs`: Remove hardcoded `"PROMOTE_TEST_GLOB_UNCOVERED"` rule string and `graph_of` duplication if avoidable without changing `Plugin` ABI (delegate via `LifecyclePlugin` or `PhaseSpec` checks).
   - `domains/containment/lib.rs`: Stop re-parsing `lasagna.yaml` directly via `serde_yml` inside `sync_config` with hardcoded `"AGENTS.md"` fallbacks; read sync target metadata via the `WorktreePort` / passed snapshot config cleanly without `lib.rs` owning YAML parsing logic.
   - Remove `validate_filename_template` from `domains/containment/core/scope_guard.rs` if unused externally, or check callers in `apps/cli` — wait: `apps/cli` imports `check_out_of_scope_output` which calls `validate_filename_template`. Keep `check_out_of_scope_output`'s signature intact, and move internal template validation out of `scope_guard.rs` or into `platform/telemetry` (note: `domains/containment` cannot depend on `platform/telemetry` unless `Cargo.toml` allows it; keep `domains/containment` free of `platform/*` bloat or keep pure string check minimal).
5. **Implement Persistent Disk IR Cache (`Cargo.toml`, `platform/cache`):**
   - Add `bincode = "1.3.3"` (or `bincode` 1.x compatible with `serde`) to root `[workspace.dependencies]` in `Cargo.toml` and `platform/cache/Cargo.toml`.
   - Implement `DiskCacheStore` (or `TieredCacheStore` wrapping `MemoryCacheStore` + `.lasagna/cache/modules/<blake3>.bin` and `.lasagna/cache/lifecycle/<blake3>.bin` using `bincode` + `tempfile` atomic writes) in `platform/cache/adapters/disk_store.rs` (exported via `platform/cache/adapters/mod.rs`). Enforce bounded read/allocation limits on `bincode` deserialization to prevent corrupt-cache OOM.
   - Note: `apps/cli` and `apps/mcp-server` currently instantiate `MemoryCacheStore`; keep `MemoryCacheStore` public AND optionally have `MemoryCacheStore::with_cache_dir(root)` or `DiskCacheStore` ready, OR wire disk persistence inside `domains/pipeline` / `platform/cache` — wait: `domains/pipeline` does NOT depend on `platform/cache` (`ModuleCacheHook` is injected from `apps/*`). Therefore, **keep `MemoryCacheStore` working as-is AND add `MemoryCacheStore::open(cache_dir)` / `DiskCacheStore`** OR make `MemoryCacheStore::default()` stay pure in-memory while exposing `DiskCacheStore` for `apps/*` (coordinate in Post-Wave Integration, or add `cache_dir: Option<PathBuf>`).
6. **Fix Pipeline Memory, Stage Gating & Delegate Truncation (`domains/pipeline`):**
   - `adapters/fs_workspace.rs` & `RayonTreeSitterPool`: Do NOT buffer raw `Vec<u8>` bytes for the entire repo simultaneously in `stage_all` before L1/L2. Hash + extract `StagedFile` metadata for light L1/L2 without retaining all file `bytes` in memory; read source bytes on cache miss inside `parse_staged` workers.
   - `flow/stage_dispatch.rs`: Filter `run_l1_static` and `run_l2_static` modules by `unit_stage_enabled(snap, unit, 1)` and `unit_stage_enabled(snap, unit, 2)` (matching `run_l3_static`).
   - `adapters/fs_workspace.rs::OsDelegateRunner::run_one_spec`: Do NOT truncate compiler/test failures to 2 lines (`lines().take(2)`). Capture bounded diagnostic output (e.g., up to 4 KiB / 40 lines) so `rustc`/`tsc`/`mypy`/`pytest` locations survive.
   - `core/stage_plan.rs::resolve_max_workers`: Reject invalid non-numeric/`num_cpus/2` values cleanly (emit warning/error rather than silently pinning to `1`).
   - `adapters/fs_snapshot.rs::collect_unmapped_files`: Support arbitrary `unit_roots` prefix depths (not just 2 segments `first/second`) and skip redundant `git_inventory_files` work where `unmapped_files` isn't needed.
7. **Deduplicate Platform/Pipeline Helpers (`domains/pipeline`, `platform/telemetry`):**
   - Unify `atomic_write` (`file_stage.rs`, `audit_jsonl.rs`), `read_bounded` (`fs_workspace.rs`, `manifest_walk.rs`), and `collect_root_files` (`fs_snapshot.rs`, `stage_plan.rs`) inside `domains/pipeline` & `platform/telemetry`.

### Acceptance Criteria
- `DetachedSignerAdapter` invokes real `ssh-keygen -Y verify` and rejects forged/invalid signatures.
- `demote --restore` adapter + flow compiles and implements checkout + post-anchor zombie cleanup.
- `run_l1_static`/`run_l2_static` honor `ci_plan.stages`; `OsDelegateRunner` preserves compiler error context; `stage_all` does not retain whole-repo `Vec<u8>` across L1/L2.
- `just bootstrap-verify && just dag-guard && cargo check --workspace --profile min-res && just test` passes.

---

## Agent 2 — Rule Engines, AST Purity & Context Packer

**Owned Paths:** `plugins/rule-dag-purity/**`, `plugins/rule-topology/**`, `plugins/ctx-bpe/**`  
**Context:** You own L1/L2/L3 static rule evaluation, contract diffing, topology checks, and BPE context packing. Keep all public `*Plugin` struct names (`RuleDagPurityPlugin`, `RuleDagPurityCstPlugin`, `RuleTopologyPlugin`, `RuleTopologyCstPlugin`, `CtxBpePlugin`) and trait impls in `lib.rs` intact.

### Tasks
1. **Eliminate JSON Re-Serialization Tax (`rule_input_cfg` Removal):**
   - Delete `rule_input_cfg`, `inject_graph_and_edges`, `edge_json`, `inject_config_sections`, `inject_lexical_bans`, `unit_lexical_bans`, `inherit_lower_bans`, and `ban_json` from ALL THREE plugins:
     - `plugins/rule-dag-purity/rule-dag-purity.flow.rs`
     - `plugins/rule-topology/rule-topology.flow.rs`
     - `plugins/ctx-bpe/ctx-bpe.flow.rs`
   - Delete `core/typed.rs` (`typed_snapshot`) from all three plugins and eliminate the `cfg_section` / `plugin_section` / `parse_schedule` fallback soup (`plugins_config` vs `plugin_configs`, `current_phase` vs `phase`).
   - Pass `&RuleEvalInput<'_>` (`input.snapshot`, `input.graph`, `input.import_edges`) directly into `flow` -> `core`, reading typed `WorkspaceSnapshot`, `DomainGraph`, and `ImportEdge` fields natively.
2. **AST-Based `contract diff` (`plugins/rule-dag-purity/core/dag.rs`):**
   - Replace regex/token-splitting `symbol_signatures` + `normalize_contract_bytes` + line-LCS fallback in `compute_contract_diff` with structural comparison of `ParsedModule.exports` (`name`, `kind`, `normalized_sig_hash`, `transitive_type_hash`) when parsed modules are available (or tree-sitter parse on base vs live contract blobs), retaining clean diff line output for `ContractDiffEntry` while enforcing ABI drift via structural hashes.
3. **Fix `rule-dag-purity` Detection Gaps & Decompose `purity.rs`:**
   - Decompose `plugins/rule-dag-purity/core/purity.rs` (`1000+` LOC monolith) into focused submodules under `plugins/rule-dag-purity/core/` (`sql_audit.rs`, `slop_purity.rs`, `contract_rules.rs`, `namespace_rules.rs`, etc. — stay within `<= 8` files in `core/` and `< 3000` BPE per file).
   - Restore `max-stubs-per-file` (`params.max: 15`) enforcement in `stub_rules` (currently commented as retired in `purity.rs`, yet mandated by `assets/rules.json` and architecture spec).
   - Fix `error_erasure`: Do NOT restrict `let _ = ...` detection to 18 hardcoded function names (`read_to_string`, `fs::`, etc.); flag discarded fallible/call expressions captured by `@lasagna-query erasure`.
   - Fix `import_rooted_banned_calls`: Support TS/Python/Go aliased imports of banned modules, not just Rust `::` namespaces.
   - Fix `observed_routes`: Do NOT flag every `purity` string literal starting with `'/'` (like regexes or file paths); scope route extraction to HTTP/router registration contexts (`.get(`, `.post(`, `.put(`, `.delete(`, `.route(`, `@app.`, `@router.`, `HandleFunc`, etc.).
   - Fix `sql_verb_table`: When `sqlparser::GenericDialect` fails on interpolated/formatted SQL (`format!`, `+`, `${...}`) inside `sql_tables` or SQL adapter calls, emit a dynamic-SQL/ownership diagnostic rather than silently returning `None`.
   - Fix `observed_env`: Support Python `os.environ["KEY"]` / `os.getenv("KEY")` and multi-line calls.
4. **Implement Missing `rule-topology` Rules & Fix Gaps (`plugins/rule-topology`):**
   - Implement `rule-topology/rule-of-three-clones`: Normalize AST declaration/capture shapes across `core/` modules per unit, hash subtrees (`>= 40` AST nodes), and emit `RULE_OF_THREE_CLONE` (`exit_code: 3`, `at_least: 4` / `P4`) when identical non-trivial subtrees appear across `>= 3` distinct units.
   - Fix `case_collision_diagnostics` (`whitelist.rs`): Check ALL workspace paths (`snapshot.unmapped_files`, `unit.root_files`, `unit.layers`), not just `batch` parsed code modules.
   - Fix `phantom_ownership_claims` (`whitelist.rs`): Distinguish `owns_tables` (requires SQL mutation/DDL sink in `adapters/`) vs `reads_tables` (SQL `SELECT` in `adapters/`), and prevent comments or arbitrary identifier substrings from satisfying sink ownership.
   - Align LOC estimation (`spatial_limits.rs`) cleanly and document/derive `max_loc_per_unit` consistently.
5. **Fix `ctx-bpe` Bugs (`plugins/ctx-bpe/core/packer.rs`):**
   - Fix `resolve_phase`: Read the target domain/unit's actual `manifest.phase` from `ContextSlice` / `WorkspaceSnapshot` instead of taking `max` over `slice.contracts`.
   - Fix `auto` tier selection (`auto>full` -> `auto>used` -> `auto>sigs`) so `auto>used` accounts for `strip_unreferenced_symbols` sizes instead of raw `bpe_tokens` on non-contract files.

### Acceptance Criteria
- Zero `rule_input_cfg` or `typed_snapshot` JSON round-tripping remains in `rule-dag-purity`, `rule-topology`, or `ctx-bpe`.
- `purity.rs` is decomposed into `<= 8` clean modules under `plugins/rule-dag-purity/core/`, each well under `per_file` token cap.
- `rule-of-three-clones` and `max-stubs-per-file` are live; `observed_routes` stops false-positiving on file paths; `ctx-bpe` resolves target unit phase accurately.
- `just bootstrap-verify && just dag-guard && cargo check --workspace --profile min-res && just test` passes.

---

## Agent 3 — Polyglot Language Plugins & CST Queries

**Owned Paths:** `plugins/lang-rust/**`, `plugins/lang-typescript/**`, `plugins/lang-go/**`, `plugins/lang-python/**`  
**Context:** You own tree-sitter `.scm` queries, import resolvers, pragma extraction, and compiler/lint/test delegates for Rust, TypeScript, Go, and Python. Preserve all existing `AstCaptureHit` query section names (`exports`, `imports`, `mods`, `stubs`, `sql_tables`, `tests`, `purity`, `flow_math`, `loop_io`, `primitives`, `slop`, `stems`, `erasure`) and metadata capture names expected by `rule-dag-purity` and `pipeline`.

### Tasks
1. **Fix `.scm` Query Blind Spots & False Positives:**
   - **`plugins/lang-rust/assets/rust.scm`:**
     - `@lasagna-query loop_io`: Expand beyond `self.<field>` to also capture free-function / module calls (`call_expression`), local variable method calls inside `for_expression` / `while_expression` / `loop_expression`, AND `.map(...)` / `.for_each(...)` iterator closures (`call_expression` with `closure_expression` containing method/I/O calls).
     - `@lasagna-query flow_math`: Capture arithmetic (`+`, `-`, `*`, `/`, `%`, `+=`, `-=`, `*=`, `/=`, `%=`) inside `match_expression` arms, `else_clause` blocks, `closure_expression` bodies, and nested blocks (not just top-level `body: (block ...)`).
     - `@lasagna-query slop`: Capture single-statement explicit `return <literal>;` and single-expression dummy `Ok(())` / `Ok(true)` / `Ok(false)` / `Some(<literal>)` bodies (while keeping early-return arms inside multi-statement bodies exempt).
   - **`plugins/lang-typescript/assets/typescript.scm`:**
     - `@lasagna-query primitives`: Remove bare `(type_alias_declaration) @primitives` over-capture; capture only `(type_alias_declaration value: (_) @type) @primitives` / `predefined_type` so struct property names (`any`) in `type Foo = { any: string }` don't false-positive as `UNTYPED_ESCAPE_HATCH`.
     - `@lasagna-query slop` & `@lasagna-query erasure`: Remove brittle `(#eq? ... "{}")` exact-string predicate or match whitespace/comment-only empty catch blocks (`catch (e) { /* ... */ }` / `catch (e) { }`).
     - `@lasagna-query flow_math`: Cover `else_clause`, `switch_case`, `arrow_function` blocks, and `augmented_assignment_expression` (`+=`, `-=`, etc.).
   - **`plugins/lang-go/assets/go.scm` & `plugins/lang-python/assets/python.scm`:**
     - Expand `flow_math` in both grammars to cover `else`, `switch`/`select` (Go), `elif`/`match`/comprehensions (Python), and compound assignments (`+=`, `-=`, `*=`, `/=`).
     - Expand `erasure` in Go to catch `if err != nil { /* comment only */ }` and in Python to catch `except ...: ...` (Ellipsis) as well as `pass`.
2. **Fix Language Import Resolvers (`core/resolver.rs`):**
   - **Rust (`plugins/lang-rust/core/resolver.rs`):**
     - Fix `module_file` / `is_symbol_segment` so `crate::core::my_fn` resolves properly when `my_fn` is a lowercase function inside `core.rs` vs `core/my_fn.rs` (check `known` module paths if available or handle `crate::Type::assoc_fn` without dropping path roots).
     - Replace hand-rolled `package_name_of` line scanner with `cargo_toml::Manifest::from_str` (`cargo_toml` is already in `plugins/lang-rust/Cargo.toml`).
   - **TypeScript (`plugins/lang-typescript/core/{resolver.rs,tsconfig_parse.rs}`):**
     - Support `tsconfig.json` `"extends"` base config resolution across local relative paths.
     - Support `package.json` `"exports"` subpath mapping alongside `"imports"`.
     - Support barrel resolution for relative imports (`./foo` -> `foo.ts`, `foo.tsx`, `foo/index.ts`, or `foo/index.tsx` instead of blindly rewriting to `foo.ts`).
   - **Go (`plugins/lang-go/core/{resolver.rs,delegate.rs}`):**
     - Resolve relative and module imports to Go package directories (matching `.go` files in that directory), not hardcoded `format!("{}.go", ...)`.
     - In `delegate.rs::unpinned_dependency_gate`, filter out `req.indirect` dependencies (consistent with `unused_dependency_gate`) so transitive `// indirect` `go.mod` lines don't false-positive.
   - **Python (`plugins/lang-python/core/{toml_text.rs,dep_gates.rs}`):**
     - Fix `dep_name_of` and `pep508_unpinned` in `dep_gates.rs` to strip PEP 508 environment markers (`; python_version < "3.11"`) before checking version pins.
     - Handle multi-line inline tables and escaped quotes reliably in `toml_text.rs`.
3. **Standardize `pragma_text.rs` & `delegate.rs` Semantics:**
   - Ensure `pragma_text.rs` and `tier_filter` / `phase_schedules` / `published_contracts` behavior is 100% consistent across all 4 `lang-*` crates (no drift between languages on `lasagna-ignore`, `stub-until`, or `approved_by:` parsing).

### Acceptance Criteria
- All 4 `.scm` query files compile cleanly via `tree-sitter::Query::new` (no invalid node types or capture syntax).
- `loop_io`, `flow_math`, `slop`, `erasure`, and `primitives` cover the cases above across Rust, TS, Go, and Python.
- `lang-rust` uses `cargo_toml` for package name parsing; `lang-typescript` resolves barrel dirs + `extends` + `exports`; `lang-go` ignores `// indirect` pins; `lang-python` handles PEP 508 markers.
- `just bootstrap-verify && just dag-guard && cargo check --workspace --profile min-res && just test` passes.

---

## Agent 4 — Lifecycle, Scaffolder, CLI/MCP Apps & Control Plane

**Owned Paths:** `plugins/lifecycle-sdd/**`, `plugins/cmd-scaffolder/**`, `plugins/sync-harnesses/**`, `apps/cli/**`, `apps/mcp-server/**`, `lasagna.yaml`  
**Context:** You own lifecycle planning, scaffolding, harness syncing, both user-facing apps (`lasagna` CLI and `lasagna-mcp`), and the root `lasagna.yaml` configuration.

### Tasks
1. **Unlock `demote --restore` (`plugins/lifecycle-sdd/core/planner.rs`):**
   - Remove the artificial block on `DemoteMode::Restore` in `plan_demote_unit`.
   - Validate that `unit.manifest.phase_anchors.contains_key(target)` when `DemoteMode::Restore` is requested (emit `ANCHOR_MISSING` blocker if absent) and return a valid `DemotionPlan` so `domains/containment` executes the restore.
2. **Fix `plugins/cmd-scaffolder`:**
   - `core/repo_map.rs::build_init_report`: Wire `--unit-root`, `--allow`, `--legacy`, `--adopt` flags into the synthesized `lasagna.yaml` / `WorkspaceSnapshot` plan instead of silently ignoring them after validation.
   - `core/init_support.rs::day1_baseline_entries`: Stop hardcoding 3 synthetic checks; wire real L1–L3 static evaluation (accept pre-computed diagnostics or invoke pipeline check during `run_init_command` in `apps/cli` to populate `.lasagna/baseline.json` with real pre-existing debt).
   - Unify `REPO_MAP.md` table format between `cmd-scaffolder/core/repo_map.rs` (currently 5 columns) and `sync-harnesses/core/fence_render.rs` (3 columns) so `init`/`domain add`/`contract` and `check`/`promote` emit the exact same `REPO_MAP.md` schema.
   - Remove `--language` undocumented alias in `scaffold_plan.rs` / `contract_cmd.rs` (standardize on `--lang`, or cleanly map if required by existing smoke tests — check `apps/cli/tests/*.smoke.rs` before removing!).
3. **Harden & Align `apps/mcp-server`:**
   - **`mcp-server.routes.rs` (DoS Fix):** Bound `Content-Length` in `read_http_request` (reject `> 10 * 1024 * 1024` bytes with HTTP `413 Payload Too Large` before allocating `vec![0u8; content_length]`).
   - **`mcp-server.workers.rs::prepare` (Security Fix):** Run `verify_l0_hard_locks` and `verify_l0_lockfiles` before reading `lasagna.yaml` and assembling the snapshot (matching `apps/cli/cli.wiring.rs::prepare_inner`).
   - **`mcp-server.promote.rs` (Perf & Parity Fix):** Replace the O(N) `for unit in &wave_units { verify_unit_before_promote(...); }` loop with `domain_pipeline::flow::wave_promote::verify_wave_target_phase` (single wave pass, matching `cli.wiring.rs`), and include `current_complete_blocker` parity.
   - **`mcp-server.wiring.rs`:** Add `hex.workspace = true` to `apps/mcp-server/Cargo.toml` and replace hand-rolled `decode_hex32` / `decode_hex_bytes` with `hex::decode_to_slice`.
   - **MCP Tool Parity:** Expose `lasagna_demote`, `lasagna_domain_add`, `lasagna_preset`, and `lasagna_plugin` in `mcp-server.wiring.rs` (`list_tool_definitions` + `dispatch_tool_call`).
4. **Decompose `apps/cli` & Wire `lasagna plugin`:**
   - **Split `apps/cli/cli.wiring.rs` (`700+` LOC):** Move command execution workers (`run_check_command`, `run_ctx_command`, `run_promote_command`, `run_demote_command`, `run_sweep_command`, `run_init_command`, etc.) into `apps/cli/cli.workers.rs` (`apps/cli/manifest.yaml` explicitly allows `[routes, workers, wiring, tests]` with `layout: flat`). Keep `cli.wiring.rs` focused on config/plugin bootstrap and report sink plumbing so every file stays well under `per_file` BPE caps.
   - **Wire `lasagna plugin` & `locked_plugins`:** Parse `plugins:` entries from `lasagna.lock` inside `locked_state_of` (both `apps/cli` and `apps/mcp-server`) instead of returning `BTreeMap::new()`. Add `Plugin` subcommand routing (`list`, `doctor`, `fetch`, `add`, `update`, `remove`) in `apps/cli` enforcing offline/immutable pin checks (Exit `7` on floating URIs or zero digests).
   - Add integration/smoke coverage in `apps/cli/tests/` for the fixed behaviors (`mcp` L0/Content-Length guard, `demote --restore`, `plugin doctor`).
5. **Reconcile Root `lasagna.yaml`:**
   - Synchronize `lasagna.yaml` with `plugins/lifecycle-sdd/core/schema.rs` (`sdd-5`): either set `phase_overrides: {}` (matching `lasagna.yaml.tmpl` so the preset is authoritative and stops dropping `stub-only-impl`, `no-premature-tests`, `rule-of-three-clones`, `require-pinned-dependencies`) OR explicitly bring `phase_overrides` into 100% parity with `sdd-5` + `docs/examples/lasagna.yaml`.
   - Set `pipeline.l4_l5_max_workers: "num_cpus/2"` (remove hardcoded `"1"`).
   - Remove `plugins_config.lang-rust.purity_banned_in_core` drift (rely on canonical `rule-dag-purity` ban list per `lasagna.yaml.tmpl`).

### Acceptance Criteria
- `apps/mcp-server` runs L0 checks in `prepare`, caps HTTP `Content-Length`, and runs single-pass wave verification.
- `apps/cli/cli.wiring.rs` is split cleanly with `apps/cli/cli.workers.rs` (`flat` layout), and `lasagna plugin list|doctor` is wired.
- `lifecycle-sdd` permits `DemoteMode::Restore` when anchor exists; `cmd-scaffolder` and `sync-harnesses` agree on `REPO_MAP.md` format.
- `lasagna.yaml` has zero drift against `sdd-5`.
- `just bootstrap-verify && just dag-guard && cargo check --workspace --profile min-res && just test` passes.

---

## Post-Wave Integration Checklist (Integrator Only — Run After Merging Agents 1–4)

1. **Deduplicate Remaining Cross-Plugin/Kernel Boilerplate in `contracts/plugin-abi`:**
   - Extract shared `pragma_text` parser (`scan_pragma_line`, `split_pragma_fields`, `phase_like`), `tier_filter`, and `phase_schedules` helpers from the 4 `lang-*` crates into `contracts/plugin-abi` (keeping `plugin-abi` pure and free of FS/IO).
   - Pass `SyncConfig` into `ScopeVerifyHook::verify_l0_hard_locks` so `domains/containment` never reads `lasagna.yaml` directly.
   - Extract shared `locked_state_of` / `parse_locked_source_uri` / `atomic_write` helper into `platform/` or `contracts/` as appropriate under `dag-guard`.
2. **Refresh Contract Pins (if `contracts/*` touched in step 1):**
   ```bash
   cargo run --profile min-res -p app-cli -- contract pin plugin-abi --all --reason "post-wave ABI dedup"
   ```
3. **Full Self-Hosting Verification:**
   ```bash
   just bootstrap-verify
   just dag-guard
   cargo check --workspace --profile min-res
   just test
   just check global
   ```
