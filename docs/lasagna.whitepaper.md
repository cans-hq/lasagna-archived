
# LASAGNA: Layered Agentic System Architecture
**Version:** 1.0-draft  
**Status:** Architectural Specification (Zero-Runtime · Language-Agnostic · Contract-Driven)  

> *"Good code has layers. Great agents know which layer to eat."*  
> *"Architecture must constrain accidental complexity without constraining necessary evolution."*

---

## 0. Abstract & Core Thesis

### 0.1 Definition
**LASAGNA** (*Layered Agentic System Architecture*) is a zero-runtime software architecture and development protocol designed natively for **multi-agent AI engineering**, **Contract-Driven Development**, and **monorepo-first** scalability. It unifies three orthogonal axes:
1. **Spatial:** Vertical Domain Slicing × Horizontal Responsibility Layers.
2. **Temporal:** Dual-Mode Progressive Stubbing & Cutover Gates (`P0–P4`): Global Scaffolding Waves (`P0–P2`), Independent Vertical Domain Convergence (`P3`), and Production System Composition (`P4`).
3. **Behavioral:** Functional Core, Imperative Shell, Worktree-Fenced Execution, Phase-Aware Sweeping, and Single-Cluster Unit-of-Work Tokens.

### 0.2 The Paradigm Shift
Classical architectures (MVC, 3-Tier, Clean, DDD) optimize for **human cognitive ergonomics** in long-lived IDEs. AI coding agents operate under radically different constraints: finite context windows, stateless sessions, shell-based traversal (`find`, `rg`, `cat`, `git`), and high probability of contract drift.

LASAGNA shifts the primary optimization target from *human code aesthetics* to **Context Economics** and **Mechanical Verifiability**—minimizing the exact token and navigation cost required for an agent to locate, comprehend, modify, and verify a unit of work without reading the entire repository.

### 0.3 Scope
* **Zero-Runtime:** Production binaries/bundles MUST contain zero imports or runtime dependencies on LASAGNA tooling.
* **Language- & Platform-Agnostic:** Universal invariants decoupled from language-specific syntax profiles (Rust, TypeScript, Go, Python) and host OS variations (Linux, macOS, Windows).
* **Mechanically Enforced:** Rules are governed by CLI static/AST validation, git scope containment, and CI gates—never by passive documentation alone.
* **Containment Boundary:** LASAGNA enforces repository integrity, worktree state, and internal plugin execution via OS-native isolation primitives (Linux Landlock/seccomp, macOS Seatbelt, Windows Job Objects). Host OS sandboxing outside the repository root is delegated to external container/hypervisor boundaries.

---

## 1. Problem Space: The Agentic Entropy Crisis

Deploying autonomous coding agents onto conventional repositories exposes five systemic failure modes:

| Failure Mode | Root Cause in Conventional Repos | Operational Consequence |
|---|---|---|
| **1.1 Context Budget Exhaustion** | Horizontal file grouping (`controllers/`, `services/`, `models/`) scatters one feature across distant paths. | Agents over-read irrelevant domains, saturating context windows and degrading reasoning accuracy. |
| **1.2 Navigation Entropy** | Deep nesting, barrel re-exports (`index.ts`), and implicit DI containers hide call graphs from `rg`/`grep`. | Agents burn tool-call budgets guessing file locations and tracing hidden runtime wiring. |
| **1.3 Contract-to-Impl Drift** | Contracts live in passive docs detached from compiled types and downstream bindings. | Contracts rot immediately; agents break consumers or silently violate invariants. |
| **1.4 Phase Blindness** | Repositories lack lifecycle state awareness per domain. | Agents prematurely write DB queries and business logic before system-wide type signatures stabilize, causing cascading rewrites. |
| **1.5 Residual & Orphan Pollution** | Agents lack write-scope containment during panic debugging or refactoring. | Codebases accumulate unreferenced zombie files (`*_v2`, `temp.*`, `debug.*`) and cross-domain boundary leaks. |
| **1.6 Non-Deterministic Governance Outputs** | Tooling defaults vary by command; diagnostics rely on unstructured stdout and shell redirection. | Agents lose diagnostics to buffer truncation and CI cannot reliably archive verifiable artifacts. |
| **1.7 Legacy Dumping Ground** | Brownfield migrations leave ungoverned legacy folders accessible. | Agents dump new unprincipled code into old directories to dodge new architectural checks. |

---

## 2. Architectural Axioms & Hard Invariants

The key words **MUST**, **MUST NOT**, **REQUIRED**, and **SHOULD** in this specification are to be interpreted as described in RFC 2119.

### 2.1 The Thirteen Core Axioms

1. **Vertical Domain Ownership**  
   Systems MUST be partitioned primarily by business bounded contexts (`domains/<domain>`), not by technical file roles. Each domain is an autonomous unit of ownership, data, and verification.

2. **Horizontal Layer Stratification**  
   Inside a domain, code MUST be stratified by abstraction and effect boundary (`flow`, `core`, `adapters`, `ports`, `tests`). Empty layers MUST NOT be created solely for structural symmetry.

3. **Context Locality**  
   All artifacts required to understand and test a domain task SHOULD reside within that domain's directory and its explicitly declared public contract dependencies.

4. **Shell-Native Navigability**  
   The filesystem MUST serve as the primary navigation interface. File names MUST explicitly declare their singular responsibility so agents can predict file contents via `find` and `rg` without AST indexing.

5. **Functional Core, Imperative Shell**  
   Domain business logic (`core/`) MUST be deterministic, pure, and side-effect-free. All I/O, network, persistence, and non-deterministic operations MUST be isolated in `adapters/` and composed at `flow/` or `apps/`.

6. **Deterministic Defaults, Explicit Sinks**  
   Validation and sweep tooling MUST default to global workspace scope when unscoped, and report-emitting commands MUST support atomic file-sink capture without relying on shell redirection.

7. **Footer Invariant**  
   Verification MUST emit a compact machine-readable state footer on every exit path, independent of report sink or output format, preserving the agent control loop even when full diagnostics are written to disk.

8. **Orthogonal Axes**  
   Scope (what), diff pruning (which), serialization format (how), output sink (where), and pagination (window) MUST remain strictly independent axes; configuring one MUST NOT silently mutate another.

9. **Strict Dependency DAG**  
   Repository dependencies MUST form a Directed Acyclic Graph (DAG). Cross-domain code dependencies are unconditionally prohibited; all inter-domain couplings MUST bind exclusively through independent top-level `contracts/<id>/*` packages.

10. **Top-Down Progressive Stubbing**  
   Architectural skeletons MUST typecheck and compile from day one using explicit typed sentinels (`todo!()`, `unimplemented!()`, `Err(NotImplemented)`). Zero-LOC file preparation, `.gitkeep` placeholders, and empty directory scaffolding are strictly prohibited. Unit layer directories (`flow/`, `core/`, `ports/`, `adapters/`) across governed domains and plugins are created strictly at `P2` with `flow/` holding complete orchestration and every non-`flow/` executable layer (`core/`, `adapters/`, `apps/*`) containing typed signatures and loud `NotImplemented` stubs only. Test paths and test suites of any kind MUST NOT exist anywhere in `P0–P2`; unit-internal `tests/` directories MUST NOT exist in `P0–P3` and are scaffolded strictly at `P4`.

11. **Contract-First Phase Gating & Published Anchors**  
   Contracts (`P1`) live in top-level `contracts/<id>/*` packages containing pure wire signatures, ADTs, error unions, and event/constant definitions. Contracts MUST NOT import `domains/*` and MUST NOT contain executable bodies or tests at `P1–P2`; behavioral contract suites (`contracts/<id>/tests/**`) are authored starting at `P3`. Pre-ship contracts (`published_anchor: null`) are branch-mutable across `P1–P3` subject to L4 consumer compilation; contracts promoted to `P4` persist `published_anchor` in `contracts/<id>/manifest.yaml` and are cryptographically locked against breaking changes.

12. **Machine-Readable Control Plane**  
   Domain ownership, active lifecycle phase, explicit dependencies, and context budgets MUST be declared in machine-parseable metadata (`manifest.yaml`) co-located with the domain.

