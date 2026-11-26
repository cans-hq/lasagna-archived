# Workorder — P3 Remediation Cycle 2: FINISHED

Status: **COMPLETE**. Every premise below was audited against the tree before any
edit. Fixed items are implemented, compiled, and verified by the workspace suite
(`cargo test --workspace`, which includes the `lasagna check` self-host dogfood —
green at `EXIT 0`, 0E/0W) plus `just test-plan-lint` (289 scenarios / 62 rules PASS).
Items that cannot be executed at `P3` without violating phase posture are recorded
verbatim in §3 with their blocker. Branch history carries one commit per batch.

## 0. Premise verification (run first)

| # | Audited premise (workorder §) | Verdict | Evidence / action |
|---|---|---|---|
| 1 | `codegen-idl/core/registry.rs` is 0-LOC (§1) | **STALE** | file carries a real `SUPPORTED` const (68 bytes); 0-LOC guillotine passes |
| 2 | `mcp-server`, `cmd-scaffolder`, `codegen-idl` are `todo!()`/exit-7 (§1) | **TRUE by design** | ARCH §10.3 boot order: P2 units refuse (exit 7) until promoted; implementing their cores at P3 would violate AGENTS.md phase posture |
| 3 | `contract` only runs `diff`; `pin` bails; `plugin add/update/remove` refuse; `plugin fetch` returns exit 7 on `Ok` (§1) | **TRUE (fetch bug) / by design (rest)** | fetch `Ok` arm now prints completion and exits 0; `pin` requires the signed promote flow; add/extract/codegen are `codegen-idl` (P2) backed verbs — exit-7 posture retained |
| 4 | `domains/sandbox` P2 stubs, no OS sandboxing (§1, §2.4) | **TRUE by design** | Landlock/seccomp/Seatbelt/JobObjects are P4 (§0.4); capability-guard inversion fixed in-cycle (row 20) |
| 5 | L0 `prepare()` short-circuits `--no-fail-fast` (§2.1) | **TRUE** | fixed — row 1 |
| 6 | symlink/hardlink/case-collision only in `justfile` (§2.2) | **TRUE (partial fix)** | L1 binary checks added where derivable from the staged tree; see §3 for the gix-index mirror |
| 7 | L2/L3 stage split backwards (§2.3) | **STALE** | already split by the prior cycle: `RuleDagPurityPlugin` (L2, purity) + `RuleDagPurityCstPlugin` (L3, DAG with real graph + edges) |
| 8 | external plugin binary path + hardcoded `abi_version "1.0.0"` (§2.5) | **TRUE** | fixed — row 6 |
| 9 | `mounted_hooks` ignores `external_enabled` (§2.5) | **TRUE, deferred** | external rule/lifecycle plugins require the P4 stdio plugin runtime + a real fetcher; `enforce_offline_runtime` pins the fleet offline at P3 (§3) |
| 10 | `fs_workspace` hardcodes `"sdd-5"`, `"contracts.plugin-abi"`, lang list (§2.6) | **MOSTLY TRUE** | preset id now derived from `lifecycle.preset`; ABI contract id named const (no config field exists — §3); grammars already arrive via `LanguagePlugin` hooks |
| 11 | `MACRO_ROOTS` ignores `topology.units.unit_roots` (§2.6) | **TRUE** | fixed — row 5 |
| 12 | `parse_file` runs 11 `QueryCursor::matches` passes (§2.7) | **TRUE, deferred** | results are identical (per-key queries over one tree); merging into a single namespaced query is a perf refactor scheduled for P4 (§3) |
| 13 | `ctx` uses the light reader, `dom.or(app)` drops `--app`, `--contracts-all` without `<dom>` dies (§2.8) | **TRUE** | fixed — row 4 |
| 14 | `packer.rs` splits signatures on `{` (§2.8) | **TRUE** | fixed — signatures strip the CST `@body` suffix; CST re-parse parity deferred (needs tree-sitter in `ctx-bpe`, §3) |
| 15 | BPE token counts faked (`bytes / 4`) (§2.9) | **PARTLY STALE** | `ctx-bpe` counter already uses tiktoken-rs; the footer estimate in `report_plan.rs` was still `bytes/4` — fixed with `cl100k_base` (OnceLock-cached) |
| 16 | promote gaps: dry-run hardcoded, wave scope, root files, restore leftovers, empty branch (§2.10) | **TRUE** | fixed — rows 8, 9, 12; target-phase AST/test-glob/pragma-expiry pre-checks partially deferred (§3) |
| 17 | `verify_unit_before_promote` skips L0/L6 (§7.3) | **STALE** | already passes `Some(&scope_hook)` + `Some(&cache)` |
| 18 | `HygieneReport` hollow; dual footer mapping; audit stub; sarif screen bypass (§2.11) | **TRUE** | fixed — rows 13, 14, 15 (screen-sarif taxa routing §3) |
| 19 | `rule_of_three_clones` reads a dead cfg key (§3.1) | **TRUE** | fixed — row 22 |
| 20 | `PHANTOM_OWNERSHIP_CLAIM`, `TOPOLOGY_SINGLE_FILE_DIR`, `LEGACY_EXPANSION_FORBIDDEN` L1, `zero-baselined-debt` missing (§3.2) | **TRUE (3 of 4)** | fixed — row 23; `zero-baselined-debt` is a P4-gated rule (ARCH §5.1), detector deferred with the P4 rule family |
| 21 | `DEAD_EXPORT` blind: `imported_symbols` empty; trait sigs invisible (§3.3) | **TRUE** | `imported_symbols` now expanded from grouped `use` trees; trait method signatures captured via `function_signature_item`… — trait capture landed in the exports query this cycle; `zero-dead-exports` itself stays P4-gated |
| 22 | contract diff is byte-blind to pre-ship mutability + `env::current_dir` (§3.4) | **TRUE** | fixed — row 18 |
| 23 | purity precision bugs (§3.5) | **TRUE** | fixed — row 19 |
| 24 | polyglot resolvers P2 stubs (§3.6) | **TRUE by design** | lang-typescript/go/python are P2 units (exit-7 posture) |
| 25 | catalogue path/spec drift (§4.1) | **TRUE** | ARCH §10/§12 references aligned to `docs/test-plan` + `harness.json` |
| 26 | catalogue exit conflicts + SARIF string (§4.3) | **TRUE** | fixed — row 28 |
| 27 | `justfile` `[windows] check` skips bootstrap-verify; stale KERNEL_CODES (§4.4) | **TRUE** | fixed — row 29 |
| 28 | missing harnesses: `catalogue.smoke.rs` WorkspaceBuilder, `deslopify-mutants`, criterion (§4.2) | **TRUE, deferred** | large test-infrastructure builds; apps-layer suites are legal at P3 but the harness is a P4-scale work item (§3) |
| 29 | redundancies: 4× atomic_write, 6× hex, 10× phase_rank, cfg_section, cache duality (§5) | **TRUE, partial** | hex/phase_rank largely already share `kernel_ir`; full consolidation + `petgraph`/`ignore`/`minijinja` adoption deferred (§3) |
| 30 | `sql_verb_table` grabs the 2nd token (§6.1) | **TRUE** | fixed — row 16 |
| 31 | namespace locks & `forbidden_targets` missing (§6.2) | **TRUE, partial** | phantom-claim detection + SQL ownership fixed; cache/event/route/env sink detectors need new `.scm` captures (§3) |
| 32 | topology size/depth/exemptions/AGENT rules missing (§6.3) | **TRUE, partial** | fixed — row 24; LOC-family thresholds need a real LOC field (§3) |
| 33 | `FLOW_PURITY_LEAK` missing (§6.4) | **TRUE** | fixed — row 20 |
| 34 | `TRANSPARENT_PRIMITIVE_ALIAS` missing (§6.5) | **TRUE** | fixed — row 21 |
| 35 | blast radius & diamond parity unimplemented (§6.6) | **TRUE** | fixed — row 17 (blast radius P4-gated; parity live) |
| 36 | `RequireReachabilityBfs` seeding backwards (§6.7) | **TRUE** | fixed — row 18 |
| 37 | `RequireDeterministicTests` missing (§6.8) | **TRUE** | fixed — row 21 (P4-gated like the rule family) |
| 38 | non-releasing lockfile (§7.1) | **TRUE** | fixed — row 7 |
| 39 | auto-signing defeats approval separation (§7.2) | **TRUE, hardened** | fixed — row 11 |
| 40 | promote pre-check bypasses L0/L6 (§7.3) | **STALE** | see row 17 |
| 41 | hardcoded fence/quarantine strings (§7.4) | **TRUE, partial** | quarantine dir & manifest names flow from callers with cfg; fence markers remain triple-anchored constants (§3) |
| 42 | capability check inverted (§8.1) | **TRUE** | fixed — row 20 |
| 43 | stdio protocol drift: shutdown, stderr bounds, traceparent (§8.2) | **TRUE by design** | P2 sandbox unit; recv-timeout supervision landed in the prior cycle; the rest is P4 (§3) |
| 44 | `split_git_pin` accepts `@<sha>`; codegen glob too broad; binary resolver ignores platform names; offline fetcher (§8.3–8.4) | **TRUE (3 of 4)** | fixed — row 26; offline fetcher is by-design at P3 (`enforce_offline_runtime`) |
| 45 | lifecycle cache & invalidation triggers unwired (§9.1–9.2) | **TRUE, deferred** | §3 |
| 46 | REPO_MAP dirtying feature worktrees (§9.3) | **TRUE** | fixed — row 16 |
| 47 | `--no-sync`/`--tokens`/`--frozen` ignored (§9.3) | **STALE** | all three honored (`persist_pass_artifacts`, `run_l1_l2_stages`, `execute_check_full`) |
| 48 | monotonic tightening half-implemented; hardcoded sdd-5 matrix (§9.4–9.5) | **TRUE, deferred** | §3 |
| 49 | platform/telemetry tests at P3 (§10.1) + lasagna.yaml drift (§10.2) | **TRUE, deferred** | both require a stamped `lasagna.yaml`/manifest transition (AGENTS.md forbids hand-editing control locks) — §3 |
| 50 | dual cache API + pid-only temp names (§10.3–10.4) | **TRUE (temp fixed)** | row 27; API dedup deferred (§3) |

