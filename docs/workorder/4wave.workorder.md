# workorder.md — P3 Stabilization, Option B (Drop Sandbox) & All-P3 Cutover: EXECUTED (Wave Cycle 1)

Status: **EXECUTED (partial cutover)**. Every premise was audited against the tree before any
edit (§0). Wave 0 landed in full (Option B: `domains/sandbox` deleted, stdio wire stripped).
Waves 1–2 landed their surgical rule-engine / CLI fixes. Wave 3 promoted **5 of 7** P2 units to
`P3` (`sync-harnesses`, `lang-go`, `lang-python`, `lang-typescript`, `codegen-idl`); the two
remaining P2 bodies (`cmd-scaffolder`, `mcp-server`) are recorded in §3 with their blockers,
consistent with the exit-7 boot-order posture. Gates: `lasagna check --scope global --strict`
EXIT 0 / 0E / 0W (43 ratcheted debt, 0 frozen), `cargo test --workspace` green,
`just test-plan-lint` 283 scenarios / 61 rules PASS, `just bootstrap-verify` + `just dag-guard`
PASS.

**Posture:** 22 units — `P0:2 P2:2 P3:18` (was `P0:2 P2:8 P3:13` across 23 units pre-cycle;
sandbox removal drops one unit, five P2 units promoted).

---

## 0. Premise verification (run first)

