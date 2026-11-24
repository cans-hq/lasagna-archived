**Part 1/3** (3 parts total: **1.** `examples/*` · **2.** `lasagna.whitepaper.md` · **3.** `lasagna-cli.architecture.md`)

```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -2,7 +2,6 @@
 # LASAGNA MASTER ARCHITECTURAL SPECIFICATION (lasagna.yaml)
 # Contract: Zero-Runtime · Polyglot Dev/CI Governance Kernel · Tier 1 Cascade
 # Cohesion: Spatial (What/Where) · Temporal (When) · Behavioral (Execution) · Kernel
 # ==============================================================================
-version: "1.0"
 schema_version: 1
 
 workspace:
@@ -43,7 +42,6 @@ topology:
   flat_max_loc: 500                    # Units <500 LOC forced to `flat` layout without ports/
   dir_required_loc: 800                # 500–800 LOC warns; >800 LOC mandates `dir` layout
   max_loc_per_unit: 8000               # Exceeding -> TOPOLOGY_SPLIT_REQUIRED
   reject_zero_loc_files: true          # 0-LOC file placeholders strictly banned; fails L1
-  reject_empty_layers: true            # In `dir` layout, 0-file layer dirs -> TOPOLOGY_EMPTY_LAYER
 
   yaml_strict:
     deny_unknown_fields: true
@@ -52,7 +50,7 @@ topology:
 
   # Structural capacity limits (Evaluated on populated layers; strict escalation via lifecycle)
   file_limits:
     dir_layer:
-      min: 2                           # 0 = TOPOLOGY_EMPTY_LAYER; 1 = warn (error via StrictSingleFileDir)
+      min: 2                           # 0 = TOPOLOGY_EMPTY_LAYER (L1); 1 = warn (error at P4 via StrictSingleFileDir)
       min_exempt_layers: [ports, assets, tests]
       max: 8                           # Per implementation dir layer (flow, core, adapters)
     unit_impl_max: 16                  # Combined flow + core + ports + adapters ceiling
@@ -62,7 +60,7 @@ topology:
   units:
     # Workspace root mappings: Maps folder globs to unit kinds or dynamic manifest resolution
     unit_roots:
-      "domains/*": { kind: domain }
+      "domains/*": { from_manifest: true }
       "crates/*": { from_manifest: true }
       "packages/*": { from_manifest: true }
       "apps/*": { kind: app }
@@ -129,12 +127,8 @@ contracts:
   enforce_consumer_parity: true         # Consumer ABI pins must match exported signatures
   modes:
     consumer_driven:
       max_dependents: 4
-      require_consumer_tests: true      # Consumer domains must supply contract suites
     hub_and_spoke:
       max_dependents: unlimited
       require_additive_only: true       # Zero deprecations/removals allowed at P2+
-      enforce_abi_compat_depth: 3       # Must maintain backward compat across 3 git minor tags
     domain_federated:
       max_dependents: 8
 
@@ -162,8 +156,7 @@ reachability:
   # Automatic: Any unit with kind: app or kind: contract is a production root,
   # whether it lives in apps/web, crates/api, or packages/billing-contract
   production_unit_kinds: [app, contract]
-  # Physical path fallbacks for unmanaged/legacy entrypoints lacking manifest.yaml
-  extra_production_roots: ["legacy/**"]
+  extra_production_roots: []
   test_roots: ["*/tests/**"]
   honor_dynamic_entrypoints: true      # Uses manifest.reachability.entrypoint for dynamic/hybrid units
   external_roots: {}                   # Polyrepo sibling contract roots: { alias: "../repo/contracts" }
@@ -191,14 +184,8 @@ ast_rules:                             # Pure thresholds & parameters (phase gat
   rule_of_three:
     enabled: true
     scope_layer: core
     min_domains: 3
     min_ast_nodes: 40
-    non_error_default_action: warn     # Escalates to error when PhaseSpec includes RuleOfThreeClones
-
-  flow_constraints:
-    max_cognitive: 8                   # Cognitive Complexity <= 8 (replaces rigid cyclomatic limit)
 
   anti_slop:
-    max_stubs_per_file: 5
     pragma_until_semantics: exclusive
     max_pragma_horizon_phases: 1
     non_suppressible_rules:
@@ -217,9 +204,6 @@ ast_rules:                             # Pure thresholds & parameters (phase gat
       - [api, endpoint, route]
       - [db, database, storage]
 
-  speculative_abstractions:
-    min_adapter_implementations: 2
-
 # ==============================================================================
 # 4. TEMPORAL LIFECYCLE ENGINE (WHEN RULES ACTIVATE: PHASE SCHEDULE)
 # ==============================================================================
@@ -240,21 +224,22 @@ lifecycle:
         - { target: "**", kind: ZeroCrossDomainImports }
         - { target: "**", kind: NoPreShipCompatShims }
         - { target: "**", kind: NoWireAliases }
       quarantine: { min_upstream_phase: none, allow_fake_fallback: false }
-      ci_plan: { l1_l6_scope: [0, 1, 6], test_globs: [], app_mount_policy: Forbidden, strict: false }
+      ci_plan: { stages: [0, 1, 6], test_globs: [], app_mount_policy: Forbidden, strict: false }
 
     P1:
       approval: Signed
       write_rules:
         - { target: "contracts/{unit}/**", access: Writable } # Types, IDLs, Errors, Events ONLY. Zero bodies.
+        - { target: "Cargo.toml|package.json|pnpm-workspace.yaml|go.mod|go.work|pyproject.toml", access: Writable }
         - { target: "**", access: Forbidden }
       ast_rules:
-        - { target: "contracts/*/!(tests)/**", kind: NoFunctionBodies }
-        - { target: "contracts/*/!(tests)/**", kind: NoBranchingOrDefaults }
-        - { target: "contracts/*/!(tests)/**", kind: NoUntypedEscapeHatches }
-        - { target: "contracts/*/!(tests)/**", kind: NoLossyPrimitives }
-        - { target: "contracts/*/!(tests)/**", kind: NoTransparentTypeAliases }
+        - { target: "contracts/**", exclude: "contracts/*/tests/**|contracts/*/gen/**", kind: NoFunctionBodies }
+        - { target: "contracts/**", exclude: "contracts/*/tests/**|contracts/*/gen/**", kind: NoBranchingOrDefaults }
+        - { target: "contracts/**", exclude: "contracts/*/tests/**|contracts/*/gen/**", kind: NoUntypedEscapeHatches }
+        - { target: "contracts/**", exclude: "contracts/*/tests/**|contracts/*/gen/**", kind: NoLossyPrimitives }
+        - { target: "contracts/**", exclude: "contracts/*/tests/**|contracts/*/gen/**", kind: NoTransparentTypeAliases }
         - { target: "**", kind: NoWireAliases }
       quarantine: { min_upstream_phase: P1, allow_fake_fallback: true }
-      ci_plan: { l1_l6_scope: [0, 1, 2, 3, 4, 6], test_globs: [], app_mount_policy: Forbidden, strict: false }
+      ci_plan: { stages: [0, 1, 2, 3, 4, 6], test_globs: [], app_mount_policy: Forbidden, strict: false }
 
     P2:
       approval: Auto
@@ -274,7 +259,7 @@ lifecycle:
         - { target: "**", kind: NoWireAliases }
         - { target: "tests/**", kind: RequireDeterministicTests }
       quarantine: { min_upstream_phase: P1, allow_fake_fallback: true }
-      ci_plan: { l1_l6_scope: [0, 1, 2, 3, 4, 5, 6], test_globs: ["*.smoke.*", "*.flow.*"], app_mount_policy: DevFlagged, strict: false }
+      ci_plan: { stages: [0, 1, 2, 3, 4, 5, 6], test_globs: ["*.smoke.*", "*.flow.*"], app_mount_policy: DevFlagged, strict: false }
 
     P3:
       approval: Auto
@@ -304,7 +289,7 @@ lifecycle:
         - { target: "**", kind: FreezeBaseline }
         - { target: "**", kind: NoWireAliases }
       quarantine: { min_upstream_phase: P3, allow_fake_fallback: false }
-      ci_plan: { l1_l6_scope: [0, 1, 2, 3, 4, 5, 6], test_globs: ["*.unit.*", "*.prop.*", "*.integration.*"], app_mount_policy: Staging, strict: false }
+      ci_plan: { stages: [0, 1, 2, 3, 4, 5, 6], test_globs: ["*.unit.*", "*.prop.*", "*.integration.*"], app_mount_policy: Staging, strict: false }
 
     P4:
       approval: Signed
@@ -326,13 +311,12 @@ lifecycle:
         - { target: "**", kind: NoStaleFeatureFlags }
         - { target: "**", kind: StrictSingleFileDir }
       quarantine: { min_upstream_phase: P4, allow_fake_fallback: false }
-      ci_plan: { l1_l6_scope: [0, 1, 2, 3, 4, 5, 6], test_globs: ["*"], app_mount_policy: Production, strict: true }
+      ci_plan: { stages: [0, 1, 2, 3, 4, 5, 6], test_globs: ["*"], app_mount_policy: Production, strict: true }
 
 # ==============================================================================
 # 5. BEHAVIORAL CONTAINMENT, HARNESS SYNC & SWEEP (EXECUTION INTEGRITY)
 # ==============================================================================
 containment:
-  worktree_fencing: true
   isolation:
     env_scrub: ["LD_*", "DYLD_*", "NODE_OPTIONS", "PYTHONPATH", "RUSTFLAGS"]
 
@@ -470,6 +454,7 @@ plugins:
     - ctx-bpe
     - sync-harnesses
     - cmd-scaffolder
+    - codegen-idl
 
   external_enabled:                    # URIs, SHA-256 & capabilities live strictly in lasagna.lock
     - id: rule-sql-lint
@@ -501,12 +486,6 @@ telemetry:
   mcp:
     transport: stdio                   # stdio | sse
     sse_bind: "127.0.0.1:7420"
-
-  granularity:
-    trace_pipeline_layers: true
-    trace_per_file_ast: false
-    log_active_pragmas_as_findings: true
-    capture_pre_sweep_diff_hash: true
 
   audit_log: .lasagna/audit/events.jsonl
   allowed_signers: .lasagna/allowed_signers
```

```diff
--- a/examples/lasagna.lock
+++ b/examples/lasagna.lock
@@ -11,6 +11,9 @@ plugins:
   - id: rule-sql-lint
     source: "github:lasagna-plugins/sql-lint//rules#d670112da68c1f83c0613d0584a9d686f9076057"
     runtime: stdio
+    platform_binaries:
+      x86_64-unknown-linux-gnu: "https://github.com/lasagna-plugins/sql-lint/releases/download/d670112/sql-lint-linux-x64#sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
+      aarch64-apple-darwin: "https://github.com/lasagna-plugins/sql-lint/releases/download/d670112/sql-lint-darwin-arm64#sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"
     sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
     commit_sha: "d670112da68c1f83c0613d0584a9d686f9076057"
     hooks: [RulePlugin]
```

