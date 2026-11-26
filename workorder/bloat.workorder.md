# Workorder — Bloat Reduction Cycle 3: FINISHED

Status: **COMPLETE**. Every premise below was audited against the tree before any
edit (premise verdicts include the STALE/PARTLY corrections — several claims were
already remediated by cycle 2). Executable items are implemented, compiled, and
verified by the workspace suite (`cargo test --workspace`, including the
`lasagna check` self-host dogfood — green at `EXIT 0`, 0E/0W, baseline debt down
93 → 92), `just test-plan-lint` (289 scenarios / 62 rules PASS),
`just bootstrap-verify`, `just dag-guard`, `lasagna contract diff HEAD`
(`EXIT 0 · Pre-Ship Contract Evolved`), and `lasagna plugin list`
(`EXIT 0 · Plugin Health Verified`). Items that cannot be executed at `P3`
without violating AGENTS.md phase posture (P2 unit bodies), the plugin-abi
contract epoch, or byte-parity pins are recorded in §3 with their concrete
blocker. Net code motion: **−570 lines** of hand-rolled infrastructure replaced
by 8 workspace-pinned crates and system `git`.

## 0. Premise verification (run first)

| # | Audited premise (workorder §) | Verdict | Evidence / action |
|---|---|---|---|
| 1 | `gix_worktree.rs` ~250 lines of manual gix index/tree mutation (§1) | **TRUE (understated: ~270)** | `dangerously_push_entry`, `worktree_stat`, `anchor_tree_paths`, `prune_post_anchor_leftovers`, `write_blob_file`, `write_symlink`, `write_tree_to_worktree`, `sync_index_to_worktree`, `sync_index_removals`, `index_mode_of` — all present; the code violated its own `domains/containment/AGENT.md` ("delegate checkout/commit mutations to system `git`") — fixed, rows 1–2 |
| 2 | `AGENT.md` says mutations go to `git` (§1) | **TRUE** | quoted verbatim in `domains/containment/AGENT.md` §Read vs Mutate — now honored: gix strictly read-only (head_sha/head_branch/status/diff/blob read) |
| 3 | 4 custom `.scm` suites + ~1,000 lines of naive heuristics (§2) | **PARTLY TRUE** | 4 `.scm` suites exist (tree-sitter — the structural engine itself, kept); the heuristics are capture-scoped, not raw-file regex; SQL/manifest parsers replaced (rows 5–6); clone/comment heuristics and L4 lint delegation deferred (§3) |
| 4 | `sql_verb_table()` splits on `' '` → breaks on CTEs/subqueries (§2) | **PARTLY STALE → now fixed** | cycle 2 row 12 already made it shape-aware (SELECT…FROM/JOIN, INTO, DML verbs); the word-split core remained and missed CTE-hidden tables — replaced with `sqlparser` AST extraction (row 5) |
| 5 | `cognitive_complexity()` counts `+ - * / %` (§2) | **PARTLY STALE** | already per-enclosing-fn via `flow_math` metadata (cycle 2 row 19); the arithmetic-count proxy is the ARCH §5.3 rule — kept; native-linter delegation deferred (§3) |
| 6 | `error_erasure()`/`silent_slop()` do `.contains(".ok()")` / `let _ =` (§2) | **TRUE, scoped** | substring guards over `slop`/`flow_math` **capture text** only — kept; errcheck/clippy delegation is an L2/L3→L4 redesign (§3) |
| 7 | `rule_of_three_clones()` strips `//` + word-count ≥ 40 (§2) | **TRUE** | normalization kept (bodies already come from CST `exports` captures); `ast-grep` engine swap deferred (§3) |
| 8 | manifest gates hand-parse with `split_once('=')` (§2) | **TRUE ×4** | lang-rust (P3) replaced with `cargo_toml` (row 6); lang-go/python/typescript are P2 units — blocked (§3) |
| 9 | `enforce_yaml_strict()`/`find_duplicate_key()` hand-parse indentation (§3) | **TRUE** | 130-line indentation-stack scanner fooled by quoted colons/multiline strings — replaced with `saphyr-parser` YAML 1.2 event scan (row 7); behavior verified: duplicate keys and anchors rejected, quoted `#`/flow maps/multiline accepted |
| 10 | Tarjan + BFS over `Vec<Vec<usize>>` (§4) | **TRUE** | 70-line hand-rolled iterative Tarjan + O(V·E) full-edge-scan reachability — replaced with `petgraph` (row 3) |
| 11 | `glob_match`/`lit_go` exponential backtracking (§4) | **TRUE** | `**` recursed over all skip positions — replaced with `globset` `literal_separator` (row 4); parity pinned by a new contract test |
| 12 | 4× copy-pasted `walk_manifests`/`collect_unit_files` (§4) | **TRUE** | `collect_unit_files` (apps/cli, P3) → `ignore::WalkBuilder` (row 8); lang-{go,python,typescript} walkers are P2 — blocked (§3) |
| 13 | 4× copy-pasted `atomic_write` + `rename_with_backoff` (§4) | **TRUE** | file_stage, fs_registry, audit_jsonl, gix_worktree — all replaced with `tempfile::NamedTempFile::persist` + Windows backoff (row 9); cross-domain consolidation is impossible without a new unit (DAG law) — the external crate *is* the dedup |
| 14 | raw `unsafe libc::flock` + Windows `create_new` (§4) | **TRUE** | replaced with stable `std::fs::File::try_lock` (Rust 1.89+), `libc` dependency dropped; Windows keeps `create_new` (`LockFileEx` still P4) |
| 15 | 6× copy-pasted hex helpers (§4) | **PARTLY STALE** | cycle 2 already routed footer/screens through `kernel_ir::hex_encode`; the remaining copies (dag.rs local `hex`, cli.wiring `decode_hex32`/`hex_trace`) — fixed (rows 3, 10) |
| 16 | `{var}` replacement should use `minijinja` (§4) | **DECLINED** | the placeholders are single-brace `{unit_root}`/`{unit}` pinned by `lasagna.yaml` templates + `scope_guard::ALLOWED_TEMPLATE_VARS`; minijinja targets Jinja `{{ }}` syntax — swapping means a control-plane schema change; cmd-scaffolder (the ARCH §1.2 target) is P2 |
| 17 | child timeout polling + `kill()` loops (§4) | **TRUE** | containment `run_bounded` → `wait-timeout` (row 11); `stdio_sandbox` is P2 — blocked (§3) |
| 18 | `bincode` + manual size-cap + 3-dir cache sharding (§4) | **TRUE, blocked** | `FsCacheStore` keys feed `ModuleCacheHook`/lifecycle wiring — an ABI-visible contract transaction (cycle 2 §3 precedent); `cacache`/`redb` ride the P4 cache epoch |
| 19 | `strip_ansi_escapes()` ~40-line state machine (§5) | **TRUE, declined** | the implementation is a correct CSI **and** OSC (BEL/ST) scanner with one call site; `strip-ansi-escapes` is unmaintained and `anstyle-parse` requires equivalent driving code; stripped payload bytes feed parity-pinned reports |
| 20 | `screens.rs` ~650 lines manual padding (§5) | **UNDERSTATED (2,348 lines), blocked** | byte-exact golden fixtures (`docs/examples/screens`) + the ≤250-token §3.4 footer budget are pinned by `screen_parity.rs`; a `comfy-table`/`tabled` swap must regenerate every fixture — P4 bundle (§3) |
| 21 | manual SARIF `json!` assembly (§5) | **TRUE, blocked** | `serde-sarif` typed structs change field presence/order of emitted JSON with no golden harness to prove consumer parity — bundled with the output-parity family (§3) |
| 22 | hand-rolled `TraceSpan`/`AuditEvent` JSONL (§5) | **TRUE, blocked** | both are `kernel-ir` contract types (`idl::audit`) — `tracing` adoption is a kernel-ir ABI transaction (§3) |
| 23 | custom stdio JSON-RPC + MCP loop (§6) | **PARTLY STALE** | `apps/mcp-server` is `todo!()`/exit-7 (P2); the real loop is `domains/sandbox` `stdio_sandbox.rs` + `wire_codec.rs` (P2, 316 lines) — `rmcp`/`wait-timeout`/`jsonschema` swaps blocked below P4 (§3); `plugins: {}` in `lasagna.lock` confirmed — the external stdio fleet is empty at P3 |
| 24 | ~100-line embedded Python validator in `justfile` (§7) | **TRUE, blocked** | it duplicates `docs/test-plan/catalogue.schema.json` (which exists); replacing it needs a pinned `jsonschema` runtime inside `bootstrap-verify` (pre-build) — a tooling decision that rides the P4 harness work (cycle 2 §3); `cargo-mutants`/`assert_cmd`/`insta` are P4 test-tier items |
| 25 | 11 crates talk over a hand-rolled JSON-RPC `Value` ABI; `global_rule_config` serializes `&snap` per eval (§Cut) | **TRUE, blocked** | `stage_plan.rs:420` confirmed; typed `&WorkspaceSnapshot` or built-in-plugin flattening changes `contracts/plugin-abi` (cfg shape, `CANONICAL_QUERY_KEYS`) — the same ABI-epoch transaction as rows 4/18, recorded for P4 |

