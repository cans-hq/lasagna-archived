
# WORKORDER — `lasagna-cli` P3 Stabilization (4 Parallel Agents)

## Global Ground Rules (MANDATORY FOR ALL 4 AGENTS)
You are editing a **self-hosted P3 Rust Cargo workspace** (`lasagna-cli`). Every unit listed below is at **`phase: P3`**.
1. **Strict Ownership Fence:** Edit ONLY files inside your assigned crate paths. Do NOT touch another agent's crates.
2. **Hard-Locked Files (DO NOT EDIT):** `lasagna.yaml`, `lasagna.lock`, `AGENTS.md`, `.lasagna/**`. Modifying them triggers `HARD_LOCK_TAMPER` (Exit 6).
3. **DAG Isolation:** `domains/*` and `plugins/*` MUST have zero dependencies on other `domains/*` or `plugins/*` crates in `Cargo.toml`. Bind strictly via `contracts/kernel-ir` and `contracts/plugin-abi`.
4. **Layer Purity (`core/`):** Inside `*/core/**`, **NEVER** use `std::fs`, `std::net`, `std::env`, `unsafe`, `unwrap()`, or `expect()`.
5. **No P3 Unit Tests in `domains/` or `plugins/`:** `tests/` directories and `#[test]` / `#[cfg(test)]` inside `domains/*` and `plugins/*` are **forbidden below P4** (`PREMATURE_DOMAIN_TESTS`). `apps/cli/tests/*.smoke.rs` and `platform/telemetry/tests/` are allowed at P3.
6. **Zero Stubs:** Never leave `todo!()`, `unimplemented!()`, or dummy returns in any P3 unit (`ZERO_STUBS_VIOLATED`).
7. **Baseline Verification:** Before finishing, run:
   `LASAGNA_RES=min just build` and `LASAGNA_RES=min just dag-guard`

---

## AGENT 1 — `plugins/rule-dag-purity` (AST Rules, Contract Diff & Pragma Dedup)
**Owned Paths:** `plugins/rule-dag-purity/**` ONLY.

### Context
`rule-dag-purity` implements L3 syntactic/DAG checks (`core/purity.rs`, `core/dag.rs`, `core/context.rs`) and `lasagna contract diff` (`rule-dag-purity.flow.rs`). Rule definitions live in `plugins/rule-dag-purity/assets/rules.json`. Because `lasagna.yaml` is hard-locked, rules scheduled with `"gate": "at_least:3"` in `assets/rules.json` activate automatically for P3+ units via `RuleCtx::active_for` without editing `lasagna.yaml`.

### Tasks
1. **Implement `TEST_IN_PRODUCTION_LAYER_FORBIDDEN` (P3–P4 test leak fix):**
   - Currently `no-premature-tests` ends at P2 (`at_most:2`) and `no-premature-domain-tests` only targets `tests/` paths. Test ASTs (`#[cfg(test)]`, `#[test]`, `describe(`, `func Test*`, `@pytest`) placed inside `flow/`, `core/`, `ports/`, or `adapters/` at P3–P4 pass silently.
   - Add `"rule-dag-purity/test-in-production-layer"` (`"code": "TEST_IN_PRODUCTION_LAYER_FORBIDDEN"`, `"exit_code": 3`, `"gate": "at_least:3"`, `"target": "flow/**|core/**|ports/**|adapters/**"`, `"per_module": true`) to `plugins/rule-dag-purity/assets/rules.json`.
   - Wire it in `core/purity.rs` (`evaluate_core_purity` + `premature_test_asts`) so any non-empty `"tests"` capture on a module in `flow/`, `core/`, `ports/`, or `adapters/` at P3+ emits `TEST_IN_PRODUCTION_LAYER_FORBIDDEN` (Exit 3).

