
# LASAGNA: Layered Agentic System Architecture
**Version:** 1.0-draft  
**Status:** Architectural Specification (Zero-Runtime · Language-Agnostic · Contract-Driven)  

> *"Good code has layers. Great agents know which layer to eat."*

---

## 0. Abstract & Core Thesis

### 0.1 Definition
**LASAGNA** (*Layered Agentic System Architecture*) is a zero-runtime software architecture and development protocol designed natively for **multi-agent AI engineering**, **Contract-Driven Development**, and **monorepo-first** scalability. It unifies three orthogonal axes:
1. **Spatial:** Vertical Domain Slicing × Horizontal Responsibility Layers.
2. **Temporal:** Top-Down Progressive Stubbing (default `P0–P7`) burning down explicit loud sentinels strictly along spatial call order (`contracts` → `flow` → `core` → `adapters` → `apps`).
3. **Behavioral:** Functional Core, Imperative Shell with post-execution & workspace containment.

### 0.2 The Paradigm Shift
Classical architectures (MVC, 3-Tier, Clean, DDD) optimize for **human cognitive ergonomics** in long-lived IDEs. AI coding agents operate under radically different constraints: finite context windows, stateless sessions, shell-based traversal (`find`, `rg`, `cat`, `git`), and high probability of contract drift.

LASAGNA shifts the primary optimization target from *human code aesthetics* to **Context Economics** and **Mechanical Verifiability**—minimizing the exact token and navigation cost required for an agent to locate, comprehend, modify, and verify a unit of work without reading the entire repository.

### 0.3 Scope
* **Zero-Runtime:** Production binaries/bundles MUST contain zero imports or runtime dependencies on LASAGNA tooling.
* **Language-Agnostic:** Universal invariants decoupled from language-specific syntax profiles (Rust, TypeScript, Go, Python).
* **Mechanically Enforced:** Rules are governed by CLI static/AST validation, git scope containment, and CI gates—never by passive documentation alone.

---

## 1. Problem Space: The Agentic Entropy Crisis

Deploying autonomous coding agents onto conventional repositories exposes five systemic failure modes:

| Failure Mode | Root Cause in Conventional Repos | Operational Consequence |
|---|---|---|
| **1.1 Context Budget Exhaustion** | Horizontal file grouping (`controllers/`, `services/`, `models/`) scatters one feature across distant paths. | Agents over-read irrelevant domains, saturating context windows and degrading reasoning accuracy. |
| **1.2 Navigation Entropy** | Deep nesting, barrel re-exports (`index.ts`), and implicit DI containers hide call graphs from `rg`/`grep`. | Agents burn tool-call budgets guessing file locations and tracing hidden runtime wiring. |
| **1.3 Contract-to-Impl Drift** | Contracts live in passive docs detached from compiled types and downstream bindings. | Contracts rot immediately; agents break consumers or silently violate invariants. |
| **1.4 Phase Blindness** | Repositories lack lifecycle state awareness per module. | Agents prematurely write DB queries and business logic before system-wide type signatures stabilize, causing cascading rewrites. |
| **1.5 Residual & Orphan Pollution** | Agents lack write-scope containment during panic debugging or refactoring. | Codebases accumulate unreferenced zombie files (`*_v2`, `temp.*`, `debug.*`) and cross-domain boundary leaks. |

---

## 2. Architectural Axioms & Hard Invariants

The key words **MUST**, **MUST NOT**, **REQUIRED**, and **SHOULD** in this specification are to be interpreted as described in RFC 2119.

### 2.1 The Nine Core Axioms

1. **Vertical Domain Ownership**  
   Systems MUST be partitioned primarily by business bounded contexts (`domains/<domain>`), not by technical file roles. Each domain is an autonomous unit of ownership, data, and verification.

2. **Horizontal Layer Stratification**  
   Inside a domain, code MUST be stratified by abstraction and effect boundary (`contract`, `flow`, `core`, `adapters`, `tests`). Empty layers MUST NOT be created solely for structural symmetry.

3. **Context Locality**  
   All artifacts required to understand and test a domain task SHOULD reside within that domain's directory and its explicitly declared public contract dependencies.

4. **Shell-Native Navigability**  
   The filesystem MUST serve as the primary navigation interface. File names MUST explicitly declare their singular responsibility so agents can predict file contents via `find` and `rg` without AST indexing.