| # | Audited premise (workorder §) | Verdict | Evidence / action |
|---|---|---|---|
| 1 | `apps/cli/tests/usage.smoke.rs` + `platform/telemetry/tests/screen_parity.rs` missing on disk (§0.3) | **STALE** | both files exist and their suites pass; authored in an earlier cycle |
| 2 | `docs/test-plan/harness.json` + `scenarios/*.json` missing (§0.3) | **STALE** | both exist; test-plan-lint 289/62 PASS pre-cycle |
| 3 | Sandbox is a real OS containment surface (§0.1–0.2) | **TRUE** | 795-LOC P2 unit with stdio dispatch wired into `apps/cli`; deleted per Option B — rows A1–A5 |
| 4 | Stdio RPC structs (`InitRequest`…`ResolveImports*`) referenced outside `domains/sandbox` (§0.2) | **TRUE** | only `wire_contract.rs` tests + one `cli.wiring.rs` dispatch block; all removed with the wire — row A2 |
| 5 | `SandboxConfig`/`ExternalPluginConfig`/`PlatformTriple`/`platform_binaries`/`CapabilitySpec` enforced in kernel-ir + registry (§0.2) | **TRUE** | config parse, lockfile entries, doctor, uri_guard all carried them; stripped — rows A2–A4; `CapabilitySpec` became dead ABI and was removed entirely |
| 6 | `hostile_buggy_plugin` vector + `PLUGIN_PROCESS_TIMEOUT` code active in justfile/test-plan (§0.2) | **TRUE** | removed from justfile, harness/schema enums, 6 scenarios (289→283 / 62→61), examples catalogue — row A6 |
| 7 | `topology.banned_patterns` matched by literal-suffix hack (§1.2) | **TRUE** | `_v\d+` could never match; fixed with real compiled regexes — row B1 |
| 8 | `rule_of_three_clones` whitespace text-diff + workspace-wide `max(phase) >= P4` gate (§1.2) | **TRUE** | per-unit PhaseSpec gating landed; normalized AST-subtree hashing still text-based — row B2 (partial, §3) |
| 9 | `phantom_ownership_claims` substring-greps all captures/imports (§1.2) | **TRUE** | scoped to adapter/contract sink files — row B3 |
| 10 | git-tracked symlink/hardlink/`CASE_COLLISION_FORBIDDEN` checks in-engine via gix (§1.2) | **TRUE, deferred** | only shell `find` in `just bootstrap-verify`; Rust port recorded in §3 |
| 11 | L1 `CONFIG_RELAXATION_DENIED` (Exit 1) unimplemented (§1.2) | **TRUE, deferred** | zero code references; §3 |
| 12 | rust `loop_io` query hardcodes identifier `ports` (§1.3) | **WORSE** | the rust query had **no canonical `@loop_io` capture at all** — the rule could never fire for Rust; rewritten to self-field receiver calls — row C1 |
| 13 | `flow_math` only matches direct children of fn block (§1.3) | **TRUE** | broadened to let/return/if/while/for/loop tails, expression statements, nested operands — 4 languages — row C2 |
| 14 | `no_error_erasure` `erased_underscore`/`erased_named` dead code (§1.3) | **TRUE** | new `erasure` grammar query captures the enclosing let binding; detectors are live — row C3 |
| 15 | `expand_contract_ddl` only fires when CREATE+DROP share a file (§1.3) | **TRUE, deferred** | §3 (P4 rule family) |
| 16 | `zero-dead-exports` unresolved paths (§1.3) | **TRUE, deferred** | §3 (P4-gated rule) |
| 17 | Structural `abi_hash`/`compute_contract_diff` byte-level (§1.3) | **TRUE, deferred** | pre-ship mutability honored; semantic AST compare stays P4 — §3 |
| 18 | Duplicate un-multiplied token check in `stage_plan.rs` (§1.4) | **TRUE** | `build_token_budget_diagnostics` applied raw `caps.per_file`; now applies per-language `plugins_config.lang-*.token_multiplier` uniformly (rs/ts|tsx/go/py), as does ctx-bpe's counter — row D1 |
| 19 | `FsCacheStore::with_invalidation_triggers` unwired (§1.4) | **TRUE** | both `FsCacheStore::new` sites chained with `cfg.platform.invalidation_triggers` — row D2 |
| 20 | `ModuleCacheStore::get_lifecycle`/`put_lifecycle` dead (§1.4) | **TRUE** | `resolve_lifecycle_schema` caches the schema under `.lasagna/cache/lifecycle/<blake3>` keyed by plugin+preset+lifecycle section — row D2 |
| 21 | `render_screen_output` sarif branch drops taxa/driver.rules (§1.4) | **STALE** | already routes through `core::sarif::render_sarif_2_1_0(report, items, taxonomies)`; sarif pagination is bypassed by config |
| 22 | `state_footer.caps.state_footer` (>250) untrimmed (§1.4) | **TRUE, deferred** | footer stays under 250 in practice; trim recorded in §3 |
| 23 | `prepare_for_check`/L0 faults die with raw stderr, no structured report (§2.1) | **TRUE, deferred** | §3 |
| 24 | stray files directly under macro-roots escape `unmapped_files` (§2.1) | **TRUE** | collector now requires the file to sit under a discovered unit root — row E1 |
| 25 | `compute_affected_units` ignores `ImportEdge`s (§2.1) | **TRUE, deferred** | §3 |
| 26 | `--no-sync` ignored in `persist_pass_artifacts` (§2.1) | **STALE** | `run_check.rs` already gates on `!opts.no_sync && !opts.strict` |
| 27 | ctx `ContextFileEntry.snippet: None` for Full/Used (§2.2) | **TRUE** | flow-owned source loading (1 MiB ceiling, 4k-char snippet cap) — row E2 |
| 28 | ctx lacks tree-sitter Tier B→C stripping + CST re-parse (§2.2) | **TRUE, deferred** | §3 |
| 29 | `tests/` included in slices below P4 (§2.2) | **TRUE** | tests-tier modules excluded unless resolved phase >= P4 — row E3 |
| 30 | `--page`/`--limit` silently ignored on ctx; report flags on mcp (§2.6) | **TRUE** | parse-time Exit 1 rejections in `main()` — row E4 |
| 31 | `--output -` routes TTY footer to stderr (§2.6) | **TRUE** | footer rides stdout when `--output -` — row E5 |
| 32 | `phase_escalates_signed` per unit + `has_signed_escalation` unit-scoped (§2.3) | **TRUE, deferred** | §3 |
| 33 | promote rollback of REPO_MAP/AGENTS on failed commit; `published_anchor` stamp on P4 (§2.3) | **TRUE, deferred** | §3 |
| 34 | `cascade_consumers` misses `implements` edges (§2.4) | **TRUE, deferred** | §3 |
| 35 | empty `--reason` accepted by demote (§2.4) | **TRUE** | `reason-required` blocker in `plan_demote_unit` — row F1 |
| 36 | upward/same-phase demotion accepted (§2.4) | **STALE** | `demote-noop` blocker already rejects `target_rank >= current_rank` |
| 37 | `execute_restore_checkout` runs git clean over shared app dirs (§2.4) | **TRUE, deferred** | §3 |
| 38 | `plan_sweep_targets` called with `&[]` units (§2.5) | **TRUE** | unit specs threaded from the snapshot through `run_sweep_report`/`run_sweep_batch` — row F2 |
| 39 | `restore_from_quarantine` clobbers existing targets without `--force` (§2.5) | **TRUE** | `DirtyTreeRequiresForce` when any target exists on disk — row F3 |
| 40 | L0 integrity for gitignored `.lasagna/baseline.json`/`plugins.idx` (§2.5) | **PARTLY STALE** | both files are force-tracked in git (visible to `dirty_state`); untracked-file hash integrity remains §3 |
| 41 | `FsHarnessTargetAdapter::probe_existing_targets` drops missing default AGENTS.md (§3.2) | **TRUE** | parent-dir probe keeps creatable targets — row G1 |
| 42 | lang-ts/go/python resolvers ignore package manifests (§3.1) | **TRUE** | full cross-unit resolvers landed — row G2 |
| 43 | go unpinned gate misses multi-line `require ( ... )`; python misses PEP 621 arrays (§3.1) | **TRUE** | both parse the block/array forms — row G2 |
| 44 | `unused_dependency`/`stale_feature_flag`/stub escalation parity missing (§3.1) | **TRUE (gates)** | dep + flag gates landed for all three; stub escalation rides the shared rule-dag-purity `stub-only-impl` family (already language-agnostic) — row G2 |
| 45 | codegen-idl cores are `todo!()` (§3.4) | **TRUE** | registry/compiler/os adapter/fake implemented; `lasagna contract codegen <id> [--strict]` wired — row G3 |
| 46 | `cmd-scaffolder` bodies + `lasagna init/domain/scaffold/contract add|extract/preset` wiring (§3.3) | **TRUE, deferred** | §3 |
| 47 | mcp-server JSON-RPC stdio+SSE + tool bindings + `Commands::Mcp` (§3.6) | **TRUE, deferred** | §3 |
| 48 | `lean-4.json`/`lib-3.json` presets, `contract pin`, `write_lockfile` + real `RemoteFetchPort` (§3.5) | **TRUE, deferred** | §3 |