2. **Fix `compute_contract_diff` (`rule-dag-purity.flow.rs` & `core/dag.rs`):**
   - **Fix hash-set mismatch:** `rule-dag-purity.flow.rs::diff_contracts` fetches `base_blobs` for *all* `UnitKind::Contract` units, then `dag.rs::compute_contract_diff` hashes *all* `blobs` into `old_abi_hash` against only `target_id`'s files into `new_abi_hash`. Scope `blobs` (or filter them) strictly to `contract_paths` belonging to `target_id`.
   - **Remove hardcoded `"contracts.kernel-ir"`:** In `dag.rs::compute_contract_diff`, when `target` is `None`, derive the target contract from `snap.contracts` (first contract or aggregate all contracts cleanly) instead of hardcoding `"contracts.kernel-ir"`.
   - **Replace byte-index diff & wire AST hashes:** `dag.rs::diff_entry` currently diffs `old.iter().enumerate()` byte-by-byte at index `i` and ignores `ParsedModule::exports` (`normalized_sig_hash`, `transitive_type_hash`). Replace byte-index comparison with line-based diffing (LCS or line-aligned delta) and incorporate structural symbol-signature comparison where parsed symbols are available.

3. **Fix `pure_only` & `bounded_io` precision (`core/purity.rs`):**
   - `pure_only` currently matches `text.starts_with(banned)` on `call_expression`s, which misses imported/aliased calls (`use std::fs as f; f::read(...)` or `use std::fs::read; read(...)`). Inspect module `raw_imports` alongside `purity` captures so calls via imported symbols/aliases rooted in banned namespaces (e.g. `std::fs`, `std::net`, `std::time`, `std::env`) are caught in `core/`.
   - `bounded_io` currently fires `UNBOUNDED_IO` on any `.read()` call, false-positiving on bounded Rust `std::io::Read::read(&mut buf)`. Exclude calls passing a `&mut` buffer slice or bounded reader, while keeping unbounded `read()` (no buffer / Python-style full read) flagged.

4. **Fix `diags.retain` collision (`core/purity.rs`):**
   - `evaluate_core_purity` deduplicates by `(rule_id, file, span)`. Since `ctx.pragma_violations` emits under `def.kebab` on the same `(file, span)` as a rule diagnostic, `retain` can drop one. Include `message` (or diagnostic code) in the dedup key so `INVALID_PRAGMA` never collides with a rule violation.

### Acceptance Criteria
- `cargo check -p plugin-rule-dag-purity` clean; zero `unwrap()`/`expect()`/`std::fs` in `core/`.
- Clean repo `lasagna contract diff` against `HEAD` no longer reports false drift when >1 contract exists.

---

## AGENT 2 — `plugins/rule-topology` & `plugins/lifecycle-sdd` (Pragmas & Lifecycle Monotonicity)
**Owned Paths:** `plugins/rule-topology/**` and `plugins/lifecycle-sdd/**` ONLY.

### Context
`rule-topology` enforces spatial layout, token/pragma limits, and `AGENT.md` checks (`core/whitelist.rs`, `core/spatial_limits.rs`). `lifecycle-sdd` merges `sdd-5` with `phase_overrides` (`core/schema.rs`) and plans `promote`/`demote` (`core/planner.rs`). Both plugins receive serialized `WorkspaceSnapshot` + `ResolvedGlobalConfig` JSON in `evaluate_path_batch` / `evaluate_cst_batch`.