5. **Functional Core, Imperative Shell**  
   Domain business logic (`core/`) MUST be deterministic, pure, and side-effect-free. All I/O, network, persistence, and non-deterministic operations MUST be isolated in `adapters/` and composed at `flow/` or `apps/`.

6. **Strict Dependency DAG**  
   Repository dependencies MUST form a Directed Acyclic Graph (DAG). Cross-domain code dependencies are unconditionally prohibited; all inter-domain couplings MUST bind exclusively through independent `contracts/*` crates/packages/repos.

7. **Top-Down Progressive Stubbing**  
   Architectural skeletons MUST compile green from day one using explicit loud stubs (`todo!()`, `Err(NotImplemented)`). Silent failure stubs, dummy success returns, and untyped fallbacks are strictly prohibited.

7. **Contract-First Phase Gating**  
   Executable contracts (`P1`) and compilable scaffolds (`P2`) MUST pass static verification before business implementation (`P3–P5`) is permitted within a domain.

8. **Machine-Readable Control Plane**  
   Domain ownership, active lifecycle phase, explicit dependencies, and context budgets MUST be declared in machine-parseable metadata (`manifest.yaml`) co-located with the domain.

9. **Super-Lean Minimalism**  
   Abstraction MUST follow proven necessity, not speculative anticipation. Localized code duplication across two domains SHOULD be preferred over premature coupling via shared packages.

### 2.2 Absolute Prohibitions (The "Never" List)

To prevent architectural decay, the following patterns are unconditionally forbidden:

* **NO Cross-Domain Imports:** Domain `A` **MUST NOT** import anything from `domains/B/*`. Inter-domain communication targets only isolated `contracts/B/*` packages.
* **NO Framework Leakage in Core:** `core/` **MUST NOT** import web frameworks, ORMs, HTTP clients, filesystem APIs, or environment readers.
* **NO Impure Inversion in Core:** `core/` functions **MUST NOT** accept closures, mutable references to external state, or interface/trait-object ports. `core/` processes pure value data only.
* **NO Dumping-Ground Files:** Generic catch-all filenames (`utils.*`, `helpers.*`, `common.*`, `misc.*`, `shared.*`) **MUST NOT** exist inside domains or packages.
* **NO Barrel-File Masking:** Re-export index files (`index.ts`, `__init__.py` re-exports) **SHOULD NOT** obscure direct module paths from `rg`/grep traversal, except as explicit public domain entry points.
* **NO Unmapped / Orphan Files:** Files outside the declared LASAGNA topology or unreferenced by any valid entry point/test **MUST NOT** persist in the repository.
* **NO Premature Logic in Early Phases:** Business branching, persistence calls, or concrete runtime side effects **MUST NOT** exist inside domains whose `manifest.yaml` phase is `P0`, `P1`, or `P2`.
* **NO Markdown-Only Governance:** Any architectural invariant that cannot be checked by static analysis, AST inspection, compiler checks, or git-diff rules **MUST NOT** be treated as an enforced constraint.


## 3. Spatial Taxonomy: Repository & Domain Topology

LASAGNA enforces a strict **whitelist-only filesystem topology**. Any file residing outside declared spatial units is treated as an architectural violation.

### 3.1 Macro-Unit Classification
A repository MUST be partitioned into at most five top-level unit classes:

```text
repo/
├── REPO_MAP.md          # Auto-generated global index
├── AGENTS.md            # Root operational protocol
├── lasagna.yaml         # Global defaults, profiles & token budgets
├── apps/                # Delivery Units (Composition roots)
├── domains/             # Business Units (Bounded contexts)
├── contracts/           # Independent Contract Crates/Packages/Repos (Public IDLs, ADTs, Interfaces, Constants)
├── platform/            # Technical Units (Observability, security, config)
└── packages/            # Technical Units (Zero-logic primitives & IDLs)
```

| Macro Unit | Ownership Scope | Build & Deploy Autonomy | Business Logic Permitted |
|---|---|---|---|
| `apps/*` | Runtime entry points (HTTP, CLI, Worker, UI) & dependency wiring. | Independently deployable. | **None** (wiring & delivery only). |
| `domains/*` | Single bounded business context, invariants, and data schema. | Independently buildable & testable. | **Yes** (100% localized here). |
| `contracts/*` | Public IDLs, ports, DTOs, events, error unions, and domain constants. | Independently versioned package/crate. | **None** (zero execution bodies/logic). |
| `platform/*` | Cross-cutting infrastructure (logging, telemetry, auth middleware). | Shared technical package. | **None** (infrastructure mechanics only). |
| `packages/*` | Pure primitives (`Result`, `Money`), cross-language IDLs, tooling. | Versioned internal package. | **None** (zero domain rules). |