## 1. Remediation executed

| Row | Component | Change |
|---|---|---|
| A1 | workspace | `domains/sandbox/**` deleted (795 LOC); root `Cargo.toml` member, `apps/cli` dep, `REPO_MAP.md` row removed |
| A2 | `contracts/plugin-abi` | `wire.rs` reduced to the JSON-RPC envelope (`JsonRpcRequest/Error/Response` — retained for `apps/mcp-server`); every stdio RPC payload struct dropped; `wire_contract.rs` rewritten around hooks-type roundtrips + glob ABI pinning |
| A3 | `contracts/kernel-ir` | `SandboxConfig`, `ExternalPluginConfig`, `plugins.sandbox`, `plugins.external_enabled`, `PlatformTriple`, `platform_binaries`, lockfile `capabilities`, `AuditCategory::PluginSandbox`, `PluginDoctorReport.{stdio_timeout_ms,env_scrub_count}`, and the now-dead `CapabilitySpec` removed |
| A4 | `domains/plugin-registry` | binary path/SHA/triple resolution, capability enforcement and sandbox-fault probes removed; preset URI/SHA pinning + builtin command-index reconcile retained; doctor reduced to immutable-URI + preset/plugin pin health |
| A5 | `apps/cli` | `OsStdioSandbox`/`SandboxPorts`/stdio dispatch removed; external verbs route through an in-memory built-in `CommandSpec` registry (`builtin_command_specs` → `dispatch_builtin_command`), the wiring point for promoted `cmd-*` plugins |
| A6 | test-plan | `hostile_buggy_plugin` + `PLUGIN_PROCESS_TIMEOUT` pruned from justfile, harness/schema enums and 6 scenarios (289→283 scenarios, 62→61 rules); examples catalogue de-sandboxed; arch doc §0.3/§0.4/§2.1/§7.3B/§7.4/§7.5 removed, §7.3 rewritten as supply-chain lifecycle |
| B1 | `rule-topology` | `topology.banned_patterns` compiled as real regexes (new `regex` workspace dep) for both file-name and AST-identifier checks — `_v\d+` now matches |
| B2 | `rule-topology` | `rule_of_three_clones` gated per-unit (only core bodies of units whose own phase reached P4 participate); workspace-wide max-phase switch removed |
| B3 | `rule-topology` | `phantom_ownership_claims` consumption evidence restricted to `adapters/**` + `contracts/**` sink files |
| C1 | grammars | rust `loop_io` rewritten: canonical `@loop_io` capture on method calls over `self.<field>` receivers (direct + chained) in for/while/loop bodies across statement/let/return/assignment/tail positions; go/py/ts broadened to any selector/attribute/member call in loop bodies |
| C2 | grammars | `flow_math` broadened to let-bindings, returns, expression statements, if/while/for/loop block tails and nested operands (4 languages); `CANONICAL_QUERY_KEYS` +`erasure` |
| C3 | `rule-dag-purity` | new `erasure` query captures enclosing `let` bindings of calls; `error_erasure`'s `erased_underscore`/`erased_named` detectors are live (naming avoids feeding `silent_resilience`, which still awaits the 61-site `unwrap_or*` cleanup — §3) |
| D1 | `pipeline`, `ctx-bpe` | per-language `token_multiplier` (lang-rust/-typescript/-go/-python, default 1.0) applied uniformly in `build_token_budget_diagnostics` and `evaluate_token_budgets` |
| D2 | `apps/cli` | `FsCacheStore::with_invalidation_triggers` chained at both cache sites; lifecycle schema cached via `get_lifecycle`/`put_lifecycle` keyed blake3(plugin‖preset‖lifecycle-section) |
| E1 | `apps/cli` | `collect_unmapped_files` requires macro-root files to sit under a discovered unit root — `domains/stray.rs` style strays are flagged |
| E2 | `ctx-bpe` | flow layer loads real source content for Full/Used (and Auto>full) tiers (1 MiB per-file ceiling); `ContextSlice.root` added (additive ABI); snippets capped at 4k chars |
| E3 | `ctx-bpe` | tests-tier modules excluded from slices unless resolved phase >= P4 |
| E4 | `apps/cli` | parse-time Exit 1: `--page`/`--limit` on `ctx`; `--output`/`--page`/`--limit` on `mcp` |
| E5 | `apps/cli` | `--output -` streams the state footer to stdout |
| F1 | `lifecycle-sdd` | `plan_demote_unit` rejects empty `--reason` (`reason-required` blocker) |
| F2 | `containment` | sweep scope resolution receives real unit specs (threaded `unit_scope_specs` → `plan_sweep_targets`) — `--scope <id>` no longer self-quarantines `platform/*`/`apps/*` |
| F3 | `containment` | quarantine restore requires `--force` when target paths exist (`DirtyTreeRequiresForce`) |
| F4 | `containment` | L6 unowned-path branch no longer re-denies fence-synced `AGENTS.md` (kernel-sync exemption; L0 `fence_update_only` remains the tamper gate) — the sync's own write previously failed the next check |
| G1 | `sync-harnesses` **P2→P3** | `probe_existing_targets` keeps targets whose parent dir can receive them (missing default `AGENTS.md` is creatable); manifest promoted, P3 anchor stamped |
| G2 | `lang-go`/`lang-python`/`lang-typescript` **P2→P3** | full cross-unit `resolve_imports`: go.mod `module`/`require` (single + block)/`replace` + go.work `use`; pyproject PEP 621 + poetry package roots; tsconfig `paths`/`baseUrl` aliases + package.json names + subpath imports — each with a local `WorkspaceIndex` (unit/contract/external-root mapping, DAG-law compliant duplication); `unused_dependency` + `stale_feature_flag` gates; multi-line require + PEP 621 array unpinned gates; fakes extended; cores split under token caps (`gomod_parse`, `dep_gates`, `toml_text`, `tsconfig_parse`) |
| G3 | `codegen-idl` **P2→P3** | `registry::kind_of` IDL detection; `compiler::build_report` parity verdict vs the committed `gen/**` tree (strict drift gate); `OsIdlCompilerAdapter` (protoc descriptor lane; openapi/ajv validator lane; blake3 tree hashing, 32 MiB ceiling); deterministic fake; `lasagna contract codegen <id> [--strict]` wired end-to-end; anchor stamped |

## 2. Verification

* `cargo check --workspace --profile min-res` — clean (pre-existing dead-code warnings only).
* `cargo test --workspace --profile min-res` — green (contract suites, usage smoke incl. `self_host_check_is_green`, screen parity with de-sandboxed doctor/codegen fixtures).
* `just test-plan-lint` — 283 scenarios / 61 rules PASS.
* `just bootstrap-verify` + `just dag-guard` — PASS (RES=min).
* `./target/min-res/lasagna check --scope global --strict` — **EXIT 0, 0E/0W, 43 ratcheted debt** (was 36 + 7 promoted-unit contract-publish entries, the same baselined posture every sibling P3 unit carries).
* Posture: **22 units: P0:2 P2:2 P3:18** — `P2` remaining: `cmd-scaffolder`, `mcp-server` (§3).

## 3. Known gaps — verified real, NOT executable this cycle

* **`cmd-scaffolder` (§3.3)** — templates/repo_map/fs_scaffolder bodies, `minijinja` adoption, and the
  `init`/`domain add`/`scaffold`/`contract add|extract`/`preset` wiring surface: a full plugin
  implementation plus an 8-command CLI surface. Exit-7 refusal remains correct per ARCH §10.3 boot
  order; `builtin_command_specs`/`dispatch_builtin_command` are the landed wiring points.
