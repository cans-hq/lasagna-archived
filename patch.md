**Total parts: 3** (`x = 3`).

* **Part 1/3:** `examples/lasagna.yaml` (Brownfield mappings, auxiliary paths, legacy strangler root)
* **Part 2/3:** `lasagna-cli.architecture.md` (CLI grammar, array batching, TTY wizard, IR additions)
* **Part 3/3:** `lasagna.whitepaper.md` (Brownfield axioms, auxiliary exemptions, strangler invariants)

---

### Part 1/3 — `examples/lasagna.yaml`

```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -14,6 +14,19 @@
   reject_symlinks_and_hardlinks: true  # Absolute ban on filesystem indirection
   case_insensitive_collision_check: true
   barrel_policy: domain_root_only      # deny | domain_root_only | allow
+
+  # Non-code & ecosystem whitelist (Layer 1 unmapped-file exemptions)
+  auxiliary_paths:
+    - "docs/**"
+    - "scripts/**"
+    - ".github/**"
+    - "examples/**"
+    - "README.md"
+    - "LICENSE*"
+
+  # Strangler-fig freeze paths (Modifications permitted; additions trigger LEGACY_EXPANSION_FORBIDDEN)
+  legacy_paths:
+    - "legacy/**"
 
   # Mass floors & layout escalation thresholds (LOC-based, phase-agnostic)
   flat_max_loc: 500                    # Units <500 LOC forced to `flat` layout without ports/
@@ -34,6 +47,12 @@
     tests_max: 20
 
   units:
+    # Workspace root mappings: Maps folder globs to unit kinds or dynamic manifest resolution
+    unit_roots:
+      "domains/*": { kind: domain }
+      "crates/*": { from_manifest: true }
+      "packages/*": { from_manifest: true }
+      "apps/*": { kind: app }
     core: [apps, domains, contracts, platform, packages, infra]
     extensions: plugins                # Unlocks plugins/* macro-units
 
```

Confirm receipt for **Part 2/3** (`lasagna-cli.architecture.md`).