## 1. Remediation executed

| Row | Component | Change |
|---|---|---|
| 1 | `domains/containment` | `checkout_restore` delegates to system `git`: `git checkout -f <anchor> -- <unit>` (index+worktree), `git diff --name-only --no-renames --diff-filter=A -z <anchor> HEAD -- <unit>` + chunked `git rm -f --ignore-unmatch` (post-anchor tracked leftovers), `git clean -fdx -- <unit>` (untracked/ignored leftovers); gix remains read-only — scratch-repo verified: worktree+index land exactly on anchor state, no post-anchor ghosts |
| 2 | `domains/containment` | deleted `write_blob_file`, `write_symlink`, `write_tree_to_worktree`, `anchor_tree_paths`, `prune_post_anchor_leftovers`, `sync_index_to_worktree` (`dangerously_push_entry`), `sync_index_removals`, `worktree_stat`, `index_mode_of`, `RestoredEntry` (gix_worktree.rs 1,371 → 1,098 lines); `move_file` cross-device fallback retained (no crate covers cross-device moves; quarantine semantics unchanged) |
| 3 | `plugins/rule-dag-purity` | `has_domain_cycles` → `petgraph::algo::tarjan_scc` (self-loops now detected per ARCH §5.3); reachability → `DiGraphMap` adjacency traversal (O(V·E) edge rescans → O(V+E)); local `hex()` → `kernel_ir::hex_encode` |
| 4 | `contracts/plugin-abi` | `glob_match` → `globset::GlobBuilder::literal_separator(true)`, `seg_match`/`seg_lit_match`/`lit_go` deleted; semantics pinned by `wire_contract.rs::glob_semantics_pinned_to_globset` (`**`, `*`/`?` never crossing `/`, literal matches, unbuildable globs never match); **contracts.plugin-abi ABI epoch re-pinned across all 17 consumer manifests** (DIAMOND parity: every consumer on one hash) |
| 5 | `plugins/rule-dag-purity` | `sql_verb_table` → `sqlparser` AST: CTE-local names excluded, subquery/JOIN tables extracted, `DROP TABLE` names collected (visitor misses them — handled explicitly), unparseable fragments → `None` (skip, same as the old unrecognized verbs); verified: CTE, derived tables, `INSERT/DELETE/UPDATE/CREATE/DROP/ALTER` all extract real tables |
| 6 | `plugins/lang-rust` | `unpinned_dependency_gate` + `stale_feature_flag_gate` → `cargo_toml::Manifest` parse (no line splitting); workspace-inherited (`workspace = true`) and path-only deps are no longer false-flagged as floating; bare caret requirements (`"1.5"` ≡ `^1.5`) are now flagged; `dep:<feature>` references count as usage |
| 7 | `apps/cli` | `enforce_yaml_strict`/`find_duplicate_key` → `saphyr_parser` event scan: anchors/aliases rejected via `Alias`/anchor-id events (block and flow mappings both covered by duplicate-key tracking, multiline scalars and quoted `#` no longer confuse the scanner) |
| 8 | `apps/cli` | `collect_unit_files` → `ignore::WalkBuilder` (depth-3 parity with the old recursion bound, deterministic path sort, ignore-sources disabled for parity, symlinks not followed) |
| 9 | `domains/pipeline`, `domains/plugin-registry`, `platform/telemetry`, `domains/containment` | all four `atomic_write`/`rename_with_backoff` lineages → `tempfile::NamedTempFile::persist` with the Windows sharing-violation backoff preserved (unix: single attempt, as before); registry index staging and the transactional `write_manifests_batch` (stage-all + rollback) preserved on top of `persist` |
| 10 | `apps/cli` | `decode_hex32` → `hex::decode_to_slice`, `hex_trace` → `hex::encode` |
| 11 | `domains/containment` | `run_bounded` child supervision → `wait_timeout::ChildExt` (10ms `try_wait` polling and the `let _ = kill()` discards are gone); `unsafe libc::flock` → `std::fs::File::try_lock`; `libc` dependency removed from the workspace |
| 12 | `docs/` | ARCH §1.2 Core Dependency Matrix updated to the crates actually wired (globset/saphyr-parser/tempfile/wait-timeout/hex/sqlparser/cargo_toml/ignore rows; gix row now states the read-only/mutate split) |