### Tasks
1. **Fix `rule-topology` config lookup & `legacy_paths` / path-prefix bugs (`core/whitelist.rs`):**
   - `rule_of_three_cfg` and `agent_md_rules` currently call `cfg.get("plugins_config")`, `cfg.get("token_budget")`, `cfg.get("containment")` directly at root, bypassing `section(cfg, ...)`. Because `global_rule_config` nests `ResolvedGlobalConfig` under `cfg["config"]`, `containment.negative_invariants.required` silently evaluates to `false` and `rule_of_three` overrides are ignored. Switch all config reads in `whitelist.rs` to `section(cfg, ...)` (checking both `"plugins_config"` and `"plugin_configs"`).
   - `evaluate_path_batch` unconditionally emits an error for every module matching `limits.legacy_paths` (`"module {} lives under a legacy path"`). Remove that blanket module-level error—brownfield `legacy_paths` allow existing files and only block net-new additions in L1/L6 (`LEGACY_EXPANSION_FORBIDDEN`).
   - `phantom_ownership_claims` emits diagnostics against `Path::new(&format!("{}/manifest.yaml", unit.id.0))`, dropping the macro root. Use `Path::new(&unit.root).join("manifest.yaml")`.

2. **Enforce full inline pragma validation in `rule-topology` (`core/whitelist.rs`):**
   - `rule-dag-purity` only validates pragmas targeting `rule-dag-purity/*` rules. `rule-topology`'s `pragma_diagnostics` only checks `approved_by` at P4 and unit pragma counts—it never validates `reason:`, `until:` expiry (`current_rank >= until_rank`), or `max_pragma_horizon_phases` for pragmas targeting `rule-topology/*`.
   - Validate `reason` (non-empty), `until` expiry, horizon (`<= current + max_pragma_horizon_phases`), and `non_suppressible_rules` for any pragma targeting a `rule-topology/*` rule (emit `INVALID_PRAGMA`, Exit 4).

3. **Wire `DomainManifest.layer_caps` (`core/spatial_limits.rs`):**
   - `layer_caps` (`max_loc_per_unit`, `max_files_per_layer`) exists in `kernel_ir::idl::workspace::DomainManifest` but is ignored in `spatial_limits.rs`. Enforce monotonic per-unit overrides (`<= global cap`) when present on a unit's manifest.

4. **Fix `lifecycle-sdd` monotonicity bypass & plugin coupling (`core/schema.rs`, `core/planner.rs`):**
   - `schema.rs::merge_sdd_5_schema`: when `enforce_monotonic_tightening` is `true`, `spec.ci_plan = ci_plan.clone()` currently overwrites `strict`, `stages`, and `app_mount_policy` unconditionally—allowing overrides to turn `P4` `strict: true` into `false` or drop CI stages. Enforce monotonic tightening on `ci_plan`: reject lowering `strict` (`true -> false`), dropping any preset `stage`, or loosening `app_mount_policy` (`Production > Staging > DevFlagged > Forbidden`) with an error (`CONFIG_RELAXATION_DENIED`).
   - `planner.rs::canonical_target_rules`: currently hardcodes `rule-dag-purity/*` and `rule-topology/*` rule IDs inside `lifecycle-sdd`. Drive required target-phase rules from the merged `LifecycleSchema` / `snap.config.lifecycle.phase_overrides` (comparing against the baseline preset schema for that phase) instead of hardcoding foreign plugin rule IDs.

### Acceptance Criteria
- `cargo check -p plugin-rule-topology -p plugin-lifecycle-sdd` clean; zero `std::fs`/`unwrap()`/`expect()` in `core/`.
- `rule-topology` reads `containment.negative_invariants.required` from `config` and `lifecycle-sdd` rejects `ci_plan` relaxation under `enforce_monotonic_tightening: true`.

---

## AGENT 3 — `domains/pipeline` (Snapshot, `gix` Inventory, Transitive Hash, Dedup Parsing)
**Owned Paths:** `domains/pipeline/**` ONLY.

### Context
`domains/pipeline` owns snapshot assembly (`adapters/fs_snapshot.rs`), file staging & Tree-sitter pool (`adapters/fs_workspace.rs`, `adapters/file_stage.rs`), and L0–L6 orchestration (`flow/run_check.rs`, `flow/verify_promote.rs`, `flow/stage_dispatch.rs`).
**Interface Freeze:** Keep existing `pub` function signatures in `domains/pipeline/flow/*` and `domains/pipeline/adapters/*` backward-compatible so `apps/cli` and `apps/mcp-server` compile unchanged. Keep `core/` and `ports/` crate-private in `lib.rs`.