13. **Super-Lean Minimalism**  
   Abstraction MUST follow proven necessity, not speculative anticipation. Localized code duplication across two domains SHOULD be preferred over premature coupling via shared packages.

### 2.2 Absolute Prohibitions (The "Never" List)

To prevent architectural decay, the following patterns are unconditionally forbidden:

* **NO Cross-Unit Imports:** `domains/A` **MUST NOT** import `domains/B/*`, and `plugins/A` **MUST NOT** import `plugins/B/*` or `domains/*`. Inter-unit couplings target only independent `contracts/*` or `packages/*`.
* **NO Premature Tests (`P0–P2` Global / `P3` Domains & Plugins):** Test paths (`tests/**`, `*.tests.*`, `*.test.*`, `*.smoke.*`, `*.unit.*`, `*.prop.*`, `*.integration.*`, `*_test.*`) and inline test AST constructs (`#[cfg(test)]`, `#[test]`, `describe(`, `it(`, `def test_*`, `func Test*`) **MUST NOT** exist in any unit (`domains/*`, `contracts/*`, `apps/*`, `plugins/*`) during `P0–P2` (`PREMATURE_TESTS`, Exit 1 or 3). Within `domains/<id>/**` and `plugins/<id>/**`, test paths and test AST constructs remain forbidden through `P3` (`PREMATURE_DOMAIN_TESTS`, Exit 1 or 3) and are authored strictly at `P4`. Behavioral contract suites in `contracts/<id>/tests/**` and smoke suites in `apps/**` begin at `P3`.
* **NO Non-Flow Implementation in `P0–P2`:** `flow/` is the sole executable layer permitted real orchestration logic at `P2`. All other executable layers (`core/`, `adapters/`, `routes/`, `workers/`, `wiring/`) across `domains/*`, `plugins/*`, `platform/*`, and `apps/*` **MUST NOT** contain business logic, I/O, branching, or non-sentinel bodies prior to `P3`; functions MUST contain typed signatures and single loud `NotImplemented` sentinels (`todo!()`, `unimplemented!()`, `Err(NotImplemented)`) only (`IMPL_FORBIDDEN_IN_P2`, Exit 3).
* **NO In-File Tests in Production Layers:** Production source files in `flow/`, `core/`, `ports/`, and `adapters/` **MUST NOT** contain inline test modules, test annotations, or test functions across any language (`TEST_IN_PRODUCTION_LAYER_FORBIDDEN`, Exit 3). All domain tests MUST be isolated inside dedicated `tests/` layers to prevent BPE token budget bloat in execution context slices.
* **NO Business Math or Regex in Flow:** Orchestrators in `flow/` **MUST NOT** execute binary arithmetic operations (`+`, `-`, `*`, `/`, `%`) on non-literal identifiers or construct/execute regular expressions (`FLOW_PURITY_LEAK`, Exit 3). All business math, transformations, and regex parsing MUST reside in `core/`.
* **NO Non-Determinism, Time, or Env in Core:** Functions in `core/` **MUST NOT** read system clocks (`Date.now()`, `SystemTime::now()`), random number generators (`rand::*`, `Math.random()`), or process environments (`process.env`, `std::env`) (`CORE_IMPURE_CALL`, Exit 3). Inputs MUST be injected as pure parameters.
* **NO Direct Legacy Imports in Pure Layers:** Governed `flow/` and `core/` layers **MUST NOT** import files residing in `legacy_paths`. Legacy interoperability MUST route through local `ports/` and be isolated inside `adapters/`.
* **NO Framework Leakage in Core:** `core/` **MUST NOT** import web frameworks, ORMs, HTTP clients, filesystem APIs, or environment readers.
* **NO Empty Structural Shells:** Files with zero lines of code (0 LOC), `.gitkeep` files, and empty layer directories (`dir_layer.min` violation) are unconditionally rejected by Layer 1 static analysis.
* **NO Export Symbol Aliasing:** Code across all layers **MUST NOT** rename symbols on export (`export { A as B }`). Identifiers MUST match their upstream declaration to preserve shell-native (`rg`) navigability. Local import aliasing (`import { A as B }`) is permitted strictly to resolve naming collisions.
* **NO Transparent Type Aliases in Boundary Layers:** `contracts/` and `ports/` **MUST NOT** expose transparent type aliases over primitive scalars (`type AccountId = string`) when nominal typing is scheduled. True nominal wrappers (newtypes, branded types) are REQUIRED at domain boundaries.
* **NO Deserialization Aliasing Under `NoWireAliases`:** Contracts and DTOs **MUST NOT** use deserializer field aliases (`#[serde(alias)]`, `@JsonAlias`) while `NoWireAliases` is active in the phase schedule.
* **NO SQL Table Alias Masking:** Persistence queries in `adapters/` **MUST NOT** use SQL table aliases to obscure, multiplex, or bypass declared `owns_tables` boundaries.
* **NO Pre-Ship Compatibility Shims:** Code MUST NOT contain backward-compatibility layers, field alias adapters, deprecation annotations, or versioned path redirects (`_v1`/`_v2`) prior to `P4` publication. Pre-ship contract changes edit active IDLs and branch call-sites directly.
* **NO Premature Caching or Concurrency Optimization:** In-memory caches, background batch workers, and cross-domain mutex locks MUST NOT exist while `NoPrematureCaching` is enforced.
* **NO Speculative Port Interfaces:** Port interfaces in `ports/` MUST represent external system boundaries (I/O, network, database, clock, filesystem, legacy strangler) and MUST be backed by at least one production adapter and one contract-verified fake in `adapters/fakes/*` under `RequireValidPortBoundaries` (enforced at P3+). Pure in-memory abstractions MUST NOT define ports.
* **NO Error Type Erasure:** Domain workflows MUST NOT erase error types using generic strings, `anyhow::Error`, or untyped exceptions under `NoErrorErasure`.
* **NO Unbounded I/O, Queries, or Payloads:** Adapters MUST NOT execute HTTP/RPC requests without hard timeouts, execute `SELECT` queries lacking both `LIMIT` and a unique/primary-key `WHERE` predicate, or accept unmetered payloads under `RequireBoundedIo` and `NoUnboundedQueries`.
* **NO Lossy Domain Primitives:** Financial amounts, balances, prices, and rates MUST NOT use floating-point types (`f32`/`f64`/`float`/`number`). Entity keys and IDs MUST NOT use unbranded primitive strings under `NoLossyPrimitives` (`LOSSY_PRIMITIVE_TYPE`, Exit 3).
* **NO Non-Idempotent Network Writes:** State-modifying network adapters MUST NOT execute mutations without idempotency keys or optimistic lock versions under `RequireIdempotentMutations`.
* **NO Unbounded Loops Over Port Calls:** Orchestration functions in `flow/` and `adapters/` MUST NOT invoke ports or I/O sinks inside unbounded loops or iterator closures under `NoIoInLoops`. Explicit fixed-bound loops (`0..N`), chunked batches (`.chunks(N)`), and cursor pagination are natively permitted.
* **NO High-Cardinality Metrics or Traces:** Raw entity IDs, timestamps, and unsanitized paths MUST NOT be emitted as telemetry tags or span attributes under `NoHighCardinalityLabels`.
* **NO Floating Dependencies in Live Releases:** Production configurations and manifests MUST NOT use dynamic version ranges (`*`, `^`, `~`, `latest`) when `RequirePinnedDependencies` is active.
* **NO Phantom Namespace Claims:** Manifests MUST NOT declare table, event, route, or env ownership lacking corresponding AST references when `ZeroPhantomOwnership` is active.
* **NO Shared Mutable State in Tests:** Test suites MUST NOT share mutable static state, global singletons, or unisolated database records across test cases under `NoSharedMutableTestState`.
* **NO Destructive Schema DDL Post-Cutover:** Database migrations MUST NOT execute destructive drops, renames, or narrowing type modifications in a single step when `EnforceExpandAndContractDdl` is active.
* **NO Mutable Remote Dependencies:** Plugins and presets sourced from remote repositories MUST be pinned to immutable commit SHAs or cryptographic digests. Dynamic URLs (`latest`, `main`) are strictly banned.
* **NO Verification-Time Network Operations:** Architectural validation (`check`) MUST execute entirely offline. Network fetches are restricted strictly to explicit fetch/install commands (`lasagna plugin fetch`, `lasagna plugin add`, `lasagna preset add`). CI environments MUST prime caches using `lasagna plugin fetch --frozen` prior to running offline verification.
* **NO Global Mutable State, `unsafe`, or Dynamic Eval in Core:** `core/` **MUST NOT** contain module-level mutable state (`static mut`, `OnceLock`, package `var`, module `let`), `unsafe`/FFI blocks, or dynamic evaluation (`eval`, `exec`, `importlib`).
* **NO Impure Inversion in Core:** `core/` functions **MUST NOT** accept impure or state-capturing closures, mutable references to external state, or interface/trait-object ports. Pure iterator transforms (`map`, `filter`) with non-capturing closures are permitted. `core/` processes pure value data only.
* **NO Expansion of Legacy Strangler Paths:** In brownfield repositories, directories declared under `legacy_paths` MUST NOT accept net-new files. All new functionality MUST be introduced inside governed units.
* **NO Dumping-Ground Files or Identifiers:** Generic catch-all names (`utils`, `helpers`, `common`, `misc`, `shared`, `manager`, `constants`, `consts`) **MUST NOT** exist in filenames, directory paths, or AST identifier declarations (`class`, `struct`, `interface`, `fn`) inside domains, plugins, or packages (`SEMANTIC_STEM_EVASION`, Exit 1).
* **NO Unscoped Constant Graveyards:** Constants **MUST NOT** be pooled into repo-wide or domain-wide grab-bag modules. Public domain constants MUST live in `contracts/<id>/*`; domain-private immutable constants MUST co-locate inside the consuming `domains/<id>/core/*` module; zero-logic technical primitives MUST live in `packages/*`.
* **NO Barrel-File Masking:** Re-export index files (`index.ts`, `__init__.py` re-exports) **SHOULD NOT** obscure direct module paths from `rg`/grep traversal, except as explicit public domain entry points.
* **NO Unmapped, Tracked-Symlinked, or Orphan Files:** Files outside declared units, declared `root_allowlist` (`docs/**`, `.github/**`), or `legacy_paths`, git-tracked symlinks/hardlinks, or implementations unreferenced by production roots at `P4` **MUST NOT** persist in the repository. Untracked symlinks generated by package managers in `.gitignore` are excluded from topology enforcement. Case collisions on case-insensitive filesystems (APFS, NTFS) are rejected via Git tree canonicalization.
* **NO Redundant Control Plane Sprawl:** Pure technical and declarative units (`contracts/*`, `packages/*`, `infra/*`) **MUST NOT** contain `AGENT.md`. Owned contract packages (`contracts/<id>/*` paired 1:1 with `domains/<id>`) **MUST NOT** contain `manifest.yaml`; their state, phase, and language derive strictly from the owning domain. Standalone contracts carry slim manifests only.
* **NO Skipped, Tautological, or Fake/Mock-Backed Verification Gates:** Integration, behavioral contract, and E2E suites MUST execute real binaries, real filesystems/Git repos, and real OS sandboxes—importing `adapters/fakes/*`, mock trait objects, or stubbed runtimes is forbidden outside pure `*.unit.*` / `*.prop.*` tests (where fakes MUST pass `RequireValidPortBoundaries`). All suites MUST ban skip directives (`#[ignore]`, `test.skip`, `t.Skip`, `@pytest.mark.skip`), tautology assertions (`assert!(true)`), empty test bodies, sleep-polling, and public network access (`net: false`).
* **NO Non-Idempotent or Unverified Detector Rules:** Verification runs (`check`, `ctx`, `sweep`, `REPO_MAP.md`) MUST produce byte-identical deterministic outputs across repeated invocations (excluding `trace_id`/`timestamp_utc_ns`). Every enforced `RuleId` and `ExitCode` MUST maintain `TP`, `TN`, `FP_guard`, and `FN_evasion` coverage verified by mutant kill-switches.
* **NO Unverified Cutover:** Units with active stubs, failing suites, or `adapters/fakes/*` bindings MUST NOT promote past readiness gates or mount into `apps/*` production entrypoints.
* **NO Markdown-Only Governance:** Any architectural invariant that cannot be checked by static analysis, AST inspection, compiler checks, or git-diff rules **MUST NOT** be treated as an enforced constraint.