* **`mcp-server` (§3.6)** — JSON-RPC stdio + SSE transport, 6 tool bindings, `Commands::Mcp` wiring.
  The `JsonRpc*` envelope survives in `contracts/plugin-abi` specifically for this unit; parse-time
  flag rejections for `mcp` already landed (row E4).
* **§3.5 lifecycle/registry completions** — `lean-4.json`/`lib-3.json` presets, standalone
  `lasagna contract pin` (publish anchor stamp + consumer `pinned_abi_hash` update + diamond
  parity), `write_lockfile` + real `RemoteFetchPort`. Publishing `contracts.kernel-ir`/`plugin-abi`
  via `contract pin` is the sanctioned way to burn the 19 `require-behavioral-contract-pass`
  baseline entries (12 pre-existing + 7 promoted units).
* **P4 rule family (§1.3)** — structural `abi_hash`/`compute_contract_diff` (AST symbol deltas),
  `expand_contract_ddl` standalone destructive DDL, `zero-dead-exports` path resolution,
  `no-silent-resilience` activation over let-bound `unwrap_or*` (61 benign config-idiom sites need
  explicit-match rewrites), normalized AST-subtree hashing for rule-of-three. All P4-gated.
* **§1.1 stage split** — moving CST-dependent rules to L3 wholesale and splitting RuleTopology
  lexical/FS (L1) from CST checks risks destabilizing the green self-host; L1/L2 already run on the
  light pass before CST (cycle-3 row A1).
* **§1.2 in-engine fs checks** — gix-backed symlink/hardlink/case-collision + `CONFIG_RELAXATION_DENIED`
  (Exit 1) validation; today only shell `find` gates these in `bootstrap-verify`.
* **§2.1/§2.3/§2.4 depth** — structured `CheckReport` on prep faults, `compute_affected_units`
  ImportEdge traversal, per-unit `phase_escalates_signed`, promote rollback of sync artifacts,
  `cascade_consumers` implements-edges, scoped `execute_restore_checkout`.
* **§2.2 CST re-parse** — ctx Tier B→C body stripping with in-memory tree-sitter verification
  (`tree-sitter` dep on ctx-bpe); source loading itself landed (row E2).