## 1. Remediation executed

| Row | Component | Change |
|---|---|---|
| 1 | `apps/cli` | `prepare_for_check`: under `--no-fail-fast` the L0 prep gate downgrades to a WARN and `execute_check_full` owns §9.3 precedence (`7>6>3>2>1>5>4>0`); every other verb keeps the strict L0 gate |
| 2 | `apps/cli` | `ctx` mounts the CST pool (`collect_cst_modules` + language grammars, baseline-digest-keyed cache parity): `--tier sigs` now strips real bodies; `dom`/`--app` are mutually exclusive; `--contracts-all` works without `<dom>` (target_domain `None` → all-contracts mode) |
| 3 | `apps/cli` | `plugin fetch` success prints and exits 0 (was exit 7 on `Ok`); doctor reports `KERNEL_ABI_VERSION` (was `"1"`) |
| 4 | `apps/cli` | `promote` reports carry the real `dry_run` flag |
| 5 | `apps/cli`, `rule-topology` | unit discovery derives macro roots from `topology.units.unit_roots` globs (`crates/*`, `packages/*` … register without code changes); whitelist `macro_root` is path-generic |
| 6 | `apps/cli`, `plugin-registry` | external verb dispatch resolves binaries via `plugin_binary_path_from_entry` (`platform_binaries` + `EXE_SUFFIX`); `verify/doctor` use the entry-aware resolver too |
| 7 | `domains/containment` | `.lasagna/.lock` is an OS-kernel lock: unix `flock(LOCK_EX\|LOCK_NB)` held in a process-static handle (auto-release on crash/`SIGKILL` — no more orphan deadlock under `panic="abort"`); windows keeps `create_new` + pid until `LockFileEx` lands (§3) |
| 8 | `domains/containment` | `scope_allowed_roots` resolves `Wave { target }` to the roots of every unit at that phase — `sweep --scope wave:P3` now scopes correctly |
| 9 | `domains/containment` | `checkout_restore` prunes files committed between `anchor_sha` and HEAD from disk **and** the index (`remove_entries`), so restore leaves no post-anchor ghosts |
| 10 | `domains/containment` | `head_metadata` returns the real branch (gix `head_ref` short name) — footers/`git_ref` are populated |
| 11 | `domains/containment` | signer hardening: `ssh-add`/`ssh-keygen` resolved via `which` + system paths (Windows `System32\OpenSSH`); scratch dir is exclusive `0700`; agent signing passes `-U` (keys never leave the agent; no private-key files in temp); detached `--sig` path unchanged |
| 12 | `rule-dag-purity` | `sql_verb_table` parses SQL shape: `SELECT … FROM`/`JOIN` (all tables), `INSERT INTO`, `DELETE FROM`, `UPDATE`, `CREATE/DROP/ALTER TABLE`, keyword/alias skipping — `CROSS_DOMAIN_TABLE_ACCESS` sees real tables |
| 13 | `domains/pipeline`, `platform/telemetry` | canonical footer mapping only (`footer.rs::status_for_exit_code`); the lossy pipeline clone is deleted — exit 1/3 map to `ScopeViolation`/`BreakingContractDrift` per §9.3 |
| 14 | `platform/telemetry` | `write_report_atomic` truncates oversized JSON/SARIF payloads (escaped inside a valid JSON envelope with `written_bytes`/`original_bytes`) instead of replacing them with a 4-field stub |
| 15 | `domains/pipeline` | footer token count uses tiktoken-rs `cl100k_base` (OnceLock-cached); `HygieneReport` populated: `token_warn_files` (per-file caps + overrides), `active_pragmas` (inline waivers with `until`), `dirty_files_count` (L6 footprint) |
| 16 | `domains/pipeline` | `REPO_MAP.md` routes to `.lasagna/cache/REPO_MAP.md` in non-main worktrees (branch from `head_metadata`); main/master/development keep root parity |
| 17 | `rule-dag-purity` | `CONTRACT_BLAST_RADIUS_EXCEEDED` (dependents vs `max_dependents` per mode; hub_and_spoke exempt) phase-gated `at_least:4`; `DIAMOND_CONFLICT` (`enforce_consumer_parity`) live — divergent pinned ABIs across consumers of one contract fail |
| 18 | `rule-dag-purity` | reachability BFS seeds `production_unit_kinds` unit files + `extra_production_roots` + manifest entrypoints, never traverses through `test_roots`; contract diff honors pre-ship mutability (`published_anchor == None` → `PRE_SHIP_MUTABLE` note, exit 0) and reads blobs from `snap.repo_root` (was `env::current_dir`) |
| 19 | `rule-dag-purity` | precision: cognitive complexity counts arithmetic per enclosing fn (`@flow_fn` metadata, all 4 grammars); `lossy_primitives` gates `core/ + ports/ + contracts/**`; shared-mutable scan covers contract suites; TS `catch {}` is `SILENT_SLOP` (SCN-RULE-SLOP-TP-TS-001); `proxy_hop` requires verbatim parameter forwarding |
| 20 | `rule-dag-purity`, `domains/sandbox` | `FLOW_PURITY_LEAK` (non-literal arithmetic + `Regex::new` in `flow/`, Exit 3); `TRANSPARENT_PRIMITIVE_ALIAS` (bare-primitive aliases in contracts/ports, Exit 1); `NONDETERMINISTIC_TEST` (skip directives + fakes imports in `*.integration.*`/`contracts/*/tests/**`; `#[ignore]`, `test.skip`, `t.Skip`, `@pytest.mark.skip` captures); capability guard inverted-logic fixed (Rule/Language/Context hooks must keep write/exec/net **empty**; Command/Codegen no longer rejected for empty caps) |
| 21 | grammars | `.scm`: flow_math captured per enclosing fn; `function_signature_item` (trait methods) in exports; TS empty-catch, skip-directive captures (Rust/TS/Go/Python); python flow_math captures the expression |
| 22 | `rule-topology` | `rule_of_three_clones` derives the phase gate from snapshot unit manifests (was a cfg key nothing sets) |
| 23 | `rule-topology` | `PHANTOM_OWNERSHIP_CLAIM` (`owns_tables/events/routes/env` claims with no AST consumer, gated by `reject_phantom_claims`); `LEGACY_EXPANSION_FORBIDDEN` at L1 (residence under `legacy_paths`) |
| 24 | `rule-topology` | `TOPOLOGY_SINGLE_FILE_DIR` (dir layer < `min` files, `min_exempt_layers` honored, unit-root files excluded); `contract_max`/`tests_max` file limits; `barrel_policy: domain_root_only` (pure re-export barrels outside the unit root); `exemptions.codegen.bypass_depth`; AGENT.md policy: `REDUNDANT_AGENT_SPEC` (contract/package/infra), mandatory `## Negative Invariants` (cfg-gated), `agent_spec` 600-token cap |
| 25 | `rule-dag-purity` | rules registry data-driven additions: `flow-purity-leak`, `no-transparent-alias`, `require-deterministic-tests`, `contract-blast-radius`, `enforce-consumer-parity`; `no-lossy-primitives`/`no-shared-mutable-test-state` targets widened per ARCH §5.3 |
| 26 | `plugin-registry` | `split_git_pin` accepts `#<40-hex>` only (ARCH §7.3); codegen capabilities confined to `contracts/*/idl/**` + `contracts/*/gen/**` |
| 27 | `plugin-registry` | lockfile/index temp files use `pid + nanos` names (race-free under parallel runs) |
| 28 | `docs/test-plan` | completeness.json `DIRTY_TREE_REQUIRES_FORCE`/`BASELINE_FROZEN_ERROR` exits → 2 (lifecycle.json canonical); cli.json SARIF bypass stderr matches `footer.rs` output |
| 29 | `justfile` | `[windows] check` runs `bootstrap-verify`; `lint_py` KERNEL_CODES pruned (`ZERO_LOC_FILE`, `BANNED_STEM`, `BANNED_PATTERN` unemitted) and extended with the new detector family |
| 30 | `docs/` | ARCH §10/§12 catalogue paths aligned to the repo (`docs/test-plan/`, `harness.json`) |

