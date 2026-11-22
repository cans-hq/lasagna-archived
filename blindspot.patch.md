**Total parts: `X = 3`**
* **Part 1/3:** `lasagna.whitepaper.md` (Architectural invariants, `P0–P7` topological order, plugin-governed lifecycle, contract drift, session-baselined containment)
* **Part 2/3:** `lasagna-cli.architecture.md` §0–§6 (Opaque `PhaseId` IR, `LifecycleSchema`, `RawImport` vs `ImportResolver`, flat-domain rules, `ctx` tiered fallback, cache key, `guard-write` / `sweep` hardening)
* **Part 3/3:** `lasagna-cli.architecture.md` §7–§10 (`LifecyclePlugin` ABI, `Grammar` vs `LanguagePlugin`, `builtin/lifecycle-sdd` full `P0–P7` enforcement spec, `phase_anchors` & `--cascade` demotion)

---

### Part 1/3 — `lasagna.whitepaper.md`

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -1,6 +1,6 @@
 # LASAGNA: Layered Agentic System Architecture
 **Version:** 1.0-draft  
-**Status:** Architectural Specification (Zero-Runtime · Language-Agnostic · Spec-Driven)  
+**Status:** Architectural Specification (Zero-Runtime · Language-Agnostic · Contract-Driven)  
 
 > *"Good code has layers. Great agents know which layer to eat."*
 
@@ -9,7 +9,7 @@
 ### 0.1 Definition
 **LASAGNA** (*Layered Agentic System Architecture*) is a zero-runtime software architecture and development protocol designed natively for **multi-agent AI engineering**, **Spec-Driven Development (SDD)**, and **monorepo-first** scalability. It unifies three orthogonal axes:
 1. **Spatial:** Vertical Domain Slicing × Horizontal Responsibility Layers.
-2. **Temporal:** Phase-Gated Execution (`P0–P7`) enforcing contract stability before implementation.
+2. **Temporal:** Plugin-Governed Phase-Gated Execution (default `P0–P7`) enforcing contract stability before implementation.
 3. **Behavioral:** Functional Core, Imperative Shell with strict mechanical containment.
 
@@ -32,7 +32,7 @@
 |---|---|---|
 | **1.1 Context Budget Exhaustion** | Horizontal file grouping (`controllers/`, `services/`, `models/`) scatters one feature across distant paths. | Agents over-read irrelevant domains, saturating context windows and degrading reasoning accuracy. |
 | **1.2 Navigation Entropy** | Deep nesting, barrel re-exports (`index.ts`), and implicit DI containers hide call graphs from `rg`/`grep`. | Agents burn tool-call budgets guessing file locations and tracing hidden runtime wiring. |
-| **1.3 Spec-to-Code Drift** | Specifications live in passive Markdown/Notion/OpenAPI files detached from compiled code. | Specs rot immediately; agents hallucinate undocumented behavior or silently violate invariants. |
+| **1.3 Contract-to-Impl Drift** | Contracts live in passive docs detached from compiled types and downstream bindings. | Contracts rot immediately; agents break consumers or silently violate invariants. |
 | **1.4 Phase Blindness** | Repositories lack lifecycle state awareness per module. | Agents prematurely write DB queries and business logic before system-wide type signatures stabilize, causing cascading rewrites. |
 | **1.5 Residual & Orphan Pollution** | Agents lack write-scope containment during panic debugging or refactoring. | Codebases accumulate unreferenced zombie files (`*_v2`, `temp.*`, `debug.*`) and cross-domain boundary leaks. |
 
@@ -58,7 +58,7 @@
 6. **Strict Dependency DAG**  
    Repository dependencies MUST form a Directed Acyclic Graph (DAG). Cross-domain dependencies MUST target only the public `contract/` layer of another domain—never its internal implementation.
 
-7. **Spec-First Phase Gating**  
+7. **Contract-First Phase Gating**  
    Executable contracts (`P1`) and compilable scaffolds (`P2`) MUST pass static verification before business implementation (`P3–P5`) is permitted within a domain.
 
 8. **Machine-Readable Control Plane**  
@@ -111,17 +111,21 @@
 ### 3.3 Control-Plane Artifacts
 To enable stateless AI execution without conversational history, control metadata MUST be co-located:
 
 * **`REPO_MAP.md` (Root):** Machine-generated summary of all domains, current phases, and public exports.
-* **`SPEC.md` (Domain):** Co-located functional requirements and acceptance invariants mapped 1:1 to `contract/`.
 * **`AGENT.md` (Domain):** Hard-capped ($\le 600$ tokens) operational constraints, domain invariants, and local verification commands. MUST NOT duplicate code signatures.
 * **`manifest.yaml` (Domain):** Machine-readable state declaration:
   ```yaml
   id: payment
   language: typescript
   phase: P4
   owns: [payment-lifecycle, ledger-entries]
+  owns_tables: [payments, ledger_entries]
   depends_on: [domain.identity.contract, domain.billing.contract]
+  quarantined_fakes: {}
+  phase_anchors:
+    P1: 9a4f1c2
   exports: [contract/payment.service.ts, contract/payment.events.ts]
   ```
 
 ### 3.4 Topology Constraints
 * **Maximum Nesting Depth:** Paths inside a domain MUST NOT exceed **3 levels** from domain root (`domains/<domain>/<layer>/<file>`).
 * **Naming Determinism:** Filenames MUST encode responsibility (`calculate-fee.ts`, `payment.errors.ts`), enabling direct `rg` prediction.
-* **No Single-File Overload:** Domain smallness does NOT mandate 5 directories; a minimal domain MAY place `contract`, `core`, and `tests` as direct files (`payment.contract.ts`, `payment.core.ts`) provided layer boundaries remain explicit.
+* **Flat-Domain Classification:** A minimal domain MAY omit layer subdirectories and place direct files at domain root using explicit layer suffixes (`*.contract.*`, `*.core.*`, `*.flow.*`, `*.adapter.*`, `*.test.*`), subject to identical layer-boundary and depth rules.
 
 ---
 
@@ -160,46 +164,56 @@
 ---
 
 ## 5. Temporal Taxonomy: Phase Lifecycle (`P0–P7`)
 
-Development progresses through an explicit per-domain state machine. Agents MUST verify `manifest.yaml` `phase` before modifying any artifact.
+Development progresses through a plugin-governed per-domain state machine (default profile: `P0–P7`). Agents MUST verify `manifest.yaml` `phase` before modifying any artifact; `P4–P7` promotions require CI or human approval policy rather than autonomous agent self-certification.
 
 ### 5.1 The Phase State Machine
 
 | Phase | Name | Primary Deliverable | Exit Criterion |
 |---|---|---|---|
-| **P0** | Discovery | `SPEC.md`, domain boundaries, `manifest.yaml` draft. | Boundaries & `depends_on` DAG declared. |
+| **P0** | Discovery | Domain boundaries, `AGENT.md`, `manifest.yaml` draft. | Acyclic `depends_on`, `owns` declared, zero code files. |
 | **P1** | Executable Contract | `contract/*` (ADTs, schemas, error types, ports). | 100% typed signatures; zero bodies/defaults/ORM tags; compiles clean. |
-| **P2** | Compilable Scaffold | `flow/*` & `adapters/*` typed stubs + `InMemory` fakes. | Full build green; zero implementation logic. |
-| **P3** | Flow Orchestration | `flow/*` sequencing & port wiring. | Flow unit tests green using port mocks/fakes. |
-| **P4** | Pure Core | `core/*` deterministic business rules & invariants. | Core unit & property-based tests 100% green. |
-| **P5** | Infrastructure Adapters | `adapters/*` concrete DB, HTTP, and queue bindings. | Adapter contract & integration tests green. |
-| **P6** | Integration & E2E | Cross-domain wiring in `apps/*` & end-to-end suites. | Full contract compatibility & E2E suites green. |
-| **P7** | Hardening | Profiling, observability hooks, dead-code purge. | Token budget, latency & zero-unused-export checks pass. |
+| **P2** | Compilable Scaffold & Fakes | `core/*` & `flow/*` sentinel stubs + `adapters/fakes/*` in-memory doubles. | Full workspace build green; zero logic in `core`/`flow`; 100% fake port coverage. |
+| **P3** | Pure Core | `core/*` deterministic business rules & invariants. | Zero stubs in `core/`; strict purity pass; offline unit & property tests green. |
+| **P4** | Flow Orchestration | `flow/*` sequencing, port injection & abstract Port Contract Suite (`*.port.*`). | Zero stubs in `flow/`; `flow/` + Port Contract tests green on `adapters/fakes/*`. |
+| **P5** | Infrastructure Adapters | `adapters/*` concrete DB, HTTP, and queue bindings. | Concrete adapters pass identical `*.port.*` suite + integration tests; zero quarantined deps. |
+| **P6** | Integration & E2E | Composition wiring in `apps/*` (via `flow/` only) & E2E suites. | Zero zombie files via BFS reachability; full E2E & Saga/Outbox suites green. |
+| **P7** | Hardening | Observability in `adapters/`/`apps/`, perf tuning, dead-code purge. | Zero dead `contract/` exports, zero unused `depends_on`, strict token caps & pragmas. |
 
 ### 5.2 Phase Permission Matrix
 
-| Artifact Category | `P1` Contract | `P2` Scaffold | `P3–P4` Flow/Core | `P5+` Adapters/Prod |
-|---|---|---|---|---|
-| **Types / Interfaces / Ports** | **Create** | Minor fix | **Locked** (bump req.) | **Locked** (bump req.) |
-| **Function Stubs (`todo!()`)** | Forbidden | **Create** | Replace | Forbidden |
-| **Flow / Core Logic** | **Forbidden** | **Forbidden** | **Implement** | Refactor only |
-| **DB / External I/O Adapters** | Port only | In-memory fake | In-memory fake | **Implement** |
-| **Tests** | Type/Schema tests | Smoke compile | Pure unit tests | Integration & E2E |
+| Artifact Category | `P1` Contract | `P2` Scaffold | `P3` Core | `P4` Flow | `P5` Adapters | `P6–P7` Wiring/Prod |
+|---|---|---|---|---|---|---|
+| **`contract/` Types & Ports** | **Create** | Additive only | **Locked** | **Locked** | **Locked** | **Immutable** |
+| **`core/` & `flow/` Stubs** | Forbidden | **Create** (sentinel) | Replace `core/` | Replace `flow/` | Forbidden | Forbidden |
+| **`core/` Pure Logic** | Forbidden | Forbidden (stubs) | **Implement** | Bugfix only | **Locked** | **Locked** |
+| **`flow/` Orchestration** | Forbidden | Forbidden (stubs) | Stubs only | **Implement** | **Locked** | **Locked** |
+| **`adapters/fakes/*`** | Forbidden | **Implement** (mem) | Read-only | Port suite target | Keep/sync | Keep/sync |
+| **`adapters/*` (Real I/O)** | Forbidden | Forbidden | Forbidden | Forbidden | **Implement** | Observability/perf |
+| **`apps/*` Mount** | Forbidden | Forbidden | Forbidden | Flagged / Fake | Flagged / Staging | **Production** |
+| **Tests** | Type/Schema | Smoke compile | Offline Unit/Prop | Flow + `*.port.*` (fake) | `*.port.*` (real) + Integ | E2E + Perf/Strict |
 
 ### 5.3 Ratchet Promotion Gates
 Phase transitions in `manifest.yaml` operate as a **one-way ratchet** enforced automatically before merge:
-* `P1 → P2`: AST confirms zero function bodies in `contract/`, zero `any`/`unknown` leaks, zero DAG cycles.
-* `P2 → P3`: Compiler confirms all `contract/` ports have compilable stubs; zero syntax errors.
-* `P3/P4 → P5`: Zero `TBD`/`todo!()` markers remaining in `flow/` and `core/`; pure unit test suite passes offline.
-* `P5 → P6`: All concrete adapters pass the exact same **Port Contract Test Suite** previously passed by `InMemory` fakes.
+* `P0 → P1`: Valid `manifest.yaml`, acyclic `depends_on`, `AGENT.md` under budget, zero code files.
+* `P1 → P2`: Zero function bodies/defaults/ORM tags in `contract/`, zero `any`/`unknown` leaks, `contract/` compiles clean.
+* `P2 → P3`: Workspace compiles clean; `core/` and `flow/` contain only sentinel stubs; every `contract/` port has an in-memory fake in `adapters/fakes/`.
+* `P3 → P4`: Zero stubs in `core/`, strict AST purity pass, offline unit/property tests 100% green.
+* `P4 → P5`: Zero stubs in `flow/`, dependency inversion verified (`flow/` does not import `adapters/`), `*.flow.*` and `*.port.*` pass on fakes *(CI/human policy gated)*.
+* `P5 → P6`: Real `adapters/*` pass the exact `*.port.*` Port Contract Suite from `P4`, zero `quarantined_fakes` on critical path, `owns_tables` isolation clean *(CI/human policy gated)*.
+* `P6 → P7`: `apps/*` mounts via `flow/` only (no direct `core/` imports), BFS reachability detects zero zombie files, E2E suites green *(CI/human policy gated)*.
 
 ### 5.4 Progressive Green CI
 LASAGNA guarantees a **continuously green `main` branch** across incomplete features by scoping CI verification to each domain's declared `phase`:
-1. CI MUST NOT execute `P5` integration suites on a domain marked `P1` or `P2`.
+1. CI MUST NOT execute `P5` integration suites on a domain below `P5`.
 2. At `P2`, all stubs MUST return valid typed sentinel errors (`Err(NotImplemented)`) or bind to `InMemory` fake adapters so global typechecks and builds remain **100% green** from day one.
 
 ### 5.5 Mixed-Phase Quarantine
 In multi-agent monorepos, mature domains (`P5+`) frequently coexist with nascent domains (`P1–P2`):
-* A domain at `P5+` **MUST NOT** take a runtime execution dependency on any domain below `P4`. If an integration point is required early, it MUST bind against an `InMemory` fake or stub adapter satisfying the `P1` contract.
+* A domain at `P5+` **MUST NOT** take a runtime execution dependency on any domain below `P4`. Early integration MUST be declared in `manifest.yaml` `quarantined_fakes` binding an `InMemory` fake satisfying the upstream `P1` contract.
 * `apps/*` production entry points **MUST ONLY** mount domains at `P5+` (or isolate lower-phase domains behind build-time feature flags).
 
-### 5.6 Spec-Drift & Contract Evolution
-* **1:1 Spec Traceability:** Every public operation declared in `SPEC.md` and `contract/` MUST map to a corresponding `flow/` handler and `tests/` suite. Undocumented public functions added to `flow/` or `core/` MUST fail verification as **Spec Drift**.
-* **Breaking Change Protocol:** Modifying a locked `contract/` file at `P3+` MUST trigger an automated breaking-change gate—requiring either backward-compatible additive versioning (`v2`) or explicit phase downgrade of affected downstream consumers for re-verification.
+### 5.6 Contract Drift & Controlled Evolution
+* **1:1 Contract Coverage:** Every public port/operation declared in `contract/` MUST map to a concrete `flow/` handler at `P4+` and `adapters/` binding at `P5+`. Unbacked or unreferenced contract symbols fail verification as **Contract Drift**.
+* **Breaking Change Protocol:** Modifying a locked `contract/` file at `P2+` triggers semantic `contract-diff` (including transitive imported types). Additive changes require explicit opt-in; breaking changes MUST either introduce side-by-side `contract/v2/` or execute a cascading demotion (`demote --soft --cascade`) that rolls downstream `P5+` consumers back to `P4` or activates their `quarantined_fakes`.
+* **Branch-Safe Rollback:** Phase transitions record commit SHAs in `manifest.yaml` `phase_anchors` so `demote --restore` operates deterministically per branch and worktree without global mutable tags.
 
 ---
 
@@ -220,7 +234,7 @@
 |---|---|---|---|
 | **Tier 1: Global** | System topology | `REPO_MAP.md`, root `AGENTS.md` | All `domains/*` implementations |
-| **Tier 2: Domain** | Bounded context | `domains/<target>/manifest.yaml`, `AGENT.md`, `SPEC.md`, `contract/*`, plus `contract/*` of `depends_on` | `core/`, `adapters/`, `flow/` of *other* domains |
+| **Tier 2: Domain** | Bounded context | `domains/<target>/manifest.yaml`, `AGENT.md`, `contract/*`, plus `contract/*` of `depends_on` | `core/`, `adapters/`, `flow/` of *other* domains |
 | **Tier 3: Execution** | Active task slice | Target layer file(s) (`core/` or `flow/`) + corresponding `tests/` | Unrelated files within the same domain |
 
 Agents **MUST NOT** perform unconstrained recursive searches (`rg` across root without path scoping) once a target domain is identified in `REPO_MAP.md`.
@@ -231,7 +245,7 @@
 * **BPE Token Budgeting:** Complexity limits MUST be measured in tokenizer units (BPE/`tiktoken`), not naive line counts, to normalize verbosity across languages.
 * **Default Caps:** Individual source files SHOULD NOT exceed `1,500` tokens; `AGENT.md` MUST NOT exceed `600` tokens; a full Tier 2 + Tier 3 task slice SHOULD remain below `12,000` tokens. Exceeding task budget triggers a mandatory domain split signal.
-* **Dependency Stripping:** When resolving `depends_on`, context packers MUST strip implementation bodies and inject **only `contract/` signatures** of upstream domains.
+* **Tiered Dependency Stripping:** When resolving `depends_on`, context packers strip implementation bodies and inject **only `contract/` signatures** (Tier A), degrading deterministically to comment-stripped signatures (Tier B) and referenced-symbol-only slices (Tier C) before failing with budget overflow.
 
 ### 6.3 Shell-Native Design
 Because agentic harnesses interact primarily through UNIX primitives (`find`, `rg`, `cat`, `sed`, `git diff`), the codebase MUST be **LSP-optional**:
@@ -250,7 +264,7 @@
 ### 6.5 Zero-Trust Containment
 Polite Markdown instructions do not stop an agent from creating rogue debug scripts during error loops. Containment MUST be mechanical:
 
 * **Pre-Write Path Interception:** Agent tool harnesses (`PreToolUse` / MCP filesystem wrappers) MUST validate every write path against active domain locks and whitelisted layer paths *before* touching disk. Writes outside authorized `domains/<target>/<valid_layer>/` MUST return immediate permission failure.
-* **Ephemeral Worktree Isolation:** Concurrent tasks SHOULD execute in isolated `git worktree` sandboxes. Post-task validation MUST auto-revert any file modified outside the assigned `--scope`.
+* **Ephemeral Worktree Isolation & Session-Baselined Sweep:** Concurrent tasks SHOULD execute in isolated `git worktree` sandboxes. Where sharing a tree, pre-task dirty-file baselines prevent post-task `--scope` sweeps from reverting unrelated parallel edits.
 * **Zombie & Orphan Pruning:** Static graph analysis from entry points (`apps/`, `contract/`, `tests/`) MUST flag any file in `flow/`, `core/`, or `adapters/` with **zero inbound references** as a residual zombie (e.g., forgotten legacy files after refactoring) and block completion.
 * **Residual Debris Sweeping:** Filenames matching transient patterns (`*temp*`, `*debug*`, `*_v2*`, `*_old*`, `*_copy*`, `*.bak`, `scratch*`) and untracked artifacts in `git status --porcelain` MUST be rejected or auto-purged prior to commit.
 
@@ -330,7 +344,7 @@
 | **3** | **Syntactic (AST)** | Tree-sitter queries | `< 60 ms` | DAG cycle detection, cross-domain `contract/`-only imports, framework ban in `core/`, `P1` body lock. |
 | **4** | **Semantic & Purity** | Native Compiler Delegate | `1–5 s` | Wrap `tsc`/`cargo`/`go vet`/`mypy` (affected-only) + block impure I/O calls (`fetch`, `fs`, `Date.now`) in `core/`. |
 | **5** | **Behavioral** | Graph & Test Harness | `2–15 s` | 1:1 `contract/`-to-test mapping, phase-scoped test suites, dead-export & zombie-file pruning. |
 | **6** | **Diff & Scope** | Git & Hook Guard | `< 10 ms` | `PreToolUse` write interception, `--scope` diff lock, `git status` residual debris sweep. |
 
 ### 8.4 Bridge to Implementation (`lasagna-cli.architecture.md`)
 To translate this whitepaper into tooling without recreating config bloat or slow plugin ecosystems, `lasagna-cli` MUST adhere to three implementation contracts:
-1. **Batteries-Included Core, Plugin-First Edges:** Structural, DAG, token budgeting, and git-scope engines MUST be compiled natively into the core binary. Extensibility (new languages, custom company policies, lifecycle gates, context formatters) MUST sit at plugin hooks using **WASM** (fast AST/rule path) or **Batch JSON over stdio** (external compilers/gates).
+1. **Lifecycle-Agnostic Microkernel, Plugin-First Governance:** Structural topology, AST extraction, DAG solving, BPE budgeting, and write containment execute natively in the core binary. Languages, lifecycle state machines (`LifecyclePlugin` with built-in `P0–P7` plugin), custom rules, context formatters, and harness syncers bind exclusively through the plugin ABI using **WASM** (fast path) or **Batch JSON-RPC over stdio** (heavy path), compiled into cached schemas for sub-10ms hot-path enforcement.
 2. **3-Tier Config Cascade:** Zero-config opinionated defaults out of the box → Global/Profile overrides (`lasagna.yaml`) → Domain overrides (`manifest.yaml`) → Mandatory `reason:` inline pragmas.
 3. **Single Source of CI Truth:** Local agent loops (`lasagna check`) and remote CI (`lasagna ci --strict`) MUST execute the exact same verification binary.
 
@@ -351,7 +365,7 @@
 | **First-Shot CI Pass Rate** | Percentage of agent task completions passing `lasagna ci` without retry loops. | Higher pass rate via `P1` type locks & tight feedback. |
 | **Cross-Domain Blast Radius** | Percentage of PRs modifying files in $> 1$ domain directory. | Near-zero for feature implementation tasks. |
 | **Parallel Conflict Rate** | Merge conflicts per 100 concurrent multi-agent task executions. | Approaches zero after `P1` contract freeze. |
-| **Spec-Drift Rate** | Undocumented exports or unverified spec clauses detected post-task. | Zero (mechanically blocked at merge). |
+| **Contract-Drift Rate** | Breaking contract mutations, unbacked ports, or dead exports detected post-task. | Zero (mechanically blocked at merge). |
```

Ready to send **Part 2/3** (`lasagna-cli.architecture.md` §0–§6) on your go—or immediately if you want consecutive parts without waiting. Let me know.

### Part 2/3 — `lasagna-cli.architecture.md` (§0–§6)

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -28,6 +28,7 @@
 |---|---|---|
 | **Path Traversal & Symlinks** | Agent passes `domains/payment/../../billing/core/x.ts` or writes through a symlink pointing outside domain scope. | Resolve canonical parent paths via `std::fs::canonicalize` against repo root *before* whitelist matching (`§8.1`). |
 | **Control-Plane Tampering** | Agent edits `lasagna.yaml`, flips `phase: P4` in `manifest.yaml`, or disables `.git/hooks` to silence failing checks. | `guard-write` hard-locks `lasagna.yaml`, `.lasagna/`, `.git/`, and `manifest.yaml` `phase:` fields unless invoked via explicit `promote`/`demote` subcommands. |
+| **Self-Certification Bypass** | Agent invokes `lasagna promote` or MCP `lasagna_promote` after writing trivial stub/dummy passes to unlock production mounts. | `approval_policy` blocks `ci_or_human_only` transitions locally (`PermissionDenied`); `guard-write` enforces cached `LifecycleSchema` write locks (`§8.1`). |
 | **Locked Contract Bypass** | Agent modifies `domains/B/contract/*` while assigned to `payment`, or alters frozen `contract/` at `P3+`. | `--scope` diff lock + `contract-diff` AST comparator rejects unauthorized `contract/` edits without `--allow-contract-change`. |
 | **Shell Redirection Escape** | Agent bypasses `PreToolUse` `Write` hooks using raw `bash` (`cat <<EOF > rogue.ts`). | Post-task `lasagna check --scope <domain>` + `sweep` inspects `git status --porcelain` against `.lasagna/session.json` baseline and reverts only session-dirty out-of-scope mutations (`[WP §6.5]`). |
 | **Hostile / Buggy Plugin** | Third-party `rule-*` plugin reads `.env` secrets, mutates files, or enters an infinite loop. | Default-deny capability sandbox + WASM fuel limits / subprocess `SIGKILL` timeouts (`§7.4–7.5`). |
@@ -71,10 +72,10 @@
 ├── domains/
 │   ├── topology/                # Whitelist FS, naming rules, depth <=3, 3-tier config cascade
-│   ├── ast-analyzer/            # Tree-sitter CST extraction, purity bans, P1 body check, contract-diff
+│   ├── ast-analyzer/            # Native tree-sitter + .scm query engine, raw AST metrics, transitive contract-diff
 │   ├── dag-solver/              # Tarjan SCC cycle detection, cross-domain check, BFS zombie pruning
-│   ├── lifecycle/               # P0–P7 matrix, promote/demote snapshots, mixed-phase quarantine, spec-drift
+│   ├── lifecycle-host/          # LifecyclePlugin orchestrator, compiled LifecycleSchema cache, atomic promote/demote
 │   ├── token-engine/            # BPE counter, ctx AST signature stripper, bloat profiler
 │   ├── containment/             # guard-write canonicalizer, --scope reversion, sweep, fenced harness sync
-│   ├── plugin-host/             # 6-state plugin lifecycle, capability sandbox, WASM & JSON-RPC host
+│   ├── plugin-host/             # 6-state plugin lifecycle, capability sandbox, WASM/JSON-RPC & builtin plugins
 │   └── scaffolder/              # init presets, add domain, REPO_MAP.md generator
 │
 ├── packages/
@@ -98,25 +99,24 @@
 ### 2.3 Intra-Domain Layer Mapping
 Every crate under `domains/<name>/` uses the identical `[WP §3.2]` layout mapped directly via `lib.rs`:
 
 ```text
-domains/lifecycle/
+domains/lifecycle-host/
 ├── Cargo.toml          # Depends ONLY on `packages/ir` (+ pure crates like `serde`)
-├── manifest.yaml       # id: lifecycle | phase: P5 | owns: [phase-state-machine]
+├── manifest.yaml       # id: lifecycle-host | phase: P5 | owns: [lifecycle-orchestration]
 ├── AGENT.md            # <= 600 tokens operational spec
-├── SPEC.md             # P0–P7 invariants & snapshot requirements
 ├── lib.rs              # Exports `pub mod contract; pub mod flow;` (core/adapters stay private!)
 ├── contract/
-│   ├── phase.types.rs  # Phase enum (P0..P7), PromotionPlan, DemotionMode, DiffReport
-│   └── phase.ports.rs  # Traits: SnapshotStorePort, SpecReaderPort
+│   ├── host.types.rs   # TransitionRequest, CascadeEffect, AnchorCommit, DiffReport
+│   └── host.ports.rs   # Traits: LifecyclePluginPort, SchemaCachePort, AnchorStorePort
 ├── flow/
-│   ├── promote.rs      # Sequences pre-flight check -> snapshot -> manifest mutation
-│   └── demote.rs       # Sequences soft unlock vs restore rollback
+│   ├── promote.rs      # Sequences plugin plan_promote -> gate checks -> anchor -> manifest write
+│   └── demote.rs       # Sequences plugin plan_demote -> cascade/quarantine -> restore
 ├── core/
-│   ├── matrix.rs       # Pure P0–P7 Permission Matrix & mixed-phase quarantine logic
-│   ├── spec_drift.rs   # Pure 1:1 traceability matcher (SPEC <-> contract <-> tests)
-│   └── contract_cmp.rs # Pure semantic AST breaking-change evaluator
+│   ├── evaluator.rs    # Pure evaluator matching WorkspaceSnapshot against LifecycleSchema rules
+│   ├── quarantine.rs   # Pure QuarantineSpec validator against DomainGraph & manifests
+│   └── contract_cmp.rs # Pure semantic & transitive AST breaking-change evaluator
 ├── adapters/
-│   └── git_snapshot.rs # Implements SnapshotStorePort via `git tag` & `manifest.yaml` I/O
+│   ├── schema_cache.rs # Implements SchemaCachePort via `.lasagna/cache/lifecycle/`
+│   └── git_anchor.rs   # Implements AnchorStorePort via commit SHAs & `manifest.yaml` atomic write
 └── tests/
-    ├── matrix.test.rs  # Pure unit tests + proptest (zero disk/git I/O)
+    ├── eval.test.rs    # Pure unit tests + proptest against synthetic LifecycleSchemas
     └── promote.test.rs # Integration tests against ephemeral temp git repos
 ```
@@ -134,15 +134,19 @@
 pub struct WorkspaceSnapshot {
     pub repo_root: PathBuf,
     pub config: ResolvedGlobalConfig,
+    pub lifecycle_schema: LifecycleSchema,
+    pub resolver_configs_hash: [u8; 32], // Hash of tsconfig.json, Cargo.toml, go.mod, pyproject.toml
     pub domains: BTreeMap<DomainId, DomainState>,
     pub apps: Vec<AppUnit>,
     pub packages: Vec<PackageUnit>,
     pub unmapped_files: Vec<PathBuf>, // Immediate Layer 1 failure if non-empty
 }
 
 pub struct DomainState {
     pub id: DomainId,
-    pub manifest: DomainManifest,     // Parsed manifest.yaml (phase, owns, depends_on, overrides)
+    pub manifest: DomainManifest,     // phase: PhaseId, owns, owns_tables, depends_on, quarantined_fakes, phase_anchors
     pub layers: BTreeMap<LayerKind, Vec<PathBuf>>, // Contract, Flow, Core, Adapters, Tests
-    pub control_files: ControlFiles,  // AGENT.md, SPEC.md paths + byte sizes
+    pub control_files: ControlFiles,  // AGENT.md path + byte size
 }
 ```
 
@@ -152,20 +156,24 @@
 pub struct ParsedModule {
     pub path: PathBuf,
     pub domain: Option<DomainId>,
     pub layer: Option<LayerKind>,
+    pub is_fake_adapter: bool,        // True for adapters/fakes/* or *.fakes.*
     pub blake3_hash: [u8; 32],
     pub bpe_tokens: u32,
     pub exports: Vec<ExportedSymbol>,
-    pub imports: Vec<ImportEdge>,
+    pub raw_imports: Vec<RawImport>,  // Unresolved specifiers; resolved post-cache via ImportResolver
     pub has_impl_bodies: bool,        // True if executable branching/bodies exist (forbidden in P1)
     pub has_stubs_only: bool,         // True if all bodies match sentinel stubs with branching == 1
+    pub has_untyped_escape: bool,     // True if any/unknown/dyn Any/interface{} in public sigs
+    pub infra_annotations: Vec<String>, // ORM/SQL/HTTP framework tags (@Entity, #[sqlx], etc.)
+    pub sql_tables: Vec<String>,      // Extracted table/collection literals for schema isolation
+    pub max_cyclomatic: u16,
     pub purity_violations: Vec<PurityHit>,
     pub pragmas: Vec<InlinePragma>,   // e.g., `// lasagna-ignore: purity (reason: ...)`
 }
 
 pub struct ExportedSymbol {
     pub name: String,
     pub kind: SymbolKind,             // Type | Interface | Function | Event | ErrorUnion
     pub signature_span: ByteSpan,     // Retained by `ctx` dependency stripper
     pub body_span: Option<ByteSpan>,  // Stripped by `ctx`; inspected by `contract-diff`
-    pub normalized_sig_hash: u64,     // Structural hash ignoring whitespace/comments
+    pub normalized_sig_hash: u64,     // Local structural AST hash
+    pub transitive_type_hash: u64,    // Closure hash including referenced upstream contract types
 }
 ```
 
@@ -194,7 +202,7 @@
 
 pub struct CheckStateFooter {
     pub scope: String,                // "all" or active domain
-    pub phase_summary: Vec<(DomainId, Phase)>,
+    pub phase_summary: Vec<(DomainId, PhaseId)>,
     pub passed_layers: u8,            // e.g., 4 of 6
     pub next_gate_blockers: u32,      // Count of blockers to next P(n+1)
     pub dirty_files_count: u32,
@@ -216,17 +224,16 @@
 | Command | Primary Flags | Orchestrated Domains | Action |
 |---|---|---|---|
 | `lasagna init` | `--preset <name>`, `--lang <id>` | `scaffolder` | Generates root topology, `lasagna.yaml`, `AGENTS.md`, starter blueprints. |
-| `lasagna add domain <id>` | `--phase <P0..P7>`, `--lang <id>` | `scaffolder`, `topology` | Scaffolds compliant domain tree, `manifest.yaml`, `AGENT.md` (`[WP §3.2]`). |
+| `lasagna add domain <id>` | `--phase <PhaseId>`, `--lang <id>` | `scaffolder`, `topology`, `lifecycle-host` | Scaffolds compliant domain tree, `manifest.yaml` (initial plugin phase), `AGENT.md` (`[WP §3.2]`). |
 | `lasagna map` | `--write` | `scaffolder`, `dag-solver` | Regenerates `REPO_MAP.md` directly from AST + manifest truth (`[WP §9.3]`). |
 | `lasagna sync` | `--dry-run` | `containment`, `sync-*` | Detects existing harness files (`CLAUDE.md`, `.cursor/rules/`, etc.) and updates fenced blocks (`§8.2`). |
 | `lasagna check` | `--scope <dom>`, `--format <tty\|agent-json\|sarif>` | All verification domains | Executes 6-layer fail-fast pipeline + emits `<250`-token State Footer (`§6.1`). |
-| `lasagna ci` | `--strict`, `--base <ref>` | `lifecycle`, `ast-analyzer` | Runs phase-scoped CI matrix, mixed-phase quarantine, and `contract-diff` (`§9.1`). |
-| `lasagna promote <dom> <P>` | `--dry-run` | `lifecycle`, `containment` | Verifies target gate criteria, tags immutable Git snapshot, bumps `manifest.yaml` (`§9.2`). |
-| `lasagna demote <dom> <P>` | `--soft` \| `--restore` | `lifecycle`, `containment` | Unlocks `contract/` at target phase (`--soft`) or rolls back domain tree to snapshot (`--restore`). |
-| `lasagna contract-diff` | `--base <git-ref>` | `ast-analyzer`, `lifecycle` | AST semantic diff on `contract/` detecting breaking API/type changes (`§5.4`). |
-| `lasagna spec verify` | `--domain <dom>` | `lifecycle`, `ast-analyzer` | Verifies 1:1 `SPEC.md` $\leftrightarrow$ `contract/` $\leftrightarrow$ `flow/` $\leftrightarrow$ `tests/` (`[WP §5.6]`). |
-| `lasagna ctx <dom>` | `--layer <L>`, `--fmt <md\|xml\|json>` | `token-engine`, `ctx-*` | Packs Tier 2+3 context with stripped `depends_on` bodies (`[WP §6.1–6.2]`). |
+| `lasagna ci` | `--strict`, `--base <ref>` | `lifecycle-host`, `ast-analyzer` | Executes plugin-defined `CiPhasePlan`, mixed-phase quarantine, and `contract-diff` (`§9.1`). |
+| `lasagna promote <dom> <phase>` | `--dry-run`, `--walk`, `--approve` | `lifecycle-host`, `containment` | Validates plugin `plan_promote`, enforces `approval_policy`, records `phase_anchors` SHA, bumps `manifest.yaml` (`§9.2`). |
+| `lasagna demote <dom> <phase>` | `--soft [--cascade]` \| `--restore` | `lifecycle-host`, `containment` | Unlocks target phase + cascades downstream `P5+` quarantine (`--soft`), or resets domain tree to `phase_anchors` SHA (`--restore`). |
+| `lasagna contract-diff` | `--base <git-ref>` | `ast-analyzer`, `lifecycle-host` | Semantic + transitive AST diff on `contract/` detecting breaking API/type changes (`§5.4`). |
+| `lasagna ctx <dom>` | `--layer <L>`, `--tier <auto\|full\|sigs\|used>` | `token-engine`, `ctx-*` | Packs Tier 2+3 context with tiered `depends_on` body/doc/symbol stripping (`[WP §6.1–6.2]`). |
 | `lasagna bloat` | `--top <N>` | `token-engine` | Ranks domains/files by BPE token cost against `lasagna.yaml` caps. |
 | `lasagna guard-write` | `--path <p>`, `--scope <dom>` | `containment` | `<10ms` pre-write hook validator using cached `LifecycleSchema` (`§8.1`). |
-| `lasagna sweep` | `--force`, `--scope <dom>` | `containment` | Purges untracked residual debris and reverts out-of-scope edits (`[WP §6.5]`). |
+| `lasagna sweep` | `--force`, `--scope <dom>`, `--session` | `containment` | Purges untracked residual debris and reverts session-dirty out-of-scope edits (`[WP §6.5]`). |
 | `lasagna plugin` | `add \| list \| update \| remove \| doctor` | `plugin-host` | Manages plugin lockfile (`lasagna.lock`), ABI health, and cache (`§7.3`). |
 | `lasagna mcp` | `--stdio` \| `--sse <addr>` | `apps/mcp-server` | Launches native MCP server harness. |
@@ -244,7 +251,7 @@
 * `lasagna_ctx(domain, layer?)` → Returns stripped BPE-counted context payload.
 * `lasagna_check(scope?)` → Returns structured `agent-json` diagnostics + State Footer.
 * `lasagna_guarded_write(path, content, scope)` → Executes `guard-write` validation *in-process* before writing bytes; returns `PermissionDenied` on violation without touching disk.
-* `lasagna_promote(domain, target_phase)` → Executes atomic gate check + phase promotion.
+* `lasagna_promote(domain, target_phase)` → Executes atomic gate check + phase promotion; returns `PermissionDenied` if `PhaseSpec.approval` requires CI or human approval (`§9.2`).
 
 ---
 
@@ -253,8 +260,8 @@
 All functions inside `domains/*/core/` accept immutable `packages/ir` structs and return `Result<T, E>` or `Vec<Diagnostic>` with **zero filesystem or subprocess side effects** (`[WP §4.2]`).
 
 ### 5.1 Topology & Whitelist Engine (`domains/topology/core`)
-* **Path Classifier:** Splits repo-relative paths against `[WP §3.1–3.2]` whitelist patterns. Computes domain-relative depth; any path with `depth > 3` (`[WP §3.4]`) or unrecognized layer directory emits `TOPOLOGY_ILLEGAL_PATH`.
+* **Path & Flat-Domain Classifier:** Matches repo-relative paths against `[WP §3.1–3.2]` layer directories (`contract/`, `core/`, `flow/`, `adapters/`, `adapters/fakes/`, `tests/`) OR root-level layer suffixes (`*.contract.*`, `*.core.*`, `*.flow.*`, `*.adapter.*`, `*.fakes.*`, `*.port.*`, `*.test.*`). Computes domain-relative depth (`<= 3`); unrecognized paths emit `TOPOLOGY_ILLEGAL_PATH`.
 * **Banned Stem Matcher:** Rejects file stems matching `utils`, `helpers`, `common`, `misc`, `shared`, `temp`, `scratch`, `debug`, or regex `.*(_v\d+|_old|_copy|\.bak)$` (`[WP §2.2]`, `[WP §6.5]`).
 * **Empty-Layer Rejector:** Any declared layer directory containing `0` valid source files emits `TOPOLOGY_EMPTY_LAYER`.
 
@@ -264,29 +271,34 @@
 * **Mandatory Pragma Reason:** Inline suppressions (`// lasagna-ignore: <rule_id> (reason: <text>)`) missing a non-empty `reason:` string are rejected as `INVALID_PRAGMA` and do not suppress diagnostics.
 
 ### 5.3 DAG & Zombie Guillotine (`domains/dag-solver/core`)
-* **Cycle Detection:** Runs `petgraph::algo::tarjan_scc` on both `DomainGraph` and intra-domain layer graphs. Any strongly connected component with `len() > 1` or self-loop triggers `DAG_CYCLE_DETECTED`.
-* **Boundary Violation Check:** For every `ImportEdge` `(src → dst)`:
+* **Two-Phase Import Resolution:** `ast-analyzer` emits `RawImport` specifiers; `LanguagePlugin::resolve_imports` maps path aliases (`tsconfig.json`, `Cargo.toml`, `go.mod`, Python packages) to canonical repo `ImportEdge`s before graph construction.
+* **Cycle Detection:** Runs `petgraph::algo::tarjan_scc` on both `DomainGraph` and intra-domain layer graphs. Any strongly connected component with `len() > 1` or self-loop triggers `DAG_CYCLE_DETECTED`.
+* **Boundary & Layer Violation Check:** For every `ImportEdge` `(src → dst)`:
   * If `src.domain != dst.domain`: fails unless `dst.layer == LayerKind::Contract` AND `dst.domain ∈ src.manifest.depends_on` (`[WP §4.1]`).
   * If `src.layer == LayerKind::Core` and `dst` resolves to an external/framework package banned in `Profile.purity_banned_in_core`: emits `CORE_FRAMEWORK_LEAK`.
+  * Evaluates `AstRuleKind::NoCrossLayerImport` rules from the domain's active `PhaseSpec` (e.g., blocking `flow -> adapters` or `apps -> core`).
+* **Schema Table Isolation:** Compares `ParsedModule.sql_tables` in `adapters/` against `manifest.owns_tables`; cross-domain table queries emit `CROSS_DOMAIN_TABLE_ACCESS`.
-* **Zombie / Orphan Pruning:** Builds `ModuleReachability` graph and executes BFS from all nodes inside `apps/*`, `domains/*/contract/*`, and `domains/*/tests/*`. Any file in `flow/`, `core/`, or `adapters/` with `visit_count == 0` emits `RESIDUAL_ZOMBIE_FILE` (`[WP §6.5]`).
+* **Zombie / Orphan Pruning:** When active `PhaseSpec` enables `RequireReachabilityBfs`, builds `ModuleReachability` and runs BFS from `apps/*`, `domains/*/contract/*`, `domains/*/tests/*`, and declared `manifest.entry_points`. Any file in `flow/`, `core/`, or `adapters/` with `visit_count == 0` emits `RESIDUAL_ZOMBIE_FILE` (`[WP §6.5]`).
 