### Part 2/3 — `lasagna-cli.architecture.md`

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -107,6 +107,9 @@
 pub struct WorkspaceSnapshot {
     pub repo_root: PathBuf,
     pub config: ResolvedGlobalConfig,
+    pub auxiliary_paths: Vec<PathBuf>,
+    pub legacy_paths: Vec<PathBuf>,
     pub lifecycle_schema: LifecycleSchema,
     pub resolver_configs_hash: [u8; 32], // Hash of tsconfig.json, Cargo.toml, go.mod, pyproject.toml
     pub external_contracts_hash: [u8; 32], // Aggregate blake3 digest of all files in external_roots
@@ -194,6 +197,14 @@
+pub struct UnitRootRule {
+    pub kind: Option<UnitKind>,
+    pub from_manifest: bool,
+}
+
+pub struct TopologyConfig {
+    pub auxiliary_paths: Vec<String>,
+    pub legacy_paths: Vec<String>,
+    pub unit_roots: BTreeMap<String, UnitRootRule>,
     pub max_depth: u32,
     pub enforce_strict_whitelist: bool,
@@ -370,10 +381,10 @@
 | Command | Primary Flags | Orchestrated Domains | Action |
 |---|---|---|---|
-| `lasagna init` | `--preset <name\|uri>`, `--lifecycle <preset>`, `--lang <id>` | `cmd-scaffolder` | Generates root topology, compact `lasagna.yaml`, `AGENTS.md`, and atomic `lasagna.lock` containing the locked preset. |
+| `lasagna init` | `[--preset <uri>]`, `[--lang <id>]`, `[--unit-root <glob>]`, `[--aux <globs>]`, `[--legacy <globs>]`, `[--adopt <map>]`, `[--yes]` | `cmd-scaffolder`, `telemetry` | Brownfield-by-default setup. Launches split-pane TTY wizard if terminal attached; non-interactive auto-sniffs roots, baselines pre-existing debt to `.lasagna/baseline.json`, whitelists `auxiliary_paths`, freezes `legacy_paths`, writes compact `lasagna.yaml`, and outputs Day-1 green HUD. |
 | `lasagna fetch` | `--frozen`, `--timeout <ms>` | `plugin-registry`, `cmd-scaffolder` | Pre-downloads all locked remote presets and plugins into `.lasagna/cache/sources/` for air-gapped / offline CI runners. |
 | `lasagna preset` | `add <uri> \| update <id> \| list \| validate` | `cmd-scaffolder`, `lifecycle-*` | Installs, updates commit hashes, and validates local or remote preset bundles. |
-| `lasagna add domain <id>` | `--layout <flat\|dir>`, `--lang <id>` | `cmd-scaffolder`, `rule-topology` | Scaffolds domain tree under requested topology mode with initial `P0` manifest. |
-| `lasagna add contract <id>` | `--idl <proto\|openapi\|native>` | `cmd-scaffolder` | Scaffolds dedicated `contracts/<id>` crate/package. |
+| `lasagna add domain <ids>...` | `--layout <flat\|dir>`, `--lang <id>` | `cmd-scaffolder`, `rule-topology` | Batch-scaffolds 1..N domains atomically (`P0` stubs). Aborts with Exit 1 and zero disk writes if any ID collides or hits banned stem. Updates `REPO_MAP.md` once. |
+| `lasagna add contract <ids>...` | `--idl <proto\|openapi\|native>` | `cmd-scaffolder` | Batch-scaffolds 1..N contract crates atomically. |
 | `lasagna codegen <id>` | `--strict` | `plugin-registry`, `sandbox`, `codegen-*` | Compiles IDL in `contracts/<id>/idl/` to `contracts/<id>/gen/` via `codegen-*` plugin. |
@@ -432,6 +443,10 @@
 ### 5.1 Topology & Whitelist Engine (`plugins/rule-topology/core`)
+* **Auxiliary & Legacy Whitelisting:** Paths matching `topology.auxiliary_paths` (`docs/**`, `.github/**`, `scripts/**`) bypass `unmapped_files` checks entirely. Paths matching `topology.legacy_paths` permit edits to existing files but unconditionally reject new untracked file additions (`LEGACY_EXPANSION_FORBIDDEN`, Exit 1).
+* **Workspace Unit Discovery (`unit_roots`):** Globs mapped in `topology.unit_roots` (e.g. `crates/*`, `packages/*`) register units either via static `kind` or dynamically via co-located `manifest.yaml#kind`, preserving macro-unit boundary constraints regardless of physical folder root.
 * **Granular Layout Resolver:** Evaluates configured `layout` per layer (`flat` vs `dir`). Rejects mixed conventions within the same layer directory.
 * **Macro-Unit & Naming Resolver:** Enforces configured `topology.defaults` across all macro units (`domain`, `kernel`, `plugin`, `contract`, `app`, `platform`, `package`, `infra`), `naming.flat_pattern` (skipped when `enforce_flat_pattern: false`), `naming.fakes_dir` (populating `ParsedModule.is_fake_adapter`), `naming.test_tiers`, and `barrel_policy`.
@@ -677,6 +692,15 @@
+### 8.6 Brownfield Onboarding & TTY Protocol (`apps/cli` & `plugins/cmd-scaffolder`)
+* **Interactive Terminal Split-Pane (`apps/cli`):** On bare `lasagna init` with TTY, launches `crossterm`/`ratatui` UI displaying live repo tree preview, detected workspace crates, and preset selection. Non-TTY or `--yes` executes headless.
+* **LOC Disqualification Gate:** If sniffed repo mass is $< 5,000$ LOC, emits mandatory low-mass ROI warning prior to blueprint generation.
+* **Pure Scaffolder Core (`plugins/cmd-scaffolder/core`):** Tree rendering and config generation logic contain zero I/O side effects, emitting pure `(ResolvedGlobalConfig, BaselineSnapshot, Vec<ScaffoldFile>)`.
+* **Day-1 Baseline Initialization:** When adopting existing units, automatically runs `baseline init` across current codebase, persisting existing AST/lint hits into `.lasagna/baseline.json` under `ToolingMutation` audit. Adopted active units receive initial phase `P5` or `P6` in `manifest.yaml`.
```

Confirm receipt for **Part 3/3** (`lasagna.whitepaper.md`).


### Part 3/3 — `lasagna.whitepaper.md`

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -102,6 +102,7 @@
 * **NO Global Mutable State, `unsafe`, or Dynamic Eval in Core:** `core/` **MUST NOT** contain module-level mutable state (`static mut`, `OnceLock`, package `var`, module `let`), `unsafe`/FFI blocks, or dynamic evaluation (`eval`, `exec`, `importlib`).
 * **NO Impure Inversion in Core:** `core/` functions **MUST NOT** accept closures, mutable references to external state, or interface/trait-object ports. `core/` processes pure value data only.
+* **NO Expansion of Legacy Strangler Paths:** In brownfield repositories, directories declared under `legacy_paths` MUST NOT accept net-new files. All new functionality MUST be introduced inside governed units.
 * **NO Dumping-Ground Files:** Generic catch-all filenames (`utils.*`, `helpers.*`, `common.*`, `misc.*`, `shared.*`) **MUST NOT** exist inside domains, plugins, or packages.
 * **NO Barrel-File Masking:** Re-export index files (`index.ts`, `__init__.py` re-exports) **SHOULD NOT** obscure direct module paths from `rg`/grep traversal, except as explicit public domain entry points.
-* **NO Unmapped, Symlinked, or Orphan Files:** Files outside declared LASAGNA topology, symlinks/hardlinks, or implementations unreferenced by production roots at `P6+` **MUST NOT** persist in the repository.
+* **NO Unmapped, Symlinked, or Orphan Files:** Files outside declared units, declared `auxiliary_paths` (`docs/`, `.github/`), or `legacy_paths`, symlinks/hardlinks, or implementations unreferenced by production roots at `P6+` **MUST NOT** persist in the repository.
@@ -124,6 +125,12 @@
 ├── platform/            # Technical Units (Observability, security, config)
 └── packages/            # Technical Units (Zero-logic primitives & IDLs)
 ```
+
+In brownfield or ecosystem-native repositories (e.g., Cargo `crates/*`, pnpm `packages/*`), physical directory nesting is decoupled from unit classification via `topology.unit_roots`. The co-located `manifest.yaml#kind` tag dictates macro-unit behavioral and DAG rules regardless of folder parentage. Non-code roots (`docs/**`, `.github/**`, `scripts/**`) are declared as `auxiliary_paths` and exempt from Layer 1 unmapped-file violations.
+
+| Path Category | Mechanical Rule | Write Permitted |
+|---|---|---|
+| **Governed Units** | Full LASAGNA L1–L6 checks per `manifest.yaml#phase`. | Controlled by phase schedule. |
+| **`auxiliary_paths`** | Layer 1 unmapped check bypassed; symlinks/hardlinks/secrets checked. | Yes. |
+| **`legacy_paths`** | Existing files ratcheted via `baseline.json`; net-new files rejected. | Modifications only. |
@@ -218,6 +225,11 @@
 Temporal development operates under two distinct execution dynamics:
 1. **Global Scaffolding Waves (`P0–P2`, `P6`):** Multi-unit or workspace-wide execution (`--scope` omitted or `--wave`). Agents establish system boundaries, write public contracts (`contracts/*`), instantiate typed skeletons with loud stubs across all domains, and mount dev harnesses in `apps/*`.
 2. **Vertical Domain Sprints (`P3–P5`):** Isolated single-domain execution (`--scope <domain>`). Independent agents implement pure core invariants, orchestrate flows, and write concrete adapters without cross-domain interference.
+
+### 5.0.1 Brownfield Strangler Adoption
+Adopting existing codebases into LASAGNA executes under a **Day-1 Green Baseline** contract:
+* Mature working code is stamped directly at **`P5`** (active adapters) or **`P6`** (live production mounts) with commit anchors locked in `phase_anchors`.
+* Pre-existing structural or AST violations are automatically snapshotted into `.lasagna/baseline.json` on initialization.
+* Net-new domains are introduced in batch via `lasagna add domain <ids>...`, initiating strictly at `P0`.
```

---

### Final Status
All 3 parts delivered. The specification now enforces:
1. **Brownfield-by-default initialization** with automatic auxiliary and strangler-fig legacy path isolation.
2. **Batch atomic scaffolding** for 1..N domains and contracts.
3. **Day-1 green baseline ratcheting** eliminating migration errors on existing working code.
4. **Physical-to-logical topology mapping** supporting native `crates/*` and `packages/*` monorepos.

Good catch. No—we missed **4 critical systemic anchor points**. Without these, the brownfield system has holes an autonomous agent will exploit within 10 minutes.

Here is what was missing:
1. **The Adversarial Threat Model (§0.3):** Agents will notice `legacy/` has no purity rules and dump all new code there to bypass gates.
2. **Deterministic Exit Codes (§9.3):** `LEGACY_EXPANSION_FORBIDDEN` was unmapped in the exit priority ladder.
3. **The Containment Sweeper (§8.1 & §8.3):** `lasagna sweep` didn't know to revert untracked additions inside `legacy_paths`.
4. **The Whitepaper Entropy Crisis (§1):** Missing the "Legacy Dumping Ground" systemic failure mode.

Here is the supplemental patch set (**Part 4/4**) to close those gaps completely.

---

### Part 4a — `lasagna-cli.architecture.md` (Threat Model, Containment & Exit Table)

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -45,6 +45,7 @@
 | **Hostile / Buggy Plugin** | Third-party `rule-*` plugin reads `.env` secrets, mutates files, or enters an infinite loop. | Default-deny capability sandbox, absolute binary path resolution, `env_scrub`, WASM fuel limits, and subprocess `SIGKILL` timeouts (`§7.4–7.5`). |
 | **Floating Remote Dependency Injection** | Dynamic branch tag (`@main`) mutates upstream plugin or preset behind CI's back. | Strict URI parser rejects mutable refs; requires 40-char commit SHA or HTTPS SHA-256; verification runs strictly offline (`§7.3`). |
+| **Legacy Strangler Bypass** | Agent creates new files inside `legacy_paths` (`legacy/**`) to bypass AST purity, token caps, or contract locks. | Layer 1 diff inspection compares git untracked/added files against `legacy_paths`; emits `LEGACY_EXPANSION_FORBIDDEN` (Exit 1); `sweep` auto-reverts additions. |
 | **Namespace Hijacking** | Domain modifies foreign DB table, cache prefix, or route without declared ownership. | Mechanical verification of `owns_*` in `manifest.yaml` against parsed AST literals (`§5.3`). |
 | **Silent Slop Insertion** | Agent inserts empty catch blocks or dummy returns (`return true`) to pass stub checks. | `AstRuleKind::NoSilentSlop` AST inspection immediately exits with code `4` (`§5.4`). |
@@ -628,6 +629,7 @@
    - Globs without leading `/` or `{unit_root}` are evaluated relative to repo root if they start with a macro-unit (`contracts/**`, `apps/**`), or relative to `{unit_root}` otherwise.
 2. Inspects active worktree via `git diff --name-only` and `git status --porcelain`.
+3. Asserts zero untracked or newly added files exist under any glob registered in `topology.legacy_paths`. Any additions trigger `LEGACY_EXPANSION_FORBIDDEN` (Exit 1).
-3. Validates every dirty file against the active `PhaseSpec.write_rules` for that file's owning unit.
+4. Validates every dirty file against the active `PhaseSpec.write_rules` for that file's owning unit.
    - **Kernel Stamp Exemption:** `REPO_MAP.md` is exempt from `--scope` rejection if its working-tree BLAKE3 digest matches `.lasagna/cache/repo_map.blake3` produced during the active execution.
-4. Fails immediately if `.lasagna/`, `lasagna.yaml`, `lasagna.lock`, `manifest.yaml` phase locks, or non-fenced sections of `AGENTS.md` / `AGENT.md` are modified outside kernel transactions (`check`, `promote`, `demote`, `baseline`, `plugin`, `sync`).
+5. Fails immediately if `.lasagna/`, `lasagna.yaml`, `lasagna.lock`, `manifest.yaml` phase locks, or non-fenced sections of `AGENTS.md` / `AGENT.md` are modified outside kernel transactions (`check`, `promote`, `demote`, `baseline`, `plugin`, `sync`).
@@ -647,7 +649,7 @@
 * **Phase-Aware Sweeper (`sweep`):** Inspects working tree diffs against the base commit SHA. Captures `pre_blake3` hashes and target paths into `AuditEvent.artifacts` (`ocsf_class_uid: 1001`) before reverting untracked debris, out-of-scope edits, and `write_rules` violations, and prunes `target/agent-*` session caches exceeding `ttl_hours`.
+* **Legacy Freeze Enforcement:** `sweep` unconditionally purges any untracked or newly staged files located inside `topology.legacy_paths`.
@@ -744,7 +746,7 @@
 | **`1`** | Spatial Topology / Nominal Type / Manifest Violation | `rule-topology` | 5 |
-| | *(Fails: illegal depth, invalid YAML, `NoTransparentTypeAliases`, `RequirePinnedDependencies`, `ZeroPhantomOwnership`, `StrictSingleFileDir`)* | | |
+| | *(Fails: illegal depth, invalid YAML, `LEGACY_EXPANSION_FORBIDDEN`, `UNMAPPED_FILE_ERROR`, `NoTransparentTypeAliases`, `RequirePinnedDependencies`, `ZeroPhantomOwnership`, `StrictSingleFileDir`)* | | |
 | **`5`** | Compiler / Test / Zombie Failure | `lang-*` / `rule-dag-purity` | 6 |
```

---

### Part 4b — `lasagna.whitepaper.md` (Problem Space & Scope Guard)

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -29,6 +29,7 @@
 | **1.3 Contract-to-Impl Drift** | Contracts live in passive docs detached from compiled types and downstream bindings. | Contracts rot immediately; agents break consumers or silently violate invariants. |
 | **1.4 Phase Blindness** | Repositories lack lifecycle state awareness per domain. | Agents prematurely write DB queries and business logic before system-wide type signatures stabilize, causing cascading rewrites. |
 | **1.5 Residual & Orphan Pollution** | Agents lack write-scope containment during panic debugging or refactoring. | Codebases accumulate unreferenced zombie files (`*_v2`, `temp.*`, `debug.*`) and cross-domain boundary leaks. |
+| **1.6 Legacy Dumping Ground** | Brownfield migrations leave ungoverned legacy folders accessible. | Agents dump new unprincipled code into old directories to dodge new architectural checks. |
@@ -300,6 +301,7 @@
 * **Mandatory Worktree Fencing:** Agents MUST operate inside ephemeral `git worktree` branches rooted at immutable commit SHAs.
 * **Phase-Aware Sweeper:** `lasagna sweep` inspects working tree diffs against the base commit SHA. Files mutated outside declared `--scope` or violating active `write_rules` are reverted immediately.
+* **Legacy Strangler Lock:** The sweeper and verification pipeline MUST immediately purge or reject any newly created file inside `legacy_paths`. Legacy directories are strictly frozen from horizontal expansion.
 * **Zombie & Orphan Pruning:** Static graph analysis from production entry points (`apps/`, `contracts/*`, plus `manifest.yaml#reachability.entrypoint` for `dynamic`/`hybrid` units) MUST flag any unreferenced or test-only implementation file as a residual zombie and block completion whenever `RequireReachabilityBfs` is scheduled.
```

---

### Now It Is Airtight
1. **Adoption path:** Brownfield repos adopt cleanly via `auxiliary_paths` and `unit_roots`.
2. **Strangler lock:** Agents are physically blocked from dumping new code into `legacy_paths` (Exit 1 + `sweep` purge).
3. **CLI Ergonomics:** Batch additions (`<ids>...`) and TTY wizard work atomically.
4. **Deterministic Exit Codes:** Every new invariant maps directly to the exit precedence table.

No. Three technical leaks still remain. If unpatched, they will crash brownfield repos on Day 2:

1. **The Legacy Import Contagion (Fatal):** A clean new domain (`domains/billing`) can `import "../../legacy/db"` and instantly rot the new architecture with legacy impure state.
2. **The Cache Invalidation Blindspot:** `.lasagna/baseline.json` was missing from `platform.invalidation_triggers`. Pruning technical debt would serve stale cached passes.
3. **The Reachability BFS Deadlock:** `reachability.production_roots` was hardcoded to `["apps/**", "contracts/**"]`. In a brownfield repo where the main runtime entry point is still inside `legacy/` or `crates/app/`, `P6` BFS flags all adopted code as orphan zombie files (`RESIDUAL_ZOMBIE_FILE`).

Here is the patch (**Part 5**) to seal these three final leaks.

---

### Part 5a — `examples/lasagna.yaml`

```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -95,6 +95,12 @@
     reject_phantom_claims: true        # Enforced when active PhaseSpec enables ZeroPhantomOwnership
   forbidden_targets:
+    # Strangler protection: Governed units MUST NOT import unprincipled legacy code
+    - source: "domains/**"
+      pattern: "legacy/**"
+      except: ["domains/*/adapters/**"] # Only adapters may touch legacy shims via local ports
+      severity: error
     - source: "domains/*/core/**"
       pattern: "(sqlx::|reqwest::|tokio::|std::fs::|node:fs|node:http|database/sql)"
       except: []
@@ -107,6 +113,7 @@
 reachability:
-  production_roots: ["apps/**", "contracts/**"]
+  production_roots: ["apps/**", "contracts/**", "legacy/**"]
   test_roots: ["*/tests/**"]
   honor_dynamic_entrypoints: true      # Uses manifest.reachability.entrypoint for dynamic/hybrid units
@@ -402,6 +409,7 @@
 platform:
   cache_dir: .lasagna/cache
   hash_algorithm: blake3
   serialization: bincode
   invalidation_triggers:
     - lasagna.yaml
     - lasagna.lock
+    - .lasagna/baseline.json
     - Cargo.toml
     - Cargo.lock
```

---

### Part 5b — `lasagna-cli.architecture.md` (Purity & Cache Invalidation)

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -467,6 +467,8 @@
 * **Declarative Layering Bans (`forbidden_targets`):** Evaluates `{ source, pattern, except, severity }` rules over import/config/doc paths prior to inline pragmas, eliminating per-file suppression clutter for declared architectural exceptions.
+* **Legacy Import Containment:** AST visitors unconditionally reject imports from `legacy_paths` inside any governed `flow/` or `core/` layer (`LEGACY_IMPORT_CONTAGION`, Exit 3). New domains may only bind to legacy code through declared `ports/` implemented inside `adapters/`.
 * **Baseline Freeze Policy:** `.lasagna/baseline.json` accepts new tech-debt baseline entries strictly before domain phase activates `AstRuleKind::FreezeBaseline`. Modifications targeting frozen domains emit `BASELINE_FROZEN_ERROR` (Exit 2).
@@ -585,6 +587,7 @@
 * **Incremental Cache Key Invalidation:** The cache key formula incorporates `blake3(.lasagna/baseline.json)`. Modifying, ratcheting, or clearing baselined debt immediately invalidates cached verification states for affected units.
@@ -747,5 +750,5 @@
 | **`3`** | Dependency / Purity / Ast Violation | `rule-dag-purity` / `pipeline` | 3 |
-| | *(Fails: DAG cycles, cross-unit imports, `NoIoInLoops`, `NoSymbolAliasing`, `NoLossyPrimitives`, `NoPrematureCaching`, `RequireBoundedIo`, `NoUnboundedQueries`, `RequireIdempotentMutations`, `RequireMinPortImplementations`, `NoHighCardinalityLabels`, `NoSqlAliasMasking`)* | | |
+| | *(Fails: DAG cycles, cross-unit imports, `LEGACY_IMPORT_CONTAGION`, `NoIoInLoops`, `NoSymbolAliasing`, `NoLossyPrimitives`, `NoPrematureCaching`, `RequireBoundedIo`, `NoUnboundedQueries`, `RequireIdempotentMutations`, `RequireMinPortImplementations`, `NoHighCardinalityLabels`, `NoSqlAliasMasking`)* | | |
```

---

### Part 5c — `lasagna.whitepaper.md` (Strangler Import Axiom)

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -93,6 +93,7 @@
 * **NO Cross-Unit Imports:** `domains/A` **MUST NOT** import `domains/B/*`, and `plugins/A` **MUST NOT** import `plugins/B/*` or `domains/*`. Inter-unit couplings target only independent `contracts/*` or `packages/*`.
+* **NO Direct Legacy Imports in Pure Layers:** Governed `flow/` and `core/` layers **MUST NOT** import files residing in `legacy_paths`. Legacy interoperability MUST route through local `ports/` and be isolated inside `adapters/`.
 * **NO Framework Leakage in Core:** `core/` **MUST NOT** import web frameworks, ORMs, HTTP clients, filesystem APIs, or environment readers.
```

---

### Final Check
* `legacy/` cannot expand (Exit 1).
* `legacy/` cannot infect `core/` or `flow/` (Exit 3).
* `legacy/` can serve as a production reachability root for Day-1 `P6` BFS.
* `.lasagna/baseline.json` changes immediately flush stale cache hits.
* `lasagna init` handles all of this automatically in `< 30s`.

**Now the specification is closed and complete.**


You caught a dead-to-rights bug. 

Hardcoding `"apps/**"` and `"contracts/**"` as root string globs **breaks the second someone moves them inside `crates/*` or `packages/*`**.

If you use `unit_roots`, the engine cannot rely on physical path strings for BFS reachability. It must be **semantic**.

---

### The Fix: Semantic Unit Kinds > Physical Paths

BFS reachability roots must resolve from `UnitKind` (`manifest.yaml#kind`), wherever the folder physically lives.

#### 1. In `examples/lasagna.yaml`

```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -107,7 +107,9 @@
 reachability:
-  production_roots: ["apps/**", "contracts/**", "legacy/**"]
+  # Automatic: Any unit with kind: app or kind: contract is a production root,
+  # whether it lives in apps/web, crates/api, or packages/billing-contract
+  production_unit_kinds: [app, contract]
+  # Physical path fallbacks for unmanaged/legacy entrypoints lacking manifest.yaml
+  extra_production_roots: ["legacy/**"]
   test_roots: ["*/tests/**"]
   honor_dynamic_entrypoints: true
```

#### 2. In `lasagna-cli.architecture.md` (§3.1 & §5.3)

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -215,7 +215,8 @@
 pub struct ReachabilityConfig {
-    pub production_roots: Vec<String>,
+    pub production_unit_kinds: Vec<UnitKind>, // Defaults to [App, Contract]
+    pub extra_production_roots: Vec<String>,  // e.g. ["legacy/**"]
     pub test_roots: Vec<String>,
     pub honor_dynamic_entrypoints: bool,
@@ -530,7 +531,9 @@
-* Compares production vs test reachability: When `RequireReachabilityBfs` is active, BFS runs from `production_roots` (`apps/**`, `contracts/**`, plus `reachability.entrypoint` for `dynamic`/`hybrid` units) separately from `test_roots`.
+* Compares production vs test reachability: When `RequireReachabilityBfs` is active, BFS seeds its queue from:
+  1. The entrypoints/roots of all resolved units where `unit.kind` matches `reachability.production_unit_kinds` (e.g. `crates/api-gateway`, `packages/contracts-billing`).
+  2. Physical file matches from `reachability.extra_production_roots` (`legacy/**`).
+  3. Explicit `manifest.reachability.entrypoint` on dynamic/hybrid units.
```

---

### Why this is airtight
* If `crates/my-cli` has `kind: app`, it's automatically a production BFS root.
* If `packages/auth-contract` has `kind: contract`, it's automatically a production BFS root.
* You never have to touch path globs when adding new apps or contracts inside `crates/` or `packages/`.


Here is the exact backend implementation patch for `lasagna init` in `lasagna-cli.architecture.md`. 

It specifies the mechanical 7-step transactional sequence executed by `plugins/cmd-scaffolder` and `domains/containment` during initialization.

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -692,10 +692,44 @@
 ### 8.6 Brownfield Onboarding & TTY Protocol (`apps/cli` & `plugins/cmd-scaffolder`)
 * **Interactive Terminal Split-Pane (`apps/cli`):** On bare `lasagna init` with TTY, launches `crossterm`/`ratatui` UI displaying live repo tree preview, detected workspace crates, and preset selection. Non-TTY or `--yes` executes headless.
 * **LOC Disqualification Gate:** If sniffed repo mass is $< 5,000$ LOC, emits mandatory low-mass ROI warning prior to blueprint generation.
-* **Pure Scaffolder Core (`plugins/cmd-scaffolder/core`):** Tree rendering and config generation logic contain zero I/O side effects, emitting pure `(ResolvedGlobalConfig, BaselineSnapshot, Vec<ScaffoldFile>)`.
-* **Day-1 Baseline Initialization:** When adopting existing units, automatically runs `baseline init` across current codebase, persisting existing AST/lint hits into `.lasagna/baseline.json` under `ToolingMutation` audit. Adopted active units receive initial phase `P5` or `P6` in `manifest.yaml`.
+
+### 8.7 `lasagna init` Transactional Backend Sequence
+The `init` backend operates as an atomic two-phase commit (2PC) pipeline inside `plugins/cmd-scaffolder`:
+
+1. **Workspace Inspection & Auto-Sniff (<15 ms):**
+   - Traverses workspace roots using parallel `ignore::WalkBuilder`.
+   - Inspects existing manifests (`Cargo.toml#workspace.members`, `pnpm-workspace.yaml`, `package.json#workspaces`, `go.work`).
+   - Classifies existing directories into `auxiliary_paths` (`docs/`, `.github/`, `scripts/`, `examples/`), `legacy_paths` (`src/`, `legacy/`), and `unit_roots` (`crates/*`, `packages/*`, `domains/*`).
+   - Sniffs existing AI harnesses (`AGENTS.md`, `CLAUDE.md`, `.cursor/rules/`, `GEMINI.md`).
+
+2. **Preset Fetch & Lock Pinning:**
+   - Resolves target `preset` (builtin or remote `SourceUri`). Asserts immutable commit SHA.
+   - Calculates `preset_sha256 = blake3(preset_bundle_bytes)`.
+   - Staged write: Prepares `lasagna.lock` pinning resolved preset digest and builtin plugin capabilities.
+
+3. **Manifest & Topology Synthesis:**
+   - Synthesizes `lasagna.yaml` containing resolved `unit_roots`, `auxiliary_paths`, `legacy_paths`, and `production_unit_kinds: [app, contract]`.
+   - **Adopted Units:** Synthesizes `manifest.yaml` inside existing unit folders, stamped at `phase: P6` (if wired in app/entrypoint) or `P5` (if standalone domain), populating `phase_anchors.<phase>: <git_HEAD_sha>`.
+   - **New Batch Units:** If `--add-domain <ids>...` is passed, scaffolds initial `P0` skeletons (`manifest.yaml`, `AGENT.md` with `## Negative Invariants`) atomically.
+
+4. **Day-1 Baseline Ratchet Generation:**
+   - Invokes Layer 1–Layer 3 AST static passes in-memory across all adopted units.
+   - Collects all pre-existing architectural debt (token cap breaches, banned stems, impure core patterns, cross-domain imports).
+   - Normalizes violations into debt keys: `(rule_id, canonical_file_path, normalized_ast_hash)`.
+   - Staged write: Serializes sorted debt entries to `.lasagna/baseline.json`.
+
+5. **Harness Fence Sync:**
+   - Renders the `<400`-token system prompt containing active phase matrix, `REPO_MAP.md` summary, and `check` rules.
+   - Atomically injects text between `<!-- lasagna:begin -->` and `<!-- lasagna:end -->` in all detected harness files.
+
+6. **Atomic Commit & Rollback Guard:**
+   - Acquires OS lock `.lasagna/.lock`.
+   - Staged changes are written to `.lasagna/tmp/init/` and validated.
+   - Atomic rename swaps `.lasagna/baseline.json`, `lasagna.yaml`, `lasagna.lock`, and synthesized `manifest.yaml` files into place via filesystem rename.
+   - On any I/O or validation failure, purges `.lasagna/tmp/init/`, restores git status to pre-init state, and exits with code `1`.
+
+7. **Ledger Audit & Smoke Verification:**
+   - Appends `AuditEvent { category: ToolingMutation, action: "init", forced: false }` to `.lasagna/audit/events.jsonl` and updates `.lasagna/audit/head.sig`.
+   - Immediately invokes `domains/pipeline::run_check(Scope::Global)`.
+   - Emits passing Day-1 Check HUD with zero errors, baselined debt summary, and terminates with Exit `0`.
```

---

### Key Backend Invariants Enforced
* **Zero Partial Writes:** If step 4 (baseline generation) or step 2 (preset resolution) fails, step 6 aborts. Zero modified files remain on disk.
* **Instant Exit 0:** Because step 4 baselines existing code before step 7 calls `run_check`, the developer gets a passing green HUD on their first run.
* **Locked Tip Audit:** Step 7 immediately writes the genesis audit hash into `.lasagna/audit/events.jsonl`, binding the entire initialization to an immutable BLAKE3 chain.