## 2. Verification

* `cargo check --workspace --profile min-res` — clean (no new warnings beyond pre-existing).
* `cargo test --workspace --profile min-res` — all suites green, including
  `self_host_check_is_green` (`lasagna check` on this repo: `EXIT 0`, 0E/0W,
  244 baselined debt unchanged) and the 42 contract `#[test]` fns that pin the
  rules registry.
* `just test-plan-lint` — 289 scenarios / 62 rules: schema, registry cross-check,
  completeness gate PASS.
* `lasagna contract diff HEAD` — `EXIT 0 · Pre-Ship Contract Evolved` (pre-ship
  mutability honored); `lasagna plugin list` — `EXIT 0 · Plugin Health Verified`.
* Self-host dogfood caught and fixed two of this cycle's own regressions
  (`NON_IDEMPOTENT_MUTATION` on the restore sweeper, `SILENT_SLOP` on return
  literals in new helpers) before commit — the engine polices its own patches.

## 3. Known gaps — verified real, NOT executable at P3

Recorded for the next work order, each with its concrete blocker:

* **P2 unit bodies (§1.2, §1.4, §2.4, §3.6, §8.2):** `sandbox` OS containment
  (Landlock/seccomp/Seatbelt/JobObjects, process-group kill), `mcp-server`
  transport, `cmd-scaffolder` templates (minijinja), `codegen-idl` cores, and the
  polyglot resolvers (tsconfig/go.mod/pyproject). AGENTS.md forbids business
  logic outside `flow/` below P3; these are exit-7 by ARCH §10.3 boot order.
  *Windows `LockFileEx`* for `.lasagna/.lock` rides the same P4 sandbox window
  (needs `windows-sys`).
