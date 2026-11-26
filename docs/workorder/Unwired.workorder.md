# Workorder — Unwired & Dead Surfaces Audit: EXECUTED (P3 Remediation Cycle 3)

Status: **COMPLETE**. Every premise was audited against the tree before any edit
(§0). P3-executable items are implemented, compiled, and verified by the
workspace suite + self-host dogfood (`lasagna check` EXIT 0, 0E/0W, 37
baselined debt — down from 93) plus `just test-plan-lint` (289 scenarios / 62
rules PASS). Items that cannot execute at P3 without violating phase posture
are recorded in §3 with their blocker.

## 0. Premise verification (run first)

| # | Audited premise (workorder §) | Verdict | Evidence / action |
|---|---|---|---|
| 1 | 5 core CLI commands hardcoded refusals (§1) | **TRUE by design** | init/scaffold/domain/preset/mcp are backed by P2 units (cmd-scaffolder, mcp-server); ARCH §10.3 boot order forbids mounting P2 units; exit-7 posture correct |
| 2 | `codegen-idl/core/registry.rs` is 0 bytes (§1) | **STALE** | file is 68 bytes with a real `SUPPORTED` const; no ZERO_LOC violation |
| 3 | codegen-idl / cmd-scaffolder / mcp-server / fake_sandbox `todo!()` (§1) | **TRUE by design** | all P2-stamped units; AGENTS.md forbids business logic outside flow/ below P3 |
| 4 | `apps/cli/Cargo.toml` lacks cmd-scaffolder/codegen-idl deps (§1) | **TRUE by design** | mounting P2 plugins at P3 would violate boot order |
| 5 | external plugin hooks dead wires (§1) | **TRUE, deferred** | stdio runtime is P4; `enforce_offline_runtime: true` pins the fleet offline at P3 |
| 6 | `plugin fetch` offline trap (§1) | **PARTLY STALE** | fetch Ok exits 0 since cycle 2; offline refusal is config-mandated |
| 7 | missing catalogue.smoke.rs + deslopify-mutants (§1) | **TRUE, deferred** | P4-scale test harness (cycle 2 §3) |
| 8 | OS sandbox completely fake (§2) | **TRUE by design** | Landlock/seccomp/Seatbelt/JobObjects are P4 (ARCH §0.4); **process-group tree kill landed this cycle** |
| 9 | `expect("rule registered")` in core (§2) | **TRUE** | **FIXED — row F1** |
| 10 | contract diff byte-level (§2) | **PARTLY STALE** | pre-ship mutability honored; semantic AST compare is P4 |
| 11 | single-pass CST claim false (§2) | **TRUE, deferred** | per-key loops over one tree; merging risks capture collisions (cycle 2 §3) |
| 12 | RuleOfThree string equality (§2) | **TRUE, deferred** | normalized AST body compare needs token-level normalization (P4 rule family) |
| 13 | double file I/O + L3 before L1/L2 (§3) | **TRUE** | **FIXED — row A1** |
| 14 | L0 tamper breaks spec order (§3) | **TRUE** | **FIXED — rows B1, B2** |
| 15 | `--no-fail-fast` runs L3–L6 after L0 fail (§3) | **TRUE** | **FIXED — row A2** |
| 16 | unmapped_files never populated (§3) | **TRUE** | **FIXED — row C1** |
| 17 | Windows lock leak (§3) | **TRUE by design** | LockFileEx is P4 (needs windows-sys); unix flock landed cycle 2 |
| 18 | YAML duplicate check skips `-` lines (§3) | **TRUE (benign)** | list items carry no map keys; flow-map `{}` dup check handles inline pairs |
| 19 | rust.scm blind spots: implicit return, proxy hop (§3) | **TRUE** | **FIXED — row D1** |
| 20 | `pub use ... as ...` invisible (§3) | **TRUE** | **FIXED — row D2** |
| 21 | P2 stub smuggling via single todo!() (§3) | **TRUE** | **FIXED — row D3** |
| 22 | error_erasure misses `let _result =` (§3) | **TRUE** | **FIXED — row D4** |
| 23 | bounded_io `.take(` bypass (§3) | **TRUE** | **FIXED — row D5** |
| 24 | lang-python unpinned deps false positive (§3) | **TRUE** | **FIXED — row D6** |
| 25 | test-plan exit-code contradictions (§3) | **TRUE** | **FIXED — row E1** |
| 26 | SCN-ADV-TIMEOUT test-stub-hang (§3) | **TRUE, deferred** | needs a real hang stub binary in the fixtures (P4 harness) |
| 27 | 4× atomic write + 3× walk_manifests + 2× telemetry engines + mini-helpers (§4) | **TRUE, partial** | scope_label wrapper inlined (row F1); cross-crate consolidation needs kernel-ir/shared-platform API (P4 refactor bundle) |
| 28 | petgraph/minijinja/ignore unused (§4) | **TRUE, deferred** | adoption is a wide mechanical refactor; bundle at P4 |
| 29 | rules.json schema drift (§4) | **TRUE** | **FIXED — row E2** |
| 30 | justfile KERNEL_CODES hardcoding (§4) | **TRUE** | **FIXED — row E3** |