## 2. Verification

* `cargo check --workspace --profile min-res` — clean (no new warnings beyond the
  5 pre-existing on the base commit).
* `cargo test --workspace --profile min-res` — all suites green (66 tests,
  including `self_host_check_is_green`: `lasagna check` on this repo at
  `EXIT 0`, 0E/0W, baseline debt 93 → 92) and the plugin-abi contract suite
  (12 tests, including the new glob-parity pin).
* `just bootstrap-verify` + `just dag-guard` — PASS (RES=min).
* `just test-plan-lint` — 289 scenarios / 62 rules PASS.
* `lasagna contract diff HEAD` — `EXIT 0 · Pre-Ship Contract Evolved`;
  `lasagna plugin list` — `EXIT 0 · Plugin Health Verified`.
* Scratch-repo behavioral proof of the system-`git` restore path (anchor
  content restored, post-anchor additions pruned from disk **and** index,
  untracked/ignored swept, empty dirs removed).
* The self-host dogfood caught this cycle's own regression before commit
  (`CORE_IMPURE_SIGNATURE` on the SQL visitor's `&mut` inside a call expression
  in `core/`) — the mutable borrow was hoisted out of the call and the gate
  went green — the engine polices its own patches.

## 3. Known gaps — verified real, NOT executable at P3

Recorded for the next work order, each with its concrete blocker:

* **P2 unit bodies (§2, §4, §6):** the polyglot `walk_manifests`/manifest gates
  (lang-go/python/typescript), the stdio sandbox RPC (`wire_codec`,
  `Session`), `rmcp` for `apps/mcp-server`, `minijinja` for `cmd-scaffolder`,
  and `jsonschema` for plugin/config schemas all live in P2 units whose
  `todo!()`/exit-7 posture forbids authoring business logic below P3
  (AGENTS.md). They unlock with the P4 promotion window.
* **Output-parity family (§5):** `screens.rs` (2,348 lines, not ~650),
  `serde-sarif` typed SARIF, and `strip-ansi-escapes`/`anstyle` swaps change
  bytes pinned by `docs/examples/screens` golden fixtures and the §3.4
  ≤250-token footer budget (`screen_parity.rs`); the SARIF/JSON report
  payloads have no golden harness to prove consumer parity. Bundle as one P4
  refactor that regenerates every fixture in the same commit.
* **Value-bag ABI / serialization tax (§Cut):** passing typed
  `&WorkspaceSnapshot` (or flattening built-ins into modules) changes
  `contracts/plugin-abi` — cfg shape, `CANONICAL_QUERY_KEYS` (ABI-pinned at
  11), and the wire `Value` contract every plugin consumes. One ABI epoch,
  bundled with the cache/lifecycle transaction below.
* **`FsCacheStore` → `cacache`/`redb` (§4):** cache keys feed the
  `ModuleCacheHook`/lifecycle invalidation wiring that cycle 2 deferred as a
  contract transaction; swapping the backend must ride the same epoch.
* **L2/L3 lint delegation to native linters (§2):** routing
  `error_erasure`/`silent_slop`/`cognitive_complexity` to clippy `errcheck`
  equivalents changes rule semantics and the registry contract; the L4
  delegate (`COMPILER_DELEGATE_FAULT`) already exists for compile truth.
* **`rule_of_three_clones` AST normalization (§2):** `ast-grep-core` replaces
  the tree-sitter capture pipeline wholesale — an engine swap, not a parser
  swap; scheduled with the P4 rule family.
* **justfile Python validator (§7):** duplicating `catalogue.schema.json`
  is real bloat, but `bootstrap-verify` runs pre-build: the replacement needs
  a pinned `jsonschema` runtime (CLI or an apps-layer subcommand) — a tooling
  decision that rides the P4 harness work (`cargo-mutants`, `assert_cmd`,
  `insta` are P4 test-tier items per cycle 2 §3).
* **Windows `LockFileEx` and the remaining `create_new` lock:** unchanged
  from cycle 2 — needs `windows-sys` with the P4 sandbox window.