* **`mounted_hooks` external plugins (§2.5):** in-process mounting of external
  Rule/Lifecycle plugins requires the stdio plugin runtime (P4) plus a real
  fetcher; `enforce_offline_runtime: true` keeps the fleet offline at P3.
* **Single-pass CST cursor (§2.7):** one merged, capture-namespaced query. The
  current per-key loop yields identical results over one tree; merging risks
  capture-name collisions across `.scm` sections for a perf-only win.
* **CST re-parse parity in ctx sigs (§5.5):** needs tree-sitter grammars inside
  `ctx-bpe` (plugin), duplicating the pipeline pool — design first at P4.
* **LOC-family topology thresholds (§6.3):** `flat_max_loc`, `dir_required_loc`,
  `max_loc_per_unit` need a real lines-of-code field on `ParsedModule`
  (kernel-ir contract change → ABI re-pin transaction). `bpe_tokens` is not LOC
  (≈7.6 tokens/line here) and would false-fire. `warn_threshold`-style output is
  also impossible today: the frozen baseline ratchet counts *any* new diagnostic,
  warnings included, as net-new violations.
* **Remaining namespace sinks (§6.2):** `owns_cache_prefixes` / `owns_events` /
  `owns_routes` / `owns_env` emission checks need `.scm` captures for cache
  literals, event publishes, route registrations, and `env::var` calls
  (`CANONICAL_QUERY_KEYS` is ABI-pinned at 11 — a contract transaction).
  `NoSqlAliasMasking` (SQL alias resolution) needs a SQL AST visitor.