## 3. Spatial Taxonomy: Repository & Domain Topology

LASAGNA enforces a strict **whitelist-only filesystem topology**. Any file residing outside declared spatial units is treated as an architectural violation.

### 3.1 Macro-Unit Classification
A repository MUST be partitioned into six core top-level unit classes, plus an optional extension unit class (`plugins/*` or `extensions/*`) when explicitly declared in `lasagna.yaml`:

```text
repo/
├── .github/             # CI workflows & repository configuration (root allowlist)
├── README.md            # Repository documentation (root allowlist)
├── REPO_MAP.md          # Ephemeral index (.lasagna/cache/REPO_MAP.md in worktrees; verified on main CI)
├── AGENTS.md            # Root operational protocol
├── lasagna.yaml         # Global defaults, profiles & token budgets
├── lasagna.lock         # Pinned presets, plugins & cryptographic hashes
├── infra/               # Deployment, IAC, and container specifications
├── apps/                # Delivery Units (Composition roots)
├── frontend/            # Presentation Units (UI routes, components, hooks)
├── domains/             # Business Units (Bounded contexts)
├── contracts/           # Independent Contract Packages (Configurable: Consumer-Driven | Hub-and-Spoke | Federated)
├── plugins/             # Optional Extension Units (Declared in lasagna.yaml topology.units.extensions)
├── platform/            # Technical Units (Observability, security, config)
└── packages/            # Technical Units (Zero-logic primitives & IDLs)
```

In brownfield or ecosystem-native repositories (e.g., Cargo `crates/*`, pnpm `packages/*`), physical directory nesting is decoupled from unit classification via `topology.unit_roots`. The co-located `manifest.yaml#kind` tag dictates macro-unit behavioral and DAG rules regardless of folder parentage. Non-code roots (`docs/**`, `.github/**`, `scripts/**`) are declared in `root_allowlist` and exempt from Layer 1 unmapped-file violations.

| Path Category | Mechanical Rule | Write Permitted |
|---|---|---|
| **Governed Units** | Full LASAGNA L1–L6 checks per `manifest.yaml` phase schedule. | Controlled by phase schedule. |
| **`root_allowlist`** | Layer 1 unmapped check bypassed; symlinks/hardlinks/secrets checked. | Yes. |
| **`legacy_paths`** | Existing files ratcheted via `baseline.json`; net-new files rejected. | Modifications only. |

| Macro Unit | Ownership Scope | Build & Deploy Autonomy | Business Logic Permitted |
|---|---|---|---|
| `apps/*` | Runtime entry points (HTTP, CLI, Worker, UI) & dependency wiring. | Independently deployable. | **None** (wiring & delivery only). |
| `domains/*` | Single bounded business context, invariants, and data schema. | Independently buildable & testable. | **Yes** (100% localized here). |
| `contracts/*` | Public IDLs, DTOs, events, error unions, domain constants, and (`P3+`) behavioral contract test suites. ZERO business logic, ZERO bodies (`P1`), ZERO domain imports. | Independently versioned package/crate. | **None** (declarations and `P3+` contract-tests only). |
| `frontend/*` | Presentation roots (routes, components, client hooks). Imports restricted to `contracts/*` and `packages/*`. | Independently buildable bundle. | UI state & display transforms only; zero `domains/*` or DB access. |
| `plugins/*` | Optional self-contained extensions implementing `contracts/*` ABIs (`topology.units.extensions`) under identical `flow/core/ports/adapters/assets/tests` stratification and `P0–P4` temporal gates. | Independently buildable/loadable; zero cross-plugin edges. | Extension-scoped logic only. |
| `platform/*` | Cross-cutting infrastructure (logging, telemetry, auth middleware). | Shared technical package. | **None** (infrastructure mechanics only). |
| `packages/*` | Pure generic primitives (`Result`, `Money`), cross-language IDLs, technical utilities. | Versioned internal package. | **None** (zero business domain rules). |
| `infra/*` | Deployment manifests, Helm charts, IaC, and container specifications. | Environment-isolated artifacts. | **None** (deployment specs only). |