### Tasks
1. **Replace `git` subprocess with `gix` in `fs_snapshot.rs` (`collect_unmapped_files`):**
   - `git_inventory_files` currently spawns `Command::new("git")`, violating the `gix` L0–L2 SLA and failing when `git` CLI isn't available.
   - Add `gix.workspace = true` to `domains/pipeline/Cargo.toml` (already a workspace dependency—NOT a `domains/*` or `plugins/*` dep, so `dag-guard` stays green) and inspect HEAD tree + index + untracked worktree files in-process via `gix`. Fall back gracefully if `root` is not a git repo.

2. **Fix `owned` contract `UnitId` collision (`fs_snapshot.rs`):**
   - `lasagna.yaml` configures `"contracts/*": { kind: contract }` (`from_manifest: false`). For a domain with `contract_mode: owned` and sibling `contracts/<id>/` (no `manifest.yaml`), `read_unit_manifest` synthesizes a second `UnitState` with `UnitId(<id>)` and `units.insert(unit_id, state)` overwrites `domains/<id>` in `snap.units`.
   - When `macro_root == "contracts"` and `contracts/<id>/manifest.yaml` does NOT exist, check whether an `owned` unit (e.g. under `domains/`, `plugins/`, etc.) owns `<id>`; if so, do NOT insert a duplicate synthetic `UnitState` into `units` (still populate `contracts` and `owned_contract_roots`).

3. **Write `REPO_MAP.md` BLAKE3 stamp in `FsWorkspaceWriter` (`adapters/fs_workspace.rs`):**
   - `FsWorkspaceWriter::write_repo_map` writes `REPO_MAP.md` (or `.lasagna/cache/REPO_MAP.md`) without updating `.lasagna/cache/repo_map.blake3`, causing L6 `exempt_repo_maps` to trip `REPO_MAP_TAMPER` on the next `lasagna check`.
   - Compute BLAKE3 of `content.as_bytes()` and atomically write `<hex>\n` to `.lasagna/cache/repo_map.blake3` (matching `GixWorktreeAdapter::repo_map_stamp_path`).

4. **Fix `resolve_transitive_type_hashes` for cross-crate contracts (`adapters/fs_workspace.rs`):**
   - `resolve_relative_import` currently returns `None` unless `specifier.starts_with('.')`, skipping all Rust `use contracts_*`, Go module paths, Python packages, and TS aliases.
   - Pass/use resolved `ImportEdge`s (or resolve cross-unit `raw_imports` via the workspace unit/contract map in `snap`) inside `parse_with_grammars` / `resolve_transitive_type_hashes` so breaking changes in upstream `contracts/*` modules propagate into downstream `transitive_type_hash` values.

5. **Eliminate double workspace read/hash & double CST parse (`flow/run_check.rs`, `flow/verify_promote.rs`):**
   - In `run_check.rs::run_static_stages`, when `ports.cst_pool.is_some()`, avoid hashing/reading every file twice (`collect_modules` then `RayonTreeSitterPool::stage_all`), or reuse staged module metadata across L1–L3 so L1–L2 doesn't duplicate full-repo I/O before L3.
   - In `verify_promote.rs::verify_target_phase`, avoid calling `collect_cst_modules` a second time right after `run_target_check` already parsed the target snapshot's CST modules—reuse or pass the parsed modules cleanly.
   - Also replace the hand-rolled `.json.tmp.<pid>` write in `fs_snapshot.rs::persist_snapshot` with `file_stage::atomic_write` (`tempfile` + Windows backoff).

### Acceptance Criteria
- `cargo check -p domain-pipeline` clean; `domains/pipeline/lib.rs` exports ONLY `flow` and `adapters`.
- `lasagna check global` followed by a second `lasagna check global` with dirty `REPO_MAP.md` does not false-trip `REPO_MAP_TAMPER`.