### 3.2 Micro-Layer Classification (Intra-Domain)
Every domain under `domains/<name>/` MUST organize code exclusively into these five horizontal layers. Unused layers MUST be omitted—empty directories are forbidden.

| Layer | Responsibility | Allowed Contents | Prohibited Contents |
|---|---|---|---|
| `flow/` | Use-case orchestration | Sequencing calls between `core/` and local `ports/`. Branching limited to dispatch/error propagation. | Business calculations, arithmetic rules, raw SQL/HTTP. |
| `core/` | Functional business engine | Pure value-to-value functions, state machines, invariants. | Frameworks, I/O, traits/ports, closures, mutable state. |
| `adapters/` | Imperative shell & I/O | DB repos, API clients, fakes, queue publishers implementing local `ports/`. | Domain business logic, cross-domain mutations. |
| `ports/` | Local port interfaces | Crate-private interfaces implemented by `adapters/`. | Public cross-domain APIs, execution logic. |
| `tests/` | Tiered verification | Port contract suites (`*.port.*`), pure unit tests, integration tests. | Production runtime exports. |

### 3.3 Control-Plane Artifacts
To enable stateless AI execution without conversational history, control metadata MUST be co-located:

* **`REPO_MAP.md` (Root):** Machine-generated summary of all domains, current phases, and public exports.
* **`AGENT.md` (Domain):** Hard-capped ($\le 600$ tokens) operational constraints, domain invariants, and local verification commands. MUST NOT duplicate code signatures.
* **`manifest.yaml` (Domain):** Machine-readable state declaration:
  ```yaml
  id: payment
  language: typescript
  phase: P4
  owns: [payment-lifecycle, ledger-entries]
  owns_tables: [payments, ledger_entries]
  owns_cache_prefixes: ["pay:"]
  owns_events: ["payment.*"]
  owns_routes: ["/v1/payments/*"]
  owns_env: ["PAYMENT_*"]
  depends_on: [contracts.identity, contracts.billing]
  quarantined_fakes: {}
  phase_anchors:
    P1: 9a4f1c2
  exports: [contract/payment.service.ts, contract/payment.events.ts]
  ```

### 3.4 Topology Granularity (Flat vs. Directory)
Structural topology is explicitly configurable per layer via the 3-tier cascade (`lasagna.yaml` → `manifest.yaml`):
* **`flat`:** Suffix-scoped files at domain root (`<dom>.flow.ts`, `<dom>.core.ts`, `<dom>.adapter.ts`).
* **`dir`:** Dedicated layer subdirectories (`flow/*.ts`, `core/*.ts`, `adapters/*.ts`).
* **Mixed Chaos Banned:** A layer configured as `dir` MUST NOT contain root-level suffixed files, and vice versa. Depth remains $\le 3$ levels from domain root.

---

## 4. Dependency & Purity Calculus

### 4.1 Directed Acyclic Graph (DAG) Rules
All internal imports MUST satisfy a strict acyclic dependency graph:

```text
  apps/* (Composition Root: DI + Mounts)
    ├──▶ contracts/* 
    ├──▶ domains/*/flow
    └──▶ domains/*/adapters (implements ports)
            │
            ▼
  domains/A/flow ──▶ domains/A/core 
         │                 │
         ▼                 ▼
   local ports/     contracts/A (own spec)
         │
         ▼
   contracts/B (upstream spec: IDL/ADTs/Constants ONLY)
```

* **Zero Cycles:** Circular dependencies between domains or intra-domain layers MUST fail static validation.
* **Cross-Domain Isolation:** `domains/A` MUST NOT import `domains/B/*`. Inter-domain couplings MUST reference independent packages under `contracts/B/*`.
* **Pure Values at Core Boundary:** Functions in `core/` MUST receive pure data and return pure data. Inversion via ports/traits occurs strictly at `flow/`.

### 4.2 Functional Core, Imperative Shell
* **Purity Law in `core/`:** Functions inside `core/` MUST be referentially transparent—identical inputs MUST yield identical outputs. Time, randomness, UUID generation, and environment configs MUST be passed in as explicit parameters from `flow/` or `adapters/`.
* **Illegal States Unrepresentable:** `contract/` and `core/` SHOULD model domain states using discriminated unions / sum types and explicit `Result<T, E>` error returns rather than throwing untyped exceptions.
* **Side-Effect Quarantine:** All network calls, filesystem operations, database queries, and console logging MUST reside exclusively within `adapters/` or `apps/`.

### 4.3 Data & Transaction Boundaries
* **Schema Ownership:** A domain MUST exclusively own its persistence tables/collections—even when sharing a single physical database instance.
* **Zero Cross-Domain Joins:** SQL `JOIN`s or direct ORM queries across tables owned by different domains are **forbidden**. Cross-domain data hydration MUST occur via `contract/` queries or materialized projections.
* **Eventual Consistency:** Mutations spanning multiple domains MUST NOT rely on distributed two-phase locks; they MUST execute via **Saga orchestration** or **Transactional Outbox** emitting typed domain events declared in `contract/`.

### 4.4 Abstraction Economics
* **Cross-Domain Rule of Three:** Shared abstractions in `packages/` SHOULD NOT be extracted until identical, stable logic appears across **at least three independent domains**.
* **Duplication Over Coupling:** Duplicating 15 lines of non-critical helper logic across two domains MUST be preferred over introducing a shared dependency edge that increases blast radius and context load.

---

## 5. Temporal Taxonomy: Top-Down Progressive Stubbing (`P0–P7`)

Temporal development strictly follows spatial execution topology (`contracts` → `flow` → `core` → `adapters` → `apps`). Systems compile and link green from day one through explicit loud stubs. Silent fallbacks are mechanically prohibited.

### 5.1 The Progressive Phase Engine

| Phase | Name | Primary Deliverable | Exit Criterion |
|---|---|---|---|
| **P0** | Discovery | Boundaries, `AGENT.md`, `manifest.yaml` namespaces. | Acyclic `depends_on`, unique namespaces claimed, zero code. |
| **P1** | Contract | Public `contracts/<domain>/*` (ADTs, ports, errors, constants). | 100% typed signatures, zero bodies, zero defaults, compiles clean. |
| **P2** | System Skeleton | `flow/` + `core/` loud stubs, `adapters/fakes/*`, `apps/*` dev wiring. | Workspace compiles; `fakes/` cover 100% local ports; `apps/*` routes bind to dev harness. |
| **P3** | Flow Orchestration | `flow/*` sequencing, port invocation, `core/` stub call-sites. | Zero stubs in `flow/`; `core/` signatures frozen; `*.flow.*` passes on `fakes/`. |
| **P4** | Pure Core | `core/*` deterministic business logic (burns down `core/` stubs). | Zero stubs in `core/`; strict pure value signatures; unit/property tests green. |
| **P5** | Adapters | `adapters/*` concrete persistence, transport, and queues. | Real adapters pass identical `*.port.*` suite; zero fake fallbacks on critical path. |
| **P6** | Live Cutover | `apps/*` production mount promotion & end-to-end integration. | Zero zombie files via BFS; production mount verified; E2E green. |
| **P7** | Hardening | Clone extraction, dead export elimination, strict budgets. | Zero AST clones $\ge 3$, zero dead exports, zero pragma bypasses. |

### 5.2 Bidirectional Phase Bounds
Phases act as strict spatial floors AND ceilings. Writing code reserved for future phases is prohibited:

| Artifact Layer | `P1` Contract | `P2` Skeleton | `P3` Flow | `P4` Core | `P5` Adapters | `P6–P7` Live/Harden |
|---|---|---|---|---|---|---|
| **`contracts/<dom>/*`** | **Author** | Additive only | Locked | Locked | Locked | **Immutable** |
| **`domains/<dom>/flow/*`** | Forbidden | Loud Stubs | **Implement** | Locked | Locked | Locked |
| **`domains/<dom>/core/*`** | Forbidden | Loud Stubs | Loud Stubs | **Implement** | Locked | Locked |
| **`adapters/fakes/*`** | Forbidden | **Implement** | Port Target | Port Target | Sync Only | Sync Only |
| **`adapters/*` (Real I/O)** | Forbidden | Forbidden | Forbidden | Forbidden | **Implement** | Read-Only |
| **`apps/*` Mounts** | Forbidden | Dev/Flagged | Dev/Flagged | Dev/Flagged | Staging | **Production** |

### 5.3 Progressive Stubbing Laws
1. **Loud Sentinels Mandatory:** Stubs MUST panic or return explicit typed sentinels (`todo!()`, `unimplemented!()`, `throw new NotImplementedError()`, `Err(NotImplemented)`).
2. **Silent Slop Banned:** Empty catch blocks, mock returns (`return true`, `return []`), and default payloads pretending completion trigger immediate failure (`NO_SILENT_SLOP`).
3. **Phase-Bound Pragmas:** Transient loud stubs MUST declare target burn-down phase: `// stub-until: P4`. Compiling past target phase triggers immediate build failure.

### 5.4 Quarantined Demotion
Demoting a domain to $P_k$ enforces immediate spatial containment:
* Layers belonging to phases $> P_k$ are marked `QuarantinedFuture`.
* Quarantined files are excluded from `lasagna ctx` serialization and compile passes.
* Re-promotion requires running the full progressive verification chain from $P_k$ upward.

### 5.4 Progressive Green CI
LASAGNA guarantees a **continuously green `main` branch** across incomplete features by scoping CI verification to each domain's declared `phase`:
1. CI MUST NOT execute `P5` integration suites on a domain below `P5`.
2. At `P2`, all stubs MUST return valid typed sentinel errors (`Err(NotImplemented)`) or bind to `InMemory` fake adapters so global typechecks and builds remain **100% green** from day one.

### 5.5 Mixed-Phase Quarantine
In multi-agent monorepos, mature domains (`P5+`) frequently coexist with nascent domains (`P1–P2`):
* A domain at `P5+` **MUST NOT** take a runtime execution dependency on any domain below `P4`. Early integration MUST be declared in `manifest.yaml` `quarantined_fakes` binding an `InMemory` fake satisfying the upstream `P1` contract.
* `apps/*` production entry points **MUST ONLY** mount domains at `P5+` (or isolate lower-phase domains behind build-time feature flags).

### 5.6 Contract Drift & Controlled Evolution
* **1:1 Contract Coverage:** Every public port/operation declared in `contract/` MUST map to a concrete `flow/` handler at `P4+` and `adapters/` binding at `P5+`. Unbacked or unreferenced contract symbols fail verification as **Contract Drift**.
* **Breaking Change Protocol:** Modifying a locked `contract/` file at `P2+` triggers semantic `contract-diff` (including transitive imported types). Additive changes require explicit opt-in; breaking changes MUST either introduce side-by-side `contract/v2/` or execute a cascading demotion (`demote --soft --cascade`) that rolls downstream `P5+` consumers back to `P4` or activates their `quarantined_fakes`.
* **Branch-Safe Rollback:** Phase transitions record commit SHAs in `manifest.yaml` `phase_anchors` so `demote --restore` operates deterministically per branch and worktree without global mutable tags.


## 6. Agentic Ergonomics & Mechanical Containment

Agents fail predictably under context saturation and unguarded shell access. LASAGNA treats **AI attention as a scarce hardware resource** and **agent file-write permissions as untrusted operations**.

### 6.1 Three-Tier Progressive Disclosure
Agents MUST traverse repositories top-down via deterministic drill-down, halting context ingestion at the minimum viable tier:

| Tier | Scope | Artifacts Read | Explicitly Excluded |
|---|---|---|---|
| **Tier 1: Global** | System topology | `REPO_MAP.md`, root `AGENTS.md` | All `domains/*` implementations |
| **Tier 2: Domain** | Bounded context | `domains/<target>/manifest.yaml`, `AGENT.md`, `contract/*`, plus `contract/*` of `depends_on` | `core/`, `adapters/`, `flow/` of *other* domains |
| **Tier 3: Execution** | Active task slice | Target layer file(s) (`core/` or `flow/`) + corresponding `tests/` | Unrelated files within the same domain |

Agents **MUST NOT** perform unconstrained recursive searches (`rg` across root without path scoping) once a target domain is identified in `REPO_MAP.md`.

### 6.2 Mechanized Rule of Three (Clone Prevention)
Pure AST subtree hashing continuously monitors `domains/*/core/*`:
* Subtree matches across 2 domains: Permitted (Axiom 9).
* Subtree matches across $\ge 3$ domains with node count $\ge 15$: Emits `RULE_OF_THREE_CLONE` warning (promotes to hard Error in `P7 --strict`), forcing extraction into `packages/*`.