```diff
--- a/examples/AGENTS.md.tmpl
+++ b/examples/AGENTS.md.tmpl
@@ -12,11 +12,11 @@
 {%- endfor %}
 - **Root Allowlist (L1 unmapped-exempt):** `{{ topology.root_allowlist | join(", ") }}`
 - **Legacy Freeze Paths (Brownfield Strangler):** {% if topology.legacy_paths | length > 0 %}`{{ topology.legacy_paths | join(", ") }}`{% else %}`none`{% endif %}
-- **Baseline Debt (`{{ pipeline.baseline_ratchet }}`):** `{{ baseline.total_debt | default(0) }}` ratcheted (`{{ baseline.frozen_debt | default(0) }}` frozen at `P3+`)
+- **Baseline Debt File:** `{{ pipeline.baseline_ratchet }}` (pre-existing debt passes `P0–P2`; frozen & burned to `0` at `P3+`)
 - **Banned Stems:** `{{ topology.banned_stems | join(", ") }}` · **Banned Patterns:** `{{ topology.banned_patterns | join(", ") }}`
 - **Non-Suppressible Rules (NEVER `lasagna-ignore`):** `{{ ast_rules.anti_slop.non_suppressible_rules | join(", ") }}`
-- **Pragma Limits:** max horizon `+{{ ast_rules.anti_slop.max_pragma_horizon_phases }}` phase (exclusive `until`) · `max_stubs_per_file={{ ast_rules.anti_slop.max_stubs_per_file }}` · `flow` max cognitive complexity=`{{ ast_rules.flow_constraints.max_cognitive }}` · min concrete adapters (`P3+`)=`{{ ast_rules.speculative_abstractions.min_adapter_implementations }}` · Rule-of-3=`{{ ast_rules.rule_of_three.min_domains }}` domains / `{{ ast_rules.rule_of_three.min_ast_nodes }}` AST nodes
-- **Hard Control Locks (NEVER hand-edit):** `{{ containment.hard_control_locks | join(", ") }}`
+- **Pragma & Clone Limits:** max horizon `+{{ ast_rules.anti_slop.max_pragma_horizon_phases }}` phase (exclusive `until`) · Rule-of-3=`{{ ast_rules.rule_of_three.min_domains }}` domains / `{{ ast_rules.rule_of_three.min_ast_nodes }}` AST nodes
+- **Hard Control Locks (NEVER hand-edit):** `{{ containment.hard_control_locks | join(", ") }}` *(kernel-managed fence/map updates in `AGENTS.md` and `REPO_MAP.md` are hash-verified at L0)*
 - **Reporting:** `output_dir={{ reporting.output_dir }}` · `page_size={{ reporting.pagination.default_page_size }}` (max `{{ reporting.pagination.max_page_size }}`) · `state_footer={{ reporting.state_footer }}`
 
 ### Active Language Profiles & Effective BPE Caps
@@ -38,7 +38,7 @@
 ### Active Phase Approval & Quarantine Matrix
 {% for phase in lifecycle.phase_overrides %}{% set spec = lifecycle.phase_overrides[phase] %}
-- **`{{ phase }}`**: approval=`{{ spec.approval }}`{% if spec.escalate_signed_if %} (escalates `Signed` on `{{ spec.escalate_signed_if | join(", ") }}`){% endif %} · `app_mount={{ spec.ci_plan.app_mount_policy }}` · `allow_fake_fallback={{ spec.quarantine.allow_fake_fallback | default(false) }}` · `min_upstream={{ spec.quarantine.min_upstream_phase | default("none") }}` · tests=`{{ spec.ci_plan.test_globs | join(", ") }}`
+- **`{{ phase }}`**: approval=`{{ spec.approval }}`{% if spec.escalate_signed_if %} (escalates `Signed` on `{{ spec.escalate_signed_if | join(", ") }}`){% endif %} · `app_mount={{ spec.ci_plan.app_mount_policy }}` · `allow_fake_fallback={{ spec.quarantine.allow_fake_fallback | default(false) }}` · `min_upstream={{ spec.quarantine.min_upstream_phase | default("none") }}` · stages=`L{{ spec.ci_plan.stages | join(",L") }}` · tests=`{{ spec.ci_plan.test_globs | join(", ") }}` · rules=`{% for r in spec.ast_rules %}{{ r.kind }}{% if r.value is defined %}({{ r.value }}){% endif %}{% if not loop.last %}, {% endif %}{% endfor %}`
 {% endfor %}
 
 ### Active Workspace Posture (`{{ workspace.mode }}`)
@@ -47,7 +47,7 @@
 {% else %}
 - **Mode: BROWNFIELD (Strangler + Day-1 Green Baseline).**
   - Adopted units carry `manifest.yaml` `phase` (`P1–P4`) and `phase_anchors`.
-  - **Baseline Ratchet (`{{ baseline.total_debt }}` active debt):** Pre-existing violations pass ONLY at `P0–P2`; **net-new violations fail immediately**. At `P3+`, baseline freezes (`FreezeBaseline`) and **must be burned down to `0`** before promotion.
+  - **Baseline Ratchet (`{{ pipeline.baseline_ratchet }}`):** Pre-existing violations pass ONLY at `P0–P2`; **net-new violations fail immediately**. At `P3+`, baseline freezes (`FreezeBaseline`) and **must be burned down to `0`** before promotion.
   - **Legacy Freeze (`{{ topology.legacy_paths | join(", ") }}`):** Existing legacy files may be edited, **NEVER add net-new files inside legacy paths** (`Exit 1: LEGACY_EXPANSION_FORBIDDEN`).
   - **Strangler Isolation:** `flow/` and `core/` MUST NEVER import `legacy_paths` (`Exit 3: LEGACY_IMPORT_CONTAGION`). Route all legacy calls behind local `ports/` implemented inside `adapters/`.
   - **Contract Extraction:** Lift contracts from adopted modules via `lasagna contract extract --from <dom> --out <id>`.
@@ -62,12 +62,12 @@
 
 | Macro-Unit | Purpose | Business Logic? | Allowed Imports |
 |---|---|---|---|
-| `apps/*` | Composition roots (HTTP/CLI/Worker wiring, DI, mounts) | **None** | `contracts/*`, `domains/*/flow`, `domains/*/adapters`, `plugins/*` |
+| `apps/*` | Composition roots (HTTP/CLI/Worker wiring, DI, mounts) | **None** | `contracts/*`, `domains/*/flow`, `domains/*/adapters`, `plugins/*`, `platform/*`, `packages/*` |
 | `domains/*` | Bounded business contexts | **100% here** | Own layers + `contracts/*` + `packages/*` + `platform/*` (**NEVER other `domains/*`**) |
 | `contracts/*` | Pure IDLs, ADTs, errors, events, behavioral tests (`tests/`) | **None** (0 bodies) | Other `contracts/*`, `packages/*` (**NEVER `domains/*`**) |
 | `platform/*` | Cross-cutting infra (telemetry, cache, auth, config) | **None** | `packages/*`, `contracts/*` |
-| `packages/*` | Pure generic primitives (`Money`, `Result`, algorithms) | **None** | Zero domain logic |
-| `infra/*` | IaC, Dockerfiles, Helm, SQL DDL migrations | **None** | Deployment specs only |
+| `packages/*` | Pure generic primitives (`Money`, `Result`, algorithms) | **None** | Other `packages/*` (zero domain logic) |
+| `infra/*` | IaC, Dockerfiles, Helm, SQL DDL migrations | **None** | None (deployment specs only) |
 | `plugins/*` | Extension units (if enabled in `topology.units`) | Extension-only | `contracts/*` (**NEVER other `plugins/*` or `domains/*`**) |
 
 ### Intra-Domain Layers (`domains/<id>/`)
@@ -101,10 +101,10 @@ Violating any invariant below causes immediate pipeline failure (`L0–L6`) or co
 
 ### CLI & MCP Reference
 - **CLI (or MCP equivalents `lasagna_check`, `lasagna_ctx`, `lasagna_promote`, `lasagna_sweep`, `lasagna_contract_diff`, `lasagna_contract_pin`):**
-  - `lasagna check [--scope global|<dom>|app:<id>|wave:<P>] [--base <ref>] [--tokens] [--strict] [--format tty|agent-json|sarif] [--output <path>] [--page N --limit K] [--all|--units-page N]`
+  - `lasagna check [--scope global|<dom>|app:<id>|wave:<P>] [--base <ref>] [--tokens] [--strict] [--no-fail-fast] [--format tty|agent-json|sarif] [--output <path>] [--page N --limit K] [--all|--units-page N]`
   - `lasagna ctx <dom> | --contracts-all [--layer <L>] [--tier auto|full|sigs|used] [--budget] [--cursor <id>]`
   - `lasagna domain add <ids>... [--layout flat|dir] [--lang <id>]`
-  - `lasagna contract <add|extract|codegen|diff|pin> ...`
+  - `lasagna contract <add|extract|codegen|diff|pin> [--allow-contract-change] ...`
   - `lasagna promote <dom> <P> | --wave <P> [--dry-run] [--sign]`
   - `lasagna demote <dom> <P> --soft [--cascade] | --restore [--force] --reason <text> [--sign]`
   - `lasagna sweep [--scope <dom>] [--restore <quarantine-id>]`
@@ -112,48 +112,26 @@ Violating any invariant below causes immediate pipeline failure (`L0–L6`) or co
 
 ---
 
-## 5. Lifecycle Playbooks (`P0 → P4`) & Progressive Stubbing
+## 5. Progressive Stubbing & Concrete Code Patterns
 
 LASAGNA builds **top-down (`contracts → flow → core → adapters → apps`)** and compiles green at every phase from `P1` onward via **loud, typed sentinels**. Active phase gates, write rules, and AST rules live in Section 1 (`lifecycle.phase_overrides`).
 
 ### End-to-End Playbooks
 - **Greenfield New Domain:** `lasagna domain add <dom>` (`P0`) → `promote <dom> P1 --sign` → author pure `contracts/<dom>/*` → `promote <dom> P2` → write complete `flow/` + loud `core/` stubs + `adapters/fakes/*` + `*.smoke.*`/`*.flow.*` → `promote <dom> P3` → replace stubs with pure `core/` + concrete `adapters/` + unit/prop/integration tests → `promote <dom> P4 --sign`.
 - **Brownfield Unit:** Check current `phase` via `lasagna check` / `REPO_MAP.md` → extract contracts (`contract extract`) if still entangled → keep legacy interop in `adapters/` behind `ports/` → burn `.lasagna/baseline.json` debt to `0` before `P3` → promote sequentially along active preset gates.
 
-### Concrete Rules & Code Patterns per Phase (Cumulative: `P_k` inherits `P0..P_k`)
-
-#### `P0` — Discovery & Boundaries (Metadata Only)
-- **Writable:** `manifest.yaml`, `AGENT.md` (via CLI only). **ALL source code forbidden (`Exit 6`).**
-- **Do:** Declare acyclic `depends_on`, disjoint `owns_tables`/`owns_events`/`owns_routes`, and `layout`.
-- **Don't:** Create `flow/`, `core/`, `adapters/`, or `.gitkeep` / empty files.
-
-#### `P1` — Contract Definition (Pure Wire Signatures Only)
-- **Writable:** `contracts/<dom>/**`. Domain internals & `apps/**` **forbidden**.
-- **Do:** Define pure ADTs, interfaces/traits, typed domain errors, events, and nominal newtypes (`struct OrderId(String);` / branded type). Compiles clean via L4.
-- **Don't:** Write function bodies, `if`/`match`/default impls (`NoBranchingOrDefaults`), `f64`/floats for money (`NoLossyPrimitives`), `any`/`dyn Any`, transparent aliases (`❌ type UserId = string;` → `✅ branded/newtype`), or `#[serde(alias)]` (`NoWireAliases`).
-
-#### `P2` — Skeleton, Flow & Progressive Stubbing (Compilable Loud Stubs)
-- **Writable:** `{unit_root}/**`, `apps/**` (DevFlagged only). Contracts: **Additive Only** (breaking edits = **Exit 2**).
-- **Do:**
-  - `flow/`: **0 stubs**, full orchestration, shallow cognitive complexity, bounded error types (`❌ anyhow::Error` / stringified errors → `✅ typed domain Error enum`), batch port calls outside loops (`NoIoInLoops`).
-  - `core/`: Loud typed sentinels ONLY from Section 1 (`stub_sentinels`), tagged `// stub-until: P3`, max `max_stubs_per_file` per file (`✅ todo!("calc_tax") // stub-until: P3`).
-  - `adapters/fakes/*`: Cover 100% of local `ports/` and declared `quarantined_fakes` so `*.smoke.*` and `*.flow.*` execute end-to-end.
-- **Don't:** Use silent fallbacks (`❌ return Ok(true);`, `❌ catch (_) {}`), trivial single-hop pass-through wrappers (`PROXY_HOP_SLOP`), or `0-LOC` placeholders.
-
-#### `P3` — Pure Core & Concrete Adapters (Zero Stubs, Real I/O)
-- **Writable:** `{unit_root}/**`, `apps/**` (Staging). **`contracts/*` LOCKED.**
-- **Do:**
-  - Eliminate **100% of stubs** (`ZeroStubs`) across `flow/core/adapters`.
-  - `core/`: Pure value-in/value-out functions only. Pass resolved values in (no `SystemTime::now()`, `rand`, `env`, `fs`, `net`, `static mut`, `unwrap()`, or trait/closure ports).
-  - `ports/`: Implement `>= min_adapter_implementations` real concrete adapters (fakes don't count—if only 1 impl is needed, inline the port to avoid `SPECULATIVE_ABSTRACTION`).
-  - `adapters/`: Explicit `LIMIT` on queries (`NoUnboundedQueries`), timeouts/bounded retries on I/O (`RequireBoundedIo`), idempotency keys on mutating handlers (`RequireIdempotentMutations`), static low-cardinality metric/span keys (`NoHighCardinalityLabels`), zero `println!`/`console.log`/`dbg!`, zero insecure TLS/CORS `*`.
-  - Burn baselined debt to `0` (`FreezeBaseline`). Pass `*.unit.*`, `*.prop.*`, `*.integration.*` with zero fakes in integration paths and zero shared mutable test state.
-
-#### `P4` — Cutover & Production Hardening (`Promote --dry-run` Checklist)
-`lasagna check` inspects **current phase only** (zero lookahead). Before running `lasagna promote <unit> P4 --sign`, clear ALL 11 P4 hardening gates:
-1. **Zero Pragmas (`ZeroPragmas`):** Delete every `// lasagna-ignore` and fix the underlying issue.
-2. **BFS Reachability (`RequireReachabilityBfs`):** Every file must be reachable from `apps/*`, `contracts/*`, or declared dynamic entrypoints (test-only modules = `RESIDUAL_ZOMBIE_FILE`, **Exit 5**).
-3. **Rule-of-3 Clones (`RuleOfThreeClones`):** Extract duplicated utility subtrees (`>=3` domains) into `packages/*`.
-4. **Dead Code & Deps (`ZeroDeadExports`, `ZeroUnusedDeps`):** Remove unused exports and manifest dependencies.
-5. **Single-File `dir` Collapse (`StrictSingleFileDir`):** Collapse 1-file `dir` layers (outside exempt layers) to `flat` or split cohesively.
-6. **Phantom Ownership (`ZeroPhantomOwnership`):** Remove unused `owns_*` claims from `manifest.yaml` or wire their AST emitters/consumers.
-7. **Pinned Dependencies (`RequirePinnedDependencies`):** Replace `^`, `~`, `*`, `latest` in `Cargo.toml`/`package.json`/`go.mod` with exact versions.
-8. **Expand-and-Contract DDL (`EnforceExpandAndContractDdl`):** Never single-step `DROP COLUMN`/`RENAME COLUMN` in migrations; use multi-step expand/dual-write/backfill/drop.
-9. **No Stale Feature Flags (`NoStaleFeatureFlags`):** Remove dead cutover toggles.
-10. **Strict Compiler & Full Tests:** `L4 --strict` and `L5` `["*"]` green.
-11. **Cryptographic Approval:** Supply `--sign` (authorized via `.lasagna/allowed_signers`).
+### Layer Code Patterns (Cumulative: `P_k` enforces union of `P0..P_k`)
+- **Contracts (`contracts/<dom>/*`):** Pure ADTs, interfaces/traits, typed domain errors, events, nominal newtypes (`✅ struct OrderId(String);` · `❌ type UserId = string;`), zero bodies (`NoBranchingOrDefaults`), zero `f32`/`f64` for money (`NoLossyPrimitives`), zero `any`/`dyn Any`, zero `#[serde(alias)]` (`NoWireAliases`).
+- **Flow (`flow/`):** Full orchestration, zero stubs, shallow cognitive complexity, typed domain errors (`❌ anyhow::Error` / stringified errors), batch port calls outside loops (`NoIoInLoops`).
+- **Core (`core/`):** While stubbed (`StubOnlyWithSentinel`), use ONLY Section 1 `stub_sentinels` tagged `// stub-until: P<n>` (`✅ todo!("calc_tax") // stub-until: P3`; `❌ return Ok(true);`, `❌ catch (_) {}`, `PROXY_HOP_SLOP`). Once pure (`PureOnly`), value-in/value-out only: pass time/rand/config as args; zero I/O, `unwrap()`, or trait/closure ports.
+- **Ports & Adapters (`ports/`, `adapters/`):** Fakes in `adapters/fakes/*` cover local ports + `quarantined_fakes` during smoke/flow phases. Concrete adapters enforce explicit `LIMIT` (`NoUnboundedQueries`), timeouts/bounded retries (`RequireBoundedIo`), idempotency keys (`RequireIdempotentMutations`), static low-cardinality telemetry keys (`NoHighCardinalityLabels`), zero debug prints, zero insecure TLS/CORS `*`. Under `RequireMinPortImplementations`, inline single-impl ports instead of keeping speculative abstractions.
+- **Production Hardening (`Promote --dry-run`):** `lasagna check` evaluates **current phase only** (zero lookahead). Before promoting to final hardening, clear `ZeroPragmas`, `RequireReachabilityBfs`, `RuleOfThreeClones`, `ZeroDeadExports`, `ZeroUnusedDeps`, `StrictSingleFileDir`, `ZeroPhantomOwnership`, `RequirePinnedDependencies`, `EnforceExpandAndContractDdl`, `NoStaleFeatureFlags`, `L4 --strict`, `L5 ["*"]`, and `--sign` (authorized via `.lasagna/allowed_signers`).
 
 ---
 
@@ -194,8 +172,8 @@ Precedence under `--no-fail-fast`: **`7 > 6 > 3 > 2 > 1 > 5 > 4 > 0`**.
 | **0** | `L0–L6` | Pass | Proceed, or preview next gate with `lasagna promote <dom> <P+1> --dry-run` |
 | **7** | `L0` / Plugin | Lockfile/SHA/ABI mismatch, disk write fault, plugin timeout | Run `lasagna plugin doctor` or `lasagna plugin fetch --frozen` |
 | **6** | `L0` / `L6` | `HARD_LOCK_TAMPER`, `BOUNDARY_LOCK_VIOLATION`, out-of-scope write | **STOP.** Run `lasagna sweep` (moves violating files safely to `.lasagna/quarantine/`; restore via `sweep --restore <id>`) |
-| **3** | `L3` | DAG cycle, cross-domain import, `LEGACY_IMPORT_CONTAGION`, impure `core/`, `IO_IN_LOOP`, SQL/sink violation, `ABI_PIN_MISMATCH`, P4 AST gate | Run `lasagna ctx <dom> --layer <L>` and fix AST/purity violation (never `lasagna-ignore` non-suppressible rules) |
-| **2** | `L3` / `L6` | `CONTRACT_DRIFT_DETECTED`, blast radius, missing `--sign`, `NoWireAliases`, `FreezeBaseline`, `EnforceExpandAndContractDdl` | Run `lasagna contract diff --base HEAD~1`, fork `v2` / `demote --cascade`, burn baseline, or ask user for `--sign` |
-| **1** | `L1` | Unmapped file, `0-LOC`, `.gitkeep`, `LEGACY_EXPANSION_FORBIDDEN`, banned stem/`*_v2`, transparent primitive alias, YAML strict error | Delete empty/banned files (`lasagna sweep`), use newtypes, move new code out of `legacy_paths` |
+| **3** | `L3` | DAG cycle, cross-domain import, `LEGACY_IMPORT_CONTAGION`, impure `core/`, `IO_IN_LOOP`, SQL/sink violation, `ABI_PIN_MISMATCH`, clone/export AST gate | Run `lasagna ctx <dom> --layer <L>` and fix AST/purity violation (never `lasagna-ignore` non-suppressible rules) |
+| **2** | `L3` / `L6` | `CONTRACT_DRIFT_DETECTED`, blast radius, missing `--sign`, `NoWireAliases`, `FreezeBaseline`, `EnforceExpandAndContractDdl` | Run `lasagna contract diff --base HEAD~1`, fork `v2` / `demote --cascade`, burn baseline, or ask user for `--sign` |
+| **1** | `L1` / `L3` | Unmapped file, `0-LOC`, `.gitkeep`, `LEGACY_EXPANSION_FORBIDDEN`, banned stem/`*_v2`, transparent primitive alias, unpinned deps, phantom `owns_*`, YAML strict error | Delete empty/banned files (`lasagna sweep`), use newtypes, pin deps, prune phantom `owns_*`, move new code out of `legacy_paths` |
 | **5** | `L4` / `L5` | Compiler error (`tsc`/`cargo`/`go`/`mypy`), red tests, `RESIDUAL_ZOMBIE_FILE`, fakes in integration tests | Fix compiler/test errors or wire/delete unreachable zombie modules |
-| **4** | `L2` | `TOKEN_CAP` overflow, `ctx` overflow, `NO_SILENT_SLOP`, debug noise, insecure shortcut, expired/invalid pragma | Split file below effective BPE cap, delete slop/expired pragmas, or scope `lasagna ctx --layer <L>` |
+| **4** | `L2` / `L3` | `TOKEN_CAP` overflow, `ctx` overflow, `NO_SILENT_SLOP`, debug noise, insecure shortcut, expired/invalid pragma | Split file below effective BPE cap, delete slop/expired pragmas, or scope `lasagna ctx --layer <L>` |
```

Say **next** for Part 2/3 (`lasagna.whitepaper.md`).

**Part 2/3** (`lasagna.whitepaper.md`)

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -36,7 +36,7 @@ Deploying autonomous coding agents onto conventional repositories exposes five s
 | **1.3 Contract-to-Impl Drift** | Contracts live in passive docs detached from compiled types and downstream bindings. | Contracts rot immediately; agents break consumers or silently violate invariants. |
 | **1.4 Phase Blindness** | Repositories lack lifecycle state awareness per domain. | Agents prematurely write DB queries and business logic before system-wide type signatures stabilize, causing cascading rewrites. |
 | **1.5 Residual & Orphan Pollution** | Agents lack write-scope containment during panic debugging or refactoring. | Codebases accumulate unreferenced zombie files (`*_v2`, `temp.*`, `debug.*`) and cross-domain boundary leaks. |
-| **1.6 Report Scatter & Ambiguous Defaults** | Commands silently default to different scopes; machine-readable output is only via shell redirection; pagination is per-command folklore. | Agents and CI scripts guess at scoping, lose diagnostics to shell-buffer truncation, and cannot reliably archive SARIF/JSON artifacts for audit. |
+| **1.6 Non-Deterministic Governance Outputs** | Tooling defaults vary by command; diagnostics rely on unstructured stdout and shell redirection. | Agents lose diagnostics to buffer truncation and CI cannot reliably archive verifiable artifacts. |
 | **1.7 Legacy Dumping Ground** | Brownfield migrations leave ungoverned legacy folders accessible. | Agents dump new unprincipled code into old directories to dodge new architectural checks. |
 
 ---
@@ -64,14 +64,14 @@ The key words **MUST**, **MUST NOT**, **REQUIRED**, and **SHOULD** in this speci
    Domain business logic (`core/`) MUST be deterministic, pure, and side-effect-free. All I/O, network, persistence, and non-deterministic operations MUST be isolated in `adapters/` and composed at `flow/` or `apps/`.
 
 6. **Deterministic Defaults, Explicit Sinks**  
-   Every scope-aware command MUST default to `global` scope when `--scope` is omitted (§4.0.1 of the CLI spec). Every report-emitting command MUST support `--output` for file-sink capture, atomically written under `reporting.output_dir` by default. Shell redirection MUST NOT be the only path to a machine-readable artifact — governance requires first-class sinks, not `> report.json` folklore.
+   Validation and sweep tooling MUST default to global workspace scope when unscoped, and report-emitting commands MUST support atomic file-sink capture without relying on shell redirection.
 
 7. **Footer Invariant**  
-   `lasagna check` MUST emit a `CheckStateFooter` on every exit path, regardless of `--output` or `--format`. Suppressing the footer is unrepresentable in the type system (`StateFooterSink` has no `None` variant) and rejected at config parse (L1) when expressed as YAML. This preserves the agent-facing contract even when the human-facing report lands in a file.
+   Verification MUST emit a compact machine-readable state footer on every exit path, independent of report sink or output format, preserving the agent control loop even when full diagnostics are written to disk.
 
 8. **Orthogonal Axes**  
-   Scope (what), pruning (which), format (how), sink (where), and pagination (window) are independent axes. No axis MAY imply another: `--base` MUST NOT narrow scope; `--format sarif` MUST NOT disable the footer; `--output <file>` MUST NOT change the exit-code precedence ladder.
+   Scope (what), diff pruning (which), serialization format (how), output sink (where), and pagination (window) MUST remain strictly independent axes; configuring one MUST NOT silently mutate another.
 
 9. **Strict Dependency DAG**  
    Repository dependencies MUST form a Directed Acyclic Graph (DAG). Cross-domain code dependencies are unconditionally prohibited; all inter-domain couplings MUST bind exclusively through independent top-level `contracts/<id>/*` packages.
 
 10. **Top-Down Progressive Stubbing**  
-    Architectural skeletons MUST compile green from day one using explicit typed sentinels (`todo!()`, `Err(NotImplemented)`). Zero-LOC file preparation, `.gitkeep` placeholders, and empty directory scaffolding are strictly prohibited. Directory creation occurs strictly at `P2` populated with compilable stubs.
+    Architectural skeletons MUST compile green from day one using explicit typed sentinels (`todo!()`, `Err(NotImplemented)`). Zero-LOC file preparation, `.gitkeep` placeholders, and empty directory scaffolding are strictly prohibited. Domain layer directories (`flow/`, `core/`, `ports/`, `adapters/`) are created strictly at `P2` populated with compilable stubs.
 
 11. **Contract-First Phase Gating**  
     Executable contracts (`P1`) live in top-level `contracts/<id>/*` packages containing pure wire signatures, ADTs, error unions, event definitions, and behavioral test suites (`tests/`). Contracts MUST NOT import `domains/*`, MUST NOT contain executable bodies, and are locked against breaking changes at `P2+`.
@@ -94,7 +94,7 @@ To prevent architectural decay, the following patterns are unconditionally forbi
 * **NO Direct Legacy Imports in Pure Layers:** Governed `flow/` and `core/` layers **MUST NOT** import files residing in `legacy_paths`. Legacy interoperability MUST route through local `ports/` and be isolated inside `adapters/`.
 * **NO Framework Leakage in Core:** `core/` **MUST NOT** import web frameworks, ORMs, HTTP clients, filesystem APIs, or environment readers.
-* **NO Empty Structural Shells:** Files with zero lines of code (0 LOC), `.gitkeep` files, and empty layer directories (`reject_empty_layers`) are unconditionally rejected by Layer 1 static analysis.
+* **NO Empty Structural Shells:** Files with zero lines of code (0 LOC), `.gitkeep` files, and empty layer directories (`dir_layer.min` violation) are unconditionally rejected by Layer 1 static analysis.
 * **NO Export Symbol Aliasing:** Code across all layers **MUST NOT** rename symbols on export (`export { A as B }`). Identifiers MUST match their upstream declaration to preserve shell-native (`rg`) navigability. Local import aliasing (`import { A as B }`) is permitted strictly to resolve naming collisions.
 * **NO Transparent Type Aliases for Domain Primitives:** Domain IDs, money, and rates **MUST NOT** use transparent type aliases over primitive types (`type AccountId = string`) when nominal typing is scheduled. True nominal wrappers (newtypes, branded types) are REQUIRED.
 * **NO Deserialization Aliasing Under `NoWireAliases`:** Contracts and DTOs **MUST NOT** use deserializer field aliases (`#[serde(alias)]`, `@JsonAlias`) while `NoWireAliases` is active in the phase schedule.
@@ -264,7 +264,7 @@ Temporal development strictly follows spatial execution topology (`contracts` 
 | **`contracts/<id>/*`** | **Author** | Additive only | **Locked** | **Immutable** |
 | **`apps/*` (Delivery Units)** | Forbidden | **Dev Wiring** | Staging Wiring | **Production Mount** |
-| **Dependency Lockfiles** | Writable | Writable | Writable | **Locked** |
+| **Workspace & Dep Manifests** | Writable | Writable | Writable | **Locked** |
 | **`domains/<dom>/**` (Internal)** | Forbidden | **Flow complete / Core stubs** | **Writable** | **Writable** |
 | *Phase Completion Criteria (Cumulative)* | 100% typed sigs | `flow/` 0 stubs + fakes build | P2 + `core/` pure + real I/O passes | P3 + BFS reachability, 0 clones, 0 pragmas |
 
@@ -273,7 +273,7 @@ Temporal development strictly follows spatial execution topology (`contracts` 
 ### 5.3 Progressive Stubbing Laws
 1. **Loud Sentinels Mandatory:** Stubs MUST panic or return explicit typed sentinels (`todo!()`, `unimplemented!()`, `throw new NotImplementedError()`, `Err(NotImplemented)`).
 2. **Anti-Slop & Anti-Goodhart Guards:** Empty catch blocks, mock returns (`return true`), trivial wrapper hops created solely to cheat file/complexity limits (`PROXY_HOP_SLOP`), and dummy type coercions (`TYPE_COERCE_EVASION`) trigger immediate failure.
-3. **Phase-Bound Pragmas & Stub Caps:** Files MUST NOT exceed `max_stubs_per_file` (`5`). Transient loud stubs MUST declare `// stub-until: P<n>`, and inline suppressions MUST declare `// lasagna-ignore: <rule> (reason: <text>, until: P<n>)` targeting at most `current_phase + 1` and excluding non-suppressible safety rules. Reaching `current_phase >= until` or `P4` with any active pragma fails verification (`ZeroPragmas`).
+3. **Phase-Bound Pragmas & Stub Caps:** Files MUST NOT exceed the configured per-file stub ceiling (`MaxStubsPerFile`). Transient loud stubs MUST declare `// stub-until: P<n>`, and inline suppressions MUST declare `// lasagna-ignore: <rule> (reason: <text>, until: P<n>)` targeting at most `current_phase + 1` and excluding non-suppressible safety rules. Reaching `current_phase >= until` or `P4` with any active pragma fails verification (`ZeroPragmas`).
 
 ### 5.4 Demotion & Cutover Revocation
 Demoting a domain to $P_k$ revokes readiness certification and cutover mounts without hiding or quarantining internal layer files:
@@ -330,7 +330,7 @@ Tooling minimizes context token footprint by reading dedicated `contracts/*`:
 * **Default Caps & Early Warning:** `AGENT.md` MUST NOT exceed `600` tokens; source files MUST NOT exceed effective token caps (`base_cap: 3,000` $\times$ `language.token_multiplier`); a full Tier 2 + Tier 3 task slice MUST remain below `12,000` tokens. Reaching `80%` (`warn_threshold: 0.8`) triggers an early split warning in the verification footer.
 * **Tiered Contract Injection:** `lasagna ctx` injects dependent domain types directly from `contracts/<dep>/*` without scanning producer domain implementations.
-* **Context Integrity Self-Validation:** `lasagna ctx` executes an in-memory compilation pass over the packed context slice. If stripping unreferenced symbols induces syntax or type errors in the target slice, the context engine rolls back to the previous disclosure tier to prevent hallucination.
+* **Context Integrity Self-Validation:** `lasagna ctx` executes an AST structural symbol-closure pass over the packed context slice. If stripping unreferenced symbols breaks parse validity or leaves dangling type references in the target slice, the context engine rolls back to the previous disclosure tier to prevent hallucination.
 
 ### 6.4 Shell-Native Design
 Because agentic harnesses interact primarily through UNIX primitives (`find`, `rg`, `cat`, `sed`, `git diff`), the codebase MUST be **LSP-optional**:
@@ -352,7 +352,7 @@ Markdown instructions do not stop an agent from mutating files during error reco
 * **Host Sandbox Boundary:** Worktree fencing and file sweeping govern working-tree modifications only. Execution isolation of agent CLI processes (restricting raw network sockets, host filesystem access outside the repo, and process signaling) MUST be provided by the host harness via container or kernel virtualization.
 * **Non-Destructive Quarantine Sweeper:** `lasagna sweep` inspects working tree diffs against the base commit SHA. Files mutated outside declared `--scope` or violating boundary locks are safely moved to `.lasagna/quarantine/<timestamp>/` rather than permanently destroyed, with restoration available via `lasagna sweep --restore <id>`.
 * **Legacy Strangler Lock:** The sweeper and verification pipeline MUST immediately purge or reject any newly created file inside `legacy_paths`. Legacy directories are strictly frozen from horizontal expansion.
-* **Zombie & Orphan Pruning:** Static graph analysis from production entry points (`apps/`, `contracts/*`, configured `extra_production_roots`, plus `manifest.yaml#reachability.entrypoint` for `dynamic` units) MUST flag any unreferenced or test-only implementation file as a residual zombie and block completion whenever `RequireReachabilityBfs` is scheduled.
+* **Zombie & Orphan Pruning:** Static graph analysis from production entry points (`production_unit_kinds`, configured `extra_production_roots`, plus `manifest.yaml#reachability.entrypoint` for `dynamic`/`hybrid` units) MUST flag any unreferenced or test-only implementation file as a residual zombie and block completion whenever `RequireReachabilityBfs` is scheduled.
 * **Residual Debris Sweeping:** Filenames matching transient patterns (`*temp*`, `*debug*`, `*_v2*`, `*_old*`, `*_copy*`, `*.bak`, `scratch*`) and untracked artifacts in `git status --porcelain` MUST be rejected or auto-purged prior to commit.
 
 ---
@@ -418,17 +418,17 @@ The enforcement engine MUST execute checks in **fail-fast latency order** across
 | Order | Layer | Mechanism | Latency Target | Enforced Invariants |
 |---|---|---|---|---|
-| **0** | **Pre-Cache Integrity** | Lockfile & digest check | `< 2 ms` | Verifies `.lasagna/**`, `lasagna.yaml`, `lasagna.lock`, `**/manifest.yaml`, build manifests (`Cargo.toml`, `tsconfig.json`, `go.mod`), and `AGENTS.md` against head anchor (`hard_control_locks`); bounds `bincode` deserialization. |
+| **0** | **Pre-Cache Integrity** | Lockfile & digest check | `< 2 ms` | Verifies `.lasagna/**`, `lasagna.yaml`, `lasagna.lock`, `**/manifest.yaml`, `**/AGENT.md`, kernel-stamped `REPO_MAP.md`, and unfenced regions of `AGENTS.md` against head anchor (`hard_control_locks`); bounds `bincode` deserialization. |
 | **1** | **Structural** | Filesystem & YAML scan | `< 5 ms` | Whitelist topology, depth $\le 3$, no symlinks/hardlinks or case collisions, strict YAML (`deny_unknown_fields`, no duplicate keys/anchors), structural `file_limits`, `AGENT.md` `## Negative Invariants`, no empty layers or banned filenames. |
 | **2** | **Lexical & Token** | BPE Tokenizer + Regex | `< 15 ms` | Token caps (`warn_threshold: 0.8`); `max_stubs_per_file`; `NoSilentSlop` AST inspection; expired `// stub-until` sentinels and `// lasagna-ignore` pragmas. |
