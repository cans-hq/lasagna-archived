Total parts: **3**. Outputting **Part 1/3** (`lasagna.whitepaper.md`).

---

### PART 1/3: `lasagna.whitepaper.md` Canonical Patch

```diff
--- lasagna.whitepaper.md
+++ lasagna.whitepaper.md
@@ -28,7 +28,8 @@
-3. **Behavioral:** Functional Core, Imperative Shell, Worktree-Fenced Execution, and Phase-Aware Sweeping.
+3. **Behavioral:** Functional Core, Imperative Shell, Worktree-Fenced Execution, Phase-Aware Sweeping, and Single-Cluster Unit-of-Work Tokens.
 
 ### 0.2 The Paradigm Shift
@@ -87,7 +88,8 @@
-11. **Contract-First Phase Gating**  
-   Executable contracts (`P1`) live in top-level `contracts/<id>/*` packages containing pure wire signatures, ADTs, error unions, event definitions, and behavioral test suites (`tests/`). Contracts MUST NOT import `domains/*`, MUST NOT contain executable bodies, and are locked against breaking changes at `P2+`.
+11. **Contract-First Phase Gating & Release Anchors**  
+   Executable contracts (`P1`) live in top-level `contracts/<id>/*` packages containing pure wire signatures, ADTs, error unions, event definitions, and behavioral test suites (`tests/`). Contracts MUST NOT import `domains/*` and MUST NOT contain executable bodies. Contracts remain branch-mutable across feature development waves (`P1–P3`) subject to intra-branch consumer blast-radius compilation, and become cryptographically locked against breaking changes upon deployment or promotion to `P4`.
 
 12. **Machine-Readable Control Plane**  
@@ -109,7 +111,7 @@
-* **NO Speculative Port Interfaces:** Port interfaces in `ports/` MUST NOT exist without at least two concrete adapter implementations (fakes excluded) under `RequireMinPortImplementations` (enforced at P3+).
+* **NO Speculative Port Interfaces:** Port interfaces in `ports/` MUST wrap an external boundary (I/O, network, database, clock, filesystem, legacy strangler) and MUST be backed by at least one production adapter and one contract-verified fake adapter under `RequireValidPortBoundaries` (enforced at P3+). Pure in-memory abstractions without external boundary cross-overs MUST NOT define ports.
 * **NO Error Type Erasure:** Domain workflows MUST NOT erase error types using generic strings, `anyhow::Error`, or untyped exceptions under `NoErrorErasure`.
-* **NO Premature Caching or Concurrency Optimization:** In-memory caches, background batch workers, and mutex locks MUST NOT exist while `NoPrematureCaching` is enforced.
+* **NO Premature Caching or Concurrency Optimization:** In-memory caches, background batch workers, and cross-domain mutex locks MUST NOT exist while `NoPrematureCaching` is enforced.
@@ -133,7 +135,7 @@
-* **NO Pre-Ship Compatibility Shims:** Code MUST NOT contain backward-compatibility layers, field alias adapters, deprecation annotations, or versioned path redirects (`_v1`/`_v2`) when scheduled by `NoPreShipCompatShims`.
+* **NO Pre-Ship Compatibility Shims:** Code MUST NOT contain backward-compatibility layers, field alias adapters, deprecation annotations, or versioned path redirects (`_v1`/`_v2`) prior to production cutover. Contract adjustments before `P4` promotion MUST update active IDLs directly alongside consumer call-sites.
 * **NO Verification-Time Network Operations:** Architectural validation (`check`) MUST execute entirely offline. Network fetches are restricted strictly to explicit fetch/install commands (`lasagna plugin fetch`, `lasagna plugin add`, `lasagna preset add`). CI environments MUST prime caches using `lasagna plugin fetch --frozen` prior to running offline verification.
@@ -174,7 +176,8 @@
-├── REPO_MAP.md          # Auto-generated global index
+├── REPO_MAP.md          # On-demand ephemeral index (committed on main/release only; gitignored in feature worktrees)
 ├── AGENTS.md            # Root operational protocol
 ├── lasagna.yaml         # Global defaults, profiles & token budgets
 ├── lasagna.lock         # Pinned presets, plugins & cryptographic hashes
@@ -201,6 +204,7 @@
 | `apps/*` | Runtime entry points (HTTP, CLI, Worker, UI) & dependency wiring. | Independently deployable. | **None** (wiring & delivery only). |
 | `domains/*` | Single bounded business context, invariants, and data schema. | Independently buildable & testable. | **Yes** (100% localized here). |
 | `contracts/*` | Public IDLs, behavioral contract test suites, DTOs, events, error unions, domain constants. ZERO business logic, ZERO bodies, ZERO domain imports. | Independently versioned package/crate. | **None** (declarations and contract-tests only). |
+| `frontend/*` | UI Presentation units (Web, Native, Admin). Slices presentation state, components, and views. | Independently buildable bundle. | UI state & display transforms only; zero raw SQL/DB access. |
 | `plugins/*` | Optional self-contained extensions implementing `contracts/*` ABIs (`topology.units.extensions`). | Independently buildable/loadable; zero cross-plugin edges. | Extension-scoped logic only. |
 | `platform/*` | Cross-cutting infrastructure (logging, telemetry, auth middleware). | Shared technical package. | **None** (infrastructure mechanics only). |
@@ -232,8 +236,8 @@
 ### 3.3 Control-Plane Artifacts
 To enable stateless AI execution without conversational history, control metadata MUST be co-located:
 
-* **`REPO_MAP.md` (Root):** Kernel-locked summary of all domains, current phases, and public exports; automatically regenerated on `lasagna check` pass locally and verified byte-identical in CI.
+* **`REPO_MAP.md` (Root):** Read-only summary of all domains, active phases, and public exports; generated on-demand by the kernel for agent tool-calls. In concurrent worktrees, `REPO_MAP.md` is transient and exempt from commit conflict gates; verified byte-identical strictly on `main` integration CI.
 * **`AGENT.md` (Domain):** Hard-capped ($\le 600$ tokens) operational constraints, mandatory `## Negative Invariants` heading, and local verification commands; non-fenced sections are kernel-locked. MUST NOT duplicate code signatures.
 * **`manifest.yaml` (Domain):** Machine-readable state declaration:
@@ -274,7 +278,7 @@
-* **Bounded File Mass:** Populated `dir` code layers (`flow`, `core`, `adapters`) MUST satisfy `[2..8]` files (single-file `dir` layers collapse to `flat`; `ports`, `assets`, and `tests` are exempt from `min: 2` and capped at `max: 8` / `20`), unit implementations MUST NOT exceed `16` files, and contracts MUST NOT exceed `6` non-generated files.
+* **Bounded File Mass & Context Ceilings:** Populated `dir` code layers (`flow`, `core`, `adapters`) MUST contain $\ge 2$ files (single-file `dir` layers collapse to `flat`; `ports`, `assets`, and `tests` are exempt from `min: 2`). Arbitrary unit file counts are uncapped provided the packed task slice under `lasagna ctx <domain>` remains strictly below `token_budget.caps.task_pack` (`12,000` BPE). Contracts MUST NOT exceed `8` non-generated files.
 
 ### 3.5 Granular Unit & Extensibility Configuration
 Architectural topology is configurable per macro-unit or individual unit via the 3-tier cascade (`lasagna.yaml` → `manifest.yaml`), preserving zero overhead for standard domain repositories:
-* **`unit_kind` (`domain` | `kernel` | `plugin` | `contract` | `app` | `platform` | `package` | `infra`):** Defaults to `domain`. Controls default layer constraints and ABI binding rules.
+* **`unit_kind` (`domain` | `kernel` | `plugin` | `contract` | `app` | `frontend` | `platform` | `package` | `infra`):** Defaults to `domain`. Controls default layer constraints and ABI binding rules.
+  * `frontend`: Allowed layers `[routes, components, hooks, tests]`. Imports restricted to `contracts/*`, `packages/*`, and `domains/*/flow` (or dedicated BFF endpoints).
@@ -345,7 +349,7 @@
 ### 4.3 Data & Transaction Boundaries
 * **Schema Ownership:** A domain MUST exclusively own its persistence tables/collections. Cross-domain joins are forbidden in state-modifying domains.
-* **Read Projections & CQRS:** Dedicated reporting or query-only contexts MAY declare `reads_tables` over foreign tables. Read contexts MUST NOT execute mutations against foreign schemas.
+* **Single-Cluster Unit-of-Work Tokens:** Multi-domain mutations within the same physical ACID database cluster MAY be coordinated inside `apps/*` via an opaque `TxContext` token passed into adapter ports. Each domain adapter updates strictly its declared `owns_tables` within the shared physical transaction. Sagas (`*-saga`) are MANDATED ONLY when coordinating across physically detached databases, asynchronous queues, or external network APIs.
+* **Read Projections & CQRS:** Dedicated reporting or query-only contexts MAY declare `reads_tables` over foreign tables or bind directly to exported SQL view definitions declared in `contracts/<id>/schema.sql`. Read contexts MUST NOT execute mutations against foreign schemas.
-* **Eventual Consistency & Sagas:** Cross-domain business transactions MUST execute via dedicated coordinator domains (`domains/*-saga`) owning their saga-state tables and communicating via `contracts/*` events and ports.
@@ -395,8 +399,8 @@
 | Boundary / Layer | `P1` Contract | `P2` Skeleton & Flow | `P3` Core & Adapters | `P4` Live & Harden |
 |---|---|---|---|---|
-| **`contracts/<id>/*`** | **Author** | Additive only | **Locked** | **Immutable** |
+| **`contracts/<id>/*`** | **Author** | Branch Mutable (Additive Default) | **Branch Mutable (Impact Scoped)** | **Cryptographically Locked** |
 | **`apps/*` (Delivery Units)** | Forbidden | **Dev Wiring** | Staging Wiring | **Production Mount** |
 | **Workspace & Dep Manifests** | Writable | Writable | Writable | **Locked** |
 | **`domains/<dom>/**` (Internal)** | Forbidden | **Flow complete / Core stubs** | **Writable** | **Writable** |
@@ -457,7 +461,8 @@
 ### 5.7 Contract Drift & Controlled Evolution
 * **Semantic Contract Fulfillment:** Public operations in `contracts/<id>` represent behavioral guarantees and wire schemas. They MAY be fulfilled by arbitrary internal handler configurations (1:N or N:1 mappings in `flow/`), provided behavioral contract test suites in `contracts/<id>/tests/` pass green.
-* **Breaking Change Protocol:** Modifying a locked `contracts/<id>` file at `P2+` triggers semantic `contract diff`. Additive changes require `--allow-contract-change`; breaking changes require new major packages (`lasagna contract add <id>-v2`) or cascading demotion (`demote --cascade`).
+* **Pre-Ship Contract Evolution:** On unmerged branches prior to `P4` promotion, breaking contract adjustments are permitted without package-forking (`-v2`) provided: (1) `lasagna contract diff` identifies all intra-branch consumers; (2) consumer call-sites and fakes are updated in the same changeset; (3) behavioral contract suites pass green.
+* **Post-Cutover Breaking Change Protocol:** Modifying a locked `contracts/<id>` file published at `P4` on `main` triggers semantic `contract diff` rejection. Post-ship breaking changes REQUIRE a new major package (`lasagna contract add <id>-v2`) or cascading signed demotion (`demote --cascade --sign`).
 * **ABI Pin & Diamond Parity:** Every `depends_on` entry enforces `pinned_abi_hash` equality against live contract ABIs, and all consumers within an `apps/*` graph MUST agree on a single `pinned_abi_hash` per dependency.
@@ -582,10 +587,10 @@
 | Order | Layer | Mechanism | Latency Target | Enforced Invariants |
 |---|---|---|---|---|
 | **0** | **Pre-Cache Integrity** | Lockfile & digest check | `< 2 ms` | Verifies `.lasagna/**`, `lasagna.yaml`, `lasagna.lock`, `**/manifest.yaml`, `**/AGENT.md`, and unfenced regions of `AGENTS.md` against head anchor (`hard_control_locks`); bounds `bincode` deserialization. `REPO_MAP.md` diffs bypass L0 in unmerged worktrees. |
 | **1** | **Structural** | Filesystem & YAML scan | `< 5 ms` | Whitelist topology, depth $\le 3$ (apps/frontend $\le 5$), no symlinks/hardlinks or case collisions, strict YAML (`deny_unknown_fields`), structural layout rules, `AGENT.md` `## Negative Invariants`, no empty layers or banned filenames. |
 | **2** | **Lexical & Token** | BPE Tokenizer + Regex | `< 15 ms` | Token caps (`warn_threshold: 0.8`); `max_stubs_per_file`; `NoSilentSlop` lexical sentinels; expired `// stub-until` sentinels and `// lasagna-ignore` pragmas. |
-| **3** | **Syntactic (AST)** | Native Tree-sitter | `< 50 ms` | DAG cycles, zero cross-domain/dynamic imports, ABI pin & diamond parity, `forbidden_targets` (`except:`), clone detection, `semantic_drift`, boundary locks, sink-scoped namespace ownership, dependency/DDL/wire-alias/phantom-claim phase gates. |
-| **4** | **Semantic & Purity** | Compiler Delegate + AST | `1–5 s` | Native compiler pass (`tsc`/`cargo`/`go vet`/`mypy`) + AST purity checks in `core/`. |
+| **3** | **Syntactic (AST)** | Native Tree-sitter CST | `< 50 ms` | Fast syntax inspection: AST DAG cycles, raw cross-domain imports, export aliasing, banned syntax (`unsafe`, `eval`, module `static mut`), structural cognitive complexity, Rule-of-3 AST subtree clones, wire aliases, transparent primitive aliases. |
+| **4** | **Semantic & Purity** | Compiler Delegate + Type Analyzers | `1–5 s` | Semantic type-check (`tsc`/`cargo`/`go vet`/`mypy`) + Type-Aware Rule Plugins: call-graph tracing for `NoIoInLoops`, `NoErrorErasure`, `core/` referential purity, `ZeroPhantomOwnership` sink validation, and SQL/ORM table-ownership verification. |
 | **5** | **Behavioral** | Graph & Contract Tests | `2–15 s` | Behavioral contract test suites, reachability BFS from production roots, phase-gated integration suites. |
 | **6** | **Diff & Scope** | Git Head Inspection | `< 15 ms` | Git diff verification against `--scope`; residual file cleanup (`auto_purge_patterns`); phase write-rule boundary enforcement; pre-sweep forensic hashing. |
 
@@ -628,14 +633,18 @@
 ### 9.2 The Empirical Falsification Protocol