### 6.3 Context Cost Equation
Tooling minimizes context token footprint by reading dedicated `contracts/*`:

$$C_{\text{task}} = C_{\text{discovery}} + C_{\text{reading}} + C_{\text{contracts}} + C_{\text{verification}}$$

* **BPE Token Budgeting:** Complexity limits MUST be measured in tokenizer units (BPE/`tiktoken`), not naive line counts, to normalize verbosity across languages.
* **Default Caps:** Individual source files SHOULD NOT exceed `1,500` tokens; `AGENT.md` MUST NOT exceed `600` tokens; a full Tier 2 + Tier 3 task slice SHOULD remain below `12,000` tokens. Exceeding task budget triggers a mandatory domain split signal.
* **Tiered Contract Injection:** `lasagna ctx` injects dependent domain types directly from `contracts/<dep>/*` without scanning producer domain implementations.

### 6.3 Shell-Native Design
Because agentic harnesses interact primarily through UNIX primitives (`find`, `rg`, `cat`, `sed`, `git diff`), the codebase MUST be **LSP-optional**:
* Every file MUST have one primary export/responsibility matching its filename so `find` serves as a reliable semantic index.
* Symbol definitions MUST be directly discoverable via `rg` without resolving dynamic metaprogramming, decorators, or multi-hop barrel re-exports.
* All control-plane state (`manifest.yaml`, `AGENT.md`) MUST remain plain-text UTF-8 for zero-dependency inspection.

### 6.4 Multi-Agent Concurrency Model
Parallel agent execution MUST follow a strict **Freeze-then-Partition** protocol:
1. **Contract Freeze (`P1`):** A coordinator (or contract agent) freezes `contract/` interfaces and DAG edges across domains before implementation begins.
2. **Exclusive Write Locks:** Worker agents receive non-overlapping ownership locks scoped to a single domain (or non-conflicting layer files inside a domain).
3. **Zero Shared-File Contention:** Two active agents **MUST NOT** hold simultaneous write permissions on the same `contract/` file or shared `packages/` primitive.

### 6.5 Zero-Trust Containment
Polite Markdown instructions do not stop an agent from creating rogue debug scripts during error loops. Containment MUST be mechanical:

* **Mechanical Scope & Workspace Sandboxing:** Tool hooks do not intercept shell writes. Agents with shell access MUST execute inside OS-level ephemeral sandboxes (`git worktree`, container, or Landlock/bwrap jail).
* **Session-Baselined Sweep:** Any modification bypassing authorized `--scope` or modifying locked control-plane files is caught post-execution by `check` and immediately reverted via `sweep --session`.
* **Zombie & Orphan Pruning:** Static graph analysis from entry points (`apps/`, `contract/`, `tests/`) MUST flag any file in `flow/`, `core/`, or `adapters/` with **zero inbound references** as a residual zombie (e.g., forgotten legacy files after refactoring) and block completion.
* **Residual Debris Sweeping:** Filenames matching transient patterns (`*temp*`, `*debug*`, `*_v2*`, `*_old*`, `*_copy*`, `*.bak`, `scratch*`) and untracked artifacts in `git status --porcelain` MUST be rejected or auto-purged prior to commit.

---

## 7. Language-Agnostic Portability

LASAGNA's architectural invariants are universal; syntactic realization is delegated to declarative **Language Profiles**.

### 7.1 Core Spec vs. Language Profiles
The root specification governs topology, DAG rules, phases, and token budgets. A **Language Profile** defines how a specific stack maps those invariants to idiomatic AST queries, purity bans, and compiler delegates:

```yaml
# Example: profiles/rust.yaml
language: rust
token_multiplier: 1.4          # Adjusts file token cap for syntactic verbosity
ast_parser: tree-sitter-rust
compiler_delegate: "cargo check --message-format=json"
purity_banned_in_core:
  - "std::fs"
  - "std::net"
  - "std::time::SystemTime"
  - "unwrap("
  - "expect("
```

### 7.2 Cross-Language Primitive Mapping
Implementations MUST use idiomatic equivalents rather than forcing foreign syntax patterns across languages:

| LASAGNA Primitive | Rust | TypeScript | Go | Python |
|---|---|---|---|---|
| **Immutability** | Ownership / `&T` | `readonly` / `as const` | Value passing / convention | `@dataclass(frozen=True)` |
| **Algebraic Types (ADTs)** | `enum` | Discriminated unions | Struct + interface marker | `Union` / `@dataclass` |
| **Error Contracts** | `Result<T, E>` | `Result<T, E>` / `Effect` | `(T, error)` + sentinel errors | `Result[T, E]` / typed exceptions |
| **Contract Ports** | `trait` | `interface` / function type | `interface` | `typing.Protocol` |
| **Exhaustive Matching** | `match` (compiler) | `switch` + `never` check | `switch` + linter | `match` + `assert_never` |
| **Purity Boundary** | Pure `fn` (no `async`/I/O) | Pure functions | Pure functions (no `ctx`/I/O) | Pure functions (no I/O) |
| **Semantic Delegate** | `cargo clippy` | `tsc --noEmit` | `go vet` / `staticcheck` | `mypy --strict` / `pyright` |

*Note:* Where a language lacks native sum types or strict immutability (e.g., Go, Python), the Language Profile MUST enforce semantic parity via static analyzers (`exhaustive`, `mypy`, `golangci-lint`).

### 7.3 Polyglot Interoperability via `contracts/`
Heterogeneous languages interact exclusively through neutral IDLs placed in `contracts/<domain>/idl/`:
* Cross-language contracts are authored in Protobuf, OpenAPI, or JSON Schema.
* Tooling compiles IDLs into language-specific packages (`@org/contracts-billing`, `crate-contracts-billing`).
* Domains consume generated bindings inside local `adapters/` without cross-runtime coupling.

## 8. Enforcement Model: Zero-Runtime Governance

Architectural invariants decay within days if enforced solely by human discipline or passive documentation. LASAGNA mandates **Dev-Time Architectural Governance** executed by a standalone CLI harness (`lasagna-cli`), deliberately rejecting both runtime frameworks and passive linters.

### 8.1 Why Runtime Frameworks Fail
Runtime frameworks (e.g., NestJS, Spring, Django) couple structural enforcement to production execution:
* **Opaque Control Flow:** Decorators, reflection, and runtime IoC containers conceal dependency edges from `rg` and static AST inspection.
* **Framework Leakage:** Domain `core/` logic becomes coupled to framework lifecycles, violating Axiom 5 and blocking polyglot portability.
* **Production Bloat:** Architectural scaffolding ships into production binaries, creating permanent vendor lock-in.

**Rule:** Production builds **MUST** remain 100% pure native code with zero runtime imports from LASAGNA.

### 8.2 Why Passive Linters Fail
Traditional linters (e.g., ESLint, Clippy) operate strictly as post-hoc syntax critics. They fail to govern agentic workflows because they cannot:
1. Scaffold cold-start topologies (`init`, `add domain`) to eliminate agent blank-slate ambiguity.
2. Manage temporal phase state machines (`P0–P7`) or execute phase-scoped CI matrices.
3. Measure BPE token budgets and pack stripped dependency contexts (`lasagna ctx`).
4. Intercept out-of-scope mutations post-execution and sweep residual debris (`lasagna sweep`).

### 8.3 The 6-Layer Enforcement Stack
The enforcement engine MUST execute checks in **fail-fast latency order**, terminating invalid agent loops in milliseconds before invoking heavy compilers:

| Order | Layer | Mechanism | Latency Target | Enforced Invariants |
|---|---|---|---|---|
| **1** | **Structural** | Filesystem & YAML scan | `< 5 ms` | Whitelist topology, depth $\le 3$, `manifest.yaml` schema, no empty layers or banned filenames. |
| **2** | **Lexical & Token** | BPE Tokenizer + Regex | `< 15 ms` | File/`AGENT.md`/task token caps; `NoSilentSlop` scan; expired `// stub-until` detection. |
| **3** | **Syntactic (AST)** | Tree-sitter queries | `< 60 ms` | DAG cycles, zero cross-domain imports, clone detection (`RULE_OF_THREE_CLONE`), phase ceilings. |
| **4** | **Semantic & Purity** | Native Compiler Delegate | `1–5 s` | Wrap `tsc`/`cargo`/`go vet`/`mypy` (affected-only) + block impure I/O calls (`fetch`, `fs`, `Date.now`) in `core/`. |
| **5** | **Behavioral** | Graph & Test Harness | `2–15 s` | Port contract parity, phase-scoped test suites, dead-export & zombie-file pruning. |
| **6** | **Diff & Scope** | Git Inspection | `< 15 ms` | Scope diff lock, phase-ceiling violation, control-plane protection, `git status` residual debris sweep. |