-| **3** | **Syntactic (AST)** | Native Tree-sitter | `< 50 ms` | DAG cycles, zero cross-domain/dynamic imports, ABI pin & diamond parity, `forbidden_targets` (`except:`), clone detection, `semantic_drift`, boundary locks, sink-scoped namespace ownership. |
+| **3** | **Syntactic (AST)** | Native Tree-sitter | `< 50 ms` | DAG cycles, zero cross-domain/dynamic imports, ABI pin & diamond parity, `forbidden_targets` (`except:`), clone detection, `semantic_drift`, boundary locks, sink-scoped namespace ownership, dependency/DDL/wire-alias/phantom-claim phase gates. |
 | **4** | **Semantic & Purity** | Compiler Delegate + AST | `1–5 s` | Native compiler pass (`tsc`/`cargo`/`go vet`/`mypy`) + AST purity checks in `core/`. |
 | **5** | **Behavioral** | Graph & Contract Tests | `2–15 s` | Behavioral contract test suites, reachability BFS, phase-gated integration suites. |
 | **6** | **Diff & Scope** | Git Head Inspection | `< 15 ms` | Git diff verification against `--scope`; residual file cleanup (`auto_purge_patterns`); phase write-rule boundary enforcement; pre-sweep forensic hashing. |
 
 ### 8.4 Bridge to Implementation (`lasagna-cli.architecture.md`)
 To translate this whitepaper into tooling without recreating config bloat or slow plugin ecosystems, `lasagna-cli` MUST adhere to three implementation contracts:
-1. **Plugin-First Microkernel:** Workspace snapshotting, CST parsing/caching, capability sandboxing, L0–L6 orchestration, and git containment execute in the microkernel. Languages (`lang-*`), lifecycle state machines (`lifecycle-*`), architectural rules (`rule-*`), context packers (`ctx-*`), harness syncers (`sync-*`), and scaffolders (`cmd-*`) bind exclusively through the plugin ABI (built-in defaults statically linked; third-party extensions executed via **Batch JSON-RPC over stdio**), compiled into cached schemas for sub-10ms hot-path enforcement.
+1. **Plugin-First Microkernel:** Workspace snapshotting, CST parsing/caching, capability sandboxing, L0–L6 orchestration, and git containment execute in the microkernel. Languages (`lang-*`), lifecycle state machines (`lifecycle-*`), architectural rules (`rule-*`), context packers (`ctx-*`), harness syncers (`sync-*`), IDL generators (`codegen-*`), and scaffolders (`cmd-*`) bind exclusively through the 7-hook plugin ABI (built-in defaults statically linked; third-party extensions executed via **Batch JSON-RPC over stdio**), compiled into cached schemas for sub-10ms hot-path enforcement.
```

Say **next** for Part 3/3 (`lasagna-cli.architecture.md`).
**Part 3/3** (`lasagna-cli.architecture.md`)

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -30,10 +30,9 @@ Autonomous agents routinely attempt accidental or heuristic bypasses during erro
 |---|---|---|---|
 | **Path Traversal, Symlinks & Case Collisions** | Agent creates symlinks/hardlinks outside scope or case-colliding filenames (`Utils.ts`). | Layer 1 rejects all symlinks/hardlinks and case collisions; Layer 6 validates canonical dirty paths against repo root and `--scope`. |
 | **Host Sandbox & Process Escapes** | Agent invokes `bash` to access `/etc`, execute raw sockets, or alter host environment. | Out of scope for `lasagna`. Kernel delegates host containment, file isolation outside the repo tree, and network blocks to external hypervisors/containers (Docker, Seatbelt, Landlock). `lasagna` strictly isolates repo tree and internal plugin executions. |
-| **Control-Plane, Cache & Baseline Tampering** | Agent edits `lasagna.yaml`, `manifest.yaml`, build manifests (`Cargo.toml`), `AGENT.md`, `.lasagna/*`, or `.lasagna/baseline.json` to cheat checks. | Layer 0 (`<2ms`) checks active worktree against immutable branch head anchor; immediately rejects any `hard_control_locks` tamper with Exit 6 before running L1–L5. |
-| **Self-Certification Bypass** | Unauthenticated process invokes `lasagna promote` on cutover gates. | `approval: Signed` requires cryptographic proof matching `.lasagna/allowed_signers`. |
+| **Control-Plane, Cache & Baseline Tampering** | Agent edits `lasagna.yaml`, `lasagna.lock`, `manifest.yaml`, `AGENT.md`, unfenced `AGENTS.md`, `.lasagna/*`, or `.lasagna/baseline.json` to cheat checks. | Layer 0 (`<2ms`) checks active worktree against immutable branch head anchor (exempting kernel-stamped `REPO_MAP.md` and fenced `AGENTS.md` blocks); immediately rejects any `hard_control_locks` tamper with Exit 6 before running L1–L5. |
+| **Forged / Unsigned Cutover Approval** | Unauthenticated process invokes `lasagna promote` or fabricates approvals on `Signed` gates (`P1`, `P4`, escalations). | `ApprovalPolicy::Signed` requires valid SSH signature matching `.lasagna/allowed_signers` via `ssh-keygen -Y verify`. |
 | **Unchecked Demotion / Wipe** | Local caller demotes domain or runs `demote --restore` to wipe code without trace. | `demote` enforces `max(current.approval, target.approval)`, requires `--reason`, snapshots `pre_restore_diff_hash`, and requires `--sign` if target phase requires `Signed`. |
 | **Locked Contract Bypass** | Agent modifies `contracts/B/*` while assigned to `payment`, or alters contract under `AdditiveContractOnly` or `Locked` write rules. | `--scope` diff lock + `contract diff` AST comparator rejects unauthorized contract edits without `--allow-contract-change`. |
 | **Shell Redirection Escape** | Process writes rogue files using raw `bash` (`cat <<EOF`, `sed`, `tee`). | Post-task `lasagna check --scope <domain>` inspects `git status --porcelain`; `sweep` auto-reverts out-of-scope and boundary mutations (`[WP §6.5]`). |
 | **Hostile / Buggy Plugin** | Third-party `rule-*` plugin reads `.env` secrets, mutates files, or enters an infinite loop. | Default-deny capability sandbox, absolute binary path resolution, `env_scrub`, and subprocess `SIGKILL` timeouts (`§7.4–7.5`). |
 | **Floating Remote Dependency Injection** | Dynamic branch tag (`@main`) mutates upstream plugin or preset behind CI's back. | Strict URI parser rejects mutable refs; requires 40-char commit SHA or HTTPS SHA-256; verification runs strictly offline (`§7.3`). |
 | **Legacy Strangler Bypass** | Agent creates new files inside `legacy_paths` (`legacy/**`) to bypass AST purity, token caps, or contract locks. | Layer 1 diff inspection compares git untracked/added files against `legacy_paths`; emits `LEGACY_EXPANSION_FORBIDDEN` (Exit 1); `sweep` auto-quarantines additions. |
 | **Namespace Hijacking** | Domain modifies foreign DB table, cache prefix, or route without declared ownership. | Mechanical verification of `owns_*` in `manifest.yaml` against parsed AST literals (`§5.3`). |
 | **Silent Slop Insertion** | Agent inserts empty catch blocks or dummy returns (`return true`) to pass stub checks. | `AstRuleKind::NoSilentSlop` AST inspection immediately exits with code `4` (`§5.4`). |
-| **Forged Phase Approval** | Unsigned process fabricates promotion to cutover gates (`P1`, `P4`). | `ApprovalPolicy::Signed` strictly requires SSH signature matching `.lasagna/allowed_signers` (`§9.2`). |
 
 ---
 
@@ -62,7 +61,7 @@
 | `blake3` + `bincode` | `platform/cache` | High-throughput content hashing and zero-alloc binary IR deserialization. |
-| `serde_yml` + `serde_json` | `contracts/kernel-ir` | Control-plane YAML parsing (`lasagna.yaml`, `manifest.yaml`) and `agent-json` / JSON-RPC wire protocols. |
+| `serde_yml` + `serde_json` | `contracts/kernel-ir` | Control-plane YAML parsing (`lasagna.yaml`, `manifest.yaml`) and `agent-json` / JSON-RPC wire protocols. |
 | `minijinja` | `plugins/cmd-scaffolder` | Lightweight Jinja2-compatible embedded templates for `init` presets and `domain add`. |
 | `uuid` (v7) | `platform/telemetry` | Monotonic `trace_id` and `event_id` generation. |
 
@@ -78,16 +77,13 @@
 ```text
 lasagna-cli/
 ├── Cargo.toml                   # Workspace root & shared dependency versions
-├── lasagna.yaml                 # Budgets, topology.units.extensions: plugins, hybrid/consumer rules
+├── lasagna.yaml                 # Budgets, unit_roots ("domains/*": from_manifest), extensions: plugins
 ├── infra/                       # Workspace container & deployment specs
 ├── REPO_MAP.md                  # Auto-generated workspace index
 ├── AGENTS.md                    # Root agent instructions
 │
-├── packages/                    # Canonical workspace primitive crates (kind: package)
-│   ├── kernel-ir/               # Pure data: WorkspaceSnapshot, ParsedModule, LifecycleSchema, CapabilitySpec, IR
-│   └── plugin-abi/              # Traits & RPC: 6 hook traits (LanguagePlugin, RulePlugin...), JSON-RPC wire types
-├── contracts/                   # Behavioral specs and cross-unit schema definitions
-│   └── plugin-contract/         # Pure IDL definitions & contract verification suites
+├── contracts/                   # Shared pure IR, traits, and behavioral contract suites (0 business logic)
+│   ├── kernel-ir/               # Pure data IR: WorkspaceSnapshot, ParsedModule, LifecycleSchema, AstRuleKind, TelemetrySink
+│   └── plugin-abi/              # 7 hook traits (LanguagePlugin, RulePlugin...), JSON-RPC wire types, behavioral suites
 │
 ├── apps/
 │   ├── cli/
@@ -98,7 +94,7 @@ lasagna-cli/
 │       └── main.rs
 │
 ├── domains/                     # Lean microkernel units (kind: kernel)
-│   ├── pipeline/                # L1–L6 fail-fast orchestrator, rayon pool, native tree-sitter host
+│   ├── pipeline/                # L0–L6 fail-fast orchestrator, rayon pool, native tree-sitter host
 │   ├── plugin-registry/         # Discovery, .lasagna/plugins.idx, SHA-256/ABI verification, dispatch
 │   ├── sandbox/                 # Default-deny capability guard, batch JSON-RPC stdio, SIGKILL timeouts
 │   └── containment/             # Git scope diff guard, worktree sweep, atomic promote/demote anchors
@@ -112,7 +108,8 @@ lasagna-cli/
 │   ├── rule-dag-purity/         # Tarjan SCC, cross-domain check, Rule-of-3 clones, BFS zombies, contract diff
 │   ├── ctx-bpe/                 # tiktoken BPE counter, signature stripper, budget profiler
 │   ├── sync-harnesses/          # AGENTS.md fenced block injector
-│   └── cmd-scaffolder/          # init, preset, domain/contract add, codegen, REPO_MAP.md generator
+│   ├── cmd-scaffolder/          # init, preset, domain/contract add, REPO_MAP.md generator
+│   └── codegen-idl/             # Strict IDL codegen for Protobuf/OpenAPI/JSON Schema
 │
 └── platform/
     ├── cache/                   # blake3 + bincode incremental IR store (.lasagna/cache/)
@@ -126,7 +123,7 @@ Compile-time Cargo workspace dependencies enforce `[WP §4.1]`. **Kernel domains
   apps/* (bootstrap + transport)
     ├──▶ domains/* (kernel orchestration)
     └──▶ plugins/* (static built-in registration)
             │
             ▼ (zero domain-to-domain or plugin-to-plugin edges)
-      domains/*, plugins/* ──▶ packages/plugin-abi ──▶ packages/kernel-ir
+      domains/*, plugins/* ──▶ contracts/plugin-abi ──▶ contracts/kernel-ir
 ```
 
 * **Compile-Time Boundary Guarantee:** Because `domains/containment/Cargo.toml` does not import `domains/pipeline`, and `plugins/lang-rust` cannot import `plugins/rule-dag-purity`, cross-unit leakage is physically rejected by `rustc` before `lasagna check` runs.
@@ -137,7 +134,7 @@ Intra-domain layers (`domains/<name>/`) use `[WP §3.2]`, while built-in extensio
 
 ```text
 domains/containment/
-├── Cargo.toml          # Depends strictly on `packages/kernel-ir` and `packages/plugin-abi`
+├── Cargo.toml          # Depends strictly on `contracts/kernel-ir` and `contracts/plugin-abi`
 ├── manifest.yaml       # id: containment | kind: kernel | phase: P3
 ├── AGENT.md            # <= 600 tokens operational spec
 ├── lib.rs              # Exports `pub mod flow;` and `pub mod adapters;` (core, ports remain crate-private)
@@ -148,7 +145,7 @@ domains/containment/
 └── tests/              # scope.unit.rs, promote.flow.rs
 
 plugins/lang-rust/
-├── Cargo.toml          # Depends strictly on `packages/plugin-abi` and `packages/kernel-ir`
+├── Cargo.toml          # Depends strictly on `contracts/plugin-abi` and `contracts/kernel-ir`
 ├── manifest.yaml       # id: lang-rust | kind: plugin | contract_mode: consumer | implements: contracts/plugin-abi
 ├── lib.rs              # Exports `LangRustPlugin` implementing `LanguagePlugin`
 ├── core/               # Cargo.toml workspace resolver & compiler JSON diagnostic mapper
@@ -168,7 +165,6 @@ Constructed by `domains/pipeline` prior to L1 execution:
 pub struct WorkspaceSnapshot {
-    pub version: String,
     pub schema_version: u32,
     pub repo_root: PathBuf,
     pub config: ResolvedGlobalConfig,
@@ -197,7 +193,7 @@ pub struct LockedPlugin {
     pub commit_sha: Option<String>,
     pub hooks: Vec<PluginHookKind>,
     pub capabilities: CapabilitySpec,
-    pub platform_binaries: Option<BTreeMap<String, PlatformArtifact>>, // Mandatory for remote stdio plugins
+    pub platform_binaries: Option<BTreeMap<String, String>>, // "<os-arch>" -> "https://...#sha256:<hex>"; mandatory for remote stdio
 }
 
 pub struct ControlFiles {
@@ -211,10 +207,6 @@ pub struct LineColSpan { pub start_line: u32, pub start_col: u32, pub end_line:
 pub struct UnitId(pub String);
 
 pub struct UnitState {
-    pub id: UnitId,
-    pub kind: UnitKind,
-    pub phase: PhaseId,
-    pub manifest: Option<UnitManifest>,
+    pub manifest: UnitManifest,
     pub root_dir: PathBuf,
     pub layers: BTreeMap<LayerKind, Vec<PathBuf>>,
     pub root_files: Vec<PathBuf>,
@@ -264,7 +256,7 @@ pub struct UnitManifest { ... }
 #[derive(Debug, Clone, Serialize, Deserialize)]
 pub struct ContractManifest {
     pub id: ContractId,
-    pub language: String,
+    pub languages: Vec<String>,
     pub phase: PhaseId,
     #[serde(default)]
     pub topology_mode: ContractTopologyMode,
@@ -306,7 +298,6 @@ pub struct PluginManifest {
 pub struct DomainManifest {
     pub id: DomainId,
     pub language: String,
-    pub kind: UnitKind,
     pub contract_mode: ContractMode,
     pub implements: Option<ContractId>,
     pub reachability: ReachabilitySpec,
@@ -370,7 +361,6 @@ pub struct TopologyConfig {
     pub flat_max_loc: u32,
     pub dir_required_loc: u32,
     pub max_loc_per_unit: u32,
-    pub reject_empty_layers: bool,
     pub file_limits: FileLimitsConfig,
     pub naming: NamingConfig,
     pub defaults: BTreeMap<String, UnitDefaultConfig>,
@@ -418,12 +408,9 @@ pub struct PaginationConfig {
 
 pub struct AstRulesConfig {
     pub rule_of_three: RuleOfThreeConfig,
-    pub flow_constraints: FlowConstraintsConfig,
     pub anti_slop: AntiSlopConfig,
     pub semantic_drift: SemanticDriftConfig,
-    pub speculative_abstractions: SpeculativeAbstractionsConfig,
 }
 
 #[derive(Debug, Clone, Serialize, Deserialize)]
 #[serde(deny_unknown_fields)]
 pub struct RuleOfThreeConfig {
     pub enabled: bool,
     pub scope_layer: LayerKind,
     pub min_domains: u32,
     pub min_ast_nodes: u32,
-    pub non_error_default_action: RuleAction, // Warn | Error
-}
-
-#[derive(Debug, Clone, Serialize, Deserialize)]
-#[serde(deny_unknown_fields)]
-pub struct SpeculativeAbstractionsConfig {
-    pub min_adapter_implementations: u8,
 }
 
-// Canonical Pure Lifecycle & Capability IR (Moved to kernel-ir to prevent crate dependency cycle)
+pub struct PhaseId(pub String);
+pub enum ApprovalEscalationTrigger { ContractsChanged, SchemaChanged, PublicApiChanged }
+pub struct QuarantineSpec { pub min_upstream_phase: Option<PhaseId>, pub allow_fake_fallback: bool }
+pub enum MountPolicy { Forbidden, DevFlagged, Staging, Production }
+
 #[derive(Debug, Clone, Serialize, Deserialize)]
 pub struct LifecycleSchema {
     pub plugin_id: String,
@@ -452,12 +439,40 @@ pub struct PhaseSpec {
 #[derive(Debug, Clone, Serialize, Deserialize)]
 pub struct AstRuleSpec {
     pub target: String,
+    pub exclude: Option<String>,
     #[serde(flatten)]
     pub kind: AstRuleKind,
 }
 
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub struct CiPhasePlan {
+    pub stages: Vec<u8>,
+    pub test_globs: Vec<String>,
+    pub app_mount_policy: MountPolicy,
+    pub strict: bool,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+pub enum AstRuleKind {
+    NoFunctionBodies, NoBranchingOrDefaults, NoUntypedEscapeHatches, NoInfraAnnotations,
+    StubOnlyWithSentinel, MaxStubsPerFile(u16), ZeroStubs, NoSilentSlop, PureOnly, RequirePureValueSignatures,
+    NoProxyHopSlop, NoTypeCoercionEvasion,
+    NoGlobalMutableState, NoCapturingClosures, NoUnsafeOrTransmute, NoDynamicEval, NoTestSkips, NoFakesInIntegration,
+    NoPreShipCompatShims, NoPrematureCaching, RequireMinPortImplementations(u8), RequireBoundedIo,
+    NoStaleFeatureFlags, NoDebugNoise, NoSilentResilience, RequireDeterministicTests,
+    NoInsecureDevShortcuts, NoErrorErasure, NoUnboundedQueries, NoLossyPrimitives,
+    RequireIdempotentMutations, NoIoInLoops, NoHighCardinalityLabels, RequirePinnedDependencies,
+    ZeroPhantomOwnership, NoSharedMutableTestState, FreezeBaseline,
+    EnforceExpandAndContractDdl, NoExportAliasing, NoTransparentTypeAliases, NoWireAliases,
+    StrictSingleFileDir, NoSqlAliasMasking, MaxCognitiveComplexity(u16), NoExternalIo,
+    ZeroCrossDomainImports, EnforceNamespaceOwnership, RequireBehavioralContractPass,
+    RequireReachabilityBfs, RuleOfThreeClones, ZeroDeadExports, ZeroUnusedDeps, ZeroPragmas,
+}
+
+/// Implemented by `platform/telemetry`; injected into `domains/*` by `apps/*` to preserve `§2.2` DAG isolation.
+pub trait TelemetrySink: Send + Sync {
+    fn record_span(&self, span: TraceSpan);
+    fn record_audit(&self, event: AuditEvent);
+}
+
 #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
 pub enum ApprovalPolicy {
     Auto,
@@ -495,12 +510,9 @@ pub struct ParsedModule {
     pub path: PathBuf,
     pub domain: Option<DomainId>,
     pub layer: Option<LayerKind>,
-    pub is_fake_adapter: bool,        // True for adapters/fakes/* or *.fakes.*
     pub blake3_hash: [u8; 32],
     pub bpe_tokens: u32,
     pub exports: Vec<ExportedSymbol>,
     pub raw_imports: Vec<RawImport>,  // Unresolved specifiers; resolved post-cache via ImportResolver
     pub has_impl_bodies: bool,        // True if executable branching/bodies exist (forbidden in P1)
-    pub has_stubs_only: bool,         // True if all bodies match todo!()/NotImplemented
-    pub has_untyped_escape: bool,     // True if any/unknown/dyn Any/interface{} in public sigs
     pub infra_annotations: Vec<String>, // ORM/SQL/HTTP framework tags (@Entity, #[sqlx], etc.)
     pub sql_tables: Vec<String>,      // Extracted table/collection literals for schema isolation
     pub max_cognitive: u16,
@@ -668,11 +680,6 @@ pub struct TraceSpan {
     pub attributes: BTreeMap<String, TelemetryValue>,
 }
 
-/// Implemented by `platform/telemetry`; injected into `domains/*` by `apps/*` to preserve `§2.2` DAG isolation.
-pub trait TelemetrySink: Send + Sync {
-    fn record_span(&self, span: TraceSpan);
-    fn record_audit(&self, event: AuditEvent);
-}
-
 **Phase-Gated Report HUD Layout:**
 Emits deterministic current-phase completion matrix, active write permissions per unit, locked/quarantined layers,
 cross-phase fake status, paginated diagnostics sorted by exit precedence, and actionable drill-down commands.
@@ -714,7 +721,7 @@ CLI flag  >  reporting.{output,format}  >  stdout ("-") / telemetry.default_form
 ```
 `--output` targeting an existing dir (or path ending `/`) synthesizes the filename from `reporting.filename_template`. Absolute paths bypass `output_dir` prefixing but still require `allow_out_of_scope` (config) or `--allow-out-of-scope-write` (CLI) when landing outside `output_dir`/`.lasagna/**` — else Exit 6.
 
-`state_footer` sinks the `CheckStateFooter` (`§3.4`) to **stderr** when `--output` is a file, keeping file artifacts pure and agent-visible footers intact. `state_footer: none` is a parse-time config error at L1 (`CONFIG_RELAXATION_DENIED`).
+`state_footer` (`Auto`) sinks `CheckStateFooter` (`§3.4`) to **stderr** whenever `--output` is a file OR `--format` is `agent-json`/`sarif` on stdout (with `CheckReport.footer` embedded in `agent-json`), and to **stdout** for `tty` stdout. `state_footer: none` is a parse-time config error at L1 (`CONFIG_RELAXATION_DENIED`).
 
 ---
 
@@ -728,10 +735,10 @@ Reserved kernel verbs cannot be overridden by plugins:
 | `lasagna init` | `[--preset <uri>]`, `[--lang <id>]`, `[--unit-root <glob>]`, `[--allow <globs>]`, `[--legacy <globs>]`, `[--adopt <map>]`, `[--domain <ids>]`, `[--yes]`, `--output <path>` | `cmd-scaffolder`, `telemetry` | Brownfield-by-default setup. Launches split-pane TTY wizard if terminal attached; non-interactive auto-sniffs roots, snapshots pre-existing debt to `.lasagna/baseline.json`, whitelists `root_allowlist`, freezes `legacy_paths`, syncs `AGENTS.md`, writes compact `lasagna.yaml`, and outputs Day-1 green HUD. `--output` captures summary log; **does not** redirect generated source. |
 | `lasagna domain add <ids>...` | `--layout <flat\|dir>`, `--lang <id>`, `--output <path>` | `cmd-scaffolder`, `rule-topology` | Batch-scaffolds 1..N domains atomically (`P0` stubs), syncs `AGENTS.md`, and updates `REPO_MAP.md`. Aborts with Exit 1 and zero disk writes on collision or banned stem. |
-| `lasagna contract <add\|extract\|diff\|codegen\|pin>` | `add <ids>... --idl <t>`; `extract --from <dom> --out <id>`; `diff --base <ref>`; `codegen <id> [--strict]`; `pin <id> --scope <dom>\|--all --reason <txt>`; `--output`, `--page`, `--limit` | `cmd-scaffolder`, `rule-dag-purity`, `sandbox`, `containment` | Unified contract lifecycle: batch-scaffold IDLs, extract `P1` contracts, run semantic AST diff, run strict IDL codegen (`contracts/*/gen/`), and update consumer `pinned_abi_hash`. |
-| `lasagna check` | `[--scope <target>]`, `--strict`, `--base <ref>`, `--tokens`, `--prune-baseline --reason <txt>`, `--no-sync`, `--format <tty\|agent-json\|sarif>`, `--output <path>`, `--page <N>`, `--limit <K>`, `--all`, `--units-page <N>`, `--allow-out-of-scope-write`, `--offline`, `--frozen` | `pipeline`, `containment`, `sync-harnesses`, active plugins | Single source of truth for local and CI verification. Executes 7-stage pipeline validating current-phase completion, auto-syncs harnesses on pass unless `--no-sync`, evaluates `--tokens` BPE budget breakdown, or prunes baseline debt. Scope defaults to global (`§4.0.1`). `--all` expands nominal units in Zone 3; `--units-page <N>` paginates Zone 3 when workspace exceeds 12 non-nominal units. |
+| `lasagna contract <add\|extract\|diff\|codegen\|pin>` | `add <ids>... --idl <t>`; `extract --from <dom> --out <id>`; `diff --base <ref> [--allow-contract-change]`; `codegen <id> [--strict]`; `pin <id> --scope <dom>\|--all --reason <txt>`; `--output`, `--page`, `--limit` | `cmd-scaffolder`, `rule-dag-purity`, `codegen-idl`, `containment` | Unified contract lifecycle: batch-scaffold IDLs, extract `P1` contracts, run semantic AST diff, run strict IDL codegen (`contracts/*/gen/`), and update consumer `pinned_abi_hash`. |
+| `lasagna check` | `[--scope <target>]`, `--strict`, `--no-fail-fast`, `--base <ref>`, `--tokens`, `--prune-baseline --reason <txt>`, `--no-sync`, `--format <tty\|agent-json\|sarif>`, `--output <path>`, `--page <N>`, `--limit <K>`, `--all`, `--units-page <N>`, `--allow-out-of-scope-write`, `--frozen` | `pipeline`, `containment`, `sync-harnesses`, active plugins | Single source of truth for local and CI verification. Executes 7-stage pipeline offline validating current-phase completion, auto-syncs harnesses on pass unless `--no-sync`, evaluates `--tokens` BPE budget breakdown, or prunes baseline debt. Scope defaults to global (`§4.0.1`). `--all` expands nominal units in the unit summary table; `--units-page <N>` paginates when workspace exceeds 12 non-nominal units. |
 | `lasagna ctx <dom> \| --contracts-all` | `--app <id>`, `--layer <L>`, `--tier <auto\|full\|sigs\|used>`, `--budget`, `--cursor <token>`, `--output <path>`, `--allow-out-of-scope-write` | `ctx-bpe`, `ctx-*` | Packs targeted context slice or prints ranked BPE token footprint (`--budget`). Unit or `--contracts-all` is mandatory; omitting exits 1. `--cursor` is the pagination primitive. |
-| `lasagna promote <dom> <phase> \| --wave <phase>` | `--dry-run`, `--walk`, `--approve`, `--sign`, `--sig <path>`, `--output <path>`, `--page <N>`, `--limit <K>` | `containment`, `lifecycle-*`, `sync-harnesses`, `telemetry` | Evaluates target-phase entry gates, advances phase, regenerates `REPO_MAP.md`, and syncs harnesses. Omitting target exits 1. |
+| `lasagna promote <dom> <phase> \| --wave <phase>` | `--dry-run`, `--sign`, `--sig <path>`, `--output <path>`, `--page <N>`, `--limit <K>` | `containment`, `lifecycle-*`, `sync-harnesses`, `telemetry` | Evaluates target-phase entry gates, advances phase, regenerates `REPO_MAP.md`, and syncs harnesses. Omitting target exits 1. |
 | `lasagna demote <dom> <phase>` | `--reason <text>`, `--soft [--cascade]` \| `--restore [--force]`, `--sign`, `--sig <path>`, `--output <path>`, `--page <N>`, `--limit <K>` | `containment`, `lifecycle-*`, `sync-harnesses`, `telemetry` | Enforces `max(current, target)` approval and syncs harnesses. `--output` writes `DemotionPlan` + `ArtifactRef` hashes. |
 | `lasagna sweep` | `[--restore <quarantine-id>]`, `--force --reason <text>`, `[--scope <dom>]`, `--output <path>` | `containment` | Non-destructive quarantine moves out-of-scope diffs, boundary violations, and untracked debris to `.lasagna/quarantine/` (`§8.3`). `--output` writes reverted paths + `ArtifactRef` hashes. |
 | `lasagna preset` | `add <uri> \| update <id> \| list \| validate`; `--output <path>`, `--page <N>`, `--limit <K>` on `list`/`validate` | `cmd-scaffolder`, `lifecycle-*` | Installs, updates, and validates preset bundles. `list`/`validate` emit paged diagnostics. `add`/`update` emit summary logs. |
@@ -746,24 +753,27 @@ Report and scope flags are factored into reusable `Args` structs to prevent drif
 ```rust
 #[derive(clap::Args, Debug, Clone)]
-pub struct ReportArgs {
+pub struct OutputArgs {
     /// Write serialized report to PATH (`-` = stdout)
     #[arg(long, value_name = "PATH", global = true)]
     pub output: Option<String>,
 
+    /// Permit writes outside reporting.output_dir / .lasagna/** (Exit 6 otherwise)
+    #[arg(long, global = true)]
+    pub allow_out_of_scope_write: bool,
+}
+
+#[derive(clap::Args, Debug, Clone)]
+pub struct PaginationArgs {
     /// Page number (1-indexed); ignored on file sinks and `--format sarif`
     #[arg(long, default_value_t = 1, global = true)]
     pub page: u32,
 
     /// Items per page (1..=reporting.pagination.max_page_size)
     #[arg(long, value_name = "N", global = true)]
     pub limit: Option<u32>,
-
-    /// Permit writes outside reporting.output_dir / .lasagna/** (Exit 6 otherwise)
-    #[arg(long, global = true)]
-    pub allow_out_of_scope_write: bool,
 }
 
 #[derive(clap::Args, Debug, Clone)]
 pub struct ScopeArgs {
@@ -774,9 +784,9 @@ pub struct ScopeArgs {
 }
 ```
 
-**Application:** diagnostic/list commands flatten both `ScopeArgs` + `ReportArgs`; mutation/summary commands flatten `ReportArgs` only; `ctx` flattens `ReportArgs` minus `--page`/`--limit` (rejected at parse via `conflicts_with`); `mcp` flattens neither.
+**Application:** diagnostic/list commands flatten `ScopeArgs` + `OutputArgs` + `PaginationArgs`; mutation/summary commands flatten `OutputArgs` (plus `PaginationArgs` where list-producing); `ctx` flattens `OutputArgs` only; `mcp` flattens neither.
 
-**Parse-time rejections (Exit 1):** `--limit 0`, `--page 0`, `ctx --page/--limit`, `mcp --output/--page/--limit`, unknown `filename_template` variables at config load (L1).
+**Parse-time rejections (Exit 1):** `--limit 0`, `--page 0`, unknown flags (`--page`/`--limit` on `ctx`, `--output`/`--page`/`--limit` on `mcp`), unknown `filename_template` variables outside `{command, scope, trace_id, phase, timestamp, ext}` at config load (L1).
 
 **Runtime clamps (WARN, exit unchanged):** `--limit > max_page_size`; `--page > total_pages`; `--page/--limit` under `--format sarif`.
 
@@ -816,13 +826,13 @@ All functions inside `domains/*/core/` and `plugins/*/core/` accept immutable `c
 * **Extension & Layer Whitelist Resolver:** Enforces configured `topology.units` (enabling `plugins/*` only when declared) and per-unit `allowed_layers` (`[flow, core, ports, adapters, tests]` default; custom subsets such as `[core, assets, tests]` when configured).
 * **Unit Mass & Ceiling Guard:** Enforces `flat_max_loc`, `dir_required_loc`, `max_loc_per_unit`, and `file_limits`.
 * **Banned Stem Matcher:** Rejects file stems matching `utils`, `helpers`, `common`, `misc`, `shared`, `temp`, `scratch`, `debug`, or regex `.*(_v\d+|_old|_copy|\.bak)$`.
-* **Structural File Limits:** Evaluates `topology.file_limits` on populated layers: `0` files in `dir` mode emits `TOPOLOGY_EMPTY_LAYER`; `1` file in non-exempt `dir` layers (`min_exempt_layers: [ports, assets, tests]`) emits `TOPOLOGY_SINGLE_FILE_DIR` (warn until escalated to error via `AstRuleKind::StrictSingleFileDir` or `--strict`, recommending `flat`); exceeding `dir_layer.max` (`8`), `unit_impl_max` (`16`), `contract_max` (`6`), or `tests_max` (`20`) fails L1.
+* **Structural File Limits:** Evaluates `topology.file_limits` on populated layers: `0` files in `dir` mode emits `TOPOLOGY_EMPTY_LAYER`; `1` file in non-exempt `dir` layers (`min_exempt_layers: [ports, assets, tests]`) emits `TOPOLOGY_SINGLE_FILE_DIR` (warning at `P0–P3`; error when active `PhaseSpec` enables `AstRuleKind::StrictSingleFileDir`, recommending `flat`); exceeding `dir_layer.max` (`8`), `unit_impl_max` (`16`), `contract_max` (`6`), or `tests_max` (`20`) fails L1.
 * **Layout Hysteresis & Filesystem Hygiene:** Domains `< 500` LOC enforce `flat`; `500–800` LOC warn (`RECOMMEND_DIR_LAYOUT`); `> 800` LOC require `dir`. Maximum depth is enforced at $\le 3$ from unit root (allowing unit-level config overrides like `apps: max_depth: 5`). Rejects git-tracked symlinks, hardlinks, and case-colliding filenames. Untracked symlinks within gitignored directories (`node_modules`) are exempt.
 * **Strict Control-Plane Parsing:** Rejects unknown YAML fields (`deny_unknown_fields`), duplicate keys, YAML anchors/aliases (`&`/`*`), and non-canonical `depends_on` shapes in L1.
-* **Negative Invariants Guard & External Roots:** Verifies root `AGENTS.md` and every `AGENT.md` (mandatory on `kind: domain | kernel`, checked if present on `kind: plugin`) contain `containment.negative_invariants.anchor` (`## Negative Invariants`), and resolves `reachability.external_roots` sibling contract paths with canonical traversal guards.
+* **Negative Invariants Guard & External Roots:** Verifies root `AGENTS.md` and every `AGENT.md` (mandatory on `kind: domain | kernel`, checked if present on `kind: app | plugin | platform`, forbidden on `contract | package | infra`) contain `containment.negative_invariants.anchor` (`## Negative Invariants`), and resolves `reachability.external_roots` sibling contract paths with canonical traversal guards.
 * **Codegen Exemption & Tamper Parity:** Paths matching `topology.exemptions.codegen.paths` are exempt from AST cyclomatic, token caps, and (when `bypass_depth: true`) `max_depth`; verified by `blake3(idl_bytes || gen_bytes)` parity and clean temp-dir `codegen` diff in L4/CI.
 
 ### 5.2 3-Tier Config & Pragma Resolver (`plugins/rule-topology/core`)
@@ -835,7 +845,7 @@ Config precedence resolves deterministically from lowest to highest specificity:
 * **Phantom Ownership Rejection:** AST inspection cross-references `manifest.yaml` `owns_*` against verified sink literals in `adapters/` and `contracts/`. Declared resources lacking AST consumers or emitters emit `PHANTOM_OWNERSHIP_CLAIM` (Exit 1) when active `PhaseSpec` schedules `AstRuleKind::ZeroPhantomOwnership`.
 * **Structural Dependency Pinning:** Package manifests (`Cargo.toml`, `package.json`, `go.mod`) are checked for SemVer wildcards (`*`, `^`, `~`, `latest`). Non-exact version specifications emit `UNPINNED_DEPENDENCY_ERROR` (Exit 1) when active `PhaseSpec` schedules `AstRuleKind::RequirePinnedDependencies`.
 * **`phase_overrides` Merge Semantics:** Merges by `PhaseId`: `approval` and `quarantine.min_upstream_phase` take `max`; `write_rules` takes stricter `WriteAccess`; `ast_rules`, `lexical_bans`, and `escalate_signed_if` take set union.
+* **`AstRuleSpec` Glob Scoping:** Evaluates `target` globs minus optional `exclude` globs via standard `globset` matching (zero non-standard extglobs).
 * **Monotonic Tightening Law:** When `lifecycle.enforce_monotonic_tightening: true`, `lasagna.yaml#lifecycle.phase_overrides` and `manifest.yaml` overrides may only add restrictions, raise `min_phase`/`approval`, or lower effective post-multiplier budgets (`manifest.token_budget.per_file <= base_cap * profile.token_multiplier`); relaxing invariants emits `CONFIG_RELAXATION_DENIED` (Exit `1`).
 * **Mandatory Pragma Reason, Horizon & Expiry:** Inline suppressions (`// lasagna-ignore: <rule_id> (reason: <text>, until: P<n>)`) missing a non-empty `reason:`, targeting `non_suppressible_rules`, exceeding `max_pragma_horizon_phases` (`current + 1`), or with `current_phase >= until` (exclusive bound) are rejected as `INVALID_PRAGMA` and do not suppress diagnostics. `check` evaluates expiry against `current_phase`; `promote` evaluates `target_phase >= until`.
 
@@ -867,7 +877,7 @@ Config precedence resolves deterministically from lowest to highest specificity:
 * **Schema Table Isolation:** Compares `ParsedModule.sql_tables` in `adapters/`: table reads must be declared in `manifest.owns_tables` or `manifest.reads_tables`; table mutations (`INSERT`, `UPDATE`, `DELETE`) on foreign tables or undeclared tables emit `CROSS_DOMAIN_TABLE_ACCESS`.
 * **Production vs. Test Reachability & Gate Honesty:** When `RequireReachabilityBfs` is active, BFS seeds its queue from: (1) the entrypoints/roots of all resolved units where `unit.kind` matches `reachability.production_unit_kinds` (e.g. `crates/api-gateway`, `packages/contracts-billing`); (2) physical file matches from `reachability.extra_production_roots` (`legacy/**`); (3) explicit `manifest.reachability.entrypoint` on dynamic/hybrid units — separately from `test_roots` (`*/tests/**`). Implementation files reachable only from `tests/` emit `RESIDUAL_ZOMBIE_FILE`. Test-skip attributes (`#[ignore]`, `test.skip`, `t.Skip`, `@pytest.mark.skip`) and `adapters/fakes/*` imports are forbidden in `*.integration.*` and `contracts/*/tests/**`.
 * **Contract Mode Verification:** Evaluates `contract_mode: owned` (`contracts/<id>` coverage) vs `contract_mode: consumer` (signature parity against `implements: contracts/<abi>`).
+* **App Mount Policy Gate (`MountPolicy`):** Evaluates diffs touching `apps/**` against `ci_plan.app_mount_policy`: `Forbidden` blocks all `apps/**` mounts (`Exit 6`); `DevFlagged` requires explicit feature-flag gating around domain mounts; `Staging` and `Production` enforce upstream `quarantine.min_upstream_phase` parity on wired units.
 
 ### 5.4 Lifecycle Schema Evaluator & Transitive `contract diff` (`domains/pipeline/core` & `plugins/rule-dag-purity/core`)
 * **Schema-Driven Phase Evaluation:** Resolves `manifest.phase`, looks up merged `LifecycleSchema` (including inherited lower-phase rules when `inherit_lower_phase_rules: true`), and evaluates strictly against that active `PhaseSpec`—zero next-phase lookahead in `check`. Target-phase gates run strictly in `promote`.
@@ -889,7 +899,7 @@ Config precedence resolves deterministically from lowest to highest specificity:
   1. **Target Domain / Wave Scope:** Reads target layer files (or `--layer <L>` scope). Global mode (`--contracts-all`) collects all `contracts/*` signatures and unit `manifest.yaml` definitions.
   2. **Contract Ingestion:** Ingests types and signatures from `contracts/<dep>/*` (and declared `reachability.external_roots` aliases) per `manifest.yaml` `depends_on`. Ignores non-code files (`manifest.yaml`, `README*`). Foreign domain implementation files are never read.
   3. **Tier Fallbacks & Pagination:** Strips unreferenced exported symbols (Tier B), then strips private implementations (Tier C). When output exceeds `12,000` tokens, emits deterministic pagination cursor.
-* **Syntax-Preserving Stripping & Context Self-Validation:** Tier C replaces function bodies with AST-valid no-op sentinels per language. Before returning context to the agent, the packer compiles the stripped slice in-memory. If stripping unreferenced symbols induces syntax or type errors in the target slice, it automatically rolls back to Tier B to guarantee semantic integrity.
+* **Syntax-Preserving Stripping & Context Self-Validation:** Tier C replaces function bodies with AST-valid no-op sentinels per language. Before returning context to the agent, the packer re-parses and checks the stripped slice's AST symbol closure in-memory (`< 5 ms`). If stripping unreferenced symbols induces CST syntax errors or dangling symbol references in the target slice, it automatically rolls back to Tier B to guarantee semantic integrity.
 
 
 ## 6. Verification Pipeline, Parallelism & Incremental Caching
@@ -900,7 +910,7 @@ Implements `[WP §8.3]`. Execution short-circuits immediately after the first sta
 When `--scope` is omitted, validation runs globally across all workspace units, verifying each file strictly against its unit's declared current phase and formatting output as a paginated Phase HUD.
 On a passing run (`Exit 0`), local `lasagna check` atomically refreshes `REPO_MAP.md` and syncs harnesses (unless `--no-sync`) if the snapshot hash changed; `lasagna check --strict` asserts `REPO_MAP.md` byte-parity and fails (`Exit 1`) on drift without writing to disk.
-Pre-pipeline **Layer 0 (`<2ms`)** verifies `.lasagna/**` and `containment.hard_control_locks` (`lasagna.yaml`, `lasagna.lock`, `REPO_MAP.md`, `AGENTS.md`, `**/AGENT.md`, `**/manifest.yaml`) against the branch head anchor (aborting with Exit 6 `HARD_LOCK_TAMPER` on tamper) before reading `.lasagna/plugins.idx` or `.lasagna/cache/*`, and enforces strict allocation bounds on `bincode` deserialization.
+Pre-pipeline **Layer 0 (`<2ms`)** verifies `.lasagna/**` and `containment.hard_control_locks` (`lasagna.yaml`, `lasagna.lock`, `REPO_MAP.md`, `AGENTS.md`, `**/AGENT.md`, `**/manifest.yaml`) against the branch head anchor—exempting `REPO_MAP.md` when its BLAKE3 digest matches `.lasagna/cache/repo_map.blake3` and `AGENTS.md` when diffs fall strictly inside `<!-- lasagna:begin -->...<!-- lasagna:end -->`—(aborting with Exit 6 `HARD_LOCK_TAMPER` on tamper) before reading `.lasagna/plugins.idx` or `.lasagna/cache/*`, and enforces strict allocation bounds on `bincode` deserialization.
 
 **Report sink write** occurs after the highest-priority exit code is finalized (`§9.3`) and before process termination. Serialization follows `--format`; destination follows `--output`; both are orthogonal. Writes are atomic (`tmp → fsync → rename`) unless `reporting.atomic_write: false`. Pagination is bypassed for file sinks and `sarif` per `§4.0.2`. The `CheckStateFooter` is emitted on **every** exit path (`§6.1` invariant) — to stderr when a file sink is active.
 
@@ -916,7 +926,7 @@ When `--scope` is omitted, validation runs globally across all workspace units (
          │
          ▼
   [L2] Lexical Bans, Silent Slop, Stub Caps & Token Budgets (warn@80%) ─▶ Error? Exit 4 + Footer
          │
          ▼ (rayon parallel + .lasagna/cache/)
-  [L3] AST + DAG + forbidden_targets + semantic_drift + Namespace Locks ──▶ Error? Exit 2 or 3 + Footer
+  [L3] AST + DAG + forbidden_targets + semantic_drift + Namespace Locks ──▶ Error? Exit 1, 2, 3, or 4 + Footer
          │
          ▼ (affected-only pruned)
   [L4] Native Compilers (lang-*) + Pure Value Verification ──▶ Error? Exit 5 + Footer
@@ -942,7 +952,7 @@ When `--scope` is omitted, validation runs globally across all workspace units (
   $$K = \texttt{blake3}(\text{file\_bytes} \parallel \text{resolved\_domain\_config\_hash} \parallel \text{locked\_preset\_sha256} \parallel \text{lang\_profile\_hash} \parallel \text{resolver\_configs\_hash} \parallel \text{external\_contracts\_hash} \parallel \text{plugin\_abi\_hash})$$
   Zero stale reads: changing a rule in `lasagna.yaml` or updating a `lang-*` plugin invalidates only affected domain cache keys.
 * **Incremental Cache Key Invalidation:** The cache key formula incorporates `blake3(.lasagna/baseline.json)`. Modifying, ratcheting, or clearing baselined debt immediately invalidates cached verification states for affected units.
-* **Compiled Lifecycle Schema (`.lasagna/cache/lifecycle/<blake3(preset_or_plugin_hash || phase_overrides)>.bin`):** Caches merged `LifecycleSchema` (`preset` + `phase_overrides`) so L1–L3 and L6 read boundary locks, `approval` parity, and AST rules in `<1ms` without spawning plugins.
+* **Compiled Lifecycle Schema (`.lasagna/cache/lifecycle/<blake3(preset_sha256 || phase_overrides)>.bin`):** Caches merged `LifecycleSchema` (`preset` + `phase_overrides`) so L1–L3 and L6 read boundary locks, `approval` parity, and AST rules in `<1ms` without spawning plugins.
 * **Worktree Head Anchor:** Evaluates dirty paths strictly against the worktree start commit SHA.
 * **Legacy Baseline Ratchet (`.lasagna/baseline.json`):** Keyed by `(rule_id, file, normalized_ast_hash)`; frozen at `P3+`. `lasagna check` passes baselined errors as debt, failing immediately on net-new violations.
 * **Plugin Command Index (`.lasagna/plugins.idx`):** Pre-parsed registry of external `cmd-*` `CommandSpec` definitions (`§4.2`), keeping core startup under `3ms`.
@@ -970,12 +980,12 @@ Every active plugin traverses six deterministic states per invocation:
 
 ### 7.1 Microkernel Rule
-The kernel (`domains/pipeline`, `domains/plugin-registry`, `domains/sandbox`, `domains/containment`) contains **zero hardcoded language syntax, lifecycle phase names, or domain rules**. Built-in stacks (`plugins/lang-*`, `plugins/lifecycle-sdd`, `plugins/rule-*`, `plugins/ctx-bpe`, `plugins/sync-harnesses`, `plugins/cmd-scaffolder`) compile statically into `apps/cli` using the **exact same `contracts/plugin-abi` traits** exposed to external stdio plugins.
+The kernel (`domains/pipeline`, `domains/plugin-registry`, `domains/sandbox`, `domains/containment`) contains **zero hardcoded language syntax, lifecycle phase names, or domain rules**. Built-in stacks (`plugins/lang-*`, `plugins/lifecycle-sdd`, `plugins/rule-*`, `plugins/ctx-bpe`, `plugins/sync-harnesses`, `plugins/cmd-scaffolder`, `plugins/codegen-idl`) compile statically into `apps/cli` using the **exact same `contracts/plugin-abi` traits** exposed to external stdio plugins.
 
-### 7.2 The Six Extension Hooks (`contracts/plugin-abi`)
+### 7.2 The Seven Extension Hooks (`contracts/plugin-abi`)
 
 ```rust
-pub struct PhaseId(pub String);
+// Uses PhaseId, UnitState, LifecycleSchema, AstRuleKind, TelemetrySink from `contracts/kernel-ir`
 
 pub struct LanguageGrammar {
     pub language_id: String,
@@ -992,7 +1002,7 @@ pub enum GrammarSource {
 pub trait LanguagePlugin {
     fn grammar(&self) -> LanguageGrammar;
     fn resolve_imports(&self, root: &Path, modules: &[ParsedModule]) -> Vec<ImportEdge>;
-    fn compiler_cmd(&self, domain: &DomainState) -> Option<CompilerSpec>;
+    fn compiler_cmd(&self, unit: &UnitState) -> Option<CompilerSpec>;
     fn behavioral_test_cmd(&self, contract: &ContractState) -> Option<CompilerSpec>;
 }
 pub trait RulePlugin {
@@ -1004,13 +1014,13 @@ pub trait LifecyclePlugin {
     /// Custom semantic checks beyond declarative AstRuleKind rules (runs in L3/L5)
     fn evaluate_domain(&self, input: &LifecycleEvalInput) -> Vec<Diagnostic>;
     fn plan_promote(
-        &self, dom: &DomainState, target: &PhaseId, opts: &PromoteOpts, graph: &DomainGraph, snap: &WorkspaceSnapshot,
+        &self, unit: &UnitState, target: &PhaseId, opts: &PromoteOpts, graph: &DomainGraph, snap: &WorkspaceSnapshot,
     ) -> Result<TransitionPlan, Vec<Diagnostic>>;
     fn plan_demote(
-        &self, dom: &DomainState, target: &PhaseId, opts: &DemoteOpts, graph: &DomainGraph, snap: &WorkspaceSnapshot,
+        &self, unit: &UnitState, target: &PhaseId, opts: &DemoteOpts, graph: &DomainGraph, snap: &WorkspaceSnapshot,
     ) -> Result<DemotionPlan, Vec<Diagnostic>>;
     fn on_transitioned(&self, event: TransitionEvent) -> Result<(), PluginErr>;
 }
-pub struct PromoteOpts { pub walk: bool, pub approve: bool, pub wave: Option<PhaseId> }
+pub struct PromoteOpts { pub wave: Option<PhaseId> }
 pub struct DemoteOpts { pub mode: DemoteMode, pub reason: String, pub forced: bool }
 pub trait ContextPlugin {
     fn serialize(&self, slice: &ContextSlice) -> Result<String, PluginErr>;
@@ -1042,35 +1052,6 @@ pub struct CompilerSpec {
     pub env: BTreeMap<String, String>,
     pub cwd: PathBuf,
 }
-```
-
-**Declarative `LifecycleSchema` IR (`contracts/plugin-abi`):**
-```rust
-pub enum ApprovalEscalationTrigger { ContractsChanged, SchemaChanged, PublicApiChanged }
-pub struct QuarantineSpec {
-    pub min_upstream_phase: Option<PhaseId>,
-    pub allow_fake_fallback: bool,
-}
-pub enum MountPolicy { Forbidden, DevFlagged, Staging, Production }
-pub struct CiPhasePlan {
-    pub l1_l6_scope: Vec<u8>,
-    pub test_globs: Vec<String>,
-    pub app_mount_policy: MountPolicy,
-    pub strict: bool,
-}
-pub enum AstRuleKind {
-    NoFunctionBodies, NoBranchingOrDefaults, NoUntypedEscapeHatches, NoInfraAnnotations,
-    StubOnlyWithSentinel, MaxStubsPerFile(u16), ZeroStubs, NoSilentSlop, PureOnly, RequirePureValueSignatures,
-    NoProxyHopSlop, NoTypeCoercionEvasion,
-    NoGlobalMutableState, NoCapturingClosures, NoUnsafeOrTransmute, NoDynamicEval, NoTestSkips, NoFakesInIntegration,
-    NoPreShipCompatShims, NoPrematureCaching, RequireMinPortImplementations(u8), RequireBoundedIo,
-    NoStaleFeatureFlags, NoDebugNoise, NoSilentResilience, RequireDeterministicTests,
-    NoInsecureDevShortcuts, NoErrorErasure, NoUnboundedQueries, NoLossyPrimitives,
-    RequireIdempotentMutations, NoIoInLoops, NoHighCardinalityLabels, RequirePinnedDependencies,
-    ZeroPhantomOwnership, NoSharedMutableTestState, FreezeBaseline,
-    EnforceExpandAndContractDdl,
-    NoExportAliasing,
-    NoTransparentTypeAliases,
-    NoWireAliases,
-    StrictSingleFileDir,
-    NoSqlAliasMasking,
-    MaxCognitiveComplexity(u16), NoExternalIo, ZeroCrossDomainImports,
-    EnforceNamespaceOwnership, RequireBehavioralContractPass, RequireReachabilityBfs,
-    RuleOfThreeClones, ZeroDeadExports, ZeroUnusedDeps, ZeroPragmas,
-}
 ```
 
 ### 7.3 Two-Axis Plugin Lifecycle
@@ -1127,7 +1108,7 @@ Enforces scope bounds across all workspace mutations regardless of mutation sour
 4. Validates every dirty file against the active `PhaseSpec.write_rules` for that file's owning unit.
    - **Kernel Stamp Exemption:** `REPO_MAP.md` is exempt from `--scope` rejection if its working-tree BLAKE3 digest matches `.lasagna/cache/repo_map.blake3` produced during the active execution.
-5. Fails immediately if any file in `containment.hard_control_locks` (`lasagna.yaml`, `lasagna.lock`, `**/manifest.yaml`, build manifests, non-fenced `AGENTS.md`/`AGENT.md`) is modified outside kernel transactions (`promote`, `demote`, `contract pin`, `plugin`, `check`). Checked at Layer 0.
+5. Fails immediately if any file in `containment.hard_control_locks` (`lasagna.yaml`, `lasagna.lock`, `**/manifest.yaml`, non-fenced `AGENTS.md`, `**/AGENT.md`) is modified outside kernel transactions (`promote`, `demote`, `contract pin`, `plugin`, `check`). Checked at Layer 0.
 6. Scrubs `env_scrub` variables and resolves `exec` paths strictly to absolute binaries.
 7. Any mutation violating scope or boundary locks triggers Layer 6 exit code `6`; `lasagna sweep` reverts violating paths.
 
@@ -1172,7 +1153,7 @@ The `init` backend operates as an atomic two-phase commit (2PC) pipeline inside
    - Traverses workspace roots using parallel `ignore::WalkBuilder`.
    - Inspects existing manifests (`Cargo.toml#workspace.members`, `pnpm-workspace.yaml`, `package.json#workspaces`, `go.work`).
-   - Classifies existing directories into `root_allowlist` (`docs/**`, `.github/**`, `scripts/**`, `examples/**`), `legacy_paths` (`src/`, `legacy/`), and `unit_roots` (`crates/*`, `packages/*`, `domains/*`).
+   - Classifies existing directories into `root_allowlist` (`docs/**`, `.github/**`, `scripts/**`, `examples/**`), `legacy_paths` (`src/**`, `legacy/**`), and `unit_roots` (`crates/*`, `packages/*`, `domains/*`).
    - Sniffs existing AI harnesses (`AGENTS.md`).
 
 2. **Preset Fetch & Lock Pinning:**
```

Done—all 3 parts form one coherent, self-hosting Day-1 specification.