## 1. Remediation executed

| Row | Component | Change |
|---|---|---|
| A1 | `domains/pipeline` | `run_static_stages` runs L1/L2 on the light pass **before** the CST stage: no more double read+hash of every file, no tree-sitter parse before the fail-fast gates |
| A2 | `domains/pipeline` | L0 hard-lock tamper (Exit 6) aborts before L1–L6 even under `--no-fail-fast` (SCN-PIPE-PREC-TP-RS-001 layer_health Fail/Fail/Fail/Skip×4) |
| B1 | `apps/cli` | `prepare_inner` probes hard locks with default lock globs **before** parsing lasagna.yaml — tampered YAML exits 6, not a parse-driven 1 |
| B2 | `apps/cli` | `.lasagna/cache/snapshot.json` persists only when L0 is clean |
| C1 | `apps/cli`, `domains/containment`, `rule-topology` | `WorktreePort::tracked_files` (HEAD tree ∪ index, recursive walk) + `unmapped_files` population in `assemble_snapshot` (hard-lock globs exempt) + `UNMAPPED_FILE_ERROR` at L1 Exit 1; 9 planning docs relocated under `docs/` (allowlist) — self-host debt 93 → 37 |
| D1 | grammars | `rust.scm` slop: implicit tail-literal returns (`fn f() -> bool { true }`) and tail-expression call hops (`{ port.submit(id, qty) }`) captured |
| D2 | `rule-dag-purity` | `export_aliasing` scans imports captures: `pub use a::b as c` flagged (EXPORT_ALIASING_FORBIDDEN) |
| D3 | `rule-dag-purity` | stub smuggling: a P2 core/ file mixing real bodies with stubs now fails IMPL_FORBIDDEN_IN_P2 per non-stub body |
| D4 | `rule-dag-purity` | error erasure: `let _` / `let _name =` bindings of fallible calls flagged (purity captures joined) |
| D5 | `rule-dag-purity` | bounded IO: detached `let mut limited = stream.take(N)` + `limited.read_to_end` flagged; inline `stream.take(4096).read_to_end` passes |
| D6 | `lang-python` | unpinned-dependency gate only reads dependency tables (`project.dependencies`, poetry, etc.); `name = "pkg"` metadata no longer flagged |
| E1 | `docs/test-plan` | completeness.json aligned to canonical suites: OUT_OF_SCOPE 6/ContainmentFault, COMPILER_DELEGATE_FAULT CompilerFault, SCOPE_MUTATION_ESCAPE ScopeViolation |
| E2 | `rule-topology` | `assets/rules.json` restructured to rule metadata objects (code/exit_code/target/gate), matching rule-dag-purity |
| E3 | `justfile` | KERNEL_CODES pruned to codes no registry declares |
| F1 | `apps/cli`, `rule-dag-purity` | `scope_label` trivial wrapper inlined; `dag.rs` `expect("rule registered")` replaced with a registry-fault early return (core/ purity) |
| F2 | `domains/sandbox` | children spawn in their own process group (`setpgid` pre_exec) and timeouts SIGKILL the whole group (`kill(-pgid)`) — grandchildren no longer leak |

## 2. Verification

* `cargo check --workspace --profile min-res` — clean (only the two pre-existing warnings: unused `FooterStatus` import in pipeline, unused `InlinePragma` in rule-dag-purity context).
* `cargo test --workspace --profile min-res` — green including `self_host_check_is_green`.
* `just test-plan-lint` — 289 scenarios / 62 rules PASS.
* `lasagna check` self-host — **EXIT 0, 0E/0W, 37 baselined debt** (was 93 pre-cycle).
* E2E spot checks: tampered `lasagna.yaml` → Exit 6 with no `.lasagna/cache` write; unmapped tracked file → `UNMAPPED_FILE_ERROR` Exit 1.

## 3. Known gaps — verified real, NOT executable at P3

* **P2 unit bodies** (sandbox OS containment, mcp-server transport, cmd-scaffolder
  templates, codegen-idl cores, polyglot resolvers): exit-7 by ARCH §10.3 boot
  order; AGENTS.md forbids business logic outside `flow/` below P3.
* **External plugin mounting** (dispatch_rule/dispatch_hook callers): requires
  the P4 stdio plugin runtime + a real fetcher; offline runtime pins the fleet.
* **Semantic AST contract diff** + **RuleOfThree token normalization** +
  **single-pass merged CST query**: P4 rule-family work (cycle 2 §3 carries
  the design blockers).
* **Windows `LockFileEx`**: needs `windows-sys`; rides the P4 sandbox window.
* **Redundancy consolidation** (4× atomic_write across domains, telemetry
  engine merge, petgraph/ignore/minijinja adoption): cross-crate API surface;
  bundle as one P4 refactor to keep the baseline ratchet quiet.
* **catalogue.smoke.rs / deslopify-mutants harness** and the
  **test-stub-hang fixture binary**: P4 test-tier builds.
* **`find_duplicate_key` hand-rolled parser**: the `-` list-line skip is
  correct YAML semantics; a real YAML AST duplicate check needs a serde_yml
  pre-pass (control-plane adjacent, P4).