### 8.4 Bridge to Implementation (`lasagna-cli.architecture.md`)
To translate this whitepaper into tooling without recreating config bloat or slow plugin ecosystems, `lasagna-cli` MUST adhere to three implementation contracts:
1. **Lifecycle-Agnostic Microkernel, Plugin-First Governance:** Structural topology, AST extraction, DAG solving, BPE budgeting, and post-execution git containment execute natively in the core binary. Languages, lifecycle state machines (`LifecyclePlugin` with built-in `P0–P7` plugin), custom rules, context formatters, and harness syncers bind exclusively through the plugin ABI using **WASM** (fast path) or **Batch JSON-RPC over stdio** (heavy path), compiled into cached schemas for sub-10ms hot-path enforcement.
2. **3-Tier Config Cascade:** Zero-config opinionated defaults out of the box → Global/Profile overrides (`lasagna.yaml`) → Domain overrides (`manifest.yaml`) → Mandatory `reason:` inline pragmas.
3. **Single Source of CI Truth:** Local agent loops (`lasagna check`) and remote CI (`lasagna ci --strict`) MUST execute the exact same verification binary.

---

## 9. Empirical Evaluation, Boundaries & Anti-Patterns

LASAGNA MUST prove architectural superiority empirically rather than aesthetically.

### 9.1 Measurable Success Metrics
When benchmarked against conventional MVC or horizontal-layer repositories under identical LLM models and task prompts, a LASAGNA repository MUST demonstrate measurable gains across:

| Metric | Measurement Definition | Target Signal |
|---|---|---|
| **Context Tokens per Task** | Total input tokens ingested from task start to passing verification. | Significant reduction ($\ge 40\%$) on repos $> 15\text{k LOC}$. |
| **Navigation Overhead** | Count of `find`/`rg`/`cat` tool calls before first valid edit. | Minimal hops ($\le 4$ reads via 3-tier disclosure). |
| **First-Shot CI Pass Rate** | Percentage of agent task completions passing `lasagna ci` without retry loops. | Higher pass rate via `P1` type locks & tight feedback. |
| **Cross-Domain Blast Radius** | Percentage of PRs modifying files in $> 1$ domain directory. | Near-zero for feature implementation tasks. |
| **Parallel Conflict Rate** | Merge conflicts per 100 concurrent multi-agent task executions. | Approaches zero after `P1` contract freeze. |
| **Contract-Drift Rate** | Breaking contract mutations, unbacked ports, or dead exports detected post-task. | Zero (mechanically blocked at merge). |

### 9.2 Disqualification Criteria (When NOT to Use LASAGNA)
Applying LASAGNA outside its operational envelope produces net negative ROI. Do **NOT** use LASAGNA for:
* **Sub-5,000 LOC Codebases & Scripts:** On tiny codebases, the token overhead of reading `manifest.yaml`, `AGENT.md`, and `contract/` exceeds the cost of reading all source files directly.
* **48-Hour Hackathons & Throwaway Prototypes:** Enforcing `P1` contract freezes and DAG boundaries slows down rapid, disposable exploration.
* **Hyper-Volatile Exploratory UI:** Frontend prototypes where layout and state boundaries change hourly invalidate `P1` locks faster than they stabilize.
* **Unenforced Teams:** Adopting LASAGNA's folder layout *without* mechanical CLI/CI enforcement yields the boilerplate cost of Clean Architecture with zero agentic safety.

### 9.3 Failure Modes & Anti-Patterns
1. **Folder Theater:** Creating five empty or single-function subdirectories inside a trivial 100-LOC domain solely for visual uniformity.
2. **Config Hell (The ESLint Trap):** Letting `lasagna.yaml` balloon into hundreds of lines of micro-overrides, forcing agents to burn context deciphering project configuration.
3. **Control-Plane Rot:** Hand-editing `REPO_MAP.md` or letting `manifest.yaml` `depends_on` drift from real AST imports. Control-plane metadata MUST be auto-generated or strictly verified against source ASTs.
4. **Shared-Package Gravity:** Allowing `packages/` to accumulate domain business rules until it degenerates into a hidden monolith coupling all domains together.

---
*End of `lasagna.whitepaper.md` — Proceed to `lasagna-cli.architecture.md` for binary, AST, plugin ABI, and context-packer specifications.*