-### 5.4 Lifecycle, `contract-diff` & Spec-Drift Engine (`domains/lifecycle/core`)
-* **Phase Permission Matrix:** Evaluates `(domain.manifest.phase, module.layer, module.has_impl_bodies, module.has_stubs_only)` against `[WP §5.2]`. Example: `phase == P1 && module.layer == Contract && module.has_impl_bodies` → `PHASE_P1_PREMATURE_LOGIC`.
-* **Mixed-Phase Quarantine:** For every edge `A → B` where `A.phase >= P5`, asserts `B.phase >= P4` (`[WP §5.5]`). Violation emits `MIXED_PHASE_CONTAGION`.
-* **Semantic `contract-diff`:** Given `base_exports` and `head_exports` from `contract/`:
+### 5.4 Lifecycle Schema Evaluator & Transitive `contract-diff` (`domains/lifecycle-host/core`)
+* **Schema-Driven Phase Evaluation:** Looks up `domain.manifest.phase` in cached `LifecycleSchema` (`§7.2`) and evaluates every `ScopedAstRule` (`NoFunctionBodies`, `StubOnlyWithSentinel`, `ZeroStubs`, `PureOnly`, `ZeroDeadExports`, etc.) + `lexical_bans` against `ParsedModule`s—zero hardcoded phase names in the evaluator.
+* **Mixed-Phase Quarantine:** Evaluates `PhaseSpec.quarantine` (`min_upstream_rank`, `allow_fake_fallback`) over `DomainGraph`. If an upstream dependency falls below `min_upstream_rank` without a valid binding in `manifest.quarantined_fakes`, emits `MIXED_PHASE_CONTAGION`.
+* **Transitive `contract-diff`:** Given `base_exports` and `head_exports` from `contract/`:
   * Removed `ExportedSymbol` → **Breaking**.
-  * Changed `normalized_sig_hash` on existing export in `P3+` without `--allow-contract-change` → **Breaking** (`CONTRACT_DRIFT_DETECTED`).
-  * Newly added export → **Non-Breaking** (permitted, triggers Spec-Drift check against `SPEC.md`).
-* **Spec-Drift Traceability:** Parses declared identifiers/headings in `SPEC.md` (`[WP §5.6]`). Verifies bidirectional set equality: every spec item resolves to a `contract/` export and `tests/` case; any undocumented public `flow/` handler emits `SPEC_DRIFT_UNDOCUMENTED`.
+  * Changed `normalized_sig_hash` or `transitive_type_hash` (upstream type mutation affecting signature ABI) when active `PhaseSpec` enforces `Locked` or `AdditiveContractOnly` → **Breaking** (`CONTRACT_DRIFT_DETECTED`).
+  * Newly added export → **Non-Breaking** (permitted under `AdditiveContractOnly` with `--allow-contract-change`).
 
 ### 5.5 Context & Token Engine (`domains/token-engine/core`)
 * **Normalized Token Cap:** Computes `effective_cap = base_cap * profile.token_multiplier` (`[WP §7.1]`). Flags files exceeding `per_file` or `AGENT.md` exceeding `600` BPE tokens.
-* **AST Body Slicer (`ctx`):** For the target domain, includes `AGENT.md`, `manifest.yaml`, `SPEC.md`, target layer files, and matching tests verbatim. For every upstream `depends_on` domain, reads `contract/` files and replaces all `ExportedSymbol.body_span` byte ranges with `/* stripped */`, keeping only `signature_span` and type definitions (`[WP §6.2]`).
-* **Budget Overflow Gate:** Sums total tokens of the sliced payload; if `sum > task_context_cap` (`12,000` default), emits `TASK_CONTEXT_OVERFLOW` advising domain partitioning.
+* **Tiered AST Body Slicer (`ctx`):** Includes target domain `AGENT.md`, `manifest.yaml`, target layer files, and matching tests verbatim. Strips upstream `depends_on` `contract/` files using three deterministic fallback tiers (`--tier auto`):
+  1. **Tier A (`full`):** Retain `signature_span` + doc comments; replace `body_span` with `/* stripped */`.
+  2. **Tier B (`sigs`):** Activated if payload $> 12,000$ tokens; strips doc comments/annotations from upstream `contract/` files.
+  3. **Tier C (`used`):** Activated if still $> 12,000$ tokens; emits only `ExportedSymbol` signatures actively referenced by target domain `ImportEdge`s.
+* **Budget Overflow Gate:** If Tier C still exceeds `task_context_cap` (`12,000`), emits `TASK_CONTEXT_OVERFLOW` advising domain partitioning.
 
@@ -312,11 +324,11 @@
   [L3] AST + DAG + Phase + `rule-*`    ──▶ Error? Exit 2 or 3 + Footer
          │
          ▼ (affected-only pruned)
   [L4] Native Compilers (lang-* shell) ──▶ Error? Exit 5 + Footer
          │
          ▼
-  [L5] Spec-Drift, Zombies & Phase Tests ─▶ Error? Exit 2 or 5 + Footer
+  [L5] Port Parity, Zombies & Phase Tests ─▶ Error? Exit 2 or 5 + Footer
          │
          ▼
   [L6] Git --scope & Residual Check    ──▶ Error? Exit 6 + Footer
@@ -331,10 +343,12 @@
 
 ### 6.3 Incremental Cache Layout (`.lasagna/`)
 * **IR Store (`.lasagna/cache/modules/<blake3>.bin`):** Stores serialized `ParsedModule` (`§3.2`) via `bincode`. Cache key formula:
-  $$K = \texttt{blake3}(\text{file\_bytes} \parallel \text{resolved\_domain\_config\_hash} \parallel \text{lang\_profile\_hash} \parallel \text{plugin\_abi\_hash})$$
+  $$K = \texttt{blake3}(\text{file\_bytes} \parallel \text{resolved\_domain\_config\_hash} \parallel \text{lang\_profile\_hash} \parallel \text{resolver\_configs\_hash} \parallel \text{plugin\_abi\_hash})$$
   Zero stale reads: changing a rule in `lasagna.yaml` or updating a `lang-*` plugin invalidates only affected domain cache keys.
+* **Compiled Lifecycle Schema (`.lasagna/cache/lifecycle/<plugin_hash>.bin`):** Caches `LifecyclePlugin::describe()` output so `guard-write` and L1–L3 read phase write-locks and AST rules in `<1ms` without spawning plugins.
+* **Session Dirty Baseline (`.lasagna/session.json`):** Records pre-task dirty `git status` paths so `lasagna sweep --session` reverts only files mutated during the active agent run.
 * **Plugin Command Index (`.lasagna/plugins.idx`):** Pre-parsed registry of external `cmd-*` `CommandSpec` definitions (`§4.2`), keeping core startup under `3ms`.
```

Say **`3/3`** when ready for the final part (`lasagna-cli.architecture.md` §7–§10: `LifecyclePlugin` ABI, `Grammar` vs `LanguagePlugin`, `builtin/lifecycle-sdd` complete `P0–P7` spec, and `phase_anchors` / `--cascade`).

### Part 3/3 — `lasagna-cli.architecture.md` (§7–§10)

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -341,31 +341,70 @@
 ## 7. Plugin-First Architecture, Lifecycle & Dual ABI
 
 ### 7.1 Microkernel Rule
-The kernel contains **zero hardcoded language syntax branches**. Built-in stacks (`builtin/typescript`, `builtin/rust`, `builtin/go`, `builtin/python`) compile statically into the binary using the **exact same `packages/ir` traits** exposed to external WASM and stdio plugins.
+The kernel contains **zero hardcoded language syntax branches and zero hardcoded lifecycle phase names**. Built-in stacks (`builtin/lang-typescript`, `builtin/lang-rust`, `builtin/lang-go`, `builtin/lang-python`) and the default lifecycle (`builtin/lifecycle-sdd`) compile statically into the binary using the **exact same `packages/ir` traits** exposed to external WASM and stdio plugins.
 
 ### 7.2 The Six Extension Hooks (`packages/ir`)
 
 ```rust