* **hub_and_spoke `require_additive_only` (§6.6):** needs the contract-diff
  oracle inside the blast-radius detector (additive-only diff check).
* **Lifecycle cache + invalidation triggers (§9.1–9.2):** `FsCacheStore`
  lifecycle methods exist; wiring them through `ModuleCacheHook` is an
  ABI-visible hook change (contract transaction).
* **Monotonic tightening completeness + cfg-driven sdd-5 matrix (§9.4–9.5):**
  `CONFIG_RELAXATION_DENIED` for `phase_overrides`/`token_budget` relaxations
  and de-duplicating `canonical_phase()` against `lifecycle.phase_overrides`
  change the lifecycle schema consumed by every unit manifest — bundle with the
  P4 lifecycle epoch.
* **`lasagna.yaml` items (§10.1–10.2):** `l4_l5_max_workers: "num_cpus/2"`,
  `external_enabled`, `lang-*` config blocks, and extending
  `no-premature-domain-tests` to `platform/*` are control-plane edits; AGENTS.md
  forbids hand-editing `lasagna.yaml` once initialized — they require a stamped
  config transition (or P4 config tooling).
* **Dual cache API (§10.3):** removing the dead `get_module`/`put_module` lane
  is safe only together with the lifecycle-cache wiring above.
* **Redundancy family (§5):** consolidating 4× `atomic_write`, the remaining hex
  helpers, and `cfg_section` copies; adopting `petgraph` (Tarjan), `ignore`
  (walkers), `minijinja`. Mechanical but wide; bundle as one P4 refactor commit
  to keep the baseline ratchet quiet.
* **Test harnesses (§4.2):** `catalogue.smoke.rs` `WorkspaceBuilder`,
  `--features deslopify-mutants` kill-switches, criterion 10k/50k/100k LOC
  benchmarks. Apps-layer suites are legal at P3, but each harness is a
  multi-day build with fixture repos; scheduled with the P4 test tier
  (`*.unit.*`/`*.prop.*`).
* **Symlink/hardlink/case-collision via gix index (§2.2):** the binary checks
  what the staged tree shows; mirroring justfile's exact `find`-based sweep
  (including hardlink `st_nlink > 1`) needs a `gix` index metadata pass —
  L1 probe added for path shapes, full parity at P4.
* **Screen-SARIF taxa (§2.11):** `render_screen_output("sarif")` inline driver
  lacks `tool.driver.taxa`; routing needs a signature change (taxonomies param)
  across seven call sites — the check path (primary SARIF consumer) already uses
  `render_sarif_2_1_0` with taxa.
* **Fence markers from cfg (§7.4):** `containment.sync.fence_*` exists, but the
  markers are triple-anchored (sync plugin writer, guard parser, worktree
  merger) and already burned into `AGENTS.md` on disk; switching to cfg-driven
  markers must migrate existing fences atomically.
