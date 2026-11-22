```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -12,6 +12,13 @@ topology:
   min_viable_mass_loc: 500             # <500 LOC domains forced to `flat` w/o ports/
   reject_empty_layers: true            # In `dir` mode, 0-file layer dirs emit TOPOLOGY_EMPTY_LAYER
   allow_barrel_reexports: false        # Bans index.ts / __init__.py masking (except domain root)
+
+  file_limits:                         # Phase-gated; evaluated only on layers unlocked by phase
+    dir_layer:
+      min: 2                           # 0 = TOPOLOGY_EMPTY_LAYER; 1 = warn (error at P7 / --strict)
+      max: 8                           # Per non-test `dir` layer (core, adapters, flow, ports)
+    unit_impl_max: 16                  # Combined flow + core + ports + adapters file ceiling
+    contract_max: 6                    # Per contracts/<id> excluding gen/** and tests/**
+    tests_max: 20                      # Per tests/ layer
 
   units:
     core: [apps, domains, contracts, platform, packages, infra]
@@ -51,6 +58,7 @@ topology:
 # ------------------------------------------------------------------------------
 token_budget:
   tokenizer: cl100k_base               # cl100k_base | o200k_base (tiktoken-rs)
+  warn_threshold: 0.8                  # Emit L2 warning & footer flag before hitting hard cap
 
   caps:
     per_file: 3000                     # Base cap * language token_multiplier (WP §6.3)
@@ -94,8 +102,19 @@ ast_rules:
     reject_empty_catch: true           # Exit 4 (NO_SILENT_SLOP)
     reject_dummy_returns: true         # return true / return [] in stubs -> Exit 4
     require_loud_sentinels: true       # todo!(), unimplemented!(), NotImplementedError
+    max_stubs_per_file: 5              # Hard ceiling on loud stubs per file in P2–P3
     enforce_stub_until: true           # Expired `// stub-until: P<n>` -> Exit 4
     require_pragma_reason: true        # `// lasagna-ignore: RULE (reason: ..., until: P<n>)` -> INVALID_PRAGMA
     require_pragma_until: true         # Rejects open-ended suppressions and any active pragma at P7
+
+  semantic_drift:                      # Fuzzy & synonym collision checks across contracts & manifests
+    enabled: true
+    fuzzy_max_distance: 2
+    fuzzy_min_word_length: 5
+    synonyms:
+      - [postgres, postgresql, pg]
+      - [auth, authentication, signin]
+      - [api, endpoint, route]
+      - [db, database, storage]
 
 # ------------------------------------------------------------------------------
 # 4. NAMESPACE ISOLATION & REACHABILITY (WP §4.3, ARCH §5.3)
@@ -108,9 +127,16 @@ namespaces:
     events: true                       # manifest.owns_events | subscribes_events
     routes: true                       # manifest.owns_routes
     env: true                          # manifest.owns_env
+  forbidden_targets: []                # [{ source: glob, pattern: regex, except: [glob], severity: error|warn }]
 
 reachability:
   static_roots: ["apps/**", "contracts/**", "*/tests/**"]
   honor_dynamic_entrypoints: true      # Uses manifest.reachability.entrypoint for dynamic/hybrid units
+  external_roots: {}                   # Sibling contract roots: { <alias>: "../repo/contracts" }
 
 # ------------------------------------------------------------------------------
 # 5. LANGUAGE PROFILES (WP §7, ARCH §7.1, §8.4)
@@ -188,6 +214,14 @@ lifecycle:
 # ------------------------------------------------------------------------------
 containment:
   worktree_fencing: true
+  isolation:
+    mode: require-target-prefix        # Isolate concurrent build outputs per worktree/session
+    prefix: "target/agent-"            # Enforced on compiler/test delegates and MCP sessions
+  negative_invariants:
+    required: true                     # Require `## Negative Invariants` heading in every AGENT.md
+    anchor: "Negative Invariants"
+
   hard_control_locks:                  # Modified strictly via kernel commands; else Exit 6
     - ".git/**"
     - ".lasagna/**"