+pub struct PhaseId(pub String);
+
+pub struct LanguageGrammar {
+    pub language_id: String,
+    pub wasm_grammar: Vec<u8>,       // Native tree-sitter loads .wasm grammar directly in Rust
+    pub queries_scm: GrammarQueries, // S-expressions for exports, raw_imports, stubs, annotations, sql_tables
+}
+
 pub trait LanguagePlugin {
-    fn parse_module(&self, path: &Path, src: &[u8]) -> Result<ParsedModule, PluginErr>;
+    fn grammar(&self) -> LanguageGrammar;
+    fn resolve_imports(&self, root: &Path, modules: &[ParsedModule]) -> Vec<ImportEdge>;
     fn compiler_cmd(&self, domain: &DomainState) -> Option<CompilerSpec>;
+    fn test_cmd(&self, domain: &DomainState, globs: &[String]) -> Option<CompilerSpec>;
 }
 pub trait RulePlugin {
     fn evaluate(&self, batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic>;
 }
-pub trait GatePlugin {
-    fn verify_transition(&self, dom: &DomainState, from: Phase, to: Phase) -> Vec<Diagnostic>;
+pub trait LifecyclePlugin {
+    /// Compiled & cached into `.lasagna/cache/lifecycle/` for <1ms hot-path enforcement
+    fn describe(&self, cfg: &Value) -> Result<LifecycleSchema, PluginErr>;
+    /// Custom semantic checks beyond declarative AstRuleKind rules (runs in L3/L5)
+    fn evaluate_domain(&self, input: &LifecycleEvalInput) -> Vec<Diagnostic>;
+    fn plan_promote(
+        &self, dom: &DomainState, target: &PhaseId, graph: &DomainGraph, snap: &WorkspaceSnapshot,
+    ) -> Result<TransitionPlan, Vec<Diagnostic>>;
+    fn plan_demote(
+        &self, dom: &DomainState, target: &PhaseId, mode: DemoteMode, graph: &DomainGraph, snap: &WorkspaceSnapshot,
+    ) -> Result<DemotionPlan, Vec<Diagnostic>>;
+    fn on_transitioned(&self, event: TransitionEvent) -> Result<(), PluginErr>;
 }
 pub trait ContextPlugin {
     fn serialize(&self, slice: &ContextSlice) -> Result<String, PluginErr>;
 }
 pub trait SyncPlugin {
     fn target_files(&self, root: &Path) -> Vec<PathBuf>;
     fn render_fence(&self, map: &RepoMapSummary) -> String;
 }
 pub trait CommandPlugin {
     fn spec(&self) -> CommandSpec;
     fn run(&self, args: &[String], snapshot: &WorkspaceSnapshot) -> ExitCode;
 }
 ```
 
+**Declarative `LifecycleSchema` IR (`packages/ir`):**
+```rust
+pub struct LifecycleSchema {
+    pub plugin_id: String,
+    pub initial_phase: PhaseId,
+    pub phases: Vec<PhaseSpec>,
+}
+pub struct PhaseSpec {
+    pub id: PhaseId,
+    pub rank: u32,
+    pub allowed_next: Vec<PhaseId>,
+    pub approval: ApprovalPolicy,                    // Agent | CiOrHuman | Signed
+    pub write_rules: Vec<(LayerGlob, WriteAccess)>,  // Writable | AdditiveContractOnly | Locked | Forbidden
+    pub ast_rules: Vec<(LayerGlob, AstRuleKind)>,    // Evaluated natively in Rayon L3 pass
+    pub lexical_bans: Vec<(LayerGlob, Vec<String>)>,
+    pub quarantine: QuarantineSpec,                  // min_upstream_rank + allow_fake_fallback
+    pub ci_plan: CiPhasePlan,                        // L1–L6 scope, test_globs, app_mount_policy, strict
+}
+pub enum AstRuleKind {
+    NoFunctionBodies, NoBranchingOrDefaults, NoUntypedEscapeHatches, NoInfraAnnotations,
+    StubOnlyWithSentinel, ZeroStubs, PureOnly, NoCrossLayerImport(Vec<LayerKind>),
+    ZeroCrossDomainTableSql, RequirePortImplementation, RequirePortTestParity,
+    RequireReachabilityBfs, ZeroDeadExports, ZeroUnusedDeps,
+}
+```
+
 ### 7.3 Two-Axis Plugin Lifecycle
 
 #### A. Management Lifecycle (`lasagna plugin`)
-* `add <src>`: Fetches `.wasm` or executable from local path/Git/OCI → validates `abi_version` compatibility → records `sha256` + `capabilities` in `lasagna.lock` → refreshes `.lasagna/plugins.idx`.
+* `add <src>`: Fetches `.wasm` or executable from local path/Git/OCI → validates `abi_version` compatibility → records `sha256` + `capabilities` in `lasagna.lock` → refreshes `.lasagna/plugins.idx` and `.lasagna/cache/lifecycle/`.
 * `list` / `update` / `remove`: Inspects lockfile pins, updates checksums, and purges stale `.lasagna/cache/` entries.
 * `doctor`: Verifies lockfile checksums, probes external binaries (`tsc`, `cargo`, etc.) on `$PATH`, and reports ABI mismatches.
@@ -395,7 +434,7 @@
 |---|---|---|---|---|
 | `rule-*`, `ctx-*` | Workspace only | **Denied** | **Denied** | **Denied** |
 | `lang-*` | Workspace only | **Denied** | Compiler delegate only | **Denied** |
-| `gate-*` | Workspace + Git RO | **Denied** | Test/IDL tools (declared) | **Denied** |
+| `lifecycle-*` | Workspace + Git RO | **Denied** | Test/bench tools (declared) | **Denied** |
 | `sync-*`, `cmd-*` | Workspace only | Explicit paths (filtered by `guard-write`) | Declared only | Explicit opt-in |
 
 ### 7.5 Dual Execution Protocol
 * **Fast Path — WASM / WASI (`wasmtime`):** Used by `rule-*`, `ctx-*`, and custom AST queries. Plugins receive linear-memory `bincode`/JSON `ParsedModule[]` batches under a deterministic fuel limit (default `10_000_000` instructions) to prevent infinite loops.
 * **Heavy Path — Batch JSON-RPC over Stdio:** External executables (`lasagna-plugin-<name>`) communicate via newline-delimited JSON-RPC 2.0 on `stdin`/`stdout`. **Single-spawn batching:** CLI sends all target modules in **one batch request** per invocation—spawning one process per file is forbidden.
@@ -413,7 +452,7 @@
 3. Verify `canonical_target.starts_with(canonical_repo_root)`.
 4. **Hard Control-Plane Lock:** Reject writes matching `.git/**`, `.lasagna/**`, `lasagna.yaml`, `lasagna.lock`, or `domains/*/manifest.yaml` (mutations permitted solely via `promote`/`demote`/`plugin`).
-5. **Scope & Whitelist Check:** Validate `canonical_target` against active `--scope <domain>`, `[WP §3]` layer topology, and current `phase` mutability (`[WP §5.2]`). Return structured denial reason on stdout/stderr + Exit `6`.
+5. **Cached Schema & Scope Check:** Validate `canonical_target` against active `--scope <domain>`, `[WP §3]` directory/flat-suffix topology, and the target domain's active `PhaseSpec.write_rules` loaded in `<1ms` from `.lasagna/cache/lifecycle/`. Reject `Forbidden`/`Locked` layers immediately on stdout/stderr + Exit `6`.
 
 ### 8.2 Smart Harness Detector & Fenced Injector (`sync`)
 Implements harness-agnostic sync (`[WP §6.5]`):
@@ -421,71 +460,82 @@
 2. Renders a compact `<400`-token summary of `REPO_MAP.md`, active phase matrix, and mandatory `lasagna check` protocol.
 3. Replaces text **strictly inside** `<!-- lasagna:begin -->` ... `<!-- lasagna:end -->` markers. If a detected file lacks markers, appends the fenced block at EOF. **Never overwrites user-authored instructions outside the fence.**
 
-### 8.3 Git Snapshots, Worktrees & Sweeper
-* **Immutable Phase Snapshots:** `promote` tags the exact domain state via `git tag -f lasagna/<domain>/<phase>` before bumping `manifest.yaml`.
-* **Demotion Mechanics:**
-  * `demote <dom> P<n> --soft`: Rewrites `phase: P<n>` in `manifest.yaml` without altering code—unlocks `contract/`/`SPEC.md` while locking downstream code against premature CI approval.
-  * `demote <dom> P<n> --restore`: Runs `git checkout lasagna/<dom>/P<n> -- domains/<dom>/` to snap the domain cleanly back to its last verified checkpoint.
-* **Residual Sweeper (`sweep`):** Parses `git status --porcelain`. Any `??` untracked file failing topology/naming rules (`§5.1`) or any `M` file outside `--scope` is deleted (`--force`) or reverted (`git checkout -- <path>`).
+### 8.3 Branch-Safe Anchors, Demotion & Session Sweeper
+* **Branch-Safe Phase Anchors:** `promote` records `phase_anchors.<PhaseId>: <git_HEAD_sha>` directly inside `domains/<dom>/manifest.yaml` before bumping `phase`, eliminating cross-branch global tag collisions.
+* **Demotion Mechanics:**
+  * `demote <dom> <target> --soft [--cascade]`: Evaluates `LifecyclePlugin::plan_demote`. If downstream dependents violate `QuarantineSpec` without a `quarantined_fakes` fallback, aborts unless `--cascade` auto-demotes affected downstream domains or enables their fake bindings.
+  * `demote <dom> <target> --restore [--force]`: Verifies clean working tree under `domains/<dom>/`, reads `phase_anchors.<target>` SHA from `manifest.yaml`, and executes `git checkout <sha> -- domains/<dom>/`.
+* **Session-Baselined Sweeper (`sweep`):** Parses `git status --porcelain` diffed against `.lasagna/session.json` (captured at task start). Any `??` untracked file failing topology/naming rules (`§5.1`) or any session-mutated `M` file outside `--scope` is purged (`--force`) or reverted without touching pre-existing parallel edits.
 
 ### 8.4 Tree-Sitter Pool & Compiler Delegate Adapters
-* **Grammar Pool:** Built-in grammars (`tree-sitter-rust`, `-typescript`, `-go`, `-python`) link statically; custom `.wasm`/shared grammars load per language profile.
+* **Native Grammar & Query Pool:** `ast-analyzer` compiles `tree-sitter` natively and executes `LanguageGrammar` (`.wasm` grammars + `.scm` S-expression queries) across Rayon thread-local parsers; `LanguagePlugin::resolve_imports` maps `RawImport`s post-cache.
 * **Normalized Compiler Parsers:** Thin adapters invoke `tsc --noEmit --pretty false`, `cargo check --message-format=json`, `go vet -json ./...`, or `mypy --output=json`, mapping compiler errors directly into canonical `Diagnostic` structs (`§3.4`).
 
 ---
 
-## 9. Phase-Aware CI/CD Orchestration & Exit Contract
+## 9. Lifecycle Orchestration (`builtin/lifecycle-sdd`), CI & Exit Contract
 
-### 9.1 `lasagna ci` Matrix Planner
-Implements Progressive Green CI (`[WP §5.4]`) and Mixed-Phase Quarantine (`[WP §5.5]`). For each domain in $D_{\text{affected}}$, the planner selects the exact mandatory gate tier from `manifest.yaml`:
-
-| Domain Phase | Layers 1–3 (`check`) | `contract-diff` | L4 Compiler | L5 Verification Scope | `apps/*` Production Mount |
-|---|---|---|---|---|---|
-| **`P0`** | L1–L2 only | Off | Off | `SPEC.md` syntax valid | Forbidden |
-| **`P1`** | Full L1–L3 (`P1` body ban) | Non-breaking | Typecheck `contract/` | Type/Schema contract tests | Forbidden |
-| **`P2`** | Full L1–L3 (stubs valid) | Non-breaking | Full compile/build | Wiring smoke compile | Feature-flagged / Fake |
-| **`P3–P4`** | Full L1–L3 (zero `TBD`) | **Strict Lock** | Full compile/build | Pure unit + property tests (offline) | Feature-flagged / Fake |
-| **`P5–P7`** | Full L1–L3 + Quarantine | **Strict Lock** | Full compile + lint | Port contract + Integration + E2E + Dead-code | **Enabled** |
-
-### 9.2 Transactional `promote` / `demote` Flow
-1. Acquire `.lasagna/.lock` advisory lockfile (prevents concurrent state mutation).
-2. Run full verification criteria required for target phase `P(target)` (`[WP §5.3]`). Abort on any diagnostic.
-3. For `promote`: execute `git tag -f lasagna/<dom>/P<current>` snapshot (`§8.3`).
-4. Atomically write updated `domains/<dom>/manifest.yaml` (`write temp -> fsync -> rename`).
-5. Trigger `lasagna map --write` (`REPO_MAP.md`) and `lasagna sync` (`§8.2`).
-6. On failure at steps 3–5, restore original `manifest.yaml` and release `.lasagna/.lock`.
+### 9.1 Built-in `builtin/lifecycle-sdd` (`P0–P7`) Specification
+Configured by default in `lasagna.yaml` (`lifecycle.plugin: builtin/sdd-p0-p7`; swappable with any external `LifecyclePlugin`). Emits the canonical `P0–P7` `LifecycleSchema`:
+
+| Phase | Approval | `WriteAccess` (`guard-write`) | Enforced `AstRuleKind` & Lexical Rules | Quarantine / `apps/*` | L4 Compiler & L5 Test Gates |
+|---|---|---|---|---|---|
+| **`P0`** | `Agent` | `manifest.yaml`, `AGENT.md` writable; code `Forbidden` | Valid `owns`, acyclic `depends_on`; zero source/test files | Upstream N/A; `apps/*` `Forbidden` | L1–L2 only |
+| **`P1`** | `Agent` | `contract/*`, `*.contract.*` writable; `core`/`flow`/`adapters` `Forbidden` | `NoFunctionBodies`, `NoBranchingOrDefaults`, `NoUntypedEscapeHatches`, `NoInfraAnnotations`; zero `TODO`/`TBD` | Upstream $\ge P1$; `apps/*` `Forbidden` | L4 typechecks `contract/`; L5 runs `*.contract.*` |
+| **`P2`** | `Agent` | `core/*`, `flow/*`, `adapters/fakes/*`, `*.smoke.*` writable; `contract/` `AdditiveContractOnly`; real `adapters/` `Forbidden` | `core`/`flow`: `StubOnlyWithSentinel` (branching $= 1$); `adapters/fakes/*`: `PureOnly` (no FS/net/clock/sleep) + `RequirePortImplementation` | Upstream $\ge P1$; `apps/*` `Forbidden` | L4 full workspace build green; L5 runs `*.smoke.*` |
+| **`P3`** | `Agent` | `core/*`, `*.unit.*`, `*.prop.*` writable; `contract/`, `flow/`, `adapters/` `Locked` | `core/`: `ZeroStubs`, `PureOnly` (no FS/net/env/clock/rand/async/panic); `flow/`: remains stubs; zero `.skip`/`#[ignore]` | Upstream $\ge P1$; `apps/*` `Forbidden` | L4 full build; L5 runs offline `*.unit.*` + `*.prop.*` |
+| **`P4`** | `Agent` (`->P5` `CiOrHuman`) | `flow/*`, `*.flow.*`, `*.port.*` writable; `contract/` `Locked`; `core/` bugfix-only; real `adapters/` `Forbidden` | `flow/`: `ZeroStubs`, `NoCrossLayerImport([Adapters])`, `PureOnly` (no raw SQL/HTTP/FS); `core/` re-verified | `< P4` upstream allowed ONLY via `quarantined_fakes`; `apps/*` `Flagged` | L4 full build; L5 runs `*.flow.*` + `*.port.*` against `adapters/fakes/*` |
+| **`P5`** | `CiOrHuman` | `adapters/*`, `*.integration.*` writable; `contract/`, `core/`, `flow/` `Locked` | `adapters/`: `RequirePortImplementation`, `NoCrossLayerImport([Core, Flow])`, `ZeroCrossDomainTableSql` (`owns_tables`), `NoInfraAnnotations` on public port returns | Critical upstream MUST be $\ge P4$ (no `quarantined_fakes`); `apps/*` `Flagged` | L4 full build; L5 executes **exact `*.port.*` suite** on real adapters + `*.integration.*` |
+| **`P6`** | `CiOrHuman` | `apps/*`, `*.e2e.*` writable; entire `domains/<dom>/*` `Locked` | `apps/*`: `NoCrossLayerImport([Core])`, wiring-only; `domains/<dom>`: `RequireReachabilityBfs` (zero zombie files) | Upstream $\ge P5$; `apps/*` `Production` | L4 full build; L5 runs `*.e2e.*` + Saga/Outbox suites |
+| **`P7`** | `CiOrHuman` | `adapters/`/`apps/` observability & perf tuning; `contract/` & `depends_on` `Locked` | `ZeroDeadExports`, `ZeroUnusedDeps`, `--strict` warnings=errors, inline pragmas require `reason:` + `approved_by:`, zero cap grace | Upstream $\ge P5$; `apps/*` `Production` | L4 `--strict` + lint; L5 full E2E + optional `gate-perf` bench |
+
+### 9.2 Transactional `promote` / `demote` Flow
+1. Acquire `.lasagna/.lock` advisory lockfile (prevents concurrent state mutation).
+2. Load active `LifecyclePlugin`; invoke `plan_promote` (enforces `PhaseSpec.allowed_next` single-step or `--walk` sequence and `approval` policy) or `plan_demote`.
+3. Execute all verification layers and test globs returned in `TransitionPlan` / `DemotionPlan`. Abort on any diagnostic.
+4. Record `phase_anchors.<current_phase>: <HEAD_sha>` inside `manifest.yaml` (or apply `--cascade` / `--restore` mutations).
+5. Atomically write updated `domains/<dom>/manifest.yaml` (`write temp -> fsync -> rename`).
+6. Trigger `lasagna map --write`, `lasagna sync`, and `LifecyclePlugin::on_transitioned`. Restore original `manifest.yaml` on failure and release `.lasagna/.lock`.
 
 ### 9.3 Deterministic Exit Codes (`0–7`)
 Agents and CI pipelines branch on exact exit codes without scraping prose:
 
 | Code | Meaning | Primary Subsystem |
 |---|---|---|
 | **`0`** | Pass (zero errors; warnings permitted unless `--strict`) | Pipeline |
 | **`1`** | Spatial Topology Violation (illegal path, depth $>3$, banned filename, invalid YAML) | `topology` |
-| **`2`** | Lifecycle / Spec / Contract Violation (phase breach, `SPEC` drift, breaking `contract-diff`) | `lifecycle` |
+| **`2`** | Lifecycle / Contract / Approval Violation (phase rule breach, approval policy denied, quarantine contagion, breaking `contract-diff`) | `lifecycle-host` |
 | **`3`** | Dependency / Purity Violation (DAG cycle, cross-domain leak, framework/I/O in `core/`) | `dag-solver` / `ast` |
 | **`4`** | Context / Token Budget Exceeded (file, `AGENT.md`, or `12k` task slice overflow) | `token-engine` |
 | **`5`** | Compiler / Test / Zombie Failure (`tsc`/`cargo` fail, phase tests red, orphan file detected) | `adapters` / `dag` |
 | **`6`** | Containment / Write-Guard Violation (`guard-write` blocked, `--scope` breach, residual debris) | `containment` |
 | **`7`** | Plugin / Internal Fault (SHA-256 mismatch, ABI incompatibility, capability violation, timeout) | `plugin-host` |
@@ -495,9 +545,9 @@
 ## 10. Testing, Benchmarking & Self-Hosting Strategy
 
 ### 10.1 Test Pyramid
-* **Pure Unit & Property Tests (`domains/*/tests/`):** `proptest` fuzzing `dag-solver` against randomized cyclic/acyclic graphs, `topology` path traversal payloads, and `lifecycle` phase-matrix transitions without touching disk.
+* **Pure Unit & Property Tests (`domains/*/tests/`):** `proptest` fuzzing `dag-solver` against randomized cyclic/acyclic graphs, `topology` path traversal payloads, `LifecycleSchema` rule evaluation, and `builtin/lifecycle-sdd` `P0–P7` transition invariants without touching disk.
 * **Golden Snapshot Tests (`insta`):** Byte-exact snapshot assertions for `--format agent-json`, `CheckStateFooter` (`§3.4`), `ctx` tiered stripped outputs, and fenced `sync` mutations.
-* **Ephemeral Git Harness:** Integration suite creating real temporary Git repositories via `tempfile` to verify `promote`, `demote --restore`, `contract-diff`, `sweep`, and WASM/stdio plugin timeout recovery end-to-end.
+* **Ephemeral Git Harness:** Integration suite creating real temporary Git repositories via `tempfile` to verify `promote`, `demote --soft --cascade`, `demote --restore`, transitive `contract-diff`, session-baselined `sweep`, `*.port.*` parity, and WASM/stdio `LifecyclePlugin` timeout recovery end-to-end.
```

That completes `3/3`. Both `lasagna.whitepaper.md` and `lasagna-cli.architecture.md` now patch cleanly with zero spec-traceability bloat, topological `P0–P7` enforcement, and a true cached `LifecyclePlugin` microkernel.

Almost—four small dangling references remain across §2.1, §3, §6.1, and §7.5 of `lasagna-cli.architecture.md`:
1. `§2.1` repo tree doesn't place `builtin/lifecycle-sdd` or `builtin/lang-*` inside `domains/` (would fail self-hosted `WP §3.1` whitelist).
2. `§3.2` references `RawImport` and `ImportEdge` without defining them; `§3.4` comment still implies `P(n+1)`.
3. `§6.1` pipeline diagram doesn't show `LifecycleSchema` / `CiPhasePlan` driving L2/L4.
4. `§7.5` omits `lifecycle-*` from the WASM / stdio protocol split.

Closing cleanup patch:

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -78,6 +78,8 @@
 │   ├── token-engine/            # BPE counter, ctx AST signature stripper, bloat profiler
 │   ├── containment/             # guard-write canonicalizer, --scope reversion, sweep, fenced harness sync
 │   ├── plugin-host/             # 6-state plugin lifecycle, capability sandbox, WASM/JSON-RPC & builtin plugins
+│   ├── builtin-lifecycle-sdd/   # Default P0–P7 LifecyclePlugin compiled against packages/ir ABI
+│   ├── builtin-langs/           # Built-in LanguagePlugin + GrammarQueries (TS, Rust, Go, Python)
 │   └── scaffolder/              # init presets, add domain, REPO_MAP.md generator
 │
 ├── packages/
@@ -177,6 +179,16 @@
     pub normalized_sig_hash: u64,     // Local structural AST hash
     pub transitive_type_hash: u64,    // Closure hash including referenced upstream contract types
 }
+
+pub struct RawImport {
+    pub specifier: String,            // Unresolved module path/alias extracted from CST
+    pub imported_symbols: Vec<String>,
+    pub span: LineColSpan,
+}
+
+pub struct ImportEdge {
+    pub src_file: PathBuf,
+    pub dst_file: PathBuf,
+    pub dst_domain: Option<DomainId>,
+    pub dst_layer: Option<LayerKind>,
+}
 ```
 
@@ -204,7 +216,7 @@
     pub scope: String,                // "all" or active domain
     pub phase_summary: Vec<(DomainId, PhaseId)>,
     pub passed_layers: u8,            // e.g., 4 of 6
-    pub next_gate_blockers: u32,      // Count of blockers to next P(n+1)
+    pub next_gate_blockers: u32,      // Count of blockers to next allowed phase
     pub dirty_files_count: u32,
     pub task_tokens: (u32, u32),      // (current, budget_cap)
 }
@@ -306,13 +318,13 @@
   [L1] Structural (topology)           ──▶ Error? Exit 1 + Footer
          │
          ▼
-  [L2] Lexical & BPE Caps (token-engine) ─▶ Error? Exit 4 + Footer
+  [L2] Lexical Bans & BPE Caps (token-engine + LifecycleSchema) ─▶ Error? Exit 4 + Footer
          │
          ▼ (rayon parallel + .lasagna/cache/)
   [L3] AST + DAG + Phase + `rule-*`    ──▶ Error? Exit 2 or 3 + Footer
          │
          ▼ (affected-only pruned)
-  [L4] Native Compilers (lang-* shell) ──▶ Error? Exit 5 + Footer
+  [L4] Native Compilers (lang-* scoped by CiPhasePlan) ──▶ Error? Exit 5 + Footer
          │
          ▼
   [L5] Port Parity, Zombies & Phase Tests ─▶ Error? Exit 2 or 5 + Footer
@@ -400,5 +412,5 @@
 ### 7.5 Dual Execution Protocol
-* **Fast Path — WASM / WASI (`wasmtime`):** Used by `rule-*`, `ctx-*`, and custom AST queries. Plugins receive linear-memory `bincode`/JSON `ParsedModule[]` batches under a deterministic fuel limit (default `10_000_000` instructions) to prevent infinite loops.
-* **Heavy Path — Batch JSON-RPC over Stdio:** External executables (`lasagna-plugin-<name>`) communicate via newline-delimited JSON-RPC 2.0 on `stdin`/`stdout`. **Single-spawn batching:** CLI sends all target modules in **one batch request** per invocation—spawning one process per file is forbidden.
+* **Fast Path — WASM / WASI (`wasmtime`):** Used by `rule-*`, `ctx-*`, `lifecycle-*` (`describe` / `evaluate_domain`), and custom AST queries. Plugins receive linear-memory `bincode`/JSON `ParsedModule[]` batches under a deterministic fuel limit (default `10_000_000` instructions) to prevent infinite loops.
+* **Heavy Path — Batch JSON-RPC over Stdio:** External executables (`lasagna-plugin-<name>`) for `lang-*`, `lifecycle-*` (external test/bench gates), `sync-*`, and `cmd-*` communicate via newline-delimited JSON-RPC 2.0 on `stdin`/`stdout`. **Single-spawn batching:** CLI sends all target modules in **one batch request** per invocation—spawning one process per file is forbidden.
```

Now both documents are internally consistent from top to bottom.

Found 4 real bugs/mismatches on re-audit:
1. `WP §0.1`, `§0.2`, `§8.3` still say `Spec-Driven Development (SDD)`, `specification drift`, and `at P3+` for `any`.
2. `CLI §2.2` DAG diagram still lists `lifecycle` instead of `lifecycle-host, builtin-lifecycle-sdd, builtin-langs`.
3. `CLI §5.3` `src.domain != dst.domain` check lacks a `Some`/`Some` guard, which would falsely block `apps/*` (`src.domain == None`) from importing `domains/*/flow` and `adapters`.
4. `CLI §7.2` + `§9.1` gives `adapters/fakes/*` the `PureOnly` rule (which bans `async`/`Mutex`), breaking async `contract/` port implementations; fakes need `NoExternalIo` (`fs`/`net`/`env`/`clock`/`sleep` banned, `async`/`Mutex` allowed), plus `builtin/sdd-p0-p7` vs `builtin/lifecycle-sdd` ID mismatch.

### Patch 5 — Final Consistency & Semantic Fixes

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -7,7 +7,7 @@
 ## 0. Abstract & Core Thesis
 
 ### 0.1 Definition
-**LASAGNA** (*Layered Agentic System Architecture*) is a zero-runtime software architecture and development protocol designed natively for **multi-agent AI engineering**, **Spec-Driven Development (SDD)**, and **monorepo-first** scalability. It unifies three orthogonal axes:
+**LASAGNA** (*Layered Agentic System Architecture*) is a zero-runtime software architecture and development protocol designed natively for **multi-agent AI engineering**, **Contract-Driven Development**, and **monorepo-first** scalability. It unifies three orthogonal axes:
 1. **Spatial:** Vertical Domain Slicing × Horizontal Responsibility Layers.
 2. **Temporal:** Plugin-Governed Phase-Gated Execution (default `P0–P7`) enforcing contract stability before implementation.
 3. **Behavioral:** Functional Core, Imperative Shell with strict mechanical containment.
 
 ### 0.2 The Paradigm Shift
-Classical architectures (MVC, 3-Tier, Clean, DDD) optimize for **human cognitive ergonomics** in long-lived IDEs. AI coding agents operate under radically different constraints: finite context windows, stateless sessions, shell-based traversal (`find`, `rg`, `cat`, `git`), and high probability of specification drift.
+Classical architectures (MVC, 3-Tier, Clean, DDD) optimize for **human cognitive ergonomics** in long-lived IDEs. AI coding agents operate under radically different constraints: finite context windows, stateless sessions, shell-based traversal (`find`, `rg`, `cat`, `git`), and high probability of contract drift.
 
@@ -327,9 +327,9 @@
 | Order | Layer | Mechanism | Latency Target | Enforced Invariants |
 |---|---|---|---|---|
 | **1** | **Structural** | Filesystem & YAML scan | `< 5 ms` | Whitelist topology, depth $\le 3$, `manifest.yaml` schema, no empty layers or banned filenames. |
-| **2** | **Lexical & Token** | BPE Tokenizer + Regex | `< 15 ms` | File/`AGENT.md`/task token caps; ban `TBD`, `TODO`, `any`, `unwrap` at `P3+`. |
-| **3** | **Syntactic (AST)** | Tree-sitter queries | `< 60 ms` | DAG cycle detection, cross-domain `contract/`-only imports, framework ban in `core/`, `P1` body lock. |
+| **2** | **Lexical & Token** | BPE Tokenizer + Regex | `< 15 ms` | File/`AGENT.md`/task token caps; phase-scoped lexical bans (`TBD`, `TODO`, `any`, `unwrap`). |
+| **3** | **Syntactic (AST)** | Tree-sitter queries | `< 60 ms` | DAG cycle detection, cross-domain `contract/`-only imports, framework ban in `core/`, cached lifecycle AST rules. |
 | **4** | **Semantic & Purity** | Native Compiler Delegate | `1–5 s` | Wrap `tsc`/`cargo`/`go vet`/`mypy` (affected-only) + block impure I/O calls (`fetch`, `fs`, `Date.now`) in `core/`. |
-| **5** | **Behavioral** | Graph & Test Harness | `2–15 s` | 1:1 `contract/`-to-test mapping, phase-scoped test suites, dead-export & zombie-file pruning. |
+| **5** | **Behavioral** | Graph & Test Harness | `2–15 s` | Port contract parity, phase-scoped test suites, dead-export & zombie-file pruning. |
 | **6** | **Diff & Scope** | Git & Hook Guard | `< 10 ms` | `PreToolUse` write interception, `--scope` diff lock, `git status` residual debris sweep. |
```

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -89,8 +89,8 @@
 ```text
   apps/cli ──┬──▶ apps/mcp-server (optional harness share)
              │
-             ├──▶ domains/{topology, ast-analyzer, dag-solver, lifecycle,
-             │             token-engine, containment, plugin-host, scaffolder}
+             ├──▶ domains/{topology, ast-analyzer, dag-solver, lifecycle-host,
+             │             builtin-lifecycle-sdd, builtin-langs, token-engine,
+             │             containment, plugin-host, scaffolder}
              │
              └──▶ platform/{cache, telemetry}
                         │
@@ -276,7 +276,7 @@
 * **Cycle Detection:** Runs `petgraph::algo::tarjan_scc` on both `DomainGraph` and intra-domain layer graphs. Any strongly connected component with `len() > 1` or self-loop triggers `DAG_CYCLE_DETECTED`.
 * **Boundary & Layer Violation Check:** For every `ImportEdge` `(src → dst)`:
-  * If `src.domain != dst.domain`: fails unless `dst.layer == LayerKind::Contract` AND `dst.domain ∈ src.manifest.depends_on` (`[WP §4.1]`).
+  * If both `src.domain` and `dst.domain` are `Some` and `src.domain != dst.domain`: fails unless `dst.layer == LayerKind::Contract` AND `dst.domain ∈ src.manifest.depends_on` (`[WP §4.1]`).
   * If `src.layer == LayerKind::Core` and `dst` resolves to an external/framework package banned in `Profile.purity_banned_in_core`: emits `CORE_FRAMEWORK_LEAK`.
   * Evaluates `AstRuleKind::NoCrossLayerImport` rules from the domain's active `PhaseSpec` (e.g., blocking `flow -> adapters` or `apps -> core`).
@@ -409,7 +409,7 @@
 pub enum AstRuleKind {
     NoFunctionBodies, NoBranchingOrDefaults, NoUntypedEscapeHatches, NoInfraAnnotations,
-    StubOnlyWithSentinel, ZeroStubs, PureOnly, NoCrossLayerImport(Vec<LayerKind>),
+    StubOnlyWithSentinel, ZeroStubs, PureOnly, NoExternalIo, NoCrossLayerImport(Vec<LayerKind>),
     ZeroCrossDomainTableSql, RequirePortImplementation, RequirePortTestParity,
     RequireReachabilityBfs, ZeroDeadExports, ZeroUnusedDeps,
 }
@@ -477,11 +477,11 @@
 ### 9.1 Built-in `builtin/lifecycle-sdd` (`P0–P7`) Specification
-Configured by default in `lasagna.yaml` (`lifecycle.plugin: builtin/sdd-p0-p7`; swappable with any external `LifecyclePlugin`). Emits the canonical `P0–P7` `LifecycleSchema`:
+Configured by default in `lasagna.yaml` (`lifecycle.plugin: builtin/lifecycle-sdd`; swappable with any external `LifecyclePlugin`). Emits the canonical `P0–P7` `LifecycleSchema`:
 
 | Phase | Approval | `WriteAccess` (`guard-write`) | Enforced `AstRuleKind` & Lexical Rules | Quarantine / `apps/*` | L4 Compiler & L5 Test Gates |
 |---|---|---|---|---|---|
 | **`P0`** | `Agent` | `manifest.yaml`, `AGENT.md` writable; code `Forbidden` | Valid `owns`, acyclic `depends_on`; zero source/test files | Upstream N/A; `apps/*` `Forbidden` | L1–L2 only |
 | **`P1`** | `Agent` | `contract/*`, `*.contract.*` writable; `core`/`flow`/`adapters` `Forbidden` | `NoFunctionBodies`, `NoBranchingOrDefaults`, `NoUntypedEscapeHatches`, `NoInfraAnnotations`; zero `TODO`/`TBD` | Upstream $\ge P1$; `apps/*` `Forbidden` | L4 typechecks `contract/`; L5 runs `*.contract.*` |
-| **`P2`** | `Agent` | `core/*`, `flow/*`, `adapters/fakes/*`, `*.smoke.*` writable; `contract/` `AdditiveContractOnly`; real `adapters/` `Forbidden` | `core`/`flow`: `StubOnlyWithSentinel` (branching $= 1$); `adapters/fakes/*`: `PureOnly` (no FS/net/clock/sleep) + `RequirePortImplementation` | Upstream $\ge P1$; `apps/*` `Forbidden` | L4 full workspace build green; L5 runs `*.smoke.*` |
+| **`P2`** | `Agent` | `core/*`, `flow/*`, `adapters/fakes/*`, `*.smoke.*` writable; `contract/` `AdditiveContractOnly`; real `adapters/` `Forbidden` | `core`/`flow`: `StubOnlyWithSentinel` (branching $= 1$); `adapters/fakes/*`: `NoExternalIo` (no FS/net/env/clock/sleep; `async`/memory state permitted) + `RequirePortImplementation` | Upstream $\ge P1$; `apps/*` `Forbidden` | L4 full workspace build green; L5 runs `*.smoke.*` |
```

That's the final diff. Zero remaining discrepancies.