### 3.2 Micro-Layer Classification (Intra-Unit)
Every governed business or extension unit (`domains/<name>/`, `plugins/<name>/`) MUST organize code into the five horizontal layers below (`plugins/*` additionally permit `assets/` for static grammars, schemas, or templates). Unused layers MUST be omitted—empty directories are forbidden. Specialized technical units (`platform/*`, `packages/*`, `apps/*`, `frontend/*`, `infra/*`) declare explicit `allowed_layers` subsets in `lasagna.yaml` / `manifest.yaml`.

| Layer | Responsibility | Allowed Contents | Prohibited Contents |
|---|---|---|---|
| `flow/` | Use-case orchestration | Sequencing calls between `core/` and local `ports/`. Cognitive Complexity <= 8. Multi-contract op dispatch. | Business calculations, arithmetic rules, raw SQL/HTTP, regex. |
| `core/` | Functional business engine | Pure value-to-value functions, state machines, invariants, co-located immutable `const`s. | Frameworks, I/O, traits/ports, closures, mutable state, inline tests, system time, PRNG, env lookups. |
| `adapters/` | Imperative shell & I/O | DB repos, API clients, fakes, queue publishers implementing local `ports/`. | Domain business logic, cross-domain mutations. |
| `ports/` | Local port interfaces | Crate-private interfaces implemented by `adapters/`. | Public cross-domain APIs, execution logic. |
| `tests/` | Tiered verification | Unit tests (`*.unit.*`), property tests (`*.prop.*`), integration tests (`*.integration.*`). Authored strictly at `P4`. | Production runtime exports. Pre-P4 internal test bloat. Behavioral contract tests belong in `contracts/<id>/tests/` (`P3+`). |

### 3.3 Control-Plane Artifacts
To enable stateless AI execution without conversational history, control metadata MUST be co-located:

* **`REPO_MAP.md` (Root):** Kernel-generated summary of all domains, active phases, and public exports; materialized in `.lasagna/cache/REPO_MAP.md` on feature branches to prevent merge conflicts and verified byte-identical at repo root on `main` integration CI.
* **`AGENT.md` (Selective Context Anchors):**
  * **Mandatory** on `domain` and `kernel` units ($\le 600$ tokens, required `## Negative Invariants` section).
  * **Optional** on `app`, `plugin`, and `platform` units ($\le 300$ tokens, allowed only for host mount/isolation specs).
  * **Strictly Forbidden** on `contract`, `package`, and `infra` units. Layer 1 rejects with `REDUNDANT_AGENT_SPEC`. Contract rules reside globally in root `AGENTS.md`.
* **`manifest.yaml` (Type-Discriminated Metadata):**
  * **Owned Contracts (`contract_mode: owned`):** Zero manifest file. State, phase, language, and pins derive 1:1 from `domains/<id>/manifest.yaml`.
  * **Standalone Contracts (`kind: contract`):** Minimal 5-field declaration (`id`, `kind`, `language`, `phase`, `topology_mode`). Zero namespace bloat.
  * **Domains (`kind: domain`):** Full spatial ownership specification:
  ```yaml
  id: payment
  kind: domain
  language: typescript
  contract_mode: owned
  allowed_layers: [flow, core, ports, adapters, tests]
  layout: { flow: flat, core: dir, ports: flat, adapters: dir, tests: dir }
  reachability: { discovery: static }
  owns: [payment-lifecycle, ledger-entries]
  owns_tables: [payments, ledger_entries]
  reads_tables: []
  owns_cache_prefixes: ["pay:"]
  owns_events: ["payment.*"]
  subscribes_events: ["order.finalized"]
  owns_routes: ["/v1/payments/*"]
  owns_env: ["PAYMENT_*"]
  token_budget:
    per_file: 3000
  depends_on:
    - { contract_id: contracts.identity, pinned_abi_hash: "8f3c91a0..." }
    - { contract_id: contracts.billing, pinned_abi_hash: "2a71d0e8..." }
  phase: P3
  quarantined_fakes: {}
  phase_anchors:
    P1: 9a4f1c2
  ```