```

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -117,7 +117,7 @@ To enable stateless AI execution without conversational history, control metadat
 ### 3.3 Control-Plane Artifacts
 To enable stateless AI execution without conversational history, control metadata MUST be co-located:
 
 * **`REPO_MAP.md` (Root):** Kernel-locked summary of all domains, current phases, and public exports; automatically regenerated on `lasagna check` pass locally and verified byte-identical in CI.
-* **`AGENT.md` (Domain):** Hard-capped ($\le 600$ tokens) operational constraints, domain invariants, and local verification commands. MUST NOT duplicate code signatures.
+* **`AGENT.md` (Domain):** Hard-capped ($\le 600$ tokens) operational constraints, mandatory `## Negative Invariants` heading, and local verification commands. MUST NOT duplicate code signatures.
 * **`manifest.yaml` (Domain):** Machine-readable state declaration:
   ```yaml
   id: payment
@@ -139,6 +139,7 @@ Structural topology is explicitly configurable per layer via the 3-tier cascade
 * **`flat`:** Suffix-scoped files at domain root (`<dom>.flow.ts`, `<dom>.core.ts`, `<dom>.adapter.ts`).
 * **`dir`:** Dedicated layer subdirectories (`flow/*.ts`, `core/*.ts`, `adapters/*.ts`).
 * **Mixed Chaos Banned:** A layer configured as `dir` MUST NOT contain root-level suffixed files, and vice versa. Depth remains $\le 3$ levels from unit root.
+* **Bounded File Mass:** Phase-unlocked `dir` layers MUST satisfy `[2..8]` files (single-file `dir` layers collapse to `flat`), unit implementations MUST NOT exceed `16` files, contracts MUST NOT exceed `6` non-generated files, and `tests/` MUST NOT exceed `20` files.
 
 ### 3.5 Granular Unit & Extensibility Configuration
 Architectural topology is configurable per macro-unit or individual unit via the 3-tier cascade (`lasagna.yaml` → `manifest.yaml`), preserving zero overhead for standard domain repositories:
@@ -220,7 +221,7 @@ Temporal development strictly follows spatial execution topology (`contracts` →
 ### 5.3 Progressive Stubbing Laws
 1. **Loud Sentinels Mandatory:** Stubs MUST panic or return explicit typed sentinels (`todo!()`, `unimplemented!()`, `throw new NotImplementedError()`, `Err(NotImplemented)`).
 2. **Silent Slop Banned:** Empty catch blocks, mock returns (`return true`, `return []`), and default payloads pretending completion trigger immediate failure (`NO_SILENT_SLOP`).
-3. **Phase-Bound Pragmas & Expiration:** Transient loud stubs MUST declare `// stub-until: P<n>`, and inline suppressions MUST declare `// lasagna-ignore: <rule> (reason: <text>, until: P<n>)`. Compiling past target phase or reaching `P7` with any active pragma fails verification (`ZeroPragmas`).
+3. **Phase-Bound Pragmas & Stub Caps:** Files MUST NOT exceed `max_stubs_per_file` (`5`). Transient loud stubs MUST declare `// stub-until: P<n>`, and inline suppressions MUST declare `// lasagna-ignore: <rule> (reason: <text>, until: P<n>)`. Compiling past target phase or reaching `P7` with any active pragma fails verification (`ZeroPragmas`).
 
 ### 5.4 Demotion & Containment
 Demoting a domain to $P_k$ enforces immediate spatial containment:
@@ -247,6 +248,7 @@ In multi-agent monorepos, mature domains (`P5+`) coexist with nascent domains (`
 * **1:1 Contract Coverage:** Under `contract_mode: owned`, every public operation declared in `contracts/<id>` MUST map to a concrete `flow/` handler at `P3+` and adapter binding at `P5+`. Under `contract_mode: consumer`, the unit MUST implement all required hooks of its declared `implements: contracts/<abi>` target.
 * **Breaking Change Protocol:** Modifying a locked `contracts/<id>` file at `P2+` triggers semantic `contract-diff`. Additive changes require `--allow-contract-change`; breaking changes require new major packages (`contracts/<id>-v2`) or cascading demotion (`demote --cascade`).
 * **Branch-Safe Rollback:** Phase transitions record commit SHAs in `manifest.yaml` `phase_anchors` so `demote --restore` operates deterministically per branch and worktree without global mutable tags.
+* **Semantic Drift & Polyrepo Contracts:** Contract exports and `manifest.yaml` namespaces (`owns_*`) are checked for synonym collisions and edit-distance typos (`<= 2`). Cross-repo contracts resolve via declared `external_roots`.
 
 ## 6. Agentic Ergonomics & Mechanical Containment
 
@@ -276,7 +278,7 @@ Tooling minimizes context token footprint by reading dedicated `contracts/*`:
 $$C_{\text{task}} = C_{\text{discovery}} + C_{\text{reading}} + C_{\text{contracts}} + C_{\text{verification}}$$
 
 * **BPE Token Budgeting:** Complexity limits MUST be measured in tokenizer units (BPE/`tiktoken`), not naive line counts, to normalize verbosity across languages.
-* **Default Caps:** `AGENT.md` MUST NOT exceed `600` tokens; source files SHOULD NOT exceed `3,000` tokens; a full Tier 2 + Tier 3 task slice SHOULD remain below `12,000` tokens.
+* **Default Caps & Early Warning:** `AGENT.md` MUST NOT exceed `600` tokens; source files MUST NOT exceed `3,000` tokens; a full Tier 2 + Tier 3 task slice MUST remain below `12,000` tokens. Reaching `80%` (`warn_threshold: 0.8`) triggers an early split warning in the verification footer.
 * **Tiered Contract Injection:** `lasagna ctx` injects dependent domain types directly from `contracts/<dep>/*` without scanning producer domain implementations.
 
 ### 6.4 Shell-Native Design
@@ -290,7 +292,7 @@ Parallel agent execution MUST follow a strict **Freeze-then-Partition** protocol
 1. **Contract Freeze (`P1`):** Interface signatures in `contracts/<id>` are verified before downstream implementation begins.
 2. **Worktree Isolation:** Worker agents MUST execute inside independent `git worktree` sandboxes.
 3. **Scope Fencing:** Agent tasks are locked to a single domain (`--scope <domain>`). Mutations outside active scope are rejected at verification.
-4. **Zero Shared-File Contention:** Concurrent agents MUST NOT hold write permissions on the same domain or contract package.
+4. **Zero Shared-File or Build Contention:** Concurrent agents MUST NOT hold write permissions on the same domain/contract package and MUST isolate compiler/build outputs under `target/agent-<session>/`.
 
 ### 6.6 Mechanical Workspace Containment
 Markdown instructions do not stop an agent from mutating files during error recovery. Containment is enforced at Git boundaries:
@@ -369,7 +371,7 @@ To translate this whitepaper into tooling without recreating config bloat or slo
 ### 8.4 Bridge to Implementation (`lasagna-cli.architecture.md`)
 To translate this whitepaper into tooling without recreating config bloat or slow plugin ecosystems, `lasagna-cli` MUST adhere to three implementation contracts:
 1. **Plugin-First Microkernel:** Workspace snapshotting, CST parsing/caching, capability sandboxing, L1–L6 orchestration, git containment, and redacted governance observability/attestation execute in the microkernel. Languages (`lang-*`), lifecycle state machines (`lifecycle-*`), architectural rules (`rule-*`), context packers (`ctx-*`), harness syncers (`sync-*`), and scaffolders (`cmd-*`) bind exclusively through the plugin ABI (with built-in defaults statically linked and third-party extensions executed via **WASM** or **Batch JSON-RPC over stdio**), compiled into cached schemas for sub-10ms hot-path enforcement.
-2. **3-Tier Config Cascade & Presets:** Named topology/lifecycle presets (`sdd-8`, `lean-4`, `lib-3`, or custom packs) keep `lasagna.yaml` compact → Global overrides (`lasagna.yaml`) → Domain overrides (`manifest.yaml`) → Expiring `reason:`/`until:` inline pragmas.
+2. **3-Tier Config Cascade & Presets:** Named topology/lifecycle presets (`sdd-8`, `lean-4`, `lib-3`, or custom packs) keep `lasagna.yaml` compact → Global overrides (`lasagna.yaml`) → Domain overrides (`manifest.yaml`) → Declarative `forbidden_targets` with `except:` globs → Expiring `reason:`/`until:` inline pragmas. Parameter sections deep-merge over defaults and MUST NOT silently disable check engines.
 3. **Single Source of CI Truth:** Local agent loops (`lasagna check`) and remote CI (`lasagna ci --strict`) MUST execute the exact same verification binary.
```

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -39,6 +39,7 @@ Autonomous agents routinely attempt accidental or heuristic bypasses during erro
 | **Control-Plane & Baseline Tampering** | Agent edits `lasagna.yaml`, `REPO_MAP.md`, `.lasagna/baseline.json`, flips `phase: P4` in `manifest.yaml`, or disables `.git/hooks`. | Layer 6 fails immediately if locked control files are modified outside dedicated kernel transactions (`check`, `promote`, `demote`, `baseline`, `plugin`). |
 | **Self-Certification Bypass** | Agent invokes `lasagna promote` after writing dummy passes. | `approval_policy` blocks `CiOrHuman` transitions locally. Layer 6 rejects unauthorized phase ceiling promotions. |
 | **Unchecked Demotion / Wipe** | Agent demotes a `P5+` domain locally or runs `demote --restore` to wipe code/locks without trace. | `demote` enforces `max(current.approval, target.approval)`, requires `--reason`, snapshots `pre_restore_diff_hash`, and emits signed attestation on `Signed` phases. |
+| **Build-Artifact Stomping** | Concurrent agents share root `target/` or `dist/` directories, corrupting artifacts or blocking on cargo locks. | `containment.isolation` forces compiler/test delegates and MCP sessions to emit under `target/agent-<session>/`. |
 | **Locked Contract Bypass** | Agent modifies `contracts/B/*` while assigned to `payment`, or alters frozen contract at `P2+`. | `--scope` diff lock + `contract-diff` AST comparator rejects unauthorized contract edits without `--allow-contract-change`. |
 | **Shell Redirection Escape** | Agent writes rogue files using raw `bash` (`cat <<EOF`, `sed`, `tee`). | Post-task `lasagna check --scope <domain>` inspects `git status --porcelain`; `sweep` auto-reverts out-of-scope and locked-layer mutations (`[WP §6.5]`). |
 | **Hostile / Buggy Plugin** | Third-party `rule-*` plugin reads `.env` secrets, mutates files, or enters an infinite loop. | Default-deny capability sandbox + WASM fuel limits / subprocess `SIGKILL` timeouts (`§7.4–7.5`). |
@@ -323,13 +324,20 @@ All functions inside `domains/*/core/` and `plugins/*/core/` accept immutable `c
 * **Granular Layout Resolver:** Evaluates configured `layout` per layer (`flat` vs `dir`). Rejects mixed conventions within the same layer directory.
 * **Extension & Layer Whitelist Resolver:** Enforces configured `topology.units` (enabling `plugins/*` only when declared) and per-unit `allowed_layers` (`[flow, core, ports, adapters, tests]` default; custom subsets such as `[core, assets, tests]` when configured).
 * **Banned Stem Matcher:** Rejects file stems matching `utils`, `helpers`, `common`, `misc`, `shared`, `temp`, `scratch`, `debug`, or regex `.*(_v\d+|_old|_copy|\.bak)$`.
-* **Empty-Layer Rejector:** In `dir` layout mode, declared layer directories containing `0` valid source files emit `TOPOLOGY_EMPTY_LAYER`. Ignored in `flat` mode.
+* **Phase-Gated File Limits:** Evaluates `topology.file_limits` strictly on phase-unlocked layers: `0` files in `dir` mode emits `TOPOLOGY_EMPTY_LAYER`; `1` file emits `TOPOLOGY_SINGLE_FILE_DIR` (warn in `P2–P6`, error in `P7` / `--strict`, recommending `flat`); exceeding `dir_layer.max` (`8`), `unit_impl_max` (`16`), `contract_max` (`6`), or `tests_max` (`20`) fails L1.
+* **Negative Invariants Guard & External Roots:** Verifies `AGENT.md` contains the `containment.negative_invariants.anchor` heading (`## Negative Invariants`) and resolves `reachability.external_roots` sibling contract paths with canonical traversal guards.
 * **Codegen Exemption:** Paths matching `contracts/*/gen/**` are exempt from AST cyclomatic and token caps; verified solely by IDL checksum parity against `contracts/*/idl/**`.
 
 ### 5.2 3-Tier Config & Pragma Resolver (`plugins/rule-topology/core`)
 Config precedence resolves deterministically from lowest to highest specificity:
 $$\text{Preset Defaults} \prec \text{Root } \texttt{lasagna.yaml} \prec \text{Domain } \texttt{manifest.yaml} \prec \text{Inline Pragma}$$
+* **Check vs. Parameter Reconciliation:** Parameter/output blocks (`token_budget`, `telemetry`, `containment.isolation`) deep-merge partial overrides over defaults and never silently disable check engines. Explicit `severity: off` overrides are rejected at `P7` and `--strict`.
+* **Declarative Layering Bans (`forbidden_targets`):** Evaluates `{ source, pattern, except, severity }` rules over import/config/doc paths prior to inline pragmas, eliminating per-file suppression clutter for declared architectural exceptions.
 * **Mandatory Pragma Reason & Expiry:** Inline suppressions (`// lasagna-ignore: <rule_id> (reason: <text>, until: P<n>)`) missing a non-empty `reason:` or expired/invalid `until:` target are rejected as `INVALID_PRAGMA` and do not suppress diagnostics.
 
 ### 5.3 DAG & Zombie Guillotine (`plugins/rule-dag-purity/core`)
@@ -340,7 +348,8 @@ Config precedence resolves deterministically from lowest to highest specificity:
 * **Flow Role Purity:** `flow/` functions allow arbitrary control-flow branching over `Result`/`Option` and port calls. Functions containing business calculations, arithmetic operations, raw SQL, or regex emit `FLOW_PURITY_LEAK`.
 * **Env Lookup Ban:** AST pass bans calls to `std::env::*` or `process.env` in `domains/*/core/*` and `domains/*/adapters/*`. Violations emit `ENV_LEAK_IN_DOMAIN`.
-* **Namespace Collision Check:** Validates parsed AST literals in `adapters/` against declared manifest keys (`owns_tables`, `owns_cache_prefixes`, `owns_events`, `owns_routes`, `owns_env`). Collisions emit `NAMESPACE_COLLISION`.
+* **Namespace & Semantic Drift Check:** Validates parsed AST literals in `adapters/` against declared manifest keys (`owns_tables`, `owns_cache_prefixes`, `owns_events`, `owns_routes`, `owns_env`), emitting `NAMESPACE_COLLISION` with deterministic edit-distance `did you mean` hints in `agent_fix_hint`. Runs `semantic_drift` (Levenshtein `<= 2`, `min_word_length: 5`, configured `synonyms`) across `contracts/*/exports` and `manifest.yaml` `owns*` declarations.
+* **Stub Density Ceiling:** Enforces `ast_rules.anti_slop.max_stubs_per_file` (`5`) across `ParsedModule.loud_stubs`.
 * **Technical Rule-of-Three:** Hashes normalized AST function subtrees in `domains/*/core/*`. Non-business utility subtrees appearing across $\ge 3$ domains with node count $\ge 15$ emit `RULE_OF_THREE_CLONE`.
 * **Schema Table Isolation:** Compares `ParsedModule.sql_tables` in `adapters/`: table reads must be declared in `manifest.owns_tables` or `manifest.reads_tables`; table mutations (`INSERT`, `UPDATE`, `DELETE`) on foreign tables or undeclared tables emit `CROSS_DOMAIN_TABLE_ACCESS`.
 * **Zombie / Orphan Pruning:** When active `PhaseSpec` enables `RequireReachabilityBfs`, builds `ModuleReachability` and runs BFS from `apps/*`, `contracts/*`, `*/tests/*`, plus `manifest.reachability.entrypoint` for units with `discovery: dynamic | hybrid`. Any unvisited implementation file in `flow/`, `core/`, `adapters/`, or `plugins/` emits `RESIDUAL_ZOMBIE_FILE` (`[WP §6.5]`).
@@ -356,9 +365,9 @@ Config precedence resolves deterministically from lowest to highest specificity:
   * Newly added export → **Non-Breaking** (permitted under `AdditiveContractOnly` with `--allow-contract-change`).
 
 ### 5.5 Context & Token Engine (`plugins/ctx-bpe/core`)
-* **Normalized Token Cap:** Computes `effective_cap = base_cap * profile.token_multiplier` (`[WP §7.1]`). Flags files exceeding `per_file` or `AGENT.md` exceeding `600` BPE tokens.
+* **Normalized Token Cap & Early Warning:** Computes `effective_cap = base_cap * profile.token_multiplier` (`[WP §7.1]`). Emits a Layer 2 warning at `token_budget.warn_threshold` (`0.8`) and fails at `1.0` (`per_file` or `AGENT.md > 600` BPE tokens).
 * **Target & Dependency Assembly (`ctx`):**
   1. **Target Domain:** Reads active layer files matching current phase. **Files marked `QuarantinedFuture` (from demoted phases) are unconditionally excluded.**
-  2. **Contract Ingestion:** Ingests types and signatures from `contracts/<dep>/*` as declared in `manifest.yaml` `depends_on`. Foreign domain implementation files are never read.
+  2. **Contract Ingestion:** Ingests types and signatures from `contracts/<dep>/*` (and declared `reachability.external_roots` aliases) per `manifest.yaml` `depends_on`. Foreign domain implementation files are never read.
   3. **Tier Fallbacks:** If token count exceeds budget, strips unreferenced exported symbols (Tier B), then strips private implementations (Tier C). Semantic contract docstrings are preserved.
 * **Budget Overflow Gate:** If Tier C still exceeds `task_context_cap` (`12,000`), emits `TASK_CONTEXT_OVERFLOW` advising domain partitioning.
 
@@ -492,6 +501,7 @@ Enforces scope bounds across all workspace mutations regardless of mutation sour
 1. Inspects active worktree via `git diff --name-only` and `git status --porcelain`.
 2. Validates all modified files against active `--scope <domain>` and declared `write_rules` in `PhaseSpec`.
 3. Fails immediately if `.lasagna/`, `lasagna.yaml`, `lasagna.lock`, `REPO_MAP.md`, or `manifest.yaml` are modified outside kernel transactions (`check`, `promote`, `demote`, `baseline`, `plugin`).
+4. Under `containment.isolation.mode: require-target-prefix`, injects and verifies isolated compiler/test output paths (`target/agent-<session>/`) and rejects shared root build-output mutations.
-4. Any mutation violating scope or phase ceiling triggers Layer 6 exit code `6`; `lasagna sweep` reverts violating paths.
+5. Any mutation violating scope, isolation prefix, or phase ceiling triggers Layer 6 exit code `6`; `lasagna sweep` reverts violating paths.
```

No—the first pass left the IR structs, `AstRuleKind`, pipeline/exit tables, `cmd-scaffolder`, and `§8.3` whitepaper table out of sync. Here are the remaining patches to close every reference:

```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -111,6 +111,7 @@ ast_rules:
     enabled: true
     fuzzy_max_distance: 2
     fuzzy_min_word_length: 5
+    targets: [contracts_exports, owns_tables, owns_events, owns_routes, owns]
     synonyms:
       - [postgres, postgresql, pg]
       - [auth, authentication, signin]
```

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -355,12 +355,12 @@ The enforcement engine MUST execute checks in **fail-fast latency order**, term
 
 | Order | Layer | Mechanism | Latency Target | Enforced Invariants |
 |---|---|---|---|---|
-| **1** | **Structural** | Filesystem & YAML scan | `< 5 ms` | Whitelist topology, depth $\le 3$, `manifest.yaml` schema, no empty layers or banned filenames. |
-| **2** | **Lexical & Token** | BPE Tokenizer + Regex | `< 15 ms` | Token caps; `NoSilentSlop` AST inspection; expired `// stub-until` sentinels and `// lasagna-ignore` pragmas. |
-| **3** | **Syntactic (AST)** | Native Tree-sitter | `< 50 ms` | DAG cycles, zero cross-domain imports, clone detection, phase ceilings, namespace ownership. |
+| **1** | **Structural** | Filesystem & YAML scan | `< 5 ms` | Whitelist topology, depth $\le 3$, phase-gated `file_limits`, `manifest.yaml` schema, `AGENT.md` `## Negative Invariants` heading, no empty layers or banned filenames. |
+| **2** | **Lexical & Token** | BPE Tokenizer + Regex | `< 15 ms` | Token caps (`warn_threshold: 0.8`); `max_stubs_per_file`; `NoSilentSlop` AST inspection; expired `// stub-until` sentinels and `// lasagna-ignore` pragmas. |
+| **3** | **Syntactic (AST)** | Native Tree-sitter | `< 50 ms` | DAG cycles, zero cross-domain imports, `forbidden_targets` (`except:`), clone detection, `semantic_drift`, phase ceilings, namespace ownership. |
 | **4** | **Semantic & Purity** | Compiler Delegate + AST | `1–5 s` | Native compiler pass (`tsc`/`cargo`/`go vet`/`mypy`) + AST purity checks in `core/`. |
 | **5** | **Behavioral** | Graph & Contract Tests | `2–15 s` | Behavioral contract test suites, reachability BFS, phase-gated integration suites. |
-| **6** | **Diff & Scope** | Git Head Inspection | `< 15 ms` | Git diff verification against base commit; control-plane, `REPO_MAP.md`, and audit-ledger lock enforcement; pre-sweep forensic hashing; residual file cleanup. |
+| **6** | **Diff & Scope** | Git Head Inspection | `< 15 ms` | Git diff verification against base commit; `target/agent-<session>/` build-artifact isolation; control-plane, `REPO_MAP.md`, and audit-ledger lock enforcement; pre-sweep forensic hashing; residual file cleanup. |
```

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -148,14 +148,22 @@ pub struct WorkspaceSnapshot {
     pub config: ResolvedGlobalConfig,
     pub lifecycle_schema: LifecycleSchema,
     pub resolver_configs_hash: [u8; 32], // Hash of tsconfig.json, Cargo.toml, go.mod, pyproject.toml
+    pub external_roots: BTreeMap<String, PathBuf>, // Resolved canonical sibling contract roots
     pub domains: BTreeMap<DomainId, DomainState>,
     pub plugins: BTreeMap<DomainId, DomainState>, // Populated when topology.units.extensions is enabled
     pub contracts: BTreeMap<ContractId, ContractState>,
     pub apps: Vec<AppUnit>,
     pub packages: Vec<PackageUnit>,
     pub unmapped_files: Vec<PathBuf>, // Immediate Layer 1 failure if non-empty
 }
 
+pub struct ControlFiles {
+    pub agent_md_path: PathBuf,
+    pub agent_md_bytes: u64,
+    pub has_negative_invariants: bool, // Verifies `## Negative Invariants` heading presence
+}
+
 pub struct DomainState {
     pub id: DomainId,
     pub manifest: DomainManifest,     // phase: PhaseId, owns, owns_tables, depends_on, quarantined_fakes, phase_anchors
@@ -264,6 +272,7 @@ pub struct CheckStateFooter {
     pub loud_stubs: (u32, u32),       // (active_allowed, next_gate_blockers)
     pub dirty_files_count: u32,
     pub task_tokens: (u32, u32),      // (current, budget_cap)
+    pub token_warn: bool,             // True when current >= budget_cap * warn_threshold
 }
 
 pub enum ActorAuthStrength { VerifiedOidc, SignedKey, LocalOsCred, UnverifiedClaim }
@@ -387,15 +396,15 @@ On a passing run (`Exit 0`), local `lasagna check` atomically refreshes `REPO_MA
   WorkspaceSnapshot (§3.1)
          │
          ▼
-  [L1] Structural (rule-topology)      ──▶ Error? Exit 1 + Footer
+  [L1] Structural (rule-topology: file_limits, Negative Invariants) ──▶ Error? Exit 1 + Footer
          │
          ▼
-  [L2] Lexical Bans, Silent Slop & Expired Stubs (pipeline + ctx-bpe) ─▶ Error? Exit 4 + Footer
+  [L2] Lexical Bans, Silent Slop, Stub Caps & Token Budgets (warn@80%) ─▶ Error? Exit 4 + Footer
          │
          ▼ (rayon parallel + .lasagna/cache/)
-  [L3] AST + Zero Cross-Unit + Clones + Namespace Locks (rule-dag-purity) ──▶ Error? Exit 2 or 3 + Footer
+  [L3] AST + DAG + forbidden_targets + semantic_drift + Namespace Locks ──▶ Error? Exit 2 or 3 + Footer
          │
          ▼ (affected-only pruned)
   [L4] Native Compilers (lang-*) + Pure Value Verification ──▶ Error? Exit 5 + Footer
          │
          ▼
   [L5] Behavioral Contract Tests (lifecycle-*), Zombies & Integration ──▶ Error? Exit 2 or 5 + Footer
          │
          ▼
-  [L6] Git --scope & Residual Check (containment) ──▶ Error? Exit 6 + Footer
+  [L6] Git --scope, target/agent-* Isolation & Residual Check ──▶ Error? Exit 6 + Footer
          │
          ▼
      Exit 0 + Footer
@@ -471,7 +480,7 @@ pub struct PhaseSpec {
 }
 pub enum AstRuleKind {
     NoFunctionBodies, NoBranchingOrDefaults, NoUntypedEscapeHatches, NoInfraAnnotations,
-    StubOnlyWithSentinel, ZeroStubs, NoSilentSlop, PureOnly, RequirePureValueSignatures,
+    StubOnlyWithSentinel, MaxStubsPerFile(u16), ZeroStubs, NoSilentSlop, PureOnly, RequirePureValueSignatures,
     MaxFlowCyclomatic(u16), NoExternalIo, ZeroCrossDomainImports,
     EnforceNamespaceOwnership, RequireBehavioralContractPass, RequireReachabilityBfs,
     RuleOfThreeClones, ZeroDeadExports, ZeroUnusedDeps, ZeroPragmas,
@@ -527,7 +536,7 @@ Enforces scope bounds across all workspace mutations regardless of mutation sour
 
 ### 8.5 Scaffolder Template Engine (`plugins/cmd-scaffolder`)
-Embeds `minijinja` blueprints via `include_dir!` (`ts-api`, `rust-workspace`, `go-service`, `python-worker`) plus built-in lifecycle presets (`sdd-8`, `lean-4`, `lib-3`) and supports `lasagna preset create|list|validate` for custom org topology/lifecycle packs. Generated output contains **zero references or dependencies** on `lasagna` (`[WP §8.1]`).
+Embeds `minijinja` blueprints via `include_dir!` (`ts-api`, `rust-workspace`, `go-service`, `python-worker`) plus built-in lifecycle presets (`sdd-8`, `lean-4`, `lib-3`) and supports `lasagna preset create|list|validate` for custom org topology/lifecycle packs. Scaffolded `AGENT.md` templates emit the mandatory `## Negative Invariants` heading. Generated output contains **zero references or dependencies** on `lasagna` (`[WP §8.1]`).
 
 ---
 
@@ -540,7 +549,7 @@ Emits canonical `P0–P7` bounds enforcing spatial call sequence (`contracts` → `
 |---|---|---|---|---|---|
 | **`P0`** | `Agent` | `manifest.yaml`, `AGENT.md`; code locked | Acyclic `depends_on`; unique namespace declarations; zero code | Upstream N/A; `apps/*` `Forbidden` | L1–L2 only |
 | **`P1`** | `Agent` | `contracts/<dom>/*`; domain code locked | `NoFunctionBodies`, `NoBranchingOrDefaults`, `NoUntypedEscapeHatches` | Upstream $\ge P1$; `apps/*` `Forbidden` | L4 typechecks `contracts/` |
-| **`P2`** | `Agent` | `ports/*`, `flow/*`, `core/*` stubs, `adapters/fakes/*`, `apps/*` dev mount | `StubOnlyWithSentinel`, `NoSilentSlop`, `NoExternalIo` in fakes; real adapters locked | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.smoke.*` |
+| **`P2`** | `Agent` | `ports/*`, `flow/*`, `core/*` stubs, `adapters/fakes/*`, `apps/*` dev mount | `StubOnlyWithSentinel`, `MaxStubsPerFile(5)`, `NoSilentSlop`, `NoExternalIo` in fakes; real adapters locked | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.smoke.*` |
 | **`P3`** | `Agent` | `flow/*`, local `ports/*`; `core/` locked stubs | `flow/`: `ZeroStubs`, purity checks; `core/`: frozen stubs + `MaxStubsPerFile(5)`; real adapters locked | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.flow.*` on fakes |
 | **`P4`** | `Agent` | `core/*`, `*.unit.*`; real adapters locked | `core/`: `ZeroStubs`, `RequirePureValueSignatures`, `PureOnly` | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.unit.*` + `*.prop.*` |
 | **`P5`** | `Agent` (branch) | `adapters/*`, `*.integration.*`; `core/` locked | `adapters/`: `EnforceNamespaceOwnership`, zero business logic | Upstream $\ge P4$; `apps/*` `Staging` | L4 full build; L5 runs behavioral contract suites |
@@ -564,12 +573,12 @@ Agents and CI pipelines branch on exact exit codes without scraping prose:
 | Code | Meaning | Primary Subsystem |
 |---|---|---|
 | **`0`** | Pass (zero errors; warnings permitted unless `--strict`) | Pipeline |
-| **`1`** | Spatial Topology Violation (illegal path, depth $>3$, banned filename, invalid YAML) | `rule-topology` |
+| **`1`** | Spatial Topology Violation (illegal path, depth $>3$, `file_limits`, missing `## Negative Invariants`, invalid `external_roots`, banned filename, invalid YAML) | `rule-topology` |
 | **`2`** | Lifecycle / Contract / Approval Violation (phase rule breach, approval policy denied, quarantine contagion, breaking `contract-diff`) | `lifecycle-*` / `containment` |
-| **`3`** | Dependency / Purity Violation (DAG cycle, cross-unit leak, framework/I/O in `core/`) | `rule-dag-purity` / `pipeline` |
-| **`4`** | Token Budget, Silent Slop, or Expired Stub Violation (`NoSilentSlop`, expired `// stub-until`, budget cap) | `ctx-bpe` / `pipeline` |
+| **`3`** | Dependency / Purity Violation (DAG cycle, cross-unit leak, `forbidden_targets`, `semantic_drift`, framework/I/O in `core/`) | `rule-dag-purity` / `pipeline` |
+| **`4`** | Token Budget, Stub Ceiling, Silent Slop, or Expired Stub Violation (`MaxStubsPerFile`, `NoSilentSlop`, expired `// stub-until`, budget cap) | `ctx-bpe` / `pipeline` |
 | **`5`** | Compiler / Test / Zombie Failure (`tsc`/`cargo` fail, phase tests red, orphan file detected) | `lang-*` / `rule-dag-purity` |
-| **`6`** | Scope / Git Containment Violation (unauthorized mutation outside `--scope`, phase ceiling breach, control-plane/audit-ledger tampering) | `containment` / `telemetry` |
+| **`6`** | Scope / Git Containment Violation (unauthorized mutation outside `--scope`, `target/agent-*` isolation breach, phase ceiling breach, control-plane/audit-ledger tampering) | `containment` / `telemetry` |
 | **`7`** | Plugin / Telemetry Sink / Internal Fault (SHA-256 mismatch, ABI incompatibility, capability violation, timeout, fail-closed SIEM/OTLP error) | `plugin-registry` / `sandbox` / `telemetry` |
 
 ---
@@ -577,7 +586,7 @@ Agents and CI pipelines branch on exact exit codes without scraping prose:
 ## 10. Testing, Benchmarking & Self-Hosting Strategy
 
 ### 10.1 Test Pyramid
-* **Pure Unit & Property Tests (`domains/*/tests/`, `plugins/*/tests/`):** `proptest` fuzzing `rule-dag-purity` against randomized cyclic/acyclic graphs, `rule-topology` path traversal payloads, `LifecycleSchema` rule evaluation, and `plugins/lifecycle-sdd` `P0–P7` transition invariants without touching disk.
+* **Pure Unit & Property Tests (`domains/*/tests/`, `plugins/*/tests/`):** `proptest` fuzzing `rule-dag-purity` against randomized cyclic/acyclic graphs, `forbidden_targets` + `except:` overrides, `semantic_drift` fuzzy/synonym collisions, `rule-topology` path traversal, `file_limits`, `warn_threshold`, `LifecycleSchema` rule evaluation, and `plugins/lifecycle-sdd` `P0–P7` transition invariants without touching disk.
 * **Golden Snapshot Tests (`insta`):** Byte-exact snapshot assertions for `--format agent-json`, `CheckStateFooter` (`§3.4`), OCSF/SARIF 2.1.0 outputs, `Redactor` secret scrubbing, `ctx` stripped outputs, and fenced `sync` mutations.
-* **Ephemeral Git Harness:** Integration suite creating temporary Git repositories via `tempfile` to verify `check` auto-refresh/CI parity of `REPO_MAP.md`, `preset create|validate`, `promote`, `demote --cascade`, `demote --restore` pre-checkout diff hashing and `max(current, target)` approval gating, `contract-diff`, worktree `sweep` pre-revert hashing, BLAKE3 + `head.sig` audit chain tamper detection, `in-toto` signature rejection, behavioral contract test suites, and plugin timeout recovery end-to-end.
+* **Ephemeral Git Harness:** Integration suite creating temporary Git repositories via `tempfile` to verify `check` auto-refresh/CI parity of `REPO_MAP.md`, `external_roots` sibling contract verification, `target/agent-*` build-artifact isolation, `preset create|validate`, `promote`, `demote --cascade`, `demote --restore` pre-checkout diff hashing and `max(current, target)` approval gating, `contract-diff`, worktree `sweep` pre-revert hashing, BLAKE3 + `head.sig` audit chain tamper detection, `in-toto` signature rejection, behavioral contract test suites, and plugin timeout recovery end-to-end.
```


No—there are three real inconsistencies left that break self-hosting (`§2.3`, `§10.3`) and `external_roots` wiring:
1. `dir_layer.min: 2` breaks `plugins/lang-rust/assets/rust.scm` (1 file), `domains/containment/ports/containment.ports.rs` (1 file), and `P2` single-file `tests/*.smoke.*` under `--strict` unless `[ports, assets, tests]` are exempt from `min: 2`.
2. `ContractState` / `ContractEpochPin` (`§3.1`) and cache key `K` (`§6.3`) lack `external_root` wiring.
3. `containment.isolation` (`target/agent-*`) needs explicit scoping to `worktree`/`mcp`/`--session` runs so `§10.3` release builds (`./target/release/lasagna`) don't trip it, and `§4.3` MCP needs to bind `session_id` to it.

Sequential patches on top of the previous diffs:

```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -16,7 +16,8 @@ topology:
   file_limits:                         # Phase-gated; evaluated only on layers unlocked by phase
     dir_layer:
       min: 2                           # 0 = TOPOLOGY_EMPTY_LAYER; 1 = warn (error at P7 / --strict)
+      min_exempt_layers: [ports, assets, tests]
       max: 8                           # Per non-test `dir` layer (core, adapters, flow, ports)
     unit_impl_max: 16                  # Combined flow + core + ports + adapters file ceiling
     contract_max: 6                    # Per contracts/<id> excluding gen/** and tests/**
@@ -217,7 +218,8 @@ containment:
   worktree_fencing: true
   isolation:
     mode: require-target-prefix        # Isolate concurrent build outputs per worktree/session
     prefix: "target/agent-"            # Enforced on compiler/test delegates and MCP sessions
+    scope: worktree_or_mcp             # Active for MCP sessions, worktree agents, and `--session`
   negative_invariants:
     required: true                     # Require `## Negative Invariants` heading in every AGENT.md
     anchor: "Negative Invariants"
```

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -139,7 +139,7 @@ Structural topology is explicitly configurable per layer via the 3-tier cascade
 * **`flat`:** Suffix-scoped files at domain root (`<dom>.flow.ts`, `<dom>.core.ts`, `<dom>.adapter.ts`).
 * **`dir`:** Dedicated layer subdirectories (`flow/*.ts`, `core/*.ts`, `adapters/*.ts`).
 * **Mixed Chaos Banned:** A layer configured as `dir` MUST NOT contain root-level suffixed files, and vice versa. Depth remains $\le 3$ levels from unit root.
-* **Bounded File Mass:** Phase-unlocked `dir` layers MUST satisfy `[2..8]` files (single-file `dir` layers collapse to `flat`), unit implementations MUST NOT exceed `16` files, contracts MUST NOT exceed `6` non-generated files, and `tests/` MUST NOT exceed `20` files.
+* **Bounded File Mass:** Phase-unlocked `dir` code layers (`flow`, `core`, `adapters`) MUST satisfy `[2..8]` files (single-file `dir` layers collapse to `flat`; `ports`, `assets`, and `tests` are exempt from `min: 2` and capped at `max: 8` / `20`), unit implementations MUST NOT exceed `16` files, and contracts MUST NOT exceed `6` non-generated files.
 
 ### 3.5 Granular Unit & Extensibility Configuration
 Architectural topology is configurable per macro-unit or individual unit via the 3-tier cascade (`lasagna.yaml` → `manifest.yaml`), preserving zero overhead for standard domain repositories:
@@ -292,7 +292,7 @@ Parallel agent execution MUST follow a strict **Freeze-then-Partition** protocol
 1. **Contract Freeze (`P1`):** Interface signatures in `contracts/<id>` are verified before downstream implementation begins.
 2. **Worktree Isolation:** Worker agents MUST execute inside independent `git worktree` sandboxes.
 3. **Scope Fencing:** Agent tasks are locked to a single domain (`--scope <domain>`). Mutations outside active scope are rejected at verification.
-4. **Zero Shared-File or Build Contention:** Concurrent agents MUST NOT hold write permissions on the same domain/contract package and MUST isolate compiler/build outputs under `target/agent-<session>/`.
+4. **Zero Shared-File or Build Contention:** Concurrent agents MUST NOT hold write permissions on the same domain/contract package, and worktree/MCP agent sessions MUST isolate compiler/build outputs under `target/agent-<session>/`.
```

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -174,6 +174,7 @@ pub struct ReachabilitySpec {
 pub struct ContractState {
     pub id: ContractId,
     pub owner_domain: DomainId,
+    pub external_root: Option<String>, // Present when resolved from `reachability.external_roots`
     pub version: String,             // e.g. "v1", "v2"
     pub content_hash: [u8; 32],      // blake3 hash of exported types/constants
     pub abi_hash: [u8; 32],          // Structural hash of breaking public signatures only
@@ -191,6 +192,7 @@ pub enum LayoutStyle { Flat, Dir }
 
 pub struct ContractEpochPin {
     pub contract_id: ContractId,
+    pub external_root: Option<String>, // Matches `reachability.external_roots` alias when external
     pub pinned_abi_hash: [u8; 32],   // Evaluated over breaking exported signatures only
 }
 
@@ -295,6 +297,7 @@ pub struct CheckStateFooter {
 ### 4.3 Native MCP Server (`apps/mcp-server`)
 Exposes all registered CLI commands dynamically through JSON-RPC tool definitions:
 * **Identity & Trace Binding:** Extracts `clientInfo.name` and `session_id` (tagged `auth_strength: UnverifiedClaim`) alongside OS `uid`/`ppid` and W3C `_meta.traceparent` into `ActorIdentity` (`kind: Agent`) and `TraceSpan` context.
+* **Build Isolation Binding:** Binds active `session_id` to `target/agent-<session_id>/` when `containment.isolation.mode: require-target-prefix` is active.
 * `lasagna_ctx`: Returns context slice with target write locks and token counts.
 * `lasagna_check`: Returns structured diagnostics and State Footer.
 * `lasagna_promote`: Executes gate check and updates manifest.
@@ -324,8 +327,8 @@ All functions inside `domains/*/core/` and `plugins/*/core/` accept immutable `c
 * **Granular Layout Resolver:** Evaluates configured `layout` per layer (`flat` vs `dir`). Rejects mixed conventions within the same layer directory.
 * **Extension & Layer Whitelist Resolver:** Enforces configured `topology.units` (enabling `plugins/*` only when declared) and per-unit `allowed_layers` (`[flow, core, ports, adapters, tests]` default; custom subsets such as `[core, assets, tests]` when configured).
 * **Banned Stem Matcher:** Rejects file stems matching `utils`, `helpers`, `common`, `misc`, `shared`, `temp`, `scratch`, `debug`, or regex `.*(_v\d+|_old|_copy|\.bak)$`.
-* **Phase-Gated File Limits:** Evaluates `topology.file_limits` strictly on phase-unlocked layers: `0` files in `dir` mode emits `TOPOLOGY_EMPTY_LAYER`; `1` file emits `TOPOLOGY_SINGLE_FILE_DIR` (warn in `P2–P6`, error in `P7` / `--strict`, recommending `flat`); exceeding `dir_layer.max` (`8`), `unit_impl_max` (`16`), `contract_max` (`6`), or `tests_max` (`20`) fails L1.
-* **Negative Invariants Guard & External Roots:** Verifies `AGENT.md` contains the `containment.negative_invariants.anchor` heading (`## Negative Invariants`) and resolves `reachability.external_roots` sibling contract paths with canonical traversal guards.
+* **Phase-Gated File Limits:** Evaluates `topology.file_limits` strictly on phase-unlocked layers: `0` files in `dir` mode emits `TOPOLOGY_EMPTY_LAYER`; `1` file in non-exempt `dir` layers (`min_exempt_layers: [ports, assets, tests]`) emits `TOPOLOGY_SINGLE_FILE_DIR` (warn in `P2–P6`, error in `P7` / `--strict`, recommending `flat`); exceeding `dir_layer.max` (`8`), `unit_impl_max` (`16`), `contract_max` (`6`), or `tests_max` (`20`) fails L1.
+* **Negative Invariants Guard & External Roots:** Verifies root `AGENTS.md` and each domain `AGENT.md` contain `containment.negative_invariants.anchor` (`## Negative Invariants`), and resolves `reachability.external_roots` sibling contract paths with canonical traversal guards.
 * **Codegen Exemption:** Paths matching `contracts/*/gen/**` are exempt from AST cyclomatic and token caps; verified solely by IDL checksum parity against `contracts/*/idl/**`.
 
 ### 5.2 3-Tier Config & Pragma Resolver (`plugins/rule-topology/core`)
@@ -421,8 +424,8 @@ On a passing run (`Exit 0`), local `lasagna check` atomically refreshes `REPO_MA
 ### 6.3 Incremental Cache Layout (`.lasagna/`)
 * **IR Store (`.lasagna/cache/modules/<blake3>.bin`):** Stores serialized `ParsedModule` (`§3.2`) via `bincode`. Cache key formula:
-  $$K = \texttt{blake3}(\text{file\_bytes} \parallel \text{resolved\_domain\_config\_hash} \parallel \text{lang\_profile\_hash} \parallel \text{resolver\_configs\_hash} \parallel \text{plugin\_abi\_hash})$$
+  $$K = \texttt{blake3}(\text{file\_bytes} \parallel \text{resolved\_domain\_config\_hash} \parallel \text{lang\_profile\_hash} \parallel \text{resolver\_configs\_hash} \parallel \text{external\_contracts\_hash} \parallel \text{plugin\_abi\_hash})$$
   Zero stale reads: changing a rule in `lasagna.yaml` or updating a `lang-*` plugin invalidates only affected domain cache keys.
 * **Compiled Lifecycle Schema (`.lasagna/cache/lifecycle/<preset_or_plugin_hash>.bin`):** Caches resolved preset or `LifecyclePlugin::describe()` output so L1–L3 and L6 read phase write-locks, `approval` parity, and AST rules in `<1ms` without spawning plugins.
 * **Worktree Head Anchor:** Evaluates dirty paths strictly against the worktree start commit SHA.
@@ -501,7 +504,7 @@ Enforces scope bounds across all workspace mutations regardless of mutation sour
 1. Inspects active worktree via `git diff --name-only` and `git status --porcelain`.
 2. Validates all modified files against active `--scope <domain>` and declared `write_rules` in `PhaseSpec`.
 3. Fails immediately if `.lasagna/`, `lasagna.yaml`, `lasagna.lock`, `REPO_MAP.md`, or `manifest.yaml` are modified outside kernel transactions (`check`, `promote`, `demote`, `baseline`, `plugin`).
-4. Under `containment.isolation.mode: require-target-prefix`, injects and verifies isolated compiler/test output paths (`target/agent-<session>/`) and rejects shared root build-output mutations.
+4. Under `containment.isolation.mode: require-target-prefix` when running in MCP, worktree, or `--session` scope, injects and verifies isolated compiler/test output paths (`target/agent-<session>/`) and rejects shared root build-output mutations.
 5. Any mutation violating scope, isolation prefix, or phase ceiling triggers Layer 6 exit code `6`; `lasagna sweep` reverts violating paths.
 
 ### 8.2 Smart Harness Detector & Fenced Injector (`sync`)
@@ -536,7 +539,7 @@ Enforces scope bounds across all workspace mutations regardless of mutation sour
 
 ### 8.5 Scaffolder Template Engine (`plugins/cmd-scaffolder`)
-Embeds `minijinja` blueprints via `include_dir!` (`ts-api`, `rust-workspace`, `go-service`, `python-worker`) plus built-in lifecycle presets (`sdd-8`, `lean-4`, `lib-3`) and supports `lasagna preset create|list|validate` for custom org topology/lifecycle packs. Scaffolded `AGENT.md` templates emit the mandatory `## Negative Invariants` heading. Generated output contains **zero references or dependencies** on `lasagna` (`[WP §8.1]`).
+Embeds `minijinja` blueprints via `include_dir!` (`ts-api`, `rust-workspace`, `go-service`, `python-worker`) plus built-in lifecycle presets (`sdd-8`, `lean-4`, `lib-3`) and supports `lasagna preset create|list|validate` for custom org topology/lifecycle packs. Scaffolded `AGENTS.md` and `AGENT.md` templates emit the mandatory `## Negative Invariants` heading. Generated output contains **zero references or dependencies** on `lasagna` (`[WP §8.1]`).
```


Two minor spec-sync details remain (both non-breaking, but needed for 100% parity across `kind: plugin` and `§3.4` output):

1. `§5.1` should say `AGENT.md` is required on `kind: domain | kernel` and checked **when present** on `kind: plugin` (since `plugins/lang-rust` omits `AGENT.md`).
2. `§3.4` TTY footer example should reflect `token_warn: true`.

Final 2-hunk polish patch for `lasagna-cli.architecture.md`:

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -286,7 +286,7 @@ pub struct TelemetrySink { ... }
 
 **Rendered TTY Footer Example (~45 tokens):**
 ```text
-[STATE: payment@P3 | Layers: 6/6 PASS | Stubs: 3 allowed (2 blocking P4) | Clones: 0 | Dirty: 1 | Tokens: 3,920/12,000 | trace:9f8a1c02]
+[STATE: payment@P3 | Layers: 6/6 PASS | Stubs: 3 allowed (2 blocking P4) | Clones: 0 | Dirty: 1 | Tokens: 9,840/12,000 [WARN >=80%] | trace:9f8a1c02]
 ```
 
 ---
@@ -328,7 +328,7 @@ All functions inside `domains/*/core/` and `plugins/*/core/` accept immutable `c
 * **Extension & Layer Whitelist Resolver:** Enforces configured `topology.units` (enabling `plugins/*` only when declared) and per-unit `allowed_layers` (`[flow, core, ports, adapters, tests]` default; custom subsets such as `[core, assets, tests]` when configured).
 * **Banned Stem Matcher:** Rejects file stems matching `utils`, `helpers`, `common`, `misc`, `shared`, `temp`, `scratch`, `debug`, or regex `.*(_v\d+|_old|_copy|\.bak)$`.
 * **Phase-Gated File Limits:** Evaluates `topology.file_limits` strictly on phase-unlocked layers: `0` files in `dir` mode emits `TOPOLOGY_EMPTY_LAYER`; `1` file in non-exempt `dir` layers (`min_exempt_layers: [ports, assets, tests]`) emits `TOPOLOGY_SINGLE_FILE_DIR` (warn in `P2–P6`, error in `P7` / `--strict`, recommending `flat`); exceeding `dir_layer.max` (`8`), `unit_impl_max` (`16`), `contract_max` (`6`), or `tests_max` (`20`) fails L1.
-* **Negative Invariants Guard & External Roots:** Verifies root `AGENTS.md` and each domain `AGENT.md` contain `containment.negative_invariants.anchor` (`## Negative Invariants`), and resolves `reachability.external_roots` sibling contract paths with canonical traversal guards.
+* **Negative Invariants Guard & External Roots:** Verifies root `AGENTS.md` and every `AGENT.md` (mandatory on `kind: domain | kernel`, checked if present on `kind: plugin`) contain `containment.negative_invariants.anchor` (`## Negative Invariants`), and resolves `reachability.external_roots` sibling contract paths with canonical traversal guards.
 * **Codegen Exemption:** Paths matching `contracts/*/gen/**` are exempt from AST cyclomatic and token caps; verified solely by IDL checksum parity against `contracts/*/idl/**`.
```

Everything across `lasagna.yaml`, `lasagna.whitepaper.md`, `lasagna-cli.architecture.md`, and the example manifests is now mutually consistent. Nothing else is missing.