---

## AGENT 4 — `platform/telemetry` & `apps/cli` (SARIF Taxonomies & CLI Pagination)
**Owned Paths:** `platform/telemetry/**` and `apps/cli/**` ONLY.

### Context
`platform/telemetry/core/sarif.rs` already implements `RuleTaxonomy` and `render_sarif_2_1_0_with_taxa`, and `plugins/*/assets/rules.json` declare `CWE`, `SOC2`, and `ISO27001` taxonomies per rule, but `audit_jsonl.rs` never passes them. Meanwhile `apps/cli/cli.routes.rs` parses global `--page`/`--limit` flags, but drops them for every command except `check`.

### Tasks
1. **Wire SARIF taxonomies end-to-end (`platform/telemetry/**` & `apps/cli/cli.wiring.rs`):**
   - Keep existing `JsonlTelemetrySink::render_check_output` and `render_screen_output` signatures backward-compatible (so `apps/mcp-server` and `platform/telemetry/tests/screen_parity.rs` don't break), and add `render_check_output_with_taxa` and `render_screen_output_with_taxa` taking `&BTreeMap<String, RuleTaxonomy>`.
   - In `apps/cli/cli.wiring.rs`, embed or load the built-in `plugins/*/assets/rules.json` taxonomy table (`RuleTaxonomy { cwe, soc2, iso27001 }`) and pass it whenever rendering `--format sarif` for `check` and screen reports (`emit_screen_report`), populating SARIF `tool.driver.taxa` and `results[].taxa`.

2. **Wire `--page` / `--limit` across all list/diagnostic commands (`apps/cli/cli.routes.rs`, `cli.wiring.rs`):**
   - Pass `page` and `limit` from `cli.routes.rs` into `run_promote_command`, `run_demote_command`, `run_contract_command`, `run_plugin_command`, and `run_preset_command`.
   - Apply `JsonlTelemetrySink::resolve_pagination` & `apply_pagination` (honoring `cfg.reporting.pagination`, file-sink bypass, `--format sarif` bypass, and `--limit > max_page_size` stderr `WARN` clamping per ARCH §4.0.2) to paginated payloads (`PromoteReport::blockers`, `DemoteReport::blockers`/`impact_rows`, `ContractDiffReport::page`/`consumers`, `PluginDoctorReport::rows`/`faults`, `ActionReceiptReport::items`).

3. **Fix L0 `enforce_yaml_strict` & tamper precedence in `apps/cli/cli.wiring.rs`:**
   - Call `domain_pipeline::adapters::fs_snapshot::enforce_yaml_strict(&raw, "lasagna.yaml")` inside `cli.wiring.rs::load_config` (matching `apps/mcp-server`).
   - In `prepare_inner`, if `l0` already detected a `HARD_LOCK_TAMPER` (Exit 6) and `load_config` subsequently fails because `lasagna.yaml` was tampered into invalid YAML, surface the Exit 6 `HARD_LOCK_TAMPER` `PrepFault` instead of downgrading it to Exit 1 `EXIT_USAGE`.

4. **Wire `scope_guard` & `cache` in `verify_wave_before_promote` (`apps/cli/cli.wiring.rs`):**
   - Pass `Some(&ContainmentScopeHook)` and `Some(&FsCacheStore)` into `execute_check_full` inside `verify_wave_before_promote` (matching single-unit `verify_target_phase`), so `--wave` promotions do not bypass L6 containment or the module cache.

### Acceptance Criteria
- `cargo check -p platform-telemetry -p app-cli` and `cargo test -p platform-telemetry -p app-cli` pass.
- `lasagna check --format sarif` emits non-empty `taxa` entries mapped from `rules.json`.
- Duplicate keys or YAML anchors in `lasagna.yaml` fail L1 in `lasagna check`.