### 3.4 Topology Granularity (Flat vs. Directory)
Structural topology is explicitly configurable per layer via the 3-tier cascade (`lasagna.yaml` → `manifest.yaml`):
* **Mass Floors & Layer Ceilings:** Units `< 500` LOC without explicit layout overrides resolve to `flat` layout without `ports/`; `500–800` LOC emit a split recommendation; `> 800` LOC mandate `dir` layout; units exceeding `max_loc_per_unit` or `file_limits` trigger mandatory domain partitioning.
* **`flat`:** Suffix-scoped files at domain root (`<dom>.flow.ts`, `<dom>.core.ts`, `<dom>.adapter.ts`).
* **`dir`:** Dedicated layer subdirectories (`flow/*.ts`, `core/*.ts`, `adapters/*.ts`).
* **Naming, Test Tiers & Macro Defaults:** All macro units (`domain`, `kernel`, `plugin`, `contract`, `app`, `platform`, `package`, `infra`) declare explicit `allowed_layers`, `layout`, `naming` templates, and `test_tiers` globs in `lasagna.yaml`.
* **Depth Overrides:** Maximum depth is $\le 3$ levels from unit root by default. Macro units with nested routing specifications (`apps/**`) MAY declare explicit overrides (`max_depth: 5`).
* **Mixed Chaos Banned:** A layer configured as `dir` MUST NOT contain root-level suffixed files, and vice versa. Depth remains $\le 3$ levels from unit root (exempting declared codegen paths) with `barrel_policy: domain_root_only`.
* **Path Representation Standard:** All filesystem invariants, layer globs, and AST relative queries MUST evaluate against forward-slash (`/`) canonical paths regardless of host platform separator (`\`).
* **Bounded File Mass & Context Ceilings:** Populated `dir` code layers (`flow`, `core`, `adapters`) MUST contain $\ge 2$ files (single-file `dir` layers collapse to `flat`; `ports`, `assets`, and `tests` are exempt from `min: 2`). Implementation unit file counts are uncapped provided the packed task slice under `lasagna ctx <domain>` remains below `token_budget.caps.task_pack` (`12,000` BPE). Contracts MUST NOT exceed `8` non-generated specification files (behavioral contract test suites in `contracts/*/tests/**` are exempt from this cap).

### 3.5 Granular Unit & Extensibility Configuration
Architectural topology is configurable per macro-unit or individual unit via the 3-tier cascade (`lasagna.yaml` → `manifest.yaml`), preserving zero overhead for standard domain repositories:
* **`unit_kind` (`domain` | `kernel` | `plugin` | `contract` | `app` | `frontend` | `platform` | `package` | `infra`):** Defaults to `domain`. Controls default layer constraints and ABI binding rules.
  * `frontend`: Allowed layers `[routes, components, hooks, tests]`, `max_depth: 5`. Imports restricted strictly to `contracts/*` and `packages/*`; zero direct imports from `domains/*`.
* **`contract_mode` (`owned` | `consumer`):**
  * `owned` *(default for `domains/*`)*: Unit authors `contracts/<id>/*` at `P1`. Pair contracts omit local `manifest.yaml` and `AGENT.md`.
  * `consumer` *(default for `plugins/*`)*: Unit binds `implements: contracts/<abi>` and verifies parity against the shared ABI contract at `P1` without authoring a redundant per-unit contract package.
* **`reachability.discovery` (`static` | `dynamic` | `hybrid`):**
  * `static` *(default)*: Unit files must be reachable via static imports from `apps/*`, `contracts/*`, or `tests/*`.
  * `dynamic` | `hybrid`: Unit `manifest.yaml` `reachability.entrypoint` serves as a valid BFS reachability root for dynamically loaded/registered units.

### 3.6 Contract Topology Modes
Contracts in `contracts/*` govern boundary fan-in based on declared `topology_mode`:
* **`consumer_driven`:** Narrow contracts owned or targeted to specific consumers. Strict blast-radius limit (`max_dependents: 4`).
* **`hub_and_spoke`:** High-fan-in shared schemas (identity, core event buses). Unlimited dependents permitted, but enforces additive-only non-breaking evolution across git minor tags.
* **`domain_federated` (Default):** Producer-owned context contracts with configurable dependent ceilings (`max_dependents: 8`).

---

## 4. Dependency & Purity Calculus

### 4.1 Directed Acyclic Graph (DAG) Rules
All internal imports MUST satisfy a strict acyclic dependency graph:

```text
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

  frontend/* ──▶ contracts/* | packages/* (zero direct edges to domains/*)
```

* **Zero Cycles:** Circular dependencies between domains or intra-domain layers MUST fail static validation.
* **Cross-Unit Isolation:** `domains/A` MUST NOT import `domains/B/*`, and `plugins/A` MUST NOT import `plugins/B/*` or `domains/*`. Inter-unit couplings MUST reference independent top-level `contracts/*` or `packages/*`.
* **Pure Values at Core Boundary:** Functions in `core/` MUST receive pure data and return pure data. Inversion via ports/traits occurs strictly at `flow/`.

### 4.2 Functional Core, Imperative Shell
* **Purity Law in `core/`:** Functions inside `core/` MUST be referentially transparent—identical inputs MUST yield identical outputs. Time, randomness, UUID generation, and environment configs MUST be passed in as explicit parameters from `flow/` or `adapters/`.
* **Illegal States Unrepresentable:** `contracts/<id>` and `core/` SHOULD model domain states using discriminated unions / sum types and explicit `Result<T, E>` error returns rather than throwing untyped exceptions.
* **Side-Effect Quarantine:** All network calls, filesystem operations, database queries, and console logging MUST reside exclusively within `adapters/` or `apps/`.
* **Environment Variable Quarantine:** Direct runtime environment lookups (`process.env`, `std::env`) are FORBIDDEN inside `domains/*/adapters/*`. Configs MUST be parsed once into typed structs in `platform/config` or `apps/*` and injected into adapters.
* **Constant Boundary Stratification:** Cross-domain constants, wire limits, event names, and error codes MUST reside in `contracts/<id>/*`. Domain-private immutable constants MUST co-locate inside the consuming `domains/<id>/core/*` file. Zero-logic technical constants MUST reside in `packages/*` (or `platform/*` for cross-cutting infrastructure).

### 4.3 Data & Transaction Boundaries
* **Schema Ownership:** A domain MUST exclusively own its persistence tables/collections. Cross-domain joins are forbidden in state-modifying domains.
* **Single-Cluster Unit-of-Work Tokens:** Multi-domain mutations within a single ACID database cluster MAY coordinate inside `apps/*` via a typed `TxToken` trait defined strictly in `platform/db` (never `packages/*` or `core/`), with `NoopTx` implementations in `adapters/fakes/*`. Cross-domain SQL foreign keys and triggers are forbidden.
* **Read Projections & CQRS:** Dedicated reporting or query-only contexts MAY declare `reads_tables` over foreign tables or bind to exported read views in `contracts/<id>/schema.sql`. Read contexts MUST NOT execute mutations against foreign schemas.
* **Eventual Consistency & Sagas:** Distributed transactions spanning physically detached databases, asynchronous queues, or external network APIs MUST execute via coordinator domains (`domains/*-saga`) communicating via `contracts/*` events and ports.

### 4.4 Abstraction Economics
* **Technical Rule of Three:** Generic technical helpers (math, formatting, algorithms) appearing in $\ge 3$ domains MAY be extracted to `packages/*`. Shared business concepts across $\ge 3$ domains MUST NOT be moved to `packages/*`; they MUST be extracted into a new domain and contract.
* **Duplication Over Coupling:** Duplicating non-critical logic across two domains MUST be preferred over introducing premature coupling edges.

---

## 5. Temporal Taxonomy: Top-Down Progressive Stubbing (`P0–P4`)

Temporal development strictly follows spatial execution topology (`contracts` → `flow` → `core` → `adapters` → `apps`). Systems compile and link green from day one through explicit loud stubs. Silent fallbacks are mechanically prohibited.

### 5.0 Temporal Execution Modes
Temporal development operates under two distinct execution dynamics:
1. **Global Scaffolding Waves (`P0–P2`, `P4`):** Multi-unit or workspace-wide execution (`lasagna promote --wave <phase>`). Agents establish system boundaries, write public contracts (`contracts/*`), instantiate typed skeletons with `flow/` orchestration and loud stubs, and promote production mounts in `apps/*`.
2. **Vertical Domain Sprints (`P3`):** Isolated single-domain execution (`--scope <domain>`). Independent agents implement pure core invariants and concrete adapters without cross-domain interference.

### 5.0.1 Brownfield Strangler Adoption
Adopting existing codebases into LASAGNA executes under a **Day-1 Green Baseline** contract:
* Existing wired or standalone units are stamped at **`P3`** with commit anchors recorded in `phase_anchors`.
* Pre-existing structural or AST violations are snapshotted into `.lasagna/baseline.json` on initialization and frozen against net-new regressions.
* Promotion to **`P4`** enforces `ZeroBaselinedDebt`—every baselined violation in the target unit MUST drain to zero prior to cutover.
* Net-new domains are introduced in batch via `lasagna domain add <ids>...`, initiating strictly at `P0`.

### 5.1 The Progressive Phase Engine

| Phase | Name | Primary Deliverable | Exit Criterion |
|---|---|---|---|
| **P0** | Discovery | Boundaries, `AGENT.md`, `manifest.yaml` namespaces. | Acyclic `depends_on`, unique namespaces claimed, zero code. |
| **P1** | Contract | Public `contracts/<domain>/*` (ADTs, ports, errors, constants). | 100% typed signatures, zero bodies, zero defaults, zero tests, compiles clean. |
| **P2** | Skeleton & Flow | `flow/*` orchestration complete; `core/*`, `adapters/*` (including `adapters/fakes/*`), and `apps/*` (`routes/`, `workers/`, `wiring/`) as typed signatures with loud `todo!()` / `NotImplemented` stubs only. | Workspace compiles/typechecks (stub unused/dead-code warnings permitted); zero stubs in `flow/`; zero non-sentinel implementation outside `flow/`; zero tests exist anywhere. |
| **P3** | Core & Adapters | `core/*` pure deterministic logic + `adapters/*` concrete persistence/I/O & verified fakes + `apps/*` staging wiring + `contracts/<id>/tests/*` behavioral suites + `apps/*` smoke suites. | Zero stubs on unflagged active flows; strict pure core; behavioral contract suites pass on real adapters; unit-internal `tests/` forbidden in domains/plugins; baseline frozen. |
| **P4** | Live Cutover & Hardening | Domain test authoring (`*.unit.*`, `*.prop.*`, `*.integration.*`), `apps/*` production mount, clone extraction, dead export removal, debt drain, strict budgets. | Full internal and external test suites authored and passing (`["*"]`); zero stubs; zero baselined debt; zero zombie files via BFS; zero AST clones $\ge 3$; zero dead exports; $\le 3$ approved pragmas; E2E green. |

### 5.2 Boundary Locks & Layer Readiness Gates
Intra-domain layers (`ports/`, `flow/`, `core/`, `adapters/`, `tests/`) remain continuously writable across `P2–P4`. Purity and spatial invariants are enforced across all layers simultaneously. Phases govern external boundary locks and cutover readiness:

| Boundary / Layer | `P1` Contract | `P2` Skeleton & Flow | `P3` Core & Adapters | `P4` Live & Harden |
|---|---|---|---|---|
| **`contracts/<id>/*`** | **Author** | Branch Mutable | Branch Mutable (L4 Verified) | **Cryptographically Locked (`published_anchor`)** |
| **`apps/*` (Delivery Units)** | Forbidden | **Dev Stubs (`DevFlagged`)** | Staging Wiring | **Production Mount** |
| **Workspace & Dep Manifests** | Writable | Writable | Writable | **Locked** |
| **`domains/<dom>/**` & `plugins/<id>/**` (Internal)** | Forbidden | **Flow complete / Core & Adapters loud stubs only** | **Writable (`tests/` forbidden)** | **Writable** |
| *Phase Completion Criteria (Cumulative)* | 100% typed sigs, 0 bodies, 0 tests | `flow/` 0 stubs + `core/`, `adapters/`, and `apps/*` loud stubs only (0 tests) | `flow/` + `core/` pure + real I/O + staging `apps/*` + `contracts/*/tests/*` green (flagged `// stub-until: P4` permitted on unmounted flows; unit `tests/` forbidden) | P3 + unit `tests/**` fully authored + 0 stubs + 0 baselined debt + BFS reachability + 0 clones + approved pragmas |

* **Cumulative Completion Law:** Phase completion is strictly monotonic and cumulative. Unit completion at phase $P_k$ requires satisfying all invariants and gates from $P_0$ through $P_k$ simultaneously. A unit at $P_3$ that re-introduces a stub in `flow/`, `core/`, `adapters/`, or `apps/*` fails $P_3$ immediately (`ZERO_STUBS_VIOLATED`).

### 5.3 Progressive Stubbing Laws
1. **Loud Sentinels Mandatory:** Stubs MUST panic or return explicit typed sentinels (`todo!()`, `unimplemented!()`, `throw new NotImplementedError()`, `Err(NotImplemented)`). At `P2`, every executable function outside `flow/` (`core/`, `adapters/`, `routes/`, `workers/`, `wiring/`) MUST consist strictly of a single loud sentinel (`IMPL_FORBIDDEN_IN_P2`, Exit 3).
2. **Anti-Slop & Anti-Goodhart Guards:** Empty catch blocks, mock literal returns (`return true;`, `return 0;`, `return "";` on ADT targets), trivial 1-line wrapper hops echoing parameters to cheat complexity/file limits (`PROXY_HOP_SLOP`, Exit 4), and dummy type coercions (`TYPE_COERCE_EVASION`) trigger immediate failure.
3. **Phase-Bound Pragmas & Stub Caps:** Files MUST NOT exceed the configured per-file stub ceiling (`MaxStubsPerFile`). Transient loud stubs MUST declare `// stub-until: P<n>`, and inline suppressions MUST declare `// lasagna-ignore: <rule> (reason: <text>, until: P<n>)` targeting at most `current_phase + 1` and excluding non-suppressible safety rules. Reaching `current_phase >= until` fails verification; `P4` enforces `MaxPragmasPerUnit` with mandatory `approved_by:` attribution on any surviving pragma.

### 5.4 Demotion & Cutover Revocation
Demoting a domain to $P_k$ revokes readiness certification and cutover mounts without hiding or quarantining internal layer files:
* Revokes production mount eligibility in `apps/*` whenever target $P_k < P_4$.
* Restores fake fallback allowances for upstream consumers if target $P_k < P_3$.
* Internal layer implementations remain intact in the working tree; missing readiness criteria are flagged for re-evaluation.
* Every demotion MUST declare an explicit `--reason`, enforce `max(current_phase.approval, target_phase.approval)` (including transitive revocation approval when `--cascade` impacts `Signed` dependents), preserve `manifest.yaml` while restoring linked `contracts/` and `apps/` mounts, capture pre-restore BLAKE3 diff hashes, and log an `AuditEvent` (requiring `--sign` when leaving `Signed` phases).
* Re-promotion requires re-verifying phase completion criteria from $P_k$ upward.

### 5.5 Progressive Green CI
LASAGNA guarantees a **continuously green `main` branch** across incomplete features by scoping CI verification to each domain's declared `phase`:
1. CI MUST NOT execute or require any test suites during `P0–P2`, and MUST NOT execute or require domain-internal test suites (`tests/*`) below `P4`. Phase `P3` validates against external contract suites (`contracts/<id>/tests/`) and `apps/*` smoke suites.
2. At `P2`, `flow/` orchestration and all non-`flow/` typed loud sentinels (`core/`, `adapters/`, `apps/*`) MUST compile and typecheck with zero concrete I/O or business logic outside `flow/`. Runtime `NotImplemented` panics/errors and compiler unused/dead-code warnings on stubs are permitted; L5 test execution is disabled.
3. At `P4`, all internal test tiers (`*.unit.*`, `*.prop.*`, `*.integration.*`) MUST be authored, populated, and executed green (`["*"]`).

### 5.6 Mixed-Phase Quarantine
In multi-agent monorepos, mature domains (`P3+`) coexist with nascent domains (`P1–P2`):
* A domain at `P3+` MUST NOT execute runtime calls against unpromoted domains. Upstream floors resolve per dependency via `max(PhaseSpec.quarantine, depends_on[].min_phase)`; coupling below the floor MUST bind through `manifest.yaml` `quarantined_fakes` verified by behavioral contract tests in `contracts/<target>/tests/` (`P3+`).
* **Promotion Waits on Completion (Universal Invariant):**
  1. `lasagna check` verifies strictly **current-`P` completion** per unit (`manifest.phase`); zero next-`P` lookahead.
  2. `lasagna promote <dom> <P+1>` is unconditionally blocked until the unit is `COMPLETE` at `manifest.phase` with zero stubs/errors.
* **Conditional Approval Escalation:** `lifecycle.phase_overrides` MAY require `Signed` approval whenever diffs touch `contracts/*` or declared schema ownership (`owns_tables`).
* `apps/*` production entry points MUST ONLY mount domains at `P4`.

### 5.7 Contract Drift & Controlled Evolution
* **Semantic Contract Fulfillment:** Public operations in `contracts/<id>` represent behavioral guarantees and wire schemas. They MAY be fulfilled by arbitrary internal handler configurations (1:N or N:1 mappings in `flow/`), provided behavioral contract test suites in `contracts/<id>/tests/` pass green.
* **Pre-Ship Contract Evolution (`published_anchor: null`):** Prior to `P4` publication, breaking contract edits are permitted without `-v2` forks provided all consumers in the workspace compile clean under L4 and pass behavioral contract suites.
* **Post-Cutover Breaking Change Protocol (`published_anchor != null`):** Modifying a published contract triggers `contract diff` rejection (`Exit 2`). Breaking changes REQUIRE a new major package (`lasagna contract add <id>-v2`) or signed cascading demotion (`demote --cascade --sign`).
* **ABI Pin & Diamond Parity:** Every `depends_on` entry targeting a published contract (`published_anchor != null`) enforces `pinned_abi_hash` equality against live contract ABIs, and all consumers within an `apps/*` graph MUST agree on a single `pinned_abi_hash`. Pre-ship contracts waive pin mismatches in favor of L4 branch compilation.
* **Branch-Safe Rollback:** Phase transitions record commit SHAs in `manifest.yaml` `phase_anchors` so `demote --restore` operates deterministically per branch and worktree without global mutable tags.
* **Semantic Drift & Polyrepo Contracts:** Contract exports and `manifest.yaml` namespaces (`owns_*`) are checked for synonym collisions and edit-distance typos (`<= 2`). Cross-repo contracts resolve via declared `external_roots`.


## 6. Agentic Ergonomics & Mechanical Containment

Agents fail predictably under context saturation and unguarded shell access. LASAGNA treats **AI attention as a scarce hardware resource** and **agent file-write permissions as untrusted operations**.

### 6.1 Three-Tier Progressive Disclosure & Pagination
Agents traverse repositories top-down via deterministic drill-down, halting context ingestion at the minimum viable tier. When global wave outputs or check diagnostics exceed operational token thresholds, tooling MUST paginate results with explicit drill-down references:

| Tier | Scope | Artifacts Read | Explicitly Excluded |
|---|---|---|---|
| **Tier 1: Global** | System topology | `REPO_MAP.md`, root `AGENTS.md` | All `domains/*` implementations |
| **Tier 2: Domain** | Bounded context | Target `manifest.yaml`, target `AGENT.md`, `contracts/<target>/*`, plus dependency signatures `contracts/<dep>/*` | Foreign domain implementations, extraneous metadata (`manifest.yaml` on deps ignored) |
| **Tier 3: Execution** | Active task slice | Target layer file(s) (`core/` or `flow/`) + corresponding `tests/` (when phase $\ge P4$) | Unrelated files within the same domain; non-existent/premature `tests/` below P4 |

Agents **MUST NOT** perform unconstrained recursive searches (`rg` across root without path scoping) once a target domain is identified in `REPO_MAP.md`.

### 6.2 Mechanized Rule of Three (Clone Prevention)
Pure AST subtree hashing continuously monitors `domains/*/core/*`:
* Subtree matches across 2 domains: Permitted (Axiom 13).
* Subtree matches across $\ge 3$ domains with node count $\ge 40$: Emits `RULE_OF_THREE_CLONE` warning (promotes to hard Error when scheduled by `RuleOfThreeClones`), forcing extraction into `packages/*`.

### 6.3 Context Cost Equation
Tooling minimizes context token footprint by reading dedicated `contracts/*`:

$$C_{\text{task}} = C_{\text{discovery}} + C_{\text{reading}} + C_{\text{contracts}} + C_{\text{verification}}$$

* **BPE Token Budgeting:** Complexity limits MUST be measured in tokenizer units (BPE/`tiktoken`), not naive line counts, to normalize verbosity across languages.
* **Default Caps & Early Warning:** `AGENT.md` MUST NOT exceed `600` tokens; source files MUST NOT exceed effective token caps (`base_cap: 3,000` $\times$ `language.token_multiplier`); a full Tier 2 + Tier 3 task slice MUST remain below `12,000` tokens. Reaching `80%` (`warn_threshold: 0.8`) triggers an early split warning in the verification footer.
* **Tiered Contract Injection:** `lasagna ctx` injects full public signatures from all `depends_on` `contracts/<dep>/*` packages without scanning producer domain implementations (preserving unused contract exports required for new integrations).
* **Syntax-Preserving Tier Stripping:** When packing Tier C (`sigs`), `lasagna ctx` strips local domain private implementation bodies with syntax-valid no-op sentinels and re-parses CST syntax in-memory, rolling back to Tier B if CST parse validity fails.

### 6.4 Shell-Native Design
Because agentic harnesses interact primarily through UNIX primitives (`find`, `rg`, `cat`, `sed`, `git diff`), the codebase MUST be **LSP-optional**:
* Every file MUST have one primary export/responsibility matching its filename so `find` serves as a reliable semantic index.
* Symbol definitions MUST be directly discoverable via `rg` without resolving dynamic metaprogramming, decorators, or multi-hop barrel re-exports.
* All control-plane state (`manifest.yaml`, `AGENT.md`) MUST remain plain-text UTF-8 for zero-dependency inspection.

### 6.5 Multi-Agent Concurrency Model
Parallel agent execution MUST follow a strict **Freeze-then-Partition** protocol:
1. **Contract Freeze (`P1`):** Interface signatures in `contracts/<id>` are verified before downstream implementation begins.
2. **Worktree Isolation:** Worker agents MUST execute inside independent `git worktree` sandboxes.
3. **Scope Fencing:** Agent tasks in phase `P3` MUST be locked to a single domain (`--scope <domain>`). Mutations outside active scope are rejected at verification. Global wave phases (`P0–P2`, `P4`) operate under workspace-level phase constraints.
4. **Zero Shared-File Contention:** Concurrent workers MUST operate in independent Git worktrees. LASAGNA treats all callers as untrusted execution environments; file boundaries are enforced purely via Git working tree diffs.

### 6.6 Mechanical Workspace Containment
Markdown instructions do not stop an agent from mutating files during error recovery. Containment is enforced at Git boundaries:

* **Mandatory Worktree Fencing:** Agents MUST operate inside ephemeral `git worktree` branches rooted at immutable commit SHAs.
* **Host Sandbox Boundary:** Worktree fencing and file sweeping govern working-tree modifications only. Execution isolation of untrusted external plugins and command runners MUST be enforced via native OS controls: Landlock/seccomp on Linux, Seatbelt sandbox profiles on macOS, and Restricted Job Objects on Windows.
* **Non-Destructive Quarantine Sweeper:** `lasagna sweep` inspects working tree diffs against the base commit SHA. Files mutated outside declared `--scope` or violating boundary locks are safely moved to `.lasagna/quarantine/<timestamp>/` rather than permanently destroyed, with restoration available via `lasagna sweep --restore <id>`.
* **Legacy Strangler Lock:** The sweeper and verification pipeline MUST immediately purge or reject any newly created file inside `legacy_paths`. Legacy directories are strictly frozen from horizontal expansion.
* **Zombie & Orphan Pruning:** Static graph analysis from production entry points (`production_unit_kinds`, configured `extra_production_roots`, plus `manifest.yaml#reachability.entrypoint` for `dynamic`/`hybrid` units) MUST flag any unreferenced or test-only implementation file as a residual zombie and block completion whenever `RequireReachabilityBfs` is scheduled.
  * *Pre-P4 Core Exemption:* Unreferenced exports in `domains/*/core/*` and `plugins/*/core/*` are exempt from zombie reachability failure while unit phase $< P4$, pending test authoring at live cutover.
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
cst_queries_scm: "assets/rust.scm" # Single-pass tree-sitter captures
ast_purity_queries:
  - "(call_expression function: (scoped_identifier path: (identifier) @p (#match? @p \"^(std::fs|std::net|std::time)\")))"
  - "(call_expression function: (field_expression field: (field_identifier) @m (#match? @m \"^(unwrap|expect)$\")))"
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
Heterogeneous languages interact through neutral IDLs in `contracts/<id>/idl/`:
* Cross-language contracts are authored in Protobuf, OpenAPI, or JSON Schema.
* `contracts/<id>/gen/*` stores generated types and is exempt from token caps and stub rules.
* Check passes verify `blake3(idl_bytes || gen_bytes)` parity and clean temp-dir regeneration against `contracts/<id>/gen/*`.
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
1. Scaffold cold-start topologies (`init`, `domain add`) to eliminate agent blank-slate ambiguity.
2. Manage temporal phase state machines (`P0–P4`) or execute phase-scoped verification matrices.
3. Measure BPE token budgets and pack stripped dependency contexts (`lasagna ctx`).

### 8.3 The 7-Stage Enforcement Pipeline (L0–L6)
The enforcement engine MUST execute checks in **fail-fast latency order** across seven distinct stages (Bootstrap Layer 0 followed by Verification Layers 1–6), terminating invalid agent loops in milliseconds before invoking heavy compilers:

| Order | Layer | Mechanism | Latency Target | Enforced Invariants |
|---|---|---|---|---|
| **0** | **Pre-Cache Integrity** | Lockfile & digest check | `< 2 ms` | Verifies governance locks (`lasagna.yaml`, `lasagna.lock`, `.lasagna/**`, unfenced `AGENTS.md`) against head anchor; bounds `bincode` deserialization. `REPO_MAP.md` is exempt in feature worktrees. |
| **1** | **Structural** | Filesystem & YAML scan | `< 5 ms` (Win: `< 15 ms`) | Whitelist topology, depth $\le 3$ (`apps`/`frontend` $\le 5$), no symlinks/hardlinks, case-collision rejections via normalized Git tree indexing, strict YAML (`deny_unknown_fields`, no duplicate keys/anchors), monotonic `manifest.yaml`/`AGENT.md` checks, structural `file_limits`, `AGENT.md` `## Negative Invariants`, no empty layers or banned filenames. |
| **2** | **Lexical & Token** | BPE Tokenizer + Regex | `< 15 ms` | Token caps (`warn_threshold: 0.8`); `max_stubs_per_file`; `NoSilentSlop` AST inspection; expired `// stub-until` sentinels and `// lasagna-ignore` pragmas. |
| **3** | **Syntactic (AST)** | Native Tree-sitter CST | `< 50 ms` | DAG cycles, raw cross-unit/dynamic imports, ABI pin parity on published contracts, `forbidden_targets`, export aliasing, banned syntax (`unsafe`, `eval`, module `static mut`), inline tests (`TEST_IN_PRODUCTION_LAYER_FORBIDDEN`), premature test AST (`PREMATURE_TESTS` global `P0–P2`; `PREMATURE_DOMAIN_TESTS` domains/plugins `P0–P3`), non-`flow/` implementation in `P0–P2` (`IMPL_FORBIDDEN_IN_P2`), AST identifier `banned_stems`, `core/` non-determinism/time/env (`CORE_IMPURE_CALL`), `flow/` math/regex purity leaks (`FLOW_PURITY_LEAK`), loop I/O (`IO_IN_LOOP_DETECTED`), proxy hops (`PROXY_HOP_SLOP`), lossy primitives (`LOSSY_PRIMITIVE_TYPE`), cognitive complexity, Rule-of-3 clones, wire/boundary type aliases. |
| **4** | **Semantic & Purity** | Compiler + Semantic Analyzers | `1–5 s` | Native compiler pass (`tsc`/`cargo`/`go vet`/`mypy`; `P2` permits stub unused/dead-code warnings) + language-native semantic analyzers (`SemanticAnalysisPlugin` / compiler plugins): typed `NoIoInLoops`, `NoErrorErasure`, `core/` purity, `RequireValidPortBoundaries`, `ZeroPhantomOwnership`, and SQL/ORM table-ownership verification. |
| **5** | **Behavioral** | Graph & Contract Tests | `2–15 s` | Disabled in `P0–P2`. `P3+`: behavioral contract test suites, smoke suites, reachability BFS, `P4` domain integration suites. |
| **6** | **Diff & Scope** | Git Head Inspection | `< 15 ms` | Git diff verification against `--scope`; residual file cleanup (`auto_purge_patterns`); phase write-rule boundary enforcement; pre-sweep forensic hashing. |

### 8.4 Bridge to Implementation (`lasagna-cli.architecture.md`)
To translate this whitepaper into tooling without recreating config bloat or slow plugin ecosystems, `lasagna-cli` MUST adhere to three implementation contracts:
1. **Plugin-First Microkernel:** Workspace snapshotting, CST parsing/caching, capability sandboxing, L0–L6 orchestration, and git containment execute in the microkernel. Languages (`lang-*`), lifecycle state machines (`lifecycle-*`), architectural rules (`rule-*`), context packers (`ctx-*`), harness syncers (`sync-*`), IDL generators (`codegen-*`), and scaffolders (`cmd-*`) bind exclusively through the 7-hook plugin ABI (built-in defaults statically linked; third-party extensions executed via **Batch JSON-RPC over stdio**), compiled into cached schemas for sub-10ms hot-path enforcement.
2. **3-Tier Config Cascade & Monotonic Tightening:** Named topology/lifecycle presets (`sdd-5`, `lean-4`, `lib-3`, or custom packs) keep `lasagna.yaml` compact → Sparse global deltas (`lasagna.yaml` + `lifecycle.phase_overrides`) → Domain overrides (`manifest.yaml`, tightening-only) → Expiring `reason:`/`until:` inline pragmas.
3. **Single Source of CI Truth:** Local agent loops (`lasagna check`) and remote CI (`lasagna check --strict`) MUST execute the exact same verification binary.
4. **Self-Hosting Bootstrap Invariant:** Self-hosted governance toolchains MUST enforce compile-time DAG isolation (`Cargo.toml` / `cargo tree` zero cross-domain and cross-plugin edges) prior to binary linkage, bring up `contracts/*` and the minimal `check` slice before non-critical plugins, gate uncommitted kernel edits against a pinned prior-tag `lasagna` binary, and pass `./target/release/lasagna check --strict` using the newly compiled binary prior to merge.

### 8.5 Governance Auditability & Cryptographic Approval
Zero-runtime governance records verification and transition history without injecting dependencies into production target binaries:

1. **Standardized Report Parity & Extensible Telemetry:** Core emits `agent-json` and `SARIF 2.1.0` (`CWE`, `SOC2`, `ISO27001`). External telemetry/compliance pipelines (OTLP, OCSF SIEM, SLSA attestation) attach cleanly via `cmd-*` or lifecycle hook plugins.
2. **Local Audit Trail & Pre-Sweep Forensics:** Lifecycle transitions and containment sweeps append structured events (including pre-revert BLAKE3 diff hashes) to `.lasagna/audit/events.jsonl`.
3. **Blind Cryptographic Approval:** The governance kernel is blind to caller identity (human vs. agent). Lifecycle transitions (promote and demote) operate under two strict modes: `Auto` (mechanical gate check) or `Signed` (external SSH/hardware key verified against `.lasagna/allowed_signers`).

---

## 9. Empirical Evaluation, Boundaries & Anti-Patterns

LASAGNA MUST prove architectural superiority empirically rather than aesthetically.

### 9.1 Measurable Success Metrics
When benchmarked against conventional MVC or horizontal-layer repositories under identical LLM models and task prompts, a LASAGNA repository MUST demonstrate measurable gains across:

| Metric | Measurement Definition | Target Signal |
|---|---|---|
| **Context Tokens per Task** | Total input tokens ingested from task start to passing verification. | Significant reduction ($\ge 40\%$) on repos $> 15\text{k LOC}$. |
| **Navigation Overhead** | Count of `find`/`rg`/`cat` tool calls before first valid edit. | Minimal hops ($\le 4$ reads via 3-tier disclosure). |
| **First-Shot CI Pass Rate** | Percentage of agent task completions passing `lasagna check --strict` without retry loops. | Higher pass rate via `P1` type locks & tight feedback. |
| **Cross-Domain Blast Radius** | Percentage of PRs modifying files in $> 1$ domain directory. | Near-zero for feature implementation tasks. |
| **Parallel Conflict Rate** | Merge conflicts per 100 concurrent multi-agent task executions. | Approaches zero after `P1` contract freeze. |
| **Contract-Drift Rate** | Breaking contract mutations, unbacked ports, or dead exports detected post-task. | Zero (mechanically blocked at merge). |

### 9.2 The Empirical Falsification Protocol
LASAGNA mandates a **Three-Arm Empirical Benchmark**:
1. **Arm A (Status Quo Monolith):** Idiomatic horizontal/layered repository using conventional linters, unchecked re-exports, and standard test runners.
2. **Arm B (Sifted Baseline Control):** Identical functional code (~20k LOC) vertically sliced into domains with co-located `AGENT.md` instructions and explicit types, without `lasagna-cli` mechanical L0–L6 gating or phase constraints.
3. **Arm C (Governed LASAGNA):** Identical functional code under full LASAGNA mechanical enforcement (`lasagna-cli` L0–L6, strict DAG, worktree scoping, automated contract diff).
4. **Evaluation:** An autonomous agent executes 30 standardized tasks (10 bugfixes, 10 feature additions, 10 cross-domain changes) across all three arms under identical LLM model versions, fixed seeds, and equivalent base system prompts.
5. **Accounting Invariant:** Measurement tracks **Total End-to-End Tokens (Input + Output tokens across all retry turns until passing PR)**, total task wall-clock duration, and human intervention count.
6. **Falsification Threshold:** Arm C MUST demonstrate at least **30% lower Total End-to-End Tokens** vs. Arm A, and **15% lower Total End-to-End Tokens** with **25% fewer retry turns** vs. Arm B.

### 9.3 Disqualification Criteria (When NOT to Use LASAGNA)
Applying LASAGNA outside its operational envelope produces net negative ROI. Do **NOT** use LASAGNA for:
* **Sub-5,000 LOC Codebases & Scripts:** On tiny codebases, the token overhead of reading `manifest.yaml`, `AGENT.md`, and `contract/` exceeds the cost of reading all source files directly.
* **48-Hour Hackathons & Throwaway Prototypes:** Enforcing `P1` contract freezes and DAG boundaries slows down rapid, disposable exploration.
* **Hyper-Volatile Exploratory UI:** Frontend prototypes where layout and state boundaries change hourly invalidate `P1` locks faster than they stabilize.
* **Unenforced Teams:** Adopting LASAGNA's folder layout *without* mechanical CLI/CI enforcement yields the boilerplate cost of Clean Architecture with zero agentic safety.

### 9.4 Failure Modes & Anti-Patterns
1. **Folder Theater:** Creating five empty or single-function subdirectories inside a trivial 100-LOC domain solely for visual uniformity.
2. **Config Hell (The ESLint Trap):** Letting `lasagna.yaml` balloon into hundreds of lines of micro-overrides, forcing agents to burn context deciphering project configuration.
3. **Control-Plane Rot:** Hand-editing `REPO_MAP.md` or letting `manifest.yaml` `depends_on` drift from real AST imports. `REPO_MAP.md` is kernel-generated during `check` locally and verified byte-identical in CI.
4. **Shared-Package Gravity:** Allowing `packages/` to accumulate domain business rules until it degenerates into a hidden monolith coupling all domains together.

---
*End of `lasagna.whitepaper.md` — Proceed to `lasagna-cli.architecture.md` for binary, AST, plugin ABI, and context-packer specifications.*