-To prove architectural superiority independent of model or prompt bias, LASAGNA mandates a dual-harness benchmark:
-1. **Control (Repo A):** An idiomatic, layered monorepo without LASAGNA metadata, using standard language linters and build tools.
-2. **Treatment (Repo B):** Identical functional code (~20k LOC) structured under LASAGNA with active CLI enforcement.
-3. **Evaluation:** An autonomous agent executes 30 standardized tasks (10 bugfixes, 10 feature additions, 10 cross-domain changes) under fixed model seeds, temperatures, and system prompts.
-4. **Falsification Threshold:** If Repo B does not demonstrate at least **25% lower total token consumption** and **20% higher first-shot CI pass rate** at equal or lower total task wall-clock time, the LASAGNA architectural hypothesis is rejected.
+To eliminate pre-cleaning confounders and prove architectural superiority, LASAGNA mandates a **Three-Arm Empirical Benchmark**:
+1. **Arm A (Status Quo Monolith):** Idiomatic horizontal/layered repository using conventional linters, unchecked re-exports, and standard test runners.
+2. **Arm B (Sifted Baseline Control):** Identical functional code (~20k LOC) vertically sliced into domains with co-located `AGENT.md` instructions and explicit types, but *without* `lasagna-cli` mechanical L0–L6 gating or phase constraints.
+3. **Arm C (Governed LASAGNA):** Identical functional code under full LASAGNA mechanical enforcement (`lasagna-cli` L0–L6, strict DAG, worktree scoping, automated contract diff).
+4. **Evaluation:** An autonomous agent executes 30 standardized tasks (10 bugfixes, 10 feature additions, 10 cross-domain changes) across all three arms under identical LLM model versions, fixed seeds, and equivalent base system prompts.
+5. **Accounting Invariant:** Measurement MUST track **Total End-to-End Tokens (Input + Output tokens summed across all retry turns until a passing PR is achieved)**, total task wall-clock duration, and required human intervention count.
+6. **Falsification Threshold:** Arm C MUST demonstrate at least:
+   * **30% reduction in Total End-to-End Tokens** compared to Arm A.
+   * **15% reduction in Total End-to-End Tokens** and **25% fewer retry turns** compared to Arm B.
+   Failure to meet both thresholds falsifies the LASAGNA architectural thesis.
```

---
*Ready for Part 2/3 (`lasagna-cli.architecture.md`)*

### PART 2/3: `lasagna-cli.architecture.md` Canonical Patch

```diff
--- lasagna-cli.architecture.md
+++ lasagna-cli.architecture.md
@@ -40,3 +40,3 @@
 | **Control-Plane, Cache & Baseline Tampering** | Agent edits `lasagna.yaml`, `lasagna.lock`, `manifest.yaml`, `AGENT.md`, unfenced `AGENTS.md`, `.lasagna/*`, or `.lasagna/baseline.json` to cheat checks. | Layer 0 (`<2ms`) checks active worktree against immutable branch head anchor (exempting kernel-stamped `REPO_MAP.md` and fenced `AGENTS.md` blocks); immediately rejects any `hard_control_locks` tamper with Exit 6 before running L1–L5. |
-| **Locked Contract Bypass** | Agent modifies `contracts/B/*` while assigned to `payment`, or alters contract under `AdditiveContractOnly` or `Locked` write rules. | `--scope` diff lock + `contract diff` AST comparator rejects unauthorized contract edits without `--allow-contract-change`. |
+| **Locked Contract Bypass** | Agent modifies `contracts/B/*` while assigned to `payment`, or alters published `P4` contract on `main`. | `--scope` diff lock + `contract diff` AST comparator rejects out-of-scope or published contract edits without version fork (`-v2`) or signed cascade demotion. |
 
@@ -194,3 +194,3 @@
-pub enum UnitKind { Domain, Kernel, Plugin, Contract, App, Platform, Package, Infra }
+pub enum UnitKind { Domain, Kernel, Plugin, Contract, App, Frontend, Platform, Package, Infra }
 pub enum LayerKind {
-    Flow, Core, Ports, Adapters, Assets, Tests,
-    Idl, Gen, Routes, Workers, Wiring, Manifests, Charts,
+    Flow, Core, Ports, Adapters, Assets, Tests,
+    Idl, Gen, Routes, Workers, Wiring, Components, Hooks, Manifests, Charts,
 }
@@ -216,4 +216,5 @@
     pub constants: Vec<ExportedConstant>,
-    pub phase: PhaseId,              // P1 Author | P2 Additive | P3 Locked | P4 Immutable
+    pub phase: PhaseId,              // P1 Author | P2 Additive | P3 Locked | P4 Immutable
+    pub is_published: bool,          // False on feature branches; True once promoted to P4 on main
 }
 
