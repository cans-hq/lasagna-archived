# Workorder — P3 Remediation: FINISHED

Status: **COMPLETE**. Every premise was audited against the tree before any
edit; every row of the remediation table below is implemented, compiled, and
verified by the workspace test suite (`cargo test --workspace`, which includes
the `lasagna check` self-host dogfood run). Branch history carries one commit
per remediation row.

## 0. Premise verification (run first — several audit claims were stale)

| # | Audited premise | Verdict | Evidence |
|---|---|---|---|
| 1 | CLI flags drift from ARCH §4.1 (`--allow-out-of-scope`, `--base-ref`, `--forced`, `--prune-reason`, `ctx --unit`, demote missing `--restore`) | **TRUE** | `apps/cli/cli.routes.rs` pre-fix; spec §4.1–4.2 mandates `--allow-out-of-scope-write`, `--base`, `--force`, `--reason`, `ctx <dom>`, `--restore [--force]` |
| 2 | Sandbox `recv()` blocks on `read_line()` before `finish(timeout_ms)` — a hung plugin deadlocks lasagna | **TRUE** | `run_session` ordered `send → recv → finish` |
| 3 | `RuleDagPurityPlugin::target_layer() == L2` clumps all rules into L2, which runs with an **empty** graph and empty `import_edges` — DAG rules could never fire and misattributed `layer_health[2]` | **TRUE** | `stage_dispatch.rs::eval_rules_for_layer` filters plugins by `target_layer()`; `run_l2_static` passes an empty graph/edges; diagnostics self-tag `PLUGIN_LAYER = L3` (`context.rs:20`) |
| 4 | `symbol_kind_of_decl()` matches the first token, so every `pub fn` classifies as `SymbolKind::Type` | **TRUE** | first token of `pub fn …` is `pub` → `_ => Type` |
| 5 | `resolve_specifier()` drops every non-contract crate edge (`CROSS_DOMAIN_IMPORT` undetectable); `split('{')` breaks `use crate::{core, ports}`; latent `contracts.<pkg>` dst_domain form never matches unit ids in `ctx.units`/graph nodes | **TRUE** | `resolver.rs` pre-fix; `dag.rs::batch_cross_edges` and `stage_plan.rs::build_domain_graph` both key on bare unit ids |
| 6 | `demote --restore` quarantine sweep nested inside `for app in snap.units.values()` — skipped with no dependent apps, repeated per app | **TRUE** | `execute_restore_checkout` pre-fix |
| 7 | `write_manifests_batch()` serializes `DomainManifest` as JSON into `manifest.yaml` | **TRUE** | `serialize_manifest` = `serde_json::to_vec_pretty` |
| 8 | CST pool parses every file **before** querying the module cache; each file read 3× (`stage_all`, `parse_file`, `file_bytes_of`) | **TRUE** | `parse_with_grammars` pre-fix ordering |
| 9 | Topology rule IDs are wrong: `ZERO_LOC_FILE` instead of `ZERO_LOC_FILE_FORBIDDEN`; `BANNED_STEM`/`OUT_OF_ALLOWLIST` misassigned to `zero-phantom-ownership` | **TRUE** | ARCH §5.1 (Zero-LOC guillotine → `ZERO_LOC_FILE_FORBIDDEN`; Banned Stem & Identifier Matcher → `SEMANTIC_STEM_EVASION`); §5.2 reserves `zero-phantom-ownership` for `PHANTOM_OWNERSHIP_CLAIM`; scenario catalogue (`SCN-PIPE-EMPTY-TP-RS-004`, `SCN-CMP-*-ZERO_LOC_FILE_FORBIDDEN-RU`, `SCN-CMP-*-SEMANTIC_STEM_EVASION-RS`) uses the canonical codes |
| 10 | `PRE_SHIP_WIRE_ALIAS` has no detector (`no-wire-aliases` delegated to the compat-shim text grep); `IN_MEMORY_PORT_FORBIDDEN` cannot see struct fields (`state: Mutex<…>`); `debug_assert!` macro invocations are invisible to every purity consumer (macros are not `call_expression`s) | **TRUE** | `purity.rs` dispatch `no-pre-ship-compat-shims \| no-wire-aliases => compat_shims`; `.scm` files had no attribute/decorator/alias-kwarg/generic-field captures |
| 11 | `write_report()` ignores the CLI format (`format_str(cfg, None)` → `.txt` synthesized names); `resolve_pagination()`/`apply_pagination()` never called; `bypass_on_file_output`/`bypass_for_sarif` config ignored, zero clamp/bypass WARNs | **TRUE** | `cli.wiring.rs` pre-fix |
| 12 | `catalogue.schema.json` `base_hull` enum rejects `p4_shipped` and `self_host_repo` used by `scenarios/completeness.json` | **TRUE** | enum listed only 5 hulls; completeness.json uses both extra values |
| 13 | `contracts/plugin-abi/manifest.yaml` sets `published_anchor` while still `P3` (spec §3.1/§5.4/§9.1: `None` until P4) | **TRUE** | manifest pre-fix carried a 40-hex anchor at P3 |
| 14 | "`contracts/kernel-ir` and `contracts/plugin-abi` have no `tests/`" / "P3 contract units fail `require-behavioral-contract-pass`" | **FALSE (stale)** | `contracts/kernel-ir/tests/{config_repo,lifecycle_module,reports_telemetry}_contract.rs` + `contracts/plugin-abi/tests/wire_contract.rs` exist with 42 `#[test]` fns; `require-behavioral-contract-pass` gates on `unit.layers["tests"] > 0` and passes |
| 15 | "`apps/cli/Cargo.toml` declares `tests/usage.smoke.rs` and `platform/telemetry/Cargo.toml` declares `tests/screen_parity.rs` — neither file exists; `cargo test` fails to compile" | **FALSE (stale)** | both files exist (78 and 4031 lines) and compile |
| 16 | "`init`/`scaffold`/`domain`/`preset`/`mcp` bail with `p2_refusal()` (Exit 7)" | **TRUE but by design** | ARCH §10.3 boot order: P2 plugins degrade to explicit exit-7 refusals instead of panicking through `todo!()` cores; the remediation table does not schedule their implementation |

## 1. Remediation executed (priority order from the original table)

| Priority | Component | Action required | Status |
|---|---|---|---|
| P0 | `apps/cli/cli.routes.rs` | Align CLI flags to Spec §4.1: add `--restore`, rename `--allow-out-of-scope`, `--base-ref`, `--forced`, `--prune-reason` | **DONE** — `--allow-out-of-scope-write`, `--base`, `--reason`, demote `--restore [--force]` (clap `conflicts_with_all` guards soft/cascade vs restore), positional `ctx <dom>`; `DemoteMode::Restore` wired through `run_demote_command` |
| P0 | `domains/sandbox` | Move `timeout_ms` kill supervision ahead of `session.recv()` | **DONE** — dedicated reader thread pumps stdout lines into a channel; `recv(timeout_ms)` uses `recv_timeout`, hard-kills the child and returns `TimeoutKilled` at the deadline; handshake and request reads both bounded |
| P0 | `domains/pipeline` | Dispatch rule-dag-purity rules dynamically across L2 and L3 | **DONE** — split into `RuleDagPurityPlugin` (L2: per-module purity/slop/stub caps per §6.1) and `RuleDagPurityCstPlugin` (L3: DAG/cycles/cross-domain with the real graph + import edges); purity diagnostics now self-tag L2, DAG diagnostics L3; CLI mounts both |
| P0 | `plugins/lang-rust` | `symbol_kind_of_decl()` accounts for `pub`/`pub(crate)` | **DONE** — modifier-skip loop (visibility, `async`, `unsafe`, `extern "C"`, `const fn`, TS `export`/`default`, …) with balanced-paren consumption for `pub(in …)`; lives in `domains/pipeline/adapters/fs_workspace.rs` where the shared `@decl` captures classify |
| P0 | `plugins/lang-rust` | `resolve_specifier()` tracks cross-domain imports | **DONE** — every workspace crate resolves with `dst_domain = Some(<unit id>)` (contract targets stay legal bindings; domain/plugin targets carry the edge so `CROSS_DOMAIN_IMPORT` fires on them); grouped `use a::{b, c::{d}}` specifiers expand recursively (`self` included); `import_specifier_of` strips `pub use ` |
| P1 | `domains/containment` | Quarantine sweep outside the `for app` loop | **DONE** — leftovers sweep hoisted after the mount-restore loop, runs exactly once |
| P1 | `domains/containment` | `write_manifests_batch()` serializes YAML | **DONE** — `serialize_manifest` uses `serde_yml::to_string`; `serde_yml` added to the crate deps (quarantine `manifest.json` stays JSON by format contract) |
| P1 | `domains/pipeline` | Query cache keys before `parse_file()` | **DONE** — `StagedFile` carries its bytes (one bounded read per file); eight-input keys computed from staged bytes → `cached_modules_batch` → only misses parse (from the in-memory source, no re-read); inline-pragma scan reads staged bytes too; `file_bytes_of` deleted |
| P1 | `plugins/rule-topology` | Canonical rule IDs | **DONE** — zero-LOC emits `ZERO_LOC_FILE_FORBIDDEN`; file-stem and banned-pattern faces emit `rule-topology/semantic-stem-evasion` / `SEMANTIC_STEM_EVASION`; `OUT_OF_ALLOWLIST` moved off `zero-phantom-ownership` (reserved for `PHANTOM_OWNERSHIP_CLAIM`) onto the structural `strict-single-file-dir` lane |
| P1 | `plugins/rule-dag-purity` | AST inspection for `PRE_SHIP_WIRE_ALIAS`, `IN_MEMORY_PORT_FORBIDDEN`, `debug_assert!` | **DONE** — new `.scm` captures: serde `alias` attributes (Rust), `@JsonAlias` decorators (TS), `alias=` kwargs (Python) under `@purity` with `@wire_alias` metadata; `generic_type` field captures under `@primitives`; `debug_assert*` macro invocations under `@purity`. Detectors: new `wire_aliases()` emits `PRE_SHIP_WIRE_ALIAS`; `in_memory_ports()` scans field types (`Mutex`/`RwLock`/`Arc`/`HashMap`/…) in addition to constructor calls; `debug_assert!` now reaches `insecure_dev_shortcuts`. Naming choices are alias-form only (`rename`/`rename_all` are naming conventions, not backward-compat aliases — the repo's own contract tags legitimately use them); `tty_noise` emits code `DEBUG_NOISE` (was the constant's name) |
| P2 | `contracts/*` | Author behavioral test suites | **ALREADY SATISFIED** (stale premise #14) — 42 real `#[test]` fns across the four contract test files; `require-behavioral-contract-pass` green on the self-host run |
| P2 | `apps/cli` | `write_report()` passes active `cli_format`; evaluate `resolve_pagination()` clamps | **DONE** — `write_report(.., cli_format, ..)` threaded through all seven call sites; `run_check_command` clamps `--limit` to `max_page_size`, honors `bypass_for_sarif`/`bypass_on_file_output`, resolves pagination post-report, prints `WARN` lines (clamp / page-beyond / bypass) to stderr, and applies the resolved state onto `report.pagination` |
| P2 | `docs/test-plan` | `base_hull` accepts `p4_shipped` and `self_host_repo` | **DONE** — enum extended to the seven hulls actually used by the scenario catalogue |

Additional P3-compliance fix executed with the table (premise #13):
`published_anchor` removed from `contracts/plugin-abi/manifest.yaml` (spec
§3.1/§5.4/§9.1 — `None` until P4 promotion).

## 2. Codebase-wide comment removal (programmatic)

All comments were stripped programmatically from the codebase
(`scripts/strip_comments.py` under the working tree, kept out of the commit):
Rust line/block/doc comments (state-machine strip that is string-, char-,
raw-string- and lifetime-safe), plus `#` comments in TOML/YAML/justfile and
`;` comments in the `.scm` grammars — while byte-preserving everything inside
string literals.

**One deliberate exception:** lines carrying the `// lasagna-ignore: <rule>
(reason: …, until: P<n>)` inline-pragma directive are functional ARCH §5.2
waiver directives (the engine parses them into `InlinePragma` records that
gate rule suppression), not prose. Stripping them would drop the waivers on
21 over-cap files and fail the P3 self-host gate with exit 4
(`ctx-bpe/token-budget`). They are the lasagna equivalent of `#[allow]`
attributes and are retained; every other comment is gone.

## 3. Known gaps — verified real, NOT scheduled by the remediation table

Recorded for the next work order (audit items outside the executed table):

* `prepare()` L0 `prep_die` runs before `execute_check_full` — breaks
  `--no-fail-fast` precedence (SCN-PIPE-PREC-TP-RS-001).
* `FooterStatus` mapping conflict: `report_plan.rs::footer_status_for_exit`
  vs `footer.rs::status_for_exit_code` (§9.3 makes the latter canonical).
* Hollow `HygieneReport` fields; footer token estimate still `bytes / 4`
  instead of tiktoken.
* `parse_file` iterates one `QueryCursor::matches` per canonical query key
  (11 passes) instead of one merged query (§8.4 single-pass cursor).
* `RawImport.imported_symbols` still empty (P4 `zero-dead-exports` is blind
  until then).
* `rust.scm` `@exports` requires `body: (block)`, skipping trait signatures.
* Detector gating drift: `COGNITIVE_COMPLEXITY` counts arithmetic,
  `LOSSY_PRIMITIVE_TYPE` core-only + wrong primitive set, `SHARED_MUTABLE…`
  tests-layer-only, `SILENT_SLOP` return-statement-only, `PROXY_HOP` lacks
  parameter-forwarding equivalence.
* `rule_of_three_clones` gates on a cfg key nothing sets; `freeze-baseline`
  declared in the registry but unimplemented.
* `--scope wave:<P>` allowed-roots empty; unowned root files skip write-rules.
* promote: target-phase stages/globs unverified, `sync: None` drops harness
  sync, `dry_run` hardcoded in the report; ssh signer writes temp keys +
  bare `ssh-keygen`.
* Sandbox has no Landlock/seccomp/Seatbelt/Job-Object OS containment.
* Registry: `split_git_pin` accepts `@<sha>`, codegen `fs_write` guard too
  broad, platform binary names ignored, offline fetch unreachable.
* `ctx` uses the light reader instead of the CST pool; signature stripping is
  naive `{`-split.
* `audit_jsonl` replaces oversized reports with a 4-field stub.
* Test-plan contradictions (DIRTY_TREE exit 2 vs 6; SARIF bypass string) and
  `[windows] check` skipping `bootstrap-verify`.
* Redundancy family: 4× `atomic_write`, 6× hex codecs, 10× `phase_rank`
  parsers, 4× manifest walkers, 2× token counters, duplicate L4 stub
  escalation, missing `petgraph`/`ignore`/`minijinja`.

## 4. Verification

* `cargo check --workspace --profile min-res` — clean; the only warning
  introduced by this work (an unused parameter) was fixed, the remaining
  warning set is byte-identical to the pre-work tree.
* `cargo test --workspace --profile min-res -- --test-threads=1` — **65
  passed / 0 failed across 46 test binaries**, including
  `self_host_check_is_green` (the compiled `lasagna` binary checks this
  repository itself: `EXIT 0 · Current Phases Nominal (0W, 240 baselined
  debt)`), all 42 contract behavioral tests, and the 19 screen-parity
  assertions.
* Scenario catalogue lint (the `just test-plan-lint` script): 289 scenarios,
  zero unknown rule ids, zero invalid hulls after the `base_hull` fix.
* `dag-guard` + bootstrap checks (symlink/hardlink/`.gitkeep`/empty-file/case
  collision/AGENTS fences/manifest phases/P0–P2 test ban/YAML anchors): all
  pass on the final tree.
* Comment stripping required re-pinning the two contract epochs (contract
  source bytes are hashed into `abi_hash`): all 21 consumer manifests
  re-pinned to the post-strip hashes (`contracts.kernel-ir@` `c441456f…`,
  `contracts.plugin-abi@` `9bf6270a…`); `ABI_PIN_MISMATCH` cleared.
* DAG law preserved: zero new cross-domain/plugin path dependencies; the
  resolver now *emits* the evidence edges the `CROSS_DOMAIN_IMPORT`
  guillotine needs, and the repo's own tree (all domain/plugin path deps are
  contracts) stays green under it.