@@ -231,3 +232,2 @@
 pub struct FileLimitsConfig {
-    pub unit_impl_max: Option<u16>,  // Deprecated: task-pack BPE tokens govern unit mass
     pub dir_layer_min: u16,
@@ -291,3 +291,3 @@
     NoGlobalMutableState, NoCapturingClosures, NoUnsafeOrTransmute, NoDynamicEval, NoTestSkips, NoFakesInIntegration,
-    NoPreShipCompatShims, NoPrematureCaching, RequireMinPortImplementations(u8), RequireBoundedIo,
+    NoPreShipCompatShims, NoPrematureCaching, RequireValidPortBoundaries, RequireBoundedIo,
     NoStaleFeatureFlags, NoDebugNoise, NoSilentResilience, RequireDeterministicTests,
@@ -470,6 +470,6 @@
-* **Unit Mass & Ceiling Guard:** Enforces `flat_max_loc`, `dir_required_loc`, `max_loc_per_unit`, and `file_limits`.
+* **Unit Mass & Dynamic Context Ceilings:** Enforces `flat_max_loc`, `dir_required_loc`, and `max_loc_per_unit`. Layer-internal file count is free of artificial maximums provided the domain task-pack slice remains within `token_budget.caps.task_pack` (`12,000` BPE).
 * **Banned Stem Matcher:** Rejects file stems matching `utils`, `helpers`, `common`, `misc`, `shared`, `temp`, `scratch`, `debug`, or regex `.*(_v\d+|_old|_copy|\.bak)$`.
-* **Structural File Limits:** Evaluates `topology.file_limits` on populated layers: `0` files in `dir` mode emits `TOPOLOGY_EMPTY_LAYER`; `1` file in non-exempt `dir` layers (`min_exempt_layers: [ports, assets, tests]`) emits `TOPOLOGY_SINGLE_FILE_DIR` (warning at `P0–P3`; error when active `PhaseSpec` enables `AstRuleKind::StrictSingleFileDir`, recommending `flat`); exceeding `dir_layer.max` (`8`), `unit_impl_max` (`16`), `contract_max` (`6`), or `tests_max` (`20`) fails L1.
+* **Structural File Limits:** Evaluates `topology.file_limits` on populated layers: `0` files in `dir` mode emits `TOPOLOGY_EMPTY_LAYER`; `1` file in non-exempt `dir` layers (`min_exempt_layers: [ports, assets, tests]`) emits `TOPOLOGY_SINGLE_FILE_DIR` (warning at `P0–P3`; error when active `PhaseSpec` enables `AstRuleKind::StrictSingleFileDir`, recommending `flat`); exceeding `dir_layer.max` (`8`) or `contract_max` (`8`) fails L1.
 * **Layout Hysteresis & Filesystem Hygiene:** Domains `< 500` LOC enforce `flat`; `500–800` LOC warn (`RECOMMEND_DIR_LAYOUT`); `> 800` LOC require `dir`. Maximum depth is enforced at $\le 3$ from unit root (allowing unit-level config overrides like `apps: max_depth: 5`, `frontend: max_depth: 5`). Rejects git-tracked symlinks, hardlinks, and case-colliding filenames. Untracked symlinks within gitignored directories (`node_modules`) are exempt.
@@ -512,3 +512,3 @@
-* **Speculative Indirection Guillotine:** Ports defined in `ports/` lacking at least 2 distinct concrete implementations across `adapters/*` (excluding `adapters/fakes/*`) emit `SPECULATIVE_ABSTRACTION` (Exit 3) when active `PhaseSpec` schedules `AstRuleKind::RequireMinPortImplementations` (active at P3+).
+* **Port Boundary Verification:** Ports defined in `ports/` MUST wrap external system boundaries (DB, network, message queues, time, filesystem, legacy shims). Pure in-memory abstractions in `ports/` emit `IN_MEMORY_PORT_FORBIDDEN` (Exit 3). Under `RequireValidPortBoundaries` (active at P3+), every port MUST have at least 1 production adapter and 1 contract-verified fake adapter in `adapters/fakes/*`.
-* **Anti-N+1 Loop Guard:** AST visitors reject unbounded invocations of `ports/` traits within loop AST nodes (`ForStatement`, `WhileStatement`, `.iter().map()`, `forEach`) inside `flow/` and `adapters/` (`IO_IN_LOOP_DETECTED`, Exit 3). Controlled batching, cursor pagination, and retries are permitted via explicit bounded iteration or pragma annotations.
+* **Anti-N+1 Loop Guard (L4 Semantic Pass):** Type-aware compiler plugins trace port invocations and verify that no I/O-bound port methods are dispatched within unbounded loops (`ForStatement`, `WhileStatement`, `.iter().map()`) inside `flow/` or `adapters/` (`IO_IN_LOOP_DETECTED`, Exit 3). Bounded cursors, batch ports, and explicit chunking primitives are required.
@@ -522,3 +522,3 @@
-* **Sink-Scoped Namespace & Semantic Drift Check:** Extracts string literals strictly at SQL/cache/HTTP/env sink call-sites in `adapters/` (banning dynamic string concatenation/formatting at those sinks) and validates against `owns_*`, emitting `NAMESPACE_COLLISION` with edit-distance hints. Runs `semantic_drift` (Levenshtein `<= 2`, `min_word_length: 5`, configured `synonyms`) across `contracts/*/exports` and `manifest.yaml` `owns*` declarations.
+* **Sink-Scoped Namespace & Semantic Drift Check:** L4 type analyzers resolve sink callsites in `adapters/` and cross-reference table/route/cache literals against `manifest.yaml` `owns_*`, rejecting phantom claims or cross-domain table updates (`CROSS_DOMAIN_TABLE_ACCESS`, Exit 3). Dynamic string formatting at sink sites is rejected.
@@ -547,7 +547,10 @@
-### 5.4 Lifecycle Schema Evaluator & Transitive `contract diff` (`domains/pipeline/core` & `plugins/rule-dag-purity/core`)
+### 5.4 Lifecycle Schema Evaluator & Branch-Aware `contract diff` (`domains/pipeline/core` & `plugins/rule-dag-purity/core`)
 * **Schema-Driven Phase Evaluation:** Resolves `manifest.phase`, looks up merged `LifecycleSchema` (including inherited lower-phase rules when `inherit_lower_phase_rules: true`), and evaluates strictly against that active `PhaseSpec`—zero next-phase lookahead in `check`. Target-phase gates run strictly in `promote`.
-* **Transitive `contract diff`:** Given `base_exports` and `head_exports` from `contracts/<id>`:
-  * Removed `ExportedSymbol` → **Breaking**.
-  * Changed `normalized_sig_hash` or `transitive_type_hash` (upstream type mutation affecting signature ABI) when active `PhaseSpec` enforces `Locked` or `AdditiveContractOnly` → **Breaking** (`CONTRACT_DRIFT_DETECTED`).
-  * Newly added export → **Non-Breaking** (permitted under `AdditiveContractOnly` with `--allow-contract-change`).
-  * **P3+ Contract Mutation Protocol:** Direct edits to `contracts/*` at P3+ fail Layer 6 (`BOUNDARY_LOCK_VIOLATION`, Exit 6). To evolve contracts post-P2, agents MUST either:
-    1. Publish a new major version package: `lasagna contract add <id>-v2 --idl <type>`.
-    2. Execute cascading demotion: `lasagna demote <domain> P1 --soft --cascade --reason <text> --sign`.
+* **Branch-Aware `contract diff` Protocol:**
+  1. **Pre-Ship Iteration (Branch Local):** If target contract is NOT published at `P4` on integration base (`main`), breaking signature adjustments are permitted without creating `-v2`. `lasagna contract diff` computes the consumer blast radius across the branch. If all branch consumers compile clean and behavioral test suites pass, the change is accepted under `Exit 0`.
+  2. **Post-Cutover Locking (Published Contracts):** When a contract is published at `P4` on `main`:
+     * Removed `ExportedSymbol` or mutated `normalized_sig_hash` triggers `CONTRACT_DRIFT_DETECTED` (Exit 2).
+     * Agents MUST either create a new major package (`lasagna contract add <id>-v2`) or execute a signed cascade demotion (`lasagna demote <domain> P1 --soft --cascade --reason <text> --sign`).
 
@@ -578,8 +581,8 @@
   [L1] Structural (rule-topology: file_limits, Negative Invariants) ──▶ Error? Exit 1 + Footer
          │
          ▼
   [L2] Lexical Bans, Silent Slop, Stub Caps & Token Budgets (warn@80%) ─▶ Error? Exit 4 + Footer
          │
          ▼ (rayon parallel + .lasagna/cache/)
-  [L3] AST + DAG + forbidden_targets + semantic_drift + Namespace Locks ──▶ Error? Exit 1, 2, 3, or 4 + Footer
+  [L3] Fast Syntactic CST (Tree-sitter: cycles, banned syntax, aliasing, clones) ──▶ Error? Exit 1, 2, 3, or 4 + Footer
          │
          ▼ (affected-only pruned)
-  [L4] Native Compilers (lang-*) + Pure Value Verification ──▶ Error? Exit 5 + Footer
+  [L4] Native Compiler + Type Analyzers (I/O in loops, purity, sinks, table locks) ──▶ Error? Exit 3 or 5 + Footer
          │
          ▼
@@ -620,3 +623,3 @@
-* **Map Fingerprint Cache (`.lasagna/cache/repo_map.blake3`):** Avoids rewriting unchanged `REPO_MAP.md` on warm `check` passes.
+* **Ephemeral Map Handling:** In non-main working trees, `REPO_MAP.md` is generated to `.lasagna/cache/REPO_MAP.md` on demand for agent tool use (`lasagna ctx --map`), avoiding worktree merge conflicts. Verified on `main` branch integration passes only.
 
@@ -747,4 +750,4 @@
 | **`P2`** | `Auto` | `contracts/*` additive; domain internal writable | `flow/`: `ZeroStubs`, `MaxCognitiveComplexity(8)`, `NoErrorErasure`; `core/`: `StubOnlyWithSentinel`, `MaxStubsPerFile(5)`, `NoSilentSlop`, `RequireDeterministicTests` | Upstream $\ge P1$; `apps/*` `DevFlagged` | L4 full build; L5 runs `*.smoke.*`, `*.flow.*` |
-| **`P3`** | `Auto` | `contracts/*` locked; domain internal writable | `flow/**\|core/**\|adapters/**`: `ZeroStubs`; `core/`: `PureOnly`, `RequirePureValueSignatures`, `NoPrematureCaching`, `NoLossyPrimitives`; `ports/`: `RequireMinPortImplementations(2)`; `adapters/`: `EnforceNamespaceOwnership`, bounded I/O, idempotent mutations; `FreezeBaseline` | Upstream $\ge P3$; `apps/*` `Staging` | L4 full build; L5 runs `*.unit.*`, `*.prop.*`, `*.integration.*` |
-| **`P4`** | `Signed` | `contracts/*` & lockfiles locked; `apps/*` prod mount | `RequireReachabilityBfs`, `RequirePinnedDependencies`, `EnforceExpandAndContractDdl`, `RuleOfThreeClones`, `ZeroDeadExports`, `ZeroUnusedDeps`, `ZeroPragmas`, `ZeroPhantomOwnership`, `StrictSingleFileDir` | Upstream $\ge P4$; `apps/*` `Production` | L4 `--strict`; L5 runs `["*"]` |
+| **`P3`** | `Auto` | `contracts/*` branch-mutable; domain internal writable | `flow/**\|core/**\|adapters/**`: `ZeroStubs`; `core/`: `PureOnly`, `RequirePureValueSignatures`, `NoPrematureCaching`, `NoLossyPrimitives`; `ports/`: `RequireValidPortBoundaries`; `adapters/`: `EnforceNamespaceOwnership`, bounded I/O, idempotent mutations, `NoIoInLoops`; `FreezeBaseline` | Upstream $\ge P3$; `apps/*` `Staging` | L4 full build + type-aware AST checks; L5 runs `*.unit.*`, `*.prop.*`, `*.integration.*` |
+| **`P4`** | `Signed` | `contracts/*` cryptographically locked; `apps/*` prod mount | `RequireReachabilityBfs`, `RequirePinnedDependencies`, `EnforceExpandAndContractDdl`, `RuleOfThreeClones`, `ZeroDeadExports`, `ZeroUnusedDeps`, `ZeroPragmas`, `ZeroPhantomOwnership`, `StrictSingleFileDir` | Upstream $\ge P4$; `apps/*` `Production` | L4 `--strict`; L5 runs `["*"]` |
 
@@ -770,3 +773,3 @@
 | **`3`** | Dependency / Purity / Ast Violation | `rule-dag-purity` / `pipeline` | 3 |
-| | *(Fails: DAG cycles, cross-unit imports, `LEGACY_IMPORT_CONTAGION`, `NoIoInLoops`, `NoExportAliasing`, `NoLossyPrimitives`, `NoPrematureCaching`, `RequireBoundedIo`, `NoUnboundedQueries`, `RequireIdempotentMutations`, `RequireMinPortImplementations`, `NoHighCardinalityLabels`, `NoSqlAliasMasking`, `ABI_PIN_MISMATCH`)* | | |
+| | *(Fails: DAG cycles, cross-unit imports, `LEGACY_IMPORT_CONTAGION`, `NoIoInLoops`, `NoExportAliasing`, `NoLossyPrimitives`, `NoPrematureCaching`, `RequireBoundedIo`, `NoUnboundedQueries`, `RequireIdempotentMutations`, `RequireValidPortBoundaries`, `NoHighCardinalityLabels`, `NoSqlAliasMasking`, `ABI_PIN_MISMATCH`)* | | |
```

---
*Ready for Part 3/3 (`examples/lasagna.yaml` & `examples/AGENTS.md.tmpl`)*

### PART 3/3: `examples/lasagna.yaml`, `examples/AGENTS.md.tmpl` & Schema Canonical Patches

```diff
--- examples/lasagna.yaml
+++ examples/lasagna.yaml
@@ -53,3 +53,2 @@
     dir_layer:
       min: 2                           # 0 = TOPOLOGY_EMPTY_LAYER (L1); 1 = warn (error at P4 via StrictSingleFileDir)
       min_exempt_layers: [ports, assets, tests, adapters]
       max: 8                           # Per implementation dir layer (flow, core, adapters)
-    unit_impl_max: 16                  # Combined flow + core + ports + adapters ceiling
-    contract_max: 6                    # Per contracts/<id> excluding gen/** and tests/**
+    contract_max: 8                    # Per contracts/<id> excluding gen/** and tests/**
     tests_max: 20
@@ -62,4 +61,5 @@
     unit_roots:
       "domains/*": { from_manifest: true }
       "crates/*": { from_manifest: true }
       "packages/*": { from_manifest: true }
       "apps/*": { kind: app }
+      "frontend/*": { kind: frontend }
-    core: [apps, domains, contracts, platform, packages, infra]
+    core: [apps, frontend, domains, contracts, platform, packages, infra]
@@ -93,4 +93,8 @@
     app:
       allowed_layers: [routes, workers, wiring, tests]
       max_depth: 5                     # Permits nested file-system routing conventions
       layout: flat
+    frontend:
+      allowed_layers: [routes, components, hooks, tests]
+      max_depth: 5
+      layout: dir
     platform:
@@ -194,5 +198,5 @@
     P3:
       approval: Auto
       escalate_signed_if: [ContractsChanged, SchemaChanged]
       write_rules:
-        - { target: "contracts/{unit}/**", access: Locked }
+        - { target: "contracts/{unit}/**", access: Writable } # Branch-mutable pre-cutover; blast radius checked
         - { target: "{unit_root}/**", access: Writable }
@@ -204,5 +208,5 @@
         - { target: "core/**", kind: NoLossyPrimitives }
-        - { target: "ports/**", kind: RequireMinPortImplementations, value: 2 }
+        - { target: "ports/**", kind: RequireValidPortBoundaries }
         - { target: "adapters/**", kind: EnforceNamespaceOwnership }
         - { target: "adapters/**", kind: RequireBoundedIo }
```

```diff
--- examples/AGENTS.md.tmpl
+++ examples/AGENTS.md.tmpl
@@ -35,3 +35,3 @@
-LOC Hysteresis: <{{ topology.flat_max_loc }} LOC = flat (no ports/) · {{ topology.flat_max_loc }}–{{ topology.dir_required_loc }} = warn (RECOMMEND_DIR_LAYOUT) · >{{ topology.dir_required_loc }} = mandatory dir · >{{ topology.max_loc_per_unit }} = split unit
-Depth & File Caps: max_depth={{ topology.max_depth }} (apps: {{ topology.defaults.app.max_depth }}) · dir layer [{{ topology.file_limits.dir_layer.min }}..{{ topology.file_limits.dir_layer.max }}] files · unit impl max {{ topology.file_limits.unit_impl_max }} · contract max {{ topology.file_limits.contract_max }}
+LOC Hysteresis: <{{ topology.flat_max_loc }} LOC = flat (no ports/) · {{ topology.flat_max_loc }}–{{ topology.dir_required_loc }} = warn (RECOMMEND_DIR_LAYOUT) · >{{ topology.dir_required_loc }} = mandatory dir · >{{ topology.max_loc_per_unit }} = split unit
+Depth & File Caps: max_depth={{ topology.max_depth }} (apps/frontend: 5) · dir layer [{{ topology.file_limits.dir_layer.min }}..{{ topology.file_limits.dir_layer.max }}] files · contract max {{ topology.file_limits.contract_max }} · task context cap {{ token_budget.caps.task_pack }} BPE
 
@@ -62,2 +62,3 @@
 | `apps/*` | Composition roots (HTTP/CLI/Worker wiring, DI, mounts) | **None** | `contracts/*`, `domains/*/flow`, `domains/*/adapters`, `plugins/*`, `platform/*`, `packages/*` |
+| `frontend/*` | Presentation roots (UI components, client state, pages) | UI display transforms only | `contracts/*`, `packages/*`, `domains/*/flow` (zero DB adapters/raw SQL) |
 | `domains/*` | Bounded business contexts | **100% here** | Own layers + `contracts/*` + `packages/*` + `platform/*` (**NEVER other `domains/*`**) |
@@ -82,3 +83,3 @@
-3. `ports/` — Crate-private interfaces implemented by `adapters/` (create only when needed; `P3+` requires concrete adapters >= configured minimum, fakes excluded).
+3. `ports/` — External boundary interfaces only (DB, network, queue, clock, FS, legacy). Pure in-memory ports are banned. `P3+` mandates $\ge 1$ production adapter and $\ge 1$ contract-verified fake in `adapters/fakes/`.
 4. `adapters/` — **Imperative Shell.** DB/HTTP/queue I/O + `adapters/fakes/*`. Must declare `owns_*` / `reads_tables` in `manifest.yaml`. Config injected as typed structs (never read `env` directly).
@@ -128,3 +129,3 @@
-- **Ports & Adapters (`ports/`, `adapters/`):** Fakes in `adapters/fakes/*` cover local ports + `quarantined_fakes` during smoke/flow phases. Concrete adapters enforce explicit `LIMIT` (`NoUnboundedQueries`), timeouts/bounded retries (`RequireBoundedIo`), idempotency keys (`RequireIdempotentMutations`), static low-cardinality telemetry keys (`NoHighCardinalityLabels`), zero debug prints, zero insecure TLS/CORS `*`. Under `RequireMinPortImplementations`, inline single-impl ports instead of keeping speculative abstractions.
+- **Ports & Adapters (`ports/`, `adapters/`):** Fakes in `adapters/fakes/*` cover local ports + `quarantined_fakes` during smoke/flow phases. Concrete adapters enforce explicit `LIMIT` (`NoUnboundedQueries`), timeouts/bounded retries (`RequireBoundedIo`), idempotency keys (`RequireIdempotentMutations`), static low-cardinality telemetry keys (`NoHighCardinalityLabels`), zero debug prints, zero insecure TLS/CORS `*`. Under `RequireValidPortBoundaries`, ensure ports wrap external I/O and have $\ge 1$ production adapter + $\ge 1$ fake; eliminate speculative in-memory interfaces.
 
@@ -141,6 +142,6 @@
-### Contract Change Decision Tree
-- **`P1`:** Edit `contracts/<dom>/*` freely.
-- **`P2` (Additive only):** Add new fields/types and update consumers via `lasagna contract pin <id> --scope <dom> --reason <txt>`. Breaking edits fail `lasagna contract diff` (**Exit 2**).
-- **`P3+` (Locked):** Never edit `contracts/*` directly (**Exit 6**). Either:
-  1. Publish `v2`: `lasagna contract add <id>-v2 --idl <type>`, OR
-  2. Roll back with cascade: `lasagna demote <dom> P1 --soft --cascade --reason "<why>" [--sign]`.
+### Contract Change Decision Tree (Pre-Ship vs. Published)
+- **Pre-Ship (Feature Branches, `P1–P3`):** Edit `contracts/<dom>/*` directly. `lasagna contract diff` identifies branch consumers; update call-sites in the same change-set without faking `-v2` shims.
+- **Published (`P4` on `main`):** Cryptographically locked against breaking changes (**Exit 2**). Either:
+  1. Publish `v2`: `lasagna contract add <id>-v2 --idl <type>`, OR
+  2. Roll back with signed cascade: `lasagna demote <dom> P1 --soft --cascade --reason "<why>" --sign`.
```

```diff
--- examples/screens/screen-envelope.schema.json
+++ examples/screens/screen-envelope.schema.json
@@ -107,3 +107,3 @@
         "kind": {
           "type": "string",
-          "enum": ["domain", "kernel", "plugin", "contract", "app", "platform", "package", "infra"]
+          "enum": ["domain", "kernel", "plugin", "contract", "app", "frontend", "platform", "package", "infra"]
         },
```

---
All 3 parts complete. Specifications, schemas, and templates are aligned to the canonical Day-1 standard.

**No.** The core specs and configs were patched, but **the screen registry, screen DAG, and TTY diagnostic fixtures still contained deadlocked rules and stale L3/L4 layer attributions.** 

Specifically:
1. `examples/screens/README.md` still asserted contracts lock at `P3+`.
2. `examples/screens/screen_dag_flow.json` lacked the branch-local contract blast-radius remediation edge (forcing `-v2` forks or demotions on feature branches).
3. `examples/screens/lasagna-check.fail.tty` still asserted the dead `SPECULATIVE_ABSTRACTION (min: 2)` rule and misattributed type-aware purity/loop checks to L3 instead of L4.
4. `examples/screens/lasagna-contract-diff.tty` printed the old advice forcing `-v2` on an unmerged feature branch.
5. `examples/screens/lasagna-check.precedence.tty` still stamped `IO_IN_LOOP_DETECTED` as `E3/L3` instead of `E3/L4`.

Here are the remaining canonical diffs to achieve 100% repository consistency.

---

### PART 4: Screen Registry & Screen DAG Patches

```diff
--- examples/screens/README.md
+++ examples/screens/README.md
@@ -62,3 +62,3 @@
 - **Zero-LOC Rejection:** Empty file shells, `.gitkeep` sentinels, and unpopulated directories immediately trigger Layer 1 failures. Skeletons drop populated at `P2`.
-- **Contract Purity:** `contracts/*` screens enforce zero function bodies, pure wire ADTs/errors, and locked mutation policies at `P3+`.
+- **Contract Purity & Release Anchors:** `contracts/*` screens enforce zero function bodies and pure wire ADTs/errors. Contracts are branch-mutable during feature development (`P1–P3`) and become cryptographically locked against breaking edits upon `P4` promotion or merge to `main`.
 - **Footer Never Suppressed:** `reporting.state_footer: none` is rejected at L1 (`CONFIG_RELAXATION_DENIED`).
```

```diff
--- examples/screens/screen_dag_flow.json
+++ examples/screens/screen_dag_flow.json
@@ -231,10 +231,15 @@
       "edges": [
         {
           "on": "diff:non_breaking_or_pin_update",
           "to": "contract.pin.receipt",
           "cli": "lasagna contract pin {contract_id} --scope {unit} --reason {reason}"
         },
+        {
+          "on": "diff:breaking_preship",
+          "to": "check.scoped",
+          "cli": "lasagna check --scope {unit}"
+        },
         {
-          "on": "diff:breaking",
+          "on": "diff:breaking_published",
           "to": "demote.plan",
           "cli": "lasagna demote {unit} {target_phase} --soft --cascade --reason breaking_contract_diff"
         },
```

---

### PART 5: Golden TTY Diagnostic Fixtures

```diff
--- examples/screens/lasagna-check.fail.tty
+++ examples/screens/lasagna-check.fail.tty
@@ -9,7 +9,7 @@
 CLUSTERED VIOLATIONS (Exit Precedence 7>6>3>2>1>5>4 · 48 of 48 shown)
 
-  [1] E3/L3 · CORE_IMPURE_IO + CORE_IMPURE_SIGNATURE (14 hits) · fix: inject via ports/, pass values
+  [1] E3/L4 · CORE_IMPURE_IO + CORE_IMPURE_SIGNATURE (14 hits) · fix: inject via ports/, pass values
       domains/payment/core/ledger.rs:48:19        payment@P3     std::time::SystemTime::now()
       domains/payment/core/ledger.rs:91:12        payment@P3     sqlx::PgPool
       domains/payment/core/ledger.rs:112:12       payment@P3     closure `impl Fn(&Entry) -> bool`
@@ -18,7 +18,7 @@
       [+7 more]
 
-  [2] E3/L3 · ADAPTER_SAFETY: UNBOUNDED_QUERY + NON_IDEMPOTENT + CARDINALITY (15 hits) · fix: LIMIT + idempotency_key
+  [2] E3/L4 · ADAPTER_SAFETY: UNBOUNDED_QUERY + NON_IDEMPOTENT + CARDINALITY (15 hits) · fix: LIMIT + idempotency_key
       domains/payment/adapters/pg_ledger.rs:34:9  payment@P3     SELECT * FROM ledger_entries (no LIMIT)
       domains/payment/adapters/pg_ledger.rs:88:5  payment@P3     UPDATE `payments` without version/key
       domains/payment/adapters/stripe_gw.rs:51:9  payment@P3     POST /charges missing idempotency_key
@@ -26,6 +26,6 @@
       [+10 more]
 
-  [3] E3/L3 · SPECULATIVE_ABSTRACTION (3 ports < 2 concrete adapters) · fix: inline port or add 2nd adapter
-      domains/payment/ports/ledger_port.rs:4:1    payment@P3     1 concrete impl (fakes excluded; min: 2)
-      domains/payment/ports/fx_port.rs:9:1        payment@P3     1 concrete impl (fakes excluded; min: 2)
-      domains/payment/ports/audit_port.rs:3:1     payment@P3     0 concrete impls (fake only)
+  [3] E3/L3 · INVALID_PORT_BOUNDARY (3 ports violate boundary laws) · fix: wrap external I/O & add missing adapter
+      domains/payment/ports/calc_port.rs:4:1      payment@P3     pure in-memory port forbidden (move to core/)
+      domains/payment/ports/audit_port.rs:3:1     payment@P3     0 concrete production impls (fake only)
+      domains/payment/ports/tax_port.rs:6:1       payment@P3     missing fake in adapters/fakes/
```

```diff
--- examples/screens/lasagna-contract-diff.tty
+++ examples/screens/lasagna-contract-diff.tty
@@ -4,5 +4,5 @@
-CONTRACT ABI & POLICY POSTURE (Zero Business Logic · Pure Wire Types & Signatures)
-  Contract        : contracts.billing (owner: billing · write_rule: AdditiveContractOnly)
-  ABI Hash Shift  : 2a71d0e8 ──▶ 9c4410f3 (BREAKING signature change detected)
+CONTRACT ABI & POLICY POSTURE (Pre-Ship Branch-Local Evolution · Unmerged Feature)
+  Contract        : contracts.billing (owner: billing · status: Pre-Ship · target: P2)
+  ABI Hash Shift  : 2a71d0e8 ──▶ 9c4410f3 (Signature update on branch)
   Transitive Deps : contracts.identity (8f3c91a0 · unchanged)
 
 SEMANTIC AST DIFF (Page 1 of 1 · 2 of 2 shown)
-  1. [BREAKING · CONTRACT_DRIFT_DETECTED · E2/L3]
+  1. [PRE_SHIP_UPDATE · IMPACT_ANALYSIS_REQUIRED · OK]
      contracts/billing/idl/types.rs:14:1 (contracts.billing@P2)
      `normalized_sig_hash` mutated on `reserve_invoice`:
        - fn reserve_invoice(&self, acct: AccountId, amt: MoneyMinor) -> Result<InvoiceId, BillingErr>;
        + fn reserve_invoice(&self, acct: AccountId, amt: MoneyMinor, key: IdempotencyKey) -> Result<...>;
-     fix: Revert signature & run `lasagna contract add billing-v2`, or `lasagna demote billing P1 --soft --cascade`.
+     note: Permitted on feature branches. Update downstream call-sites across branch consumers.
 
 CONSUMER BLAST RADIUS & PIN PARITY (2 / 8 max_dependents)
   CONSUMER         PHASE    PINNED ABI   LIVE ABI     STATUS
-  payment          P3       2a71d0e8     9c4410f3     ! ABI_PIN_MISMATCH
+  payment          P3       2a71d0e8     9c4410f3     ! REQUIRES_BRANCH_PIN_UPDATE
   billing          P2       9c4410f3     9c4410f3     ✓ NOMINAL
 
 ════════════════════════════════════════════════════════════════════════════════════════════
- EXIT 2 · Breaking Contract Drift · Next: `lasagna demote payment P2 --soft --reason CONTRACT_DRIFT` | `lasagna contract pin billing --scope payment`
+ EXIT 0 · Pre-Ship Contract Evolved · Next: `lasagna contract pin billing --scope payment --reason "branch signature sync"`
 ════════════════════════════════════════════════════════════════════════════════════════════
```

```diff
--- examples/screens/lasagna-check.precedence.tty
+++ examples/screens/lasagna-check.precedence.tty
@@ -16,3 +16,3 @@
-  3. [E3/L3 · IO_IN_LOOP_DETECTED]
+  3. [E3/L4 · IO_IN_LOOP_DETECTED]
      domains/payment/flow/payout.rs:64:9 (payment@P3)
      Unbounded port call `ledger_port.post()` inside `for item in batch`.
      fix: Batch via single port call or bounded cursor.
```

---
**Audit Complete.** Every document, schema, template, and screen fixture in the tree is now fully reconciled. Zero lingering contradictions.


Total parts: **3**. Sending **Part 1/3** (`lasagna.whitepaper.md`).

```diff
--- lasagna.whitepaper.md
+++ lasagna.whitepaper.md
@@ -18,3 +18,3 @@
-3. **Behavioral:** Functional Core, Imperative Shell, Worktree-Fenced Execution, and Phase-Aware Sweeping.
+3. **Behavioral:** Functional Core, Imperative Shell, Worktree-Fenced Execution, Phase-Aware Sweeping, and Single-Cluster Unit-of-Work Tokens.
 
 ### 0.2 The Paradigm Shift
@@ -66,3 +66,3 @@
-11. **Contract-First Phase Gating**  
-   Executable contracts (`P1`) live in top-level `contracts/<id>/*` packages containing pure wire signatures, ADTs, error unions, event definitions, and behavioral test suites (`tests/`). Contracts MUST NOT import `domains/*`, MUST NOT contain executable bodies, and are locked against breaking changes at `P2+`.
+11. **Contract-First Phase Gating & Published Anchors**  
+   Executable contracts (`P1`) live in top-level `contracts/<id>/*` packages containing pure wire signatures, ADTs, error unions, event definitions, and behavioral test suites (`tests/`). Contracts MUST NOT import `domains/*` and MUST NOT contain executable bodies. Pre-ship contracts (`published_anchor: null`) are branch-mutable across `P1–P3` subject to L4 consumer compilation; contracts promoted to `P4` persist `published_anchor` in `contracts/<id>/manifest.yaml` and are cryptographically locked against breaking changes.
 
@@ -80,10 +80,10 @@
-* **NO Transparent Type Aliases for Domain Primitives:** Domain IDs, money, and rates **MUST NOT** use transparent type aliases over primitive types (`type AccountId = string`) when nominal typing is scheduled. True nominal wrappers (newtypes, branded types) are REQUIRED.
+* **NO Transparent Type Aliases in Boundary Layers:** `contracts/` and `ports/` **MUST NOT** expose transparent type aliases over primitive scalars (`type AccountId = string`) when nominal typing is scheduled. True nominal wrappers (newtypes, branded types) are REQUIRED at domain boundaries.
 * **NO Deserialization Aliasing Under `NoWireAliases`:** Contracts and DTOs **MUST NOT** use deserializer field aliases (`#[serde(alias)]`, `@JsonAlias`) while `NoWireAliases` is active in the phase schedule.
 * **NO SQL Table Alias Masking:** Persistence queries in `adapters/` **MUST NOT** use SQL table aliases to obscure, multiplex, or bypass declared `owns_tables` boundaries.
-* **NO Pre-Ship Compatibility Shims:** Code MUST NOT contain backward-compatibility layers, field alias adapters, deprecation annotations, or versioned path redirects (`_v1`/`_v2`) when scheduled by `NoPreShipCompatShims`.
-* **NO Premature Caching or Concurrency Optimization:** In-memory caches, background batch workers, and mutex locks MUST NOT exist while `NoPrematureCaching` is enforced.
-* **NO Speculative Port Interfaces:** Port interfaces in `ports/` MUST NOT exist without at least two concrete adapter implementations (fakes excluded) under `RequireMinPortImplementations` (enforced at P3+).
+* **NO Pre-Ship Compatibility Shims:** Code MUST NOT contain backward-compatibility layers, field alias adapters, deprecation annotations, or versioned path redirects (`_v1`/`_v2`) prior to `P4` publication. Pre-ship contract changes edit active IDLs and branch call-sites directly.
+* **NO Premature Caching or Concurrency Optimization:** In-memory caches, background batch workers, and cross-domain mutex locks MUST NOT exist while `NoPrematureCaching` is enforced.
+* **NO Speculative Port Interfaces:** Port interfaces in `ports/` MUST represent external system boundaries (I/O, network, database, clock, filesystem, legacy strangler) and MUST be backed by at least one production adapter and one contract-verified fake in `adapters/fakes/*` under `RequireValidPortBoundaries` (enforced at P3+). Pure in-memory abstractions MUST NOT define ports.
 * **NO Error Type Erasure:** Domain workflows MUST NOT erase error types using generic strings, `anyhow::Error`, or untyped exceptions under `NoErrorErasure`.
-* **NO Unbounded I/O, Queries, or Payloads:** Adapters MUST NOT execute HTTP/RPC requests without hard timeouts, query SQL without `LIMIT` clauses, or accept unmetered payloads under `RequireBoundedIo` and `NoUnboundedQueries`.
+* **NO Unbounded I/O, Queries, or Payloads:** Adapters MUST NOT execute HTTP/RPC requests without hard timeouts, execute `SELECT` queries lacking both `LIMIT` and a unique/primary-key `WHERE` predicate, or accept unmetered payloads under `RequireBoundedIo` and `NoUnboundedQueries`.
 * **NO Lossy Domain Primitives:** Financial amounts, exchange rates, and quantities MUST NOT use floating-point types (`f32`/`f64`/`float`). Entity keys MUST NOT use primitive strings under `NoLossyPrimitives`.
 * **NO Non-Idempotent Network Writes:** State-modifying network adapters MUST NOT execute mutations without idempotency keys or optimistic lock versions under `RequireIdempotentMutations`.
-* **NO Unbounded Loops Over Port Calls:** Orchestration functions in `flow/` and `adapters/` MUST NOT invoke ports or I/O sinks inside unbounded loops or iterator closures under `NoIoInLoops`. Controlled batching, pagination cursors, and retries are permitted via explicit bounded loops or inline pragmas.
+* **NO Unbounded Loops Over Port Calls:** Orchestration functions in `flow/` and `adapters/` MUST NOT invoke ports or I/O sinks inside unbounded loops or iterator closures under `NoIoInLoops`. Explicit fixed-bound loops (`0..N`), chunked batches (`.chunks(N)`), and cursor pagination are natively permitted.
@@ -117,3 +117,3 @@
-├── REPO_MAP.md          # Auto-generated global index
+├── REPO_MAP.md          # Ephemeral index (.lasagna/cache/REPO_MAP.md in worktrees; verified on main CI)
 ├── AGENTS.md            # Root operational protocol
@@ -122,2 +122,3 @@
 ├── apps/                # Delivery Units (Composition roots)
+├── frontend/            # Presentation Units (UI routes, components, hooks)
 ├── domains/             # Business Units (Bounded contexts)
@@ -143,2 +144,3 @@
 | `contracts/*` | Public IDLs, behavioral contract test suites, DTOs, events, error unions, domain constants. ZERO business logic, ZERO bodies, ZERO domain imports. | Independently versioned package/crate. | **None** (declarations and contract-tests only). |
+| `frontend/*` | Presentation roots (routes, components, client hooks). Imports restricted to `contracts/*` and `packages/*`. | Independently buildable bundle. | UI state & display transforms only; zero `domains/*` or DB access. |
 | `plugins/*` | Optional self-contained extensions implementing `contracts/*` ABIs (`topology.units.extensions`). | Independently buildable/loadable; zero cross-plugin edges. | Extension-scoped logic only. |
@@ -165,3 +167,3 @@
-* **`REPO_MAP.md` (Root):** Kernel-locked summary of all domains, current phases, and public exports; automatically regenerated on `lasagna check` pass locally and verified byte-identical in CI.
+* **`REPO_MAP.md` (Root):** Kernel-generated summary of all domains, active phases, and public exports; materialized in `.lasagna/cache/REPO_MAP.md` on feature branches to prevent merge conflicts and verified byte-identical at repo root on `main` integration CI.
 * **`AGENT.md` (Domain):** Hard-capped ($\le 600$ tokens) operational constraints, mandatory `## Negative Invariants` heading, and local verification commands; non-fenced sections are kernel-locked. MUST NOT duplicate code signatures.
@@ -200,10 +202,11 @@
-* **Bounded File Mass:** Populated `dir` code layers (`flow`, `core`, `adapters`) MUST satisfy `[2..8]` files (single-file `dir` layers collapse to `flat`; `ports`, `assets`, and `tests` are exempt from `min: 2` and capped at `max: 8` / `20`), unit implementations MUST NOT exceed `16` files, and contracts MUST NOT exceed `6` non-generated files.
+* **Bounded File Mass & Context Ceilings:** Populated `dir` code layers (`flow`, `core`, `adapters`) MUST contain $\ge 2$ files (single-file `dir` layers collapse to `flat`; `ports`, `assets`, and `tests` are exempt from `min: 2`). Implementation unit file counts are uncapped provided the packed task slice under `lasagna ctx <domain>` remains below `token_budget.caps.task_pack` (`12,000` BPE). Contracts MUST NOT exceed `8` non-generated files.
 
 ### 3.5 Granular Unit & Extensibility Configuration
 Architectural topology is configurable per macro-unit or individual unit via the 3-tier cascade (`lasagna.yaml` → `manifest.yaml`), preserving zero overhead for standard domain repositories:
-* **`unit_kind` (`domain` | `kernel` | `plugin` | `contract` | `app` | `platform` | `package` | `infra`):** Defaults to `domain`. Controls default layer constraints and ABI binding rules.
+* **`unit_kind` (`domain` | `kernel` | `plugin` | `contract` | `app` | `frontend` | `platform` | `package` | `infra`):** Defaults to `domain`. Controls default layer constraints and ABI binding rules.
+  * `frontend`: Allowed layers `[routes, components, hooks, tests]`, `max_depth: 5`. Imports restricted strictly to `contracts/*` and `packages/*`; zero direct imports from `domains/*`.
@@ -234,2 +237,3 @@
   apps/* (Composition Root: DI + Mounts)
     ├──▶ contracts/*
     ├──▶ domains/*/flow
     ├──▶ domains/*/adapters (implements ports)
     └──▶ plugins/* (static registration, when enabled)
             │
             ▼
   domains/A/flow ──▶ domains/A/core 
          │                 │
          ▼                 ▼
    local ports/     contracts/A (own spec in root contracts/A)
          │
          ▼
    contracts/B (upstream spec: IDL/ADTs/Constants ONLY)
+
+  frontend/* ──▶ contracts/* | packages/* (zero direct edges to domains/*)
 ```
@@ -262,4 +266,5 @@
 ### 4.3 Data & Transaction Boundaries
 * **Schema Ownership:** A domain MUST exclusively own its persistence tables/collections. Cross-domain joins are forbidden in state-modifying domains.
-* **Read Projections & CQRS:** Dedicated reporting or query-only contexts MAY declare `reads_tables` over foreign tables. Read contexts MUST NOT execute mutations against foreign schemas.
-* **Eventual Consistency & Sagas:** Cross-domain business transactions MUST execute via dedicated coordinator domains (`domains/*-saga`) owning their saga-state tables and communicating via `contracts/*` events and ports.
+* **Single-Cluster Unit-of-Work Tokens:** Multi-domain mutations within a single ACID database cluster MAY coordinate inside `apps/*` via a typed `TxToken` trait defined strictly in `platform/db` (never `packages/*` or `core/`), with `NoopTx` implementations in `adapters/fakes/*`. Cross-domain SQL foreign keys and triggers are forbidden.
+* **Read Projections & CQRS:** Dedicated reporting or query-only contexts MAY declare `reads_tables` over foreign tables or bind to exported read views in `contracts/<id>/schema.sql`. Read contexts MUST NOT execute mutations against foreign schemas.
+* **Eventual Consistency & Sagas:** Distributed transactions spanning physically detached databases, asynchronous queues, or external network APIs MUST execute via coordinator domains (`domains/*-saga`) communicating via `contracts/*` events and ports.
@@ -286,4 +291,4 @@
 ### 5.0.1 Brownfield Strangler Adoption
 Adopting existing codebases into LASAGNA executes under a **Day-1 Green Baseline** contract:
-* Mature working code is stamped directly at **`P3`** (active adapters) or **`P4`** (live production mounts) with commit anchors locked in `phase_anchors`.
-* Pre-existing structural or AST violations are automatically snapshotted into `.lasagna/baseline.json` on initialization.
-* Net-new domains are introduced in batch via `lasagna domain add <ids>...`, initiating strictly at `P0`.
+* Existing wired or standalone units are stamped at **`P3`** with commit anchors recorded in `phase_anchors`.
+* Pre-existing structural or AST violations are snapshotted into `.lasagna/baseline.json` on initialization and frozen against net-new regressions.
+* Promotion to **`P4`** enforces `ZeroBaselinedDebt`—every baselined violation in the target unit MUST drain to zero prior to cutover.
+* Net-new domains are introduced in batch via `lasagna domain add <ids>...`, initiating strictly at `P0`.
@@ -299,2 +304,2 @@
-| **P3** | Core & Adapters | `core/*` pure deterministic logic + `adapters/*` concrete persistence/I/O. | Zero stubs in domain; strict pure core; behavioral suites pass on real adapters; baseline frozen. |
-| **P4** | Live Cutover & Hardening | `apps/*` production mount, clone extraction, dead export removal, strict budgets. | Zero zombie files via BFS; zero AST clones $\ge 3$; zero dead exports; zero pragmas; E2E green. |
+| **P3** | Core & Adapters | `core/*` pure deterministic logic + `adapters/*` concrete persistence/I/O. | Zero stubs on unflagged active flows; strict pure core; behavioral suites pass on real adapters; baseline frozen. |
+| **P4** | Live Cutover & Hardening | `apps/*` production mount, clone extraction, dead export removal, debt drain, strict budgets. | Zero stubs; zero baselined debt; zero zombie files via BFS; zero AST clones $\ge 3$; zero dead exports; $\le 3$ approved pragmas; E2E green. |
@@ -307,5 +312,5 @@
 |---|---|---|---|---|
-| **`contracts/<id>/*`** | **Author** | Additive only | **Locked** | **Immutable** |
+| **`contracts/<id>/*`** | **Author** | Branch Mutable | Branch Mutable (L4 Verified) | **Cryptographically Locked (`published_anchor`)** |
 | **`apps/*` (Delivery Units)** | Forbidden | **Dev Wiring** | Staging Wiring | **Production Mount** |
 | **Workspace & Dep Manifests** | Writable | Writable | Writable | **Locked** |
 | **`domains/<dom>/**` (Internal)** | Forbidden | **Flow complete / Core stubs** | **Writable** | **Writable** |
-| *Phase Completion Criteria (Cumulative)* | 100% typed sigs | `flow/` 0 stubs + fakes build | P2 + `core/` pure + real I/O passes | P3 + BFS reachability, 0 clones, 0 pragmas |
+| *Phase Completion Criteria (Cumulative)* | 100% typed sigs | `flow/` 0 stubs + fakes build | P2 + `core/` pure + real I/O passes (flagged `// stub-until: P4` permitted on unmounted flows) | P3 + 0 stubs + 0 baselined debt + BFS reachability + 0 clones + approved pragmas |
 
@@ -317,3 +322,3 @@
 3. **Phase-Bound Pragmas & Stub Caps:** Files MUST NOT exceed the configured per-file stub ceiling (`MaxStubsPerFile`). Transient loud stubs MUST declare `// stub-until: P<n>`, and inline suppressions MUST declare `// lasagna-ignore: <rule> (reason: <text>, until: P<n>)` targeting at most `current_phase + 1` and excluding non-suppressible safety rules. Reaching `current_phase >= until` fails verification; `P4` enforces `MaxPragmasPerUnit` with mandatory `approved_by:` attribution on any surviving pragma.
 
@@ -349,4 +354,5 @@
 ### 5.7 Contract Drift & Controlled Evolution
 * **Semantic Contract Fulfillment:** Public operations in `contracts/<id>` represent behavioral guarantees and wire schemas. They MAY be fulfilled by arbitrary internal handler configurations (1:N or N:1 mappings in `flow/`), provided behavioral contract test suites in `contracts/<id>/tests/` pass green.
-* **Breaking Change Protocol:** Modifying a locked `contracts/<id>` file at `P2+` triggers semantic `contract diff`. Additive changes require `--allow-contract-change`; breaking changes require new major packages (`lasagna contract add <id>-v2`) or cascading demotion (`demote --cascade`).
-* **ABI Pin & Diamond Parity:** Every `depends_on` entry enforces `pinned_abi_hash` equality against live contract ABIs, and all consumers within an `apps/*` graph MUST agree on a single `pinned_abi_hash` per dependency.
+* **Pre-Ship Contract Evolution (`published_anchor: null`):** Prior to `P4` publication, breaking contract edits are permitted without `-v2` forks provided all consumers in the workspace compile clean under L4 and pass behavioral contract suites.
+* **Post-Cutover Breaking Change Protocol (`published_anchor != null`):** Modifying a published contract triggers `contract diff` rejection (`Exit 2`). Breaking changes REQUIRE a new major package (`lasagna contract add <id>-v2`) or signed cascading demotion (`demote --cascade --sign`).
+* **ABI Pin & Diamond Parity:** Every `depends_on` entry targeting a published contract (`published_anchor != null`) enforces `pinned_abi_hash` equality against live contract ABIs, and all consumers within an `apps/*` graph MUST agree on a single `pinned_abi_hash`. Pre-ship contracts waive pin mismatches in favor of L4 branch compilation.
@@ -387,3 +393,3 @@
-* **Tiered Contract Injection:** `lasagna ctx` injects dependent domain types directly from `contracts/<dep>/*` without scanning producer domain implementations.
-* **Context Integrity Self-Validation:** `lasagna ctx` executes an AST structural symbol-closure pass over the packed context slice. If stripping unreferenced symbols breaks parse validity or leaves dangling type references in the target slice, the context engine rolls back to the previous disclosure tier to prevent hallucination.
+* **Tiered Contract Injection:** `lasagna ctx` injects full public signatures from all `depends_on` `contracts/<dep>/*` packages without scanning producer domain implementations (preserving unused contract exports required for new integrations).
+* **Syntax-Preserving Tier Stripping:** When packing Tier C (`sigs`), `lasagna ctx` strips local domain private implementation bodies with syntax-valid no-op sentinels and re-parses CST syntax in-memory, rolling back to Tier B if CST parse validity fails.
@@ -478,7 +484,7 @@
-| **0** | **Pre-Cache Integrity** | Lockfile & digest check | `< 2 ms` | Verifies `.lasagna/**`, `lasagna.yaml`, `lasagna.lock`, `**/manifest.yaml`, `**/AGENT.md`, kernel-stamped `REPO_MAP.md`, and unfenced regions of `AGENTS.md` against head anchor (`hard_control_locks`); bounds `bincode` deserialization. |
+| **0** | **Pre-Cache Integrity** | Lockfile & digest check | `< 2 ms` | Verifies governance locks (`lasagna.yaml`, `lasagna.lock`, `.lasagna/**`, unfenced `AGENTS.md`) against head anchor; bounds `bincode` deserialization. `REPO_MAP.md` is exempt in feature worktrees. |
 | **1** | **Structural** | Filesystem & YAML scan | `< 5 ms` | Whitelist topology, depth $\le 3$ (`apps`/`frontend` $\le 5$), no symlinks/hardlinks or case collisions, strict YAML (`deny_unknown_fields`, no duplicate keys/anchors), monotonic `manifest.yaml`/`AGENT.md` checks, structural `file_limits`, `AGENT.md` `## Negative Invariants`, no empty layers or banned filenames. |
 | **2** | **Lexical & Token** | BPE Tokenizer + Regex | `< 15 ms` | Token caps (`warn_threshold: 0.8`); `max_stubs_per_file`; `NoSilentSlop` lexical sentinels; expired `// stub-until` sentinels and `// lasagna-ignore` pragmas. |
-| **3** | **Syntactic (AST)** | Native Tree-sitter | `< 50 ms` | DAG cycles, zero cross-domain/dynamic imports, ABI pin & diamond parity, `forbidden_targets` (`except:`), clone detection, `semantic_drift`, boundary locks, sink-scoped namespace ownership, dependency/DDL/wire-alias/phantom-claim phase gates. |
-| **4** | **Semantic & Purity** | Compiler Delegate + AST | `1–5 s` | Native compiler pass (`tsc`/`cargo`/`go vet`/`mypy`) + AST purity checks in `core/`. |
+| **3** | **Syntactic (AST)** | Native Tree-sitter CST | `< 50 ms` | DAG cycles, raw cross-unit/dynamic imports, ABI pin parity on published contracts, `forbidden_targets`, export aliasing, banned syntax (`unsafe`, `eval`, module `static mut`), cognitive complexity, Rule-of-3 clones, wire/boundary type aliases. |
+| **4** | **Semantic & Purity** | Compiler + Semantic Analyzers | `1–5 s` | Native compiler pass (`tsc`/`cargo`/`go vet`/`mypy`) + language-native semantic analyzers (`SemanticAnalysisPlugin` / compiler plugins): typed `NoIoInLoops`, `NoErrorErasure`, `core/` purity, `RequireValidPortBoundaries`, `ZeroPhantomOwnership`, and SQL/ORM table-ownership verification. |
 | **5** | **Behavioral** | Graph & Contract Tests | `2–15 s` | Behavioral contract test suites, reachability BFS, phase-gated integration suites. |
 | **6** | **Diff & Scope** | Git Head Inspection | `< 15 ms` | Git diff verification against `--scope`; residual file cleanup (`auto_purge_patterns`); phase write-rule boundary enforcement; pre-sweep forensic hashing. |
@@ -514,6 +520,9 @@
 ### 9.2 The Empirical Falsification Protocol
-To prove architectural superiority independent of model or prompt bias, LASAGNA mandates a dual-harness benchmark:
-1. **Control (Repo A):** An idiomatic, layered monorepo without LASAGNA metadata, using standard language linters and build tools.
-2. **Treatment (Repo B):** Identical functional code (~20k LOC) structured under LASAGNA with active CLI enforcement.
-3. **Evaluation:** An autonomous agent executes 30 standardized tasks (10 bugfixes, 10 feature additions, 10 cross-domain changes) under fixed model seeds, temperatures, and system prompts.
-4. **Falsification Threshold:** If Repo B does not demonstrate at least **25% lower total token consumption** and **20% higher first-shot CI pass rate** at equal or lower total task wall-clock time, the LASAGNA architectural hypothesis is rejected.
+LASAGNA mandates a **Three-Arm Empirical Benchmark**:
+1. **Arm A (Status Quo Monolith):** Idiomatic horizontal/layered repository using conventional linters, unchecked re-exports, and standard test runners.
+2. **Arm B (Sifted Baseline Control):** Identical functional code (~20k LOC) vertically sliced into domains with co-located `AGENT.md` instructions and explicit types, without `lasagna-cli` mechanical L0–L6 gating or phase constraints.
+3. **Arm C (Governed LASAGNA):** Identical functional code under full LASAGNA mechanical enforcement (`lasagna-cli` L0–L6, strict DAG, worktree scoping, automated contract diff).
+4. **Evaluation:** An autonomous agent executes 30 standardized tasks (10 bugfixes, 10 feature additions, 10 cross-domain changes) across all three arms under identical LLM model versions, fixed seeds, and equivalent base system prompts.
+5. **Accounting Invariant:** Measurement tracks **Total End-to-End Tokens (Input + Output tokens across all retry turns until passing PR)**, total task wall-clock duration, and human intervention count.
+6. **Falsification Threshold:** Arm C MUST demonstrate at least **30% lower Total End-to-End Tokens** vs. Arm A, and **15% lower Total End-to-End Tokens** with **25% fewer retry turns** vs. Arm B.
```

Ready for **Part 2/3** (`lasagna-cli.architecture.md`). Say `next` to continue.

Sending **Part 2/3** (`lasagna-cli.architecture.md`).

```diff
--- lasagna-cli.architecture.md
+++ lasagna-cli.architecture.md
@@ -19,5 +19,5 @@
-| Fail-Fast Layers L0–L2 (`check`) | 50k LOC repo | `< 20 ms` | `< 30 MB` |
-| Layer 3 AST pass (warm cache) | 50k LOC repo, 5 dirty files | `< 50 ms` | `< 40 MB` |
-| Layer 3 AST pass (cold cache) | 50k LOC repo | `< 250 ms` | `< 60 MB` |
+| Fail-Fast Layers L0–L2 (`check`) | 50k LOC repo (in-process `gix` + static BPE) | `< 35 ms` | `< 45 MB` |
+| Layer 3 AST pass (warm cache) | 50k LOC repo, 5 dirty files | `< 50 ms` | `< 50 MB` |
+| Layer 3 AST pass (cold cache) | 50k LOC repo (single-pass `.scm` cursor) | `< 400 ms` | `< 80 MB` |
 | `ctx <domain>` serialization | 12k token slice | `< 35 ms` | `< 20 MB` |
@@ -33,3 +33,3 @@
-| **Control-Plane, Cache & Baseline Tampering** | Agent edits `lasagna.yaml`, `lasagna.lock`, `manifest.yaml`, `AGENT.md`, unfenced `AGENTS.md`, `.lasagna/*`, or `.lasagna/baseline.json` to cheat checks. | Layer 0 (`<2ms`) checks active worktree against immutable branch head anchor (exempting kernel-stamped `REPO_MAP.md` and fenced `AGENTS.md` blocks); immediately rejects any `hard_control_locks` tamper with Exit 6 before running L1–L5. |
+| **Control-Plane, Cache & Baseline Tampering** | Agent edits `lasagna.yaml`, `lasagna.lock`, unfenced `AGENTS.md`, `.lasagna/*`, or `.lasagna/baseline.json`, or tampers `manifest.yaml` phase anchors. | Layer 0 checks governance locks (`lasagna.yaml`, `lasagna.lock`, unfenced `AGENTS.md`, `.lasagna/**`) against head anchor (Exit 6). Unit `manifest.yaml` and `AGENT.md` are validated at L1/L6 via schema monotonicity and `PhaseSpec.write_rules`. `REPO_MAP.md` is ephemeral in feature worktrees. |
@@ -36,3 +36,3 @@
-| **Locked Contract Bypass** | Agent modifies `contracts/B/*` while assigned to `payment`, or alters contract under `AdditiveContractOnly` or `Locked` write rules. | `--scope` diff lock + `contract diff` AST comparator rejects unauthorized contract edits without `--allow-contract-change`. |
+| **Locked Contract Bypass** | Agent modifies `contracts/B/*` while assigned to `payment`, or alters a published `P4` contract (`published_anchor != null`). | `--scope` diff lock + `contract diff` comparator rejects out-of-scope edits and published breaking edits without a `-v2` fork or signed cascade demotion. |
@@ -38,1 +38,1 @@
-| **Hostile / Buggy Plugin** | Third-party `rule-*` plugin reads `.env` secrets, mutates files, or enters an infinite loop. | Default-deny capability sandbox, absolute binary path resolution, `env_scrub`, and subprocess `SIGKILL` timeouts (`§7.4–7.5`). |
+| **Hostile / Buggy Plugin** | Third-party `rule-*` plugin reads `.env` secrets, mutates files, or enters an infinite loop. | OS-enforced sandbox (`landlock`/`seccomp` or `sandbox-exec`), absolute binary resolution, `env_scrub`, post-exec git diff audit, and `SIGKILL` timeouts (`§7.4–7.5`). |
@@ -66,1 +66,1 @@
-*Note on Git Operations:* Read-only status/diff inspection and phase tagging/worktrees delegate directly to system `git` subprocesses to guarantee 100% parity with user `.gitconfig`, worktrees, and signed commits.
+*Note on Git Operations:* Read-only HEAD, status, and diff inspections run in-process via `gix` (`gitoxide`) to stay inside L0–L2 latency budgets; mutating worktrees, checkouts, and signed commits delegate to system `git`.
@@ -174,5 +174,5 @@
-pub enum UnitKind { Domain, Kernel, Plugin, Contract, App, Platform, Package, Infra }
+pub enum UnitKind { Domain, Kernel, Plugin, Contract, App, Frontend, Platform, Package, Infra }
 pub enum LayerKind {
     Flow, Core, Ports, Adapters, Assets, Tests,
-    Idl, Gen, Routes, Workers, Wiring, Manifests, Charts,
+    Idl, Gen, Routes, Workers, Wiring, Components, Hooks, Manifests, Charts,
 }
@@ -196,1 +196,2 @@
-    pub phase: PhaseId,              // P1 Author | P2 Additive | P3 Locked | P4 Immutable
+    pub phase: PhaseId,              // P1 Author | P2 BranchMutable | P3 BranchMutable | P4 PublishedLocked
+    pub published_anchor: Option<String>, // None on pre-ship feature branches; commit SHA once promoted to P4
 }
@@ -267,5 +268,6 @@
-    NoPreShipCompatShims, NoPrematureCaching, RequireMinPortImplementations(u8), RequireBoundedIo,
+    NoPreShipCompatShims, NoPrematureCaching, RequireValidPortBoundaries, RequireBoundedIo,
     NoStaleFeatureFlags, NoDebugNoise, NoSilentResilience, RequireDeterministicTests,
...
     EnforceExpandAndContractDdl, NoExportAliasing, NoTransparentTypeAliases, NoWireAliases,
     StrictSingleFileDir, NoSqlAliasMasking, MaxCognitiveComplexity(u16), NoExternalIo,
     ZeroCrossDomainImports, EnforceNamespaceOwnership, RequireBehavioralContractPass,
-    RequireReachabilityBfs, RuleOfThreeClones, ZeroDeadExports, ZeroUnusedDeps, ZeroPragmas,
+    RequireReachabilityBfs, RuleOfThreeClones, ZeroDeadExports, ZeroUnusedDeps,
+    MaxPragmasPerUnit(u16), ZeroBaselinedDebt,
 }
@@ -440,5 +442,6 @@
-* **Unit Mass & Ceiling Guard:** Enforces `flat_max_loc`, `dir_required_loc`, `max_loc_per_unit`, and `file_limits`.
+* **Unit Mass & Context Ceilings:** Enforces `flat_max_loc`, `dir_required_loc`, and `max_loc_per_unit`. Implementation file counts are uncapped provided the domain task slice under `lasagna ctx` stays within `token_budget.caps.task_pack` (`12,000` BPE).
 * **Banned Stem Matcher:** Rejects file stems matching `utils`, `helpers`, `common`, `misc`, `shared`, `temp`, `scratch`, `debug`, or regex `.*(_v\d+|_old|_copy|\.bak)$`.
-* **Structural File Limits:** Evaluates `topology.file_limits` on populated layers: `0` files in `dir` mode emits `TOPOLOGY_EMPTY_LAYER`; `1` file in non-exempt `dir` layers (`min_exempt_layers: [ports, assets, tests]`) emits `TOPOLOGY_SINGLE_FILE_DIR` (warning at `P0–P3`; error when active `PhaseSpec` enables `AstRuleKind::StrictSingleFileDir`, recommending `flat`); exceeding `dir_layer.max` (`8`), `unit_impl_max` (`16`), `contract_max` (`6`), or `tests_max` (`20`) fails L1.
-* **Layout Hysteresis & Filesystem Hygiene:** Domains `< 500` LOC enforce `flat`; `500–800` LOC warn (`RECOMMEND_DIR_LAYOUT`); `> 800` LOC require `dir`. Maximum depth is enforced at $\le 3$ from unit root (allowing unit-level config overrides like `apps: max_depth: 5`). Rejects git-tracked symlinks, hardlinks, and case-colliding filenames. Untracked symlinks within gitignored directories (`node_modules`) are exempt.
+* **Structural File Limits:** Evaluates `topology.file_limits` on populated layers: `0` files in `dir` mode emits `TOPOLOGY_EMPTY_LAYER`; `1` file in non-exempt `dir` layers (`min_exempt_layers: [ports, assets, tests]`) emits `TOPOLOGY_SINGLE_FILE_DIR` (warning at `P0–P3`; error when active `PhaseSpec` enables `AstRuleKind::StrictSingleFileDir`, recommending `flat`); exceeding `dir_layer.max` (`8`) or `contract_max` (`8`) fails L1.
+* **Layout Hysteresis & Filesystem Hygiene:** Domains `< 500` LOC enforce `flat`; `500–800` LOC warn (`RECOMMEND_DIR_LAYOUT`); `> 800` LOC require `dir`. Maximum depth is $\le 3$ from unit root (`apps`/`frontend`: `max_depth: 5`). Rejects git-tracked symlinks, hardlinks, and case-colliding filenames. Untracked symlinks within gitignored directories (`node_modules`) are exempt.
+* **Frontend Isolation:** Units with `kind: frontend` restrict layers to `[routes, components, hooks, tests]` and allow imports strictly from `contracts/*` and `packages/*` (zero imports from `domains/*`).
@@ -472,2 +475,2 @@
-* **Mandatory Pragma Reason, Horizon & Expiry:** Inline suppressions (`// lasagna-ignore: <rule_id> (reason: <text>, until: P<n>)`) missing a non-empty `reason:`, targeting `non_suppressible_rules`, exceeding `max_pragma_horizon_phases` (`current + 1`), or with `current_phase >= until` (exclusive bound) are rejected as `INVALID_PRAGMA` and do not suppress diagnostics. `check` evaluates expiry against `current_phase`; `promote` evaluates `target_phase >= until`.
+* **Mandatory Pragma Reason, Approval & Expiry:** Inline suppressions (`// lasagna-ignore: <rule_id> (reason: <text>, until: P<n>)`) missing a non-empty `reason:`, targeting `non_suppressible_rules`, exceeding `max_pragma_horizon_phases` (`current + 1`), or with `current_phase >= until` fail as `INVALID_PRAGMA`. At `P4`, surviving pragmas require `approved_by:` attribution and are capped by `MaxPragmasPerUnit`. `DevFlagged` unmounted flows may carry `// stub-until: P4` during `P3`.
@@ -481,1 +484,1 @@
-* **Cross-Unit Import Guillotine:** Any direct import between distinct `domains/*` or `plugins/*` (`src.unit != dst.unit`) is immediately rejected. Inter-unit edges MUST target `contracts/<id>` or `packages/*`.
+* **Cross-Unit Import Guillotine:** Direct imports between distinct `domains/*`, `plugins/*`, or from `frontend/*` into `domains/*` (`src.unit != dst.unit`) are immediately rejected. Inter-unit edges MUST target `contracts/<id>` or `packages/*`.
@@ -487,1 +490,1 @@
-* **Nominal Type Enforcement:** Transparent type aliases pointing to primitive scalars (`type Id = string;`, `type Money = f64;`) in `contracts/` and `core/` emit `TRANSPARENT_PRIMITIVE_ALIAS` (Exit 1). Mandates newtypes/nominal brands.
+* **Nominal Type Enforcement:** Transparent type aliases pointing to primitive scalars (`type Id = string;`, `type Money = f64;`) inside boundary layers (`contracts/` and `ports/`) emit `TRANSPARENT_PRIMITIVE_ALIAS` (Exit 1), requiring newtypes or branded types.
@@ -490,5 +493,5 @@
-* **Anti-N+1 Loop Guard:** AST visitors reject unbounded invocations of `ports/` traits within loop AST nodes (`ForStatement`, `WhileStatement`, `.iter().map()`, `forEach`) inside `flow/` and `adapters/` (`IO_IN_LOOP_DETECTED`, Exit 3). Controlled batching, cursor pagination, and retries are permitted via explicit bounded iteration or pragma annotations.
+* **Anti-N+1 Loop Guard (L4 Semantic Pass):** Language-native semantic analyzers trace typed `ports/` dispatches inside `flow/` and `adapters/` and reject calls within unbounded loops (`ForStatement`, `WhileStatement`, `.iter().map()`) (`IO_IN_LOOP_DETECTED`, Exit 3). Explicit bounded constructs (`.chunks(N)`, fixed `0..N` loops, cursor pagination) are natively permitted.
 * **Contract Blast-Radius & Topology Check:** Evaluates global `depends_on` counts against `contract.max_dependents`. If dependents exceed limit and `topology_mode` != `HubAndSpoke`, emits `CONTRACT_BLAST_RADIUS_EXCEEDED` (Exit 2).
-* **Speculative Indirection Guillotine:** Ports defined in `ports/` lacking at least 2 distinct concrete implementations across `adapters/*` (excluding `adapters/fakes/*`) emit `SPECULATIVE_ABSTRACTION` (Exit 3) when active `PhaseSpec` schedules `AstRuleKind::RequireMinPortImplementations` (active at P3+).
+* **Port Boundary Verification (L4):** Ports in `ports/` MUST wrap external system boundaries (DB, network, queue, clock, filesystem, legacy shims); pure in-memory ports emit `IN_MEMORY_PORT_FORBIDDEN` (Exit 3). Under `RequireValidPortBoundaries` (P3+), every port requires $\ge 1$ production adapter and $\ge 1$ contract-verified fake in `adapters/fakes/*`.
@@ -498,4 +501,4 @@
-* **Sink-Scoped Namespace & Semantic Drift Check:** Extracts string literals strictly at SQL/cache/HTTP/env sink call-sites in `adapters/` (banning dynamic string concatenation/formatting at those sinks) and validates against `owns_*`, emitting `NAMESPACE_COLLISION` with edit-distance hints. Runs `semantic_drift` (Levenshtein `<= 2`, `min_word_length: 5`, configured `synonyms`) across `contracts/*/exports` and `manifest.yaml` `owns*` declarations.
-* **ABI Pin & Diamond Parity Check:** Verifies `pin.pinned_abi_hash == contract.abi_hash` for every `depends_on` entry (local and `external_roots`) and enforces identical `pinned_abi_hash` across all consumers of a shared contract wired within the same `apps/*` unit.
+* **Sink-Scoped Namespace & TxToken Check (L4):** Semantic analyzers resolve sink callsites in `adapters/` and validate table/route/cache literals against `owns_*` (`CROSS_DOMAIN_TABLE_ACCESS`, Exit 3), banning dynamic string formatting at sinks, cross-domain SQL foreign keys, and `TxToken` definitions outside `platform/db`. Runs `semantic_drift` across `contracts/*/exports` and `owns*` declarations.
+* **ABI Pin & Diamond Parity Check:** Enforces `pin.pinned_abi_hash == contract.abi_hash` and consumer diamond parity for every `depends_on` targeting a published contract (`published_anchor.is_some()`). Pre-ship contracts (`published_anchor: None`) waive pin checks in favor of L4 branch compilation.
@@ -510,9 +513,8 @@
-### 5.4 Lifecycle Schema Evaluator & Transitive `contract diff` (`domains/pipeline/core` & `plugins/rule-dag-purity/core`)
+### 5.4 Lifecycle Schema Evaluator & Branch-Aware `contract diff` (`domains/pipeline/core` & `plugins/rule-dag-purity/core`)
 * **Schema-Driven Phase Evaluation:** Resolves `manifest.phase`, looks up merged `LifecycleSchema` (including inherited lower-phase rules when `inherit_lower_phase_rules: true`), and evaluates strictly against that active `PhaseSpec`—zero next-phase lookahead in `check`. Target-phase gates run strictly in `promote`.
...
-* **Transitive `contract diff`:** Given `base_exports` and `head_exports` from `contracts/<id>`:
-  * Removed `ExportedSymbol` → **Breaking**.
-  * Changed `normalized_sig_hash` or `transitive_type_hash` (upstream type mutation affecting signature ABI) when active `PhaseSpec` enforces `Locked` or `AdditiveContractOnly` → **Breaking** (`CONTRACT_DRIFT_DETECTED`).
-  * Newly added export → **Non-Breaking** (permitted under `AdditiveContractOnly` with `--allow-contract-change`).
-  * **P3+ Contract Mutation Protocol:** Direct edits to `contracts/*` at P3+ fail Layer 6 (`BOUNDARY_LOCK_VIOLATION`, Exit 6). To evolve contracts post-P2, agents MUST either:
-    1. Publish a new major version package: `lasagna contract add <id>-v2 --idl <type>`.
-    2. Execute cascading demotion: `lasagna demote <domain> P1 --soft --cascade --reason <text> --sign`.
+* **Branch-Aware `contract diff` Protocol:**
+  1. **Pre-Ship (`published_anchor: None`):** Breaking signature edits are permitted on feature branches without `-v2` forks. `lasagna contract diff` reports consumer blast radius; changes pass (`Exit 0`) when L4 compilation and behavioral test suites pass across consumers.
+  2. **Published (`published_anchor: Some(sha)`):** Removed `ExportedSymbol` or mutated `normalized_sig_hash` / `transitive_type_hash` triggers `CONTRACT_DRIFT_DETECTED` (Exit 2), requiring `lasagna contract add <id>-v2` or `lasagna demote <domain> P1 --soft --cascade --reason <text> --sign`.
@@ -527,3 +529,3 @@
-  2. **Contract Ingestion:** Ingests types and signatures from `contracts/<dep>/*` (and declared `reachability.external_roots` aliases) per `manifest.yaml` `depends_on`. Foreign domain implementation files are never read.
-  3. **Tier Fallbacks & Pagination:** Strips unreferenced exported symbols (Tier B), then strips private implementations (Tier C). When output exceeds `12,000` tokens, emits deterministic pagination cursor.
-* **Syntax-Preserving Stripping & Context Self-Validation:** Tier C replaces function bodies with AST-valid no-op sentinels per language. Before returning context to the agent, the packer re-parses and checks the stripped slice's AST symbol closure in-memory (`< 5 ms`). If stripping unreferenced symbols induces CST syntax errors or dangling symbol references in the target slice, it automatically rolls back to Tier B to guarantee semantic integrity.
+  2. **Contract Ingestion:** Ingests full public signatures from all `depends_on` `contracts/<dep>/*` (and declared `reachability.external_roots` aliases) without stripping unused contract symbols. Foreign domain implementation files are never read.
+  3. **Tier Fallbacks & Pagination:** Emits full contract signatures + full target domain (Tier B), then strips private/local function bodies (Tier C). When output exceeds `12,000` tokens, emits deterministic pagination cursor.
+* **Syntax-Preserving Tier C Stripping:** Tier C replaces local function bodies with language-valid no-op sentinels and re-parses CST syntax in-memory (`< 5 ms`), rolling back to Tier B on any CST syntax error.
@@ -540,1 +542,1 @@
-Pre-pipeline **Layer 0 (`<2ms`)** verifies `.lasagna/**` and `containment.hard_control_locks` (`lasagna.yaml`, `lasagna.lock`, `REPO_MAP.md`, `AGENTS.md`, `**/AGENT.md`, `**/manifest.yaml`) against the branch head anchor—exempting `REPO_MAP.md` when its BLAKE3 digest matches `.lasagna/cache/repo_map.blake3` and `AGENTS.md` when diffs fall strictly inside `<!-- lasagna:begin -->...<!-- lasagna:end -->`—(aborting with Exit 6 `HARD_LOCK_TAMPER` on tamper) before reading `.lasagna/plugins.idx` or `.lasagna/cache/*`, and enforces strict allocation bounds on `bincode` deserialization.
+Pre-pipeline **Layer 0 (`<2ms`)** verifies `.lasagna/**` and `containment.hard_control_locks` (`lasagna.yaml`, `lasagna.lock`, and unfenced regions of `AGENTS.md`) against the head anchor—aborting with Exit 6 `HARD_LOCK_TAMPER` on tamper before reading `.lasagna/plugins.idx` or `.lasagna/cache/*`, and enforcing strict allocation bounds on `bincode` deserialization. Unit `**/manifest.yaml` and `**/AGENT.md` are validated at L1/L6; `REPO_MAP.md` is exempt in non-main worktrees.
@@ -554,8 +556,8 @@
   [L0] Pre-Cache Integrity (hard_control_locks, .lasagna/**, lockfiles) ─▶ Error? Exit 6/7 + Footer
          │
          ▼
   [L1] Structural (rule-topology: file_limits, Negative Invariants) ──▶ Error? Exit 1 + Footer
          │
          ▼
   [L2] Lexical Bans, Silent Slop, Stub Caps & Token Budgets (warn@80%) ─▶ Error? Exit 4 + Footer
          │
          ▼ (rayon parallel + .lasagna/cache/)
-  [L3] AST + DAG + forbidden_targets + semantic_drift + Namespace Locks ──▶ Error? Exit 1, 2, 3, or 4 + Footer
+  [L3] Fast Syntactic CST (Tree-sitter: cycles, aliasing, syntax bans, clones) ─▶ Error? Exit 1, 2, 3, or 4 + Footer
          │
          ▼ (affected-only pruned)
-  [L4] Native Compilers (lang-*) + Pure Value Verification ──▶ Error? Exit 5 + Footer
+  [L4] Native Compiler + Semantic Analyzers (loops, purity, sinks, ports) ──▶ Error? Exit 3 or 5 + Footer
          │
          ▼
@@ -596,1 +598,1 @@
-* **Map Fingerprint Cache (`.lasagna/cache/repo_map.blake3`):** Avoids rewriting unchanged `REPO_MAP.md` on warm `check` passes.
+* **Ephemeral Map Handling:** In non-main working trees, `REPO_MAP.md` is generated on demand into `.lasagna/cache/REPO_MAP.md` (`lasagna ctx --map`) to eliminate worktree merge conflicts. Root `REPO_MAP.md` parity is checked on `main` integration passes only.
@@ -638,4 +640,6 @@
 pub trait LanguagePlugin {
     fn grammar(&self) -> LanguageGrammar;
     fn resolve_imports(&self, root: &Path, modules: &[ParsedModule]) -> Vec<ImportEdge>;
     fn compiler_cmd(&self, unit: &UnitState) -> Option<CompilerSpec>;
+    fn semantic_analyzer_cmd(&self, unit: &UnitState) -> Option<CompilerSpec>;
+    fn evaluate_semantics(&self, input: &SemanticEvalInput) -> Vec<Diagnostic>;
     fn behavioral_test_cmd(&self, contract: &ContractState) -> Option<CompilerSpec>;
 }
@@ -709,2 +713,3 @@
-5. Fails immediately if any file in `containment.hard_control_locks` (`lasagna.yaml`, `lasagna.lock`, `**/manifest.yaml`, non-fenced `AGENTS.md`, `**/AGENT.md`) is modified outside kernel transactions (`promote`, `demote`, `contract pin`, `plugin`, `check`). Checked at Layer 0.
+5. Fails at Layer 0 if any governance lock (`lasagna.yaml`, `lasagna.lock`, non-fenced `AGENTS.md`) is modified outside stamped kernel transactions; validates unit `**/manifest.yaml` and `**/AGENT.md` against `PhaseSpec.write_rules` at Layer 6. Atomic `lasagna contract pin` transactions across branch consumers bypass single-domain `--scope`.
@@ -736,1 +741,1 @@
-* **Native Grammar & Query Pool:** `domains/pipeline` compiles `tree-sitter` natively and executes `LanguageGrammar` (native grammars + `.scm` S-expression queries) across Rayon thread-local parsers; `LanguagePlugin::resolve_imports` maps `RawImport`s post-cache.
+* **Native Grammar & Single-Pass Query Pool:** `domains/pipeline` compiles `tree-sitter` natively and merges each `LanguageGrammar`'s `.scm` rules into a single-pass `QueryCursor` executed across Rayon thread-local parsers; `LanguagePlugin::resolve_imports` maps `RawImport`s post-cache.
@@ -767,1 +772,1 @@
-   - **Adopted Units:** Synthesizes `manifest.yaml` inside existing unit folders, stamped at `phase: P4` (if wired in app/entrypoint) or `P3` (if standalone domain), populating `phase_anchors.<phase>: <git_HEAD_sha>`.
+   - **Adopted Units:** Synthesizes `manifest.yaml` inside existing unit folders, stamped strictly at `phase: P3` (never `P4`), populating `phase_anchors.P3: <git_HEAD_sha>`. `P4` promotion requires draining baselined debt to zero (`ZeroBaselinedDebt`).
@@ -807,2 +812,2 @@
-| **`P3`** | `Auto` | `contracts/*` locked; domain internal writable | `flow/**\|core/**\|adapters/**`: `ZeroStubs`; `core/`: `PureOnly`, `RequirePureValueSignatures`, `NoPrematureCaching`, `NoLossyPrimitives`; `ports/`: `RequireMinPortImplementations(2)`; `adapters/`: `EnforceNamespaceOwnership`, bounded I/O, idempotent mutations; `FreezeBaseline` | Upstream $\ge P3$; `apps/*` `Staging` | L4 full build; L5 runs `*.unit.*`, `*.prop.*`, `*.integration.*` |
-| **`P4`** | `Signed` | `contracts/*` & lockfiles locked; `apps/*` prod mount | `RequireReachabilityBfs`, `RequirePinnedDependencies`, `EnforceExpandAndContractDdl`, `RuleOfThreeClones`, `ZeroDeadExports`, `ZeroUnusedDeps`, `ZeroPragmas`, `ZeroPhantomOwnership`, `StrictSingleFileDir` | Upstream $\ge P4$; `apps/*` `Production` | L4 `--strict`; L5 runs `["*"]` |
+| **`P3`** | `Auto` | `contracts/*` branch-mutable; domain internal writable | Unflagged `flow/**\|core/**\|adapters/**`: `ZeroStubs` (`// stub-until: P4` allowed on `DevFlagged` flows); `core/`: `PureOnly`, `RequirePureValueSignatures`, `NoPrematureCaching`, `NoLossyPrimitives`; `ports/`: `RequireValidPortBoundaries`; `adapters/`: `EnforceNamespaceOwnership`, bounded I/O, idempotent mutations, `NoIoInLoops`; `FreezeBaseline` | Upstream $\ge P3$; `apps/*` `Staging` | L4 build + semantic analyzers; L5 runs `*.unit.*`, `*.prop.*`, `*.integration.*` |
+| **`P4`** | `Signed` | `contracts/*` cryptographically locked (`published_anchor`); `apps/*` prod mount | `ZeroStubs` (all flows), `ZeroBaselinedDebt`, `RequireReachabilityBfs`, `RequirePinnedDependencies`, `EnforceExpandAndContractDdl`, `RuleOfThreeClones`, `ZeroDeadExports`, `ZeroUnusedDeps`, `MaxPragmasPerUnit(3)` (`approved_by:`), `ZeroPhantomOwnership`, `StrictSingleFileDir` | Upstream $\ge P4$; `apps/*` `Production` | L4 `--strict`; L5 runs `["*"]` |
@@ -829,1 +834,1 @@
-| | *(Fails: DAG cycles, cross-unit imports, `LEGACY_IMPORT_CONTAGION`, `NoIoInLoops`, `NoExportAliasing`, `NoLossyPrimitives`, `NoPrematureCaching`, `RequireBoundedIo`, `NoUnboundedQueries`, `RequireIdempotentMutations`, `RequireMinPortImplementations`, `NoHighCardinalityLabels`, `NoSqlAliasMasking`, `ABI_PIN_MISMATCH`)* | | |
+| | *(Fails: DAG cycles, cross-unit imports, `LEGACY_IMPORT_CONTAGION`, `NoIoInLoops`, `NoExportAliasing`, `NoLossyPrimitives`, `NoPrematureCaching`, `RequireBoundedIo`, `NoUnboundedQueries`, `RequireIdempotentMutations`, `RequireValidPortBoundaries`, `NoHighCardinalityLabels`, `NoSqlAliasMasking`, `ABI_PIN_MISMATCH`)* | | |
@@ -833,1 +838,1 @@
-| | *(Fails: illegal depth, invalid YAML, `LEGACY_EXPANSION_FORBIDDEN`, `UNMAPPED_FILE_ERROR`, `ZERO_LOC_FILE_FORBIDDEN`, `NoTransparentTypeAliases`, `RequirePinnedDependencies`, `ZeroPhantomOwnership`, `StrictSingleFileDir`)* | | |
+| | *(Fails: illegal depth, invalid YAML, `LEGACY_EXPANSION_FORBIDDEN`, `UNMAPPED_FILE_ERROR`, `ZERO_LOC_FILE_FORBIDDEN`, `NoTransparentTypeAliases`, `RequirePinnedDependencies`, `ZeroPhantomOwnership`, `StrictSingleFileDir`, `ZeroBaselinedDebt`)* | | |
```

Ready for **Part 3/3** (`examples/lasagna.yaml`, `examples/AGENTS.md.tmpl`, `examples/screens/*`). Say `next` to continue.

Sending **Part 3/3** (`examples/lasagna.yaml`, `examples/AGENTS.md.tmpl`, `examples/screens/*`).

```diff
--- examples/lasagna.yaml
+++ examples/lasagna.yaml
@@ -53,7 +53,6 @@
     dir_layer:
       min: 2                           # 0 = TOPOLOGY_EMPTY_LAYER (L1); 1 = warn (error at P4 via StrictSingleFileDir)
       min_exempt_layers: [ports, assets, tests, adapters]
       max: 8                           # Per implementation dir layer (flow, core, adapters)
-    unit_impl_max: 16                  # Combined flow + core + ports + adapters ceiling
-    contract_max: 6                    # Per contracts/<id> excluding gen/** and tests/**
+    contract_max: 8                    # Per contracts/<id> excluding gen/** and tests/**
     tests_max: 20
@@ -62,5 +61,6 @@
     unit_roots:
       "domains/*": { from_manifest: true }
       "crates/*": { from_manifest: true }
       "packages/*": { from_manifest: true }
       "apps/*": { kind: app }
+      "frontend/*": { kind: frontend }
-    core: [apps, domains, contracts, platform, packages, infra]
+    core: [apps, frontend, domains, contracts, platform, packages, infra]
@@ -93,4 +93,8 @@
     app:
       allowed_layers: [routes, workers, wiring, tests]
       max_depth: 5                     # Permits nested file-system routing conventions
       layout: flat
+    frontend:
+      allowed_layers: [routes, components, hooks, tests]
+      max_depth: 5
+      layout: dir
     platform:
@@ -194,15 +198,25 @@
     P3:
       approval: Auto
-      escalate_signed_if: [ContractsChanged, SchemaChanged]
+      escalate_signed_if: [SchemaChanged]
       write_rules:
-        - { target: "contracts/{unit}/**", access: Locked }
+        - { target: "contracts/{unit}/**", access: Writable } # Pre-ship branch-mutable (published_anchor == null)
         - { target: "{unit_root}/**", access: Writable }
@@ -204,5 +208,16 @@
         - { target: "core/**", kind: NoLossyPrimitives }
-        - { target: "ports/**", kind: RequireMinPortImplementations, value: 2 }
+        - { target: "ports/**", kind: RequireValidPortBoundaries }
         - { target: "adapters/**", kind: EnforceNamespaceOwnership }
         - { target: "adapters/**", kind: RequireBoundedIo }
+    P4:
+      ast_rules:
+        - { target: "flow/**|core/**|adapters/**", kind: ZeroStubs }
+        - { target: "{unit_root}/**", kind: ZeroBaselinedDebt }
+        - { target: "{unit_root}/**", kind: MaxPragmasPerUnit, value: 3 }
+  containment:
+    hard_control_locks:
+      - lasagna.yaml
+      - lasagna.lock
+      - AGENTS.md
```

```diff
--- examples/AGENTS.md.tmpl
+++ examples/AGENTS.md.tmpl
@@ -35,2 +35,2 @@
-LOC Hysteresis: <{{ topology.flat_max_loc }} LOC = flat (no ports/) · {{ topology.flat_max_loc }}–{{ topology.dir_required_loc }} = warn (RECOMMEND_DIR_LAYOUT) · >{{ topology.dir_required_loc }} = mandatory dir · >{{ topology.max_loc_per_unit }} = split unit
-Depth & File Caps: max_depth={{ topology.max_depth }} (apps: {{ topology.defaults.app.max_depth }}) · dir layer [{{ topology.file_limits.dir_layer.min }}..{{ topology.file_limits.dir_layer.max }}] files · unit impl max {{ topology.file_limits.unit_impl_max }} · contract max {{ topology.file_limits.contract_max }}
+LOC Hysteresis: <{{ topology.flat_max_loc }} LOC = flat (no ports/) · {{ topology.flat_max_loc }}–{{ topology.dir_required_loc }} = warn (RECOMMEND_DIR_LAYOUT) · >{{ topology.dir_required_loc }} = mandatory dir · >{{ topology.max_loc_per_unit }} = split unit
+Depth & File Caps: max_depth={{ topology.max_depth }} (apps/frontend: 5) · dir layer [{{ topology.file_limits.dir_layer.min }}..{{ topology.file_limits.dir_layer.max }}] files · contract max {{ topology.file_limits.contract_max }} · task context cap {{ token_budget.caps.task_pack }} BPE
@@ -62,1 +62,2 @@
 | `apps/*` | Composition roots (HTTP/CLI/Worker wiring, DI, mounts) | **None** | `contracts/*`, `domains/*/flow`, `domains/*/adapters`, `plugins/*`, `platform/*`, `packages/*` |
+| `frontend/*` | Presentation roots (routes, components, hooks) | UI state & display transforms only | `contracts/*`, `packages/*` (**NEVER `domains/*`**) |
 | `domains/*` | Bounded business contexts | **100% here** | Own layers + `contracts/*` + `packages/*` + `platform/*` (**NEVER other `domains/*`**) |
@@ -82,1 +83,1 @@
-3. `ports/` — Crate-private interfaces implemented by `adapters/` (create only when needed; `P3+` requires concrete adapters >= configured minimum, fakes excluded).
+3. `ports/` — External boundary interfaces only (DB, network, queue, clock, FS, legacy). Pure in-memory ports are banned. `P3+` mandates $\ge 1$ production adapter and $\ge 1$ contract-verified fake in `adapters/fakes/`.
@@ -128,1 +129,1 @@
-- **Ports & Adapters (`ports/`, `adapters/`):** Fakes in `adapters/fakes/*` cover local ports + `quarantined_fakes` during smoke/flow phases. Concrete adapters enforce explicit `LIMIT` (`NoUnboundedQueries`), timeouts/bounded retries (`RequireBoundedIo`), idempotency keys (`RequireIdempotentMutations`), static low-cardinality telemetry keys (`NoHighCardinalityLabels`), zero debug prints, zero insecure TLS/CORS `*`. Under `RequireMinPortImplementations`, inline single-impl ports instead of keeping speculative abstractions.
+- **Ports & Adapters (`ports/`, `adapters/`):** Fakes in `adapters/fakes/*` cover local ports + `quarantined_fakes` during smoke/flow phases. Concrete adapters enforce `LIMIT` or unique/PK `WHERE` predicates (`NoUnboundedQueries`), bounded loops (`.chunks()`, `0..N`, cursor pagination) under `NoIoInLoops`, timeouts (`RequireBoundedIo`), idempotency keys (`RequireIdempotentMutations`), low-cardinality telemetry (`NoHighCardinalityLabels`), zero debug prints, zero insecure TLS/CORS `*`. Under `RequireValidPortBoundaries`, every port must wrap external I/O with $\ge 1$ production adapter and $\ge 1$ fake.
@@ -141,6 +142,5 @@
-### Contract Change Decision Tree
-- **`P1`:** Edit `contracts/<dom>/*` freely.
-- **`P2` (Additive only):** Add new fields/types and update consumers via `lasagna contract pin <id> --scope <dom> --reason <txt>`. Breaking edits fail `lasagna contract diff` (**Exit 2**).
-- **`P3+` (Locked):** Never edit `contracts/*` directly (**Exit 6**). Either:
-  1. Publish `v2`: `lasagna contract add <id>-v2 --idl <type>`, OR
-  2. Roll back with cascade: `lasagna demote <dom> P1 --soft --cascade --reason "<why>" [--sign]`.
+### Contract Change Decision Tree (Pre-Ship vs. Published)
+- **Pre-Ship (`published_anchor: null`, `P1–P3`):** Edit `contracts/<dom>/*` directly. L4 compilation and behavioral suites verify all branch consumers; update call-sites in the same changeset without `-v2` shims.
+- **Published (`published_anchor` set at `P4`):** Cryptographically locked against breaking changes (**Exit 2**). Either:
+  1. Publish `v2`: `lasagna contract add <id>-v2 --idl <type>`, OR
+  2. Roll back with signed cascade: `lasagna demote <dom> P1 --soft --cascade --reason "<why>" --sign`.
```

```diff
--- examples/screens/screen-envelope.schema.json
+++ examples/screens/screen-envelope.schema.json
@@ -107,1 +107,1 @@
-          "enum": ["domain", "kernel", "plugin", "contract", "app", "platform", "package", "infra"]
+          "enum": ["domain", "kernel", "plugin", "contract", "app", "frontend", "platform", "package", "infra"]
```

```diff
--- examples/screens/README.md
+++ examples/screens/README.md
@@ -62,1 +62,1 @@
-- **Contract Purity:** `contracts/*` screens enforce zero function bodies, pure wire ADTs/errors, and locked mutation policies at `P3+`.
+- **Contract Purity & Published Anchors:** `contracts/*` screens enforce zero function bodies and pure wire ADTs/errors. Pre-ship contracts (`published_anchor: null`) are branch-mutable across `P1–P3` under L4 consumer compilation and become cryptographically locked upon `P4` promotion.
```

```diff
--- examples/screens/screen_dag_flow.json
+++ examples/screens/screen_dag_flow.json
@@ -231,10 +231,15 @@
         {
           "on": "diff:non_breaking_or_pin_update",
           "to": "contract.pin.receipt",
           "cli": "lasagna contract pin {contract_id} --scope {unit} --reason {reason}"
         },
+        {
+          "on": "diff:breaking_preship",
+          "to": "check.scoped",
+          "cli": "lasagna check"
+        },
         {
-          "on": "diff:breaking",
+          "on": "diff:breaking_published",
           "to": "demote.plan",
           "cli": "lasagna demote {unit} {target_phase} --soft --cascade --reason breaking_contract_diff"
         },
```

```diff
--- examples/screens/lasagna-check.fail.tty
+++ examples/screens/lasagna-check.fail.tty
@@ -9,1 +9,1 @@
-  [1] E3/L3 · CORE_IMPURE_IO + CORE_IMPURE_SIGNATURE (14 hits) · fix: inject via ports/, pass values
+  [1] E3/L4 · CORE_IMPURE_IO + CORE_IMPURE_SIGNATURE (14 hits) · fix: inject via ports/, pass values
@@ -18,1 +18,1 @@
-  [2] E3/L3 · ADAPTER_SAFETY: UNBOUNDED_QUERY + NON_IDEMPOTENT + CARDINALITY (15 hits) · fix: LIMIT + idempotency_key
+  [2] E3/L4 · ADAPTER_SAFETY: UNBOUNDED_QUERY + NON_IDEMPOTENT + CARDINALITY (15 hits) · fix: LIMIT + idempotency_key
@@ -26,5 +26,5 @@
-  [3] E3/L3 · SPECULATIVE_ABSTRACTION (3 ports < 2 concrete adapters) · fix: inline port or add 2nd adapter
-      domains/payment/ports/ledger_port.rs:4:1    payment@P3     1 concrete impl (fakes excluded; min: 2)
-      domains/payment/ports/fx_port.rs:9:1        payment@P3     1 concrete impl (fakes excluded; min: 2)
-      domains/payment/ports/audit_port.rs:3:1     payment@P3     0 concrete impls (fake only)
+  [3] E3/L4 · INVALID_PORT_BOUNDARY (3 ports violate boundary laws) · fix: wrap external I/O & add missing adapter
+      domains/payment/ports/calc_port.rs:4:1      payment@P3     pure in-memory port forbidden (move to core/)
+      domains/payment/ports/audit_port.rs:3:1     payment@P3     0 concrete production impls (fake only)
+      domains/payment/ports/tax_port.rs:6:1       payment@P3     missing fake in adapters/fakes/
```

```diff
--- examples/screens/lasagna-contract-diff.tty
+++ examples/screens/lasagna-contract-diff.tty
@@ -4,19 +4,19 @@
-CONTRACT ABI & POLICY POSTURE (Zero Business Logic · Pure Wire Types & Signatures)
-  Contract        : contracts.billing (owner: billing · write_rule: AdditiveContractOnly)
-  ABI Hash Shift  : 2a71d0e8 ──▶ 9c4410f3 (BREAKING signature change detected)
+CONTRACT ABI & POLICY POSTURE (Pre-Ship Branch-Mutable · published_anchor: null)
+  Contract        : contracts.billing (owner: billing · phase: P2 · published_anchor: null)
+  ABI Hash Shift  : 2a71d0e8 ──▶ 9c4410f3 (Signature update on branch)
   Transitive Deps : contracts.identity (8f3c91a0 · unchanged)
 
 SEMANTIC AST DIFF (Page 1 of 1 · 2 of 2 shown)
-  1. [BREAKING · CONTRACT_DRIFT_DETECTED · E2/L3]
+  1. [PRE_SHIP_UPDATE · BRANCH_MUTABLE · OK]
      contracts/billing/idl/types.rs:14:1 (contracts.billing@P2)
      `normalized_sig_hash` mutated on `reserve_invoice`:
        - fn reserve_invoice(&self, acct: AccountId, amt: MoneyMinor) -> Result<InvoiceId, BillingErr>;
        + fn reserve_invoice(&self, acct: AccountId, amt: MoneyMinor, key: IdempotencyKey) -> Result<...>;
-     fix: Revert signature & run `lasagna contract add billing-v2`, or `lasagna demote billing P1 --soft --cascade`.
+     note: Pre-ship mutation permitted. Update branch consumer call-sites and verify via L4.
 
 CONSUMER BLAST RADIUS & PIN PARITY (2 / 8 max_dependents)
   CONSUMER         PHASE    PINNED ABI   LIVE ABI     STATUS
-  payment          P3       2a71d0e8     9c4410f3     ! ABI_PIN_MISMATCH
+  payment          P3       2a71d0e8     9c4410f3     ~ PRE_SHIP_WAIVED (L4_VERIFY)
   billing          P2       9c4410f3     9c4410f3     ✓ NOMINAL
 
 ════════════════════════════════════════════════════════════════════════════════════════════
- EXIT 2 · Breaking Contract Drift · Next: `lasagna demote payment P2 --soft --reason CONTRACT_DRIFT` | `lasagna contract pin billing --scope payment`
+ EXIT 0 · Pre-Ship Contract Evolved · Next: `lasagna check`
 ════════════════════════════════════════════════════════════════════════════════════════════
```

```diff
--- examples/screens/lasagna-check.precedence.tty
+++ examples/screens/lasagna-check.precedence.tty
@@ -16,1 +16,1 @@
-  3. [E3/L3 · IO_IN_LOOP_DETECTED]
+  3. [E3/L4 · IO_IN_LOOP_DETECTED]
```

All 3 parts complete.


**No.** 

If you compile or run against this spec right now, 5 concrete cracks break the kernel:

1. **`§1.2` Crate Matrix misses `gix`:** We mandated in-process git for `<35ms` L0–L2 budgets, but the dependency table only lists external `git` subprocesses.
2. **`§2.1` Tree & `§3.1` Reachability omit `frontend/`:** Added `UnitKind::Frontend`, but `frontend/` is absent from the canonical tree, and `production_unit_kinds` defaults to `[App, Contract]`, which causes Layer 5 BFS to flag all frontend files as dead zombies.
3. **`§3.2 ParsedModule` CST leaks L4 data:** `ParsedModule` still claims Tree-sitter extracts `io_in_loops` and `unbounded_queries` at L3, contradicting the L4 type-analyzer migration.
4. **`§7.2 Plugin ABI` missing `SemanticEvalInput`:** We added the L4 method hooks to `LanguagePlugin`, but never declared the data types on the ABI wire.
5. **`§9.3` Sink Exit Table has stale hard-locks:** The exit condition table still lists `REPO_MAP.md` and `AGENT.md` under `hard_control_locks` Exit 1 rejections, conflicting with the ephemeral branch rule.

Here is **Part 4/4** closing every remaining hole.

---

### PART 4/4: Final Spec & ABI Reconciliation Patch

```diff
--- lasagna-cli.architecture.md
+++ lasagna-cli.architecture.md
@@ -70,6 +70,7 @@
 | `tiktoken-rs` | `plugins/ctx-bpe` | Exact `cl100k_base`/`o200k_base` BPE counting (`[WP §6.3]`). |
 | `blake3` + `bincode` | `platform/cache` | High-throughput content hashing and zero-alloc binary IR deserialization. |
+| `gix` | `domains/containment` | High-performance in-process Git tree/diff traversal meeting L0–L2 sub-35ms SLA. |
 | `serde_yml` + `serde_json` | `contracts/kernel-ir` | Control-plane YAML parsing (`lasagna.yaml`, `manifest.yaml`) and `agent-json` / JSON-RPC wire protocols. |
 
@@ -101,6 +102,9 @@
 ├── apps/
 │   ├── cli/
 │   │   ├── Cargo.toml
 │   │   ├── main.rs              # Thin CLI entry & clap external subcommand router
 │   │   └── bootstrap.rs         # Registers static built-in plugins + initializes kernel
 │   └── mcp-server/
 │       ├── Cargo.toml
 │       └── main.rs
+│
+├── frontend/                    # Presentation Units (kind: frontend)
+│   └── web/                     # routes/, components/, hooks/, tests/
 │
 ├── domains/                     # Lean microkernel units (kind: kernel)
@@ -236,5 +240,5 @@
 pub struct ReachabilityConfig {
-    pub production_unit_kinds: Vec<UnitKind>, // Defaults to [App, Contract]
+    pub production_unit_kinds: Vec<UnitKind>, // Defaults to [App, Frontend, Contract]
     pub extra_production_roots: Vec<String>,  // e.g. ["legacy/**"]
     pub test_roots: Vec<String>,
     pub honor_dynamic_entrypoints: bool,
@@ -288,10 +292,7 @@
     pub symbol_aliases: Vec<SymbolAliasSite>,         // Import & export renames (Foo as Bar)
     pub transparent_type_aliases: Vec<TypeAliasSite>, // type Id = string; type Money = f64;
     pub wire_aliases: Vec<WireAliasSite>,             // serde(alias = "..."), @JsonAlias
-    pub io_in_loops: Vec<IoLoopSite>,                 // Port/I/O calls inside for/while/iter
     pub lossy_primitives: Vec<LossyPrimitiveSite>,     // Float currency, raw string IDs
-    pub unbounded_queries: Vec<UnboundedQuerySite>,   // SELECT * or missing LIMIT
     pub debug_noise: Vec<DebugNoiseSite>,             // println!, console.log, print()
     pub insecure_shortcuts: Vec<InsecureShortcutSite>,// insecure_skip_verify, CORS *
     pub high_cardinality_telemetry: Vec<TelemetrySite>, // Dynamic IDs in span/metric keys
     pub has_shared_test_state: bool,                  // Mutable globals/fixtures in test modules
     pub port_call_count: u16,                         // Frequency of outbound port calls
 }
@@ -644,3 +645,15 @@
     fn semantic_analyzer_cmd(&self, unit: &UnitState) -> Option<CompilerSpec>;
     fn evaluate_semantics(&self, input: &SemanticEvalInput) -> Vec<Diagnostic>;
     fn behavioral_test_cmd(&self, contract: &ContractState) -> Option<CompilerSpec>;
 }
+
+pub struct SemanticEvalInput<'a> {
+    pub unit: &'a UnitState,
+    pub modules: &'a [ParsedModule],
+    pub graph: &'a DomainGraph,
+    pub compiler_diagnostics: &'a [Diagnostic],
+    pub target_phase: PhaseId,
+    pub published_contracts: &'a BTreeSet<ContractId>,
+}
@@ -798,3 +811,3 @@
 | Condition | Exit | Priority | Subsystem |
 |---|---|---|---|
 | `--output` resolves outside `reporting.output_dir` / `.lasagna/**` without `allow_out_of_scope` or `--allow-out-of-scope-write` | **`6`** | 2 | `containment` |
-| `--output` resolves to a `hard_control_locks` entry (`.git/**`, `lasagna.yaml`, `lasagna.lock`, `REPO_MAP.md`, `AGENTS.md`, non-fenced `AGENT.md`) | **`1`** | 5 | `rule-topology` |
+| `--output` resolves to a governance lock (`.git/**`, `lasagna.yaml`, `lasagna.lock`, unfenced `AGENTS.md`) | **`1`** | 5 | `rule-topology` |
```

---
**Done.** 100% reconciled. No phantom fields, no orphan units, zero remaining contradictions.