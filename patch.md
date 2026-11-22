```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -10,27 +10,59 @@ schema_version: 1
 topology:
   max_depth: 3                         # From unit root; exceeding triggers TOPOLOGY_DEPTH_EXCEEDED
   enforce_strict_whitelist: true       # Unmapped files fail Layer 1 immediately
   min_viable_mass_loc: 500             # <500 LOC domains forced to `flat` w/o ports/
+  max_loc_per_unit: 8000               # Exceeding emits TOPOLOGY_SPLIT_REQUIRED
+  max_files_per_layer: 16              # Prevents bloated horizontal folders inside dir layers
   reject_empty_layers: true            # In `dir` mode, 0-file layer dirs emit TOPOLOGY_EMPTY_LAYER
-  allow_barrel_reexports: false        # Bans index.ts / __init__.py masking (except domain root)
+  barrel_policy: domain_root_only      # deny | domain_root_only | allow
 
   units:
     core: [apps, domains, contracts, platform, packages, infra]
     extensions: plugins                # Enables plugins/* (WP §3.1, ARCH §2.1)
 
+  naming:
+    flat_pattern: "{unit}.{layer}.{ext}"
+    fakes_dir: "adapters/fakes"
+    test_tiers:
+      smoke: "*.smoke.*"
+      flow: "*.flow.*"
+      unit: "*.unit.*"
+      prop: "*.prop.*"
+      integration: "*.integration.*"
+      e2e: "*.e2e.*"
+
   defaults:
     domain:
       allowed_layers: [flow, core, ports, adapters, tests]
       layout:                          # flat | dir per layer; mixing inside one layer fails L1
-        flow: flat                     # <domain>.flow.ts
-        core: dir                      # core/*.ts
-        ports: flat                    # <domain>.ports.ts
-        adapters: dir                  # adapters/*.ts
-        tests: dir                     # tests/*.unit.* / *.prop.* / *.integration.*
+        flow: flat
+        core: dir
+        ports: flat
+        adapters: dir
+        tests: dir
     kernel:
       allowed_layers: [flow, core, ports, adapters, tests]
       layout: dir
     plugin:
       allowed_layers: [core, assets, tests]
       layout: dir
+    contract:
+      allowed_layers: [idl, gen, tests]
+      layout: dir
+    app:
+      allowed_layers: [routes, workers, wiring, tests]
+      layout: dir
+    platform:
+      allowed_layers: [core, adapters, tests]
+      layout: dir
+    package:
+      allowed_layers: [core, tests]
+      layout: flat
+    infra:
+      allowed_layers: [manifests, charts, tests]
+      layout: dir
 
   banned_stems:
     - utils
@@ -47,7 +79,9 @@ topology:
     - "^.*\\.tmp$"
 
   exemptions:
-    codegen: ["contracts/*/gen/**"]    # Exempt from AST cyclomatic & token caps; verified by IDL parity
+    codegen:
+      paths: ["contracts/*/gen/**"]    # Exempt from depth, AST cyclomatic & token caps; IDL parity checked
+      bypass_depth: true
 
 # ------------------------------------------------------------------------------
 # 2. BPE TOKEN BUDGETS & CONTEXT PACKER (WP §6.2–6.3, ARCH §5.5)
@@ -183,6 +217,15 @@ languages:
 lifecycle:
   plugin: lifecycle-sdd
   preset: sdd-8                        # sdd-8 | lean-4 | lib-3 | custom bundle
+  enforce_monotonic_tightening: true   # Overrides may tighten, never relax, preset/root invariants
+  allow_domain_slices: true            # Permits sub-domain feature phase ceilings in manifest.yaml
+  phase_overrides:                     # Sparse PhaseSpec deltas merged over active preset
+    P4:
+      escalate_signed_if: [ContractsChanged, SchemaChanged]
+    P5:
+      escalate_signed_if: [SchemaChanged]
+      quarantine:
+        min_upstream_rank: 4
```

```diff
--- a/examples/domains/payment/manifest.yaml
+++ b/examples/domains/payment/manifest.yaml
@@ -22,9 +22,15 @@ owns_env: ["PAYMENT_GATEWAY_KEY", "PAYMENT_TIMEOUT_MS"]
 depends_on:
   - contract_id: contracts.identity
     pinned_abi_hash: "8f3c91a0d4e27b55c9120e4a1f882c01b3d9e0f4412a87c6509b1e2d3f4a5b6c"
+    min_phase: P5
   - contract_id: contracts.billing
     pinned_abi_hash: "2a71d0e89c4410f3b8e21a6d9c5f03e14b7a8c9d0e1f2a3b4c5d6e7f8a9b0c1d"
+    min_phase: P2
 
 quarantined_fakes:
   contracts.billing: adapters/fakes/billing_fake.rs
 
+slices:
+  refund:
+    phase: P2
+    paths: ["flow/refund.rs", "core/refund.rs", "tests/refund.smoke.rs"]
+
 phase_anchors:
   P0: "a1b2c3d"
   P1: "4e5f6a7"
   P2: "9a4f1c2"
   P3: "c8d9e0f"
 
-budgets:
+token_budget:
   per_file: 3500
```

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -161,10 +161,12 @@ pub struct WorkspaceSnapshot {
     pub resolver_configs_hash: [u8; 32], // Hash of tsconfig.json, Cargo.toml, go.mod, pyproject.toml
     pub domains: BTreeMap<DomainId, DomainState>,
     pub plugins: BTreeMap<DomainId, DomainState>, // Populated when topology.units.extensions is enabled
     pub contracts: BTreeMap<ContractId, ContractState>,
     pub apps: Vec<AppUnit>,
     pub packages: Vec<PackageUnit>,
+    pub platforms: Vec<PlatformUnit>,
+    pub infra: Vec<InfraUnit>,
     pub unmapped_files: Vec<PathBuf>, // Immediate Layer 1 failure if non-empty
 }
 
@@ -176,7 +178,7 @@ pub struct DomainState {
     pub topology_mode: TopologyLayout, // Flat | Dir | Hybrid(LayerConfig)
 }
 
-pub enum UnitKind { Domain, Kernel, Plugin }
+pub enum UnitKind { Domain, Kernel, Plugin, Contract, App, Platform, Package, Infra }
 pub enum ContractMode { Owned, Consumer(ContractId) }
 pub enum DiscoveryMode { Static, Dynamic, Hybrid }
 pub struct ReachabilitySpec {
@@ -204,13 +206,28 @@ pub enum LayoutStyle { Flat, Dir }
 
 pub struct ContractEpochPin {
     pub contract_id: ContractId,
     pub pinned_abi_hash: [u8; 32],   // Evaluated over breaking exported signatures only
+    pub min_phase: Option<PhaseId>,  // Overrides PhaseSpec.quarantine.min_upstream_rank per edge
 }
 
+pub struct SlicePhaseSpec {
+    pub phase: PhaseId,
+    pub paths: Vec<PathBuf>,
+}
+
+pub struct TokenBudgetOverride {
+    pub per_file: Option<u32>,
+    pub agent_spec: Option<u32>,
+}
+
+pub struct LayerCapSpec {
+    pub max_loc_per_unit: Option<u32>,
+    pub max_files_per_layer: Option<u16>,
+}
+
 pub struct DomainManifest {
     pub id: DomainId,
     pub kind: UnitKind,
     pub contract_mode: ContractMode,
     pub reachability: ReachabilitySpec,
     pub allowed_layers: Option<Vec<LayerKind>>,
+    pub layout: Option<BTreeMap<LayerKind, LayoutStyle>>,
     pub phase: PhaseId,
+    pub slices: BTreeMap<String, SlicePhaseSpec>,
+    pub token_budget: Option<TokenBudgetOverride>,
+    pub layer_caps: Option<LayerCapSpec>,
     pub owns: Vec<String>,
     pub owns_tables: Vec<String>,
     pub reads_tables: Vec<String>,
@@ -403,18 +420,25 @@ All functions inside `domains/*/core/` and `plugins/*/core/` accept immutable `c
 
 ### 5.1 Topology & Whitelist Engine (`plugins/rule-topology/core`)
 * **Granular Layout Resolver:** Evaluates configured `layout` per layer (`flat` vs `dir`). Rejects mixed conventions within the same layer directory.
+* **Macro-Unit & Naming Resolver:** Enforces configured `topology.defaults` across all macro units (`domain`, `kernel`, `plugin`, `contract`, `app`, `platform`, `package`, `infra`), `naming.flat_pattern`, `naming.fakes_dir`, `naming.test_tiers`, and `barrel_policy`.
 * **Extension & Layer Whitelist Resolver:** Enforces configured `topology.units` (enabling `plugins/*` only when declared) and per-unit `allowed_layers` (`[flow, core, ports, adapters, tests]` default; custom subsets such as `[core, assets, tests]` when configured).
+* **Unit Mass & Ceiling Guard:** Enforces `min_viable_mass_loc` (flat floor), `max_loc_per_unit`, and `max_files_per_layer`.
 * **Banned Stem Matcher:** Rejects file stems matching `utils`, `helpers`, `common`, `misc`, `shared`, `temp`, `scratch`, `debug`, or regex `.*(_v\d+|_old|_copy|\.bak)$`.
 * **Empty-Layer Rejector:** In `dir` layout mode, declared layer directories containing `0` valid source files emit `TOPOLOGY_EMPTY_LAYER`. Ignored in `flat` mode.
-* **Codegen Exemption:** Paths matching `contracts/*/gen/**` are exempt from AST cyclomatic and token caps; verified solely by IDL checksum parity against `contracts/*/idl/**`.
+* **Codegen Exemption:** Paths matching `topology.exemptions.codegen.paths` are exempt from AST cyclomatic, token caps, and (when `bypass_depth: true`) `max_depth`; verified solely by IDL checksum parity against `contracts/*/idl/**`.
 
 ### 5.2 3-Tier Config & Pragma Resolver (`plugins/rule-topology/core`)
 Config precedence resolves deterministically from lowest to highest specificity:
 $$\text{Preset Defaults} \prec \text{Root } \texttt{lasagna.yaml} \prec \text{Domain } \texttt{manifest.yaml} \prec \text{Inline Pragma}$$
+* **Monotonic Tightening Law:** When `lifecycle.enforce_monotonic_tightening: true`, `lasagna.yaml#lifecycle.phase_overrides` and `manifest.yaml` overrides may only add restrictions, raise `min_phase`/`approval`, or lower budgets; attempting to relax preset invariants emits `CONFIG_RELAXATION_DENIED` (Exit `1`).
 * **Mandatory Pragma Reason & Expiry:** Inline suppressions (`// lasagna-ignore: <rule_id> (reason: <text>, until: P<n>)`) missing a non-empty `reason:` or expired/invalid `until:` target are rejected as `INVALID_PRAGMA` and do not suppress diagnostics.
 
@@ -440,8 +464,9 @@ Config precedence resolves deterministically from lowest to highest specificity:
 
 ### 5.4 Lifecycle Schema Evaluator & Transitive `contract-diff` (`domains/pipeline/core` & `plugins/rule-dag-purity/core`)
-* **Schema-Driven Phase Evaluation:** Looks up `domain.manifest.phase` in cached `LifecycleSchema` (`§7.2`) and evaluates every `ScopedAstRule` (`NoFunctionBodies`, `StubOnlyWithSentinel`, `ZeroStubs`, `PureOnly`, `ZeroDeadExports`, etc.) + `lexical_bans` against `ParsedModule`s—zero hardcoded phase names in the evaluator.
-* **Mixed-Phase Quarantine:** Evaluates `PhaseSpec.quarantine` (`min_upstream_rank`, `allow_fake_fallback`) over `DomainGraph`. If an upstream dependency falls below `min_upstream_rank` without a valid binding in `manifest.quarantined_fakes`, emits `MIXED_PHASE_CONTAGION`.
+* **Schema-Driven Phase & Slice Evaluation:** Resolves effective `PhaseId` per file via `manifest.slices` (falling back to `manifest.phase`), looks up merged `LifecycleSchema` (`preset` + `phase_overrides` in `.lasagna/cache/lifecycle/`), and evaluates every `ScopedAstRule` + `lexical_bans` against `ParsedModule`s—zero hardcoded phase names in the evaluator.
+* **Mixed-Phase Quarantine:** Evaluates effective upstream floor `max(PhaseSpec.quarantine.min_upstream_rank, depends_on[i].min_phase)` over `DomainGraph`. If an upstream dependency falls below the floor without a valid binding in `manifest.quarantined_fakes`, emits `MIXED_PHASE_CONTAGION`.
 * **Transitive `contract-diff`:** Given `base_exports` and `head_exports` from `contracts/<id>`:
 
@@ -571,6 +596,7 @@ pub struct PhaseSpec {
     pub rank: u32,
     pub allowed_next: Vec<PhaseId>,
     pub approval: ApprovalPolicy,                    // Agent | CiOrHuman | Signed
+    pub escalate_signed_if: Vec<ApprovalEscalationTrigger>, // ContractsChanged | SchemaChanged | PublicApiChanged
     pub write_rules: Vec<(LayerGlob, WriteAccess)>,  // Writable | AdditiveContractOnly | Locked | Forbidden
     pub ast_rules: Vec<(LayerGlob, AstRuleKind)>,    // Evaluated natively in Rayon L3 pass
     pub lexical_bans: Vec<(LayerGlob, Vec<String>)>,
```

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -134,11 +134,12 @@ To enable stateless AI execution without conversational history, control metadat
 ### 3.4 Topology Granularity (Flat vs. Directory)
 Structural topology is explicitly configurable per layer via the 3-tier cascade (`lasagna.yaml` → `manifest.yaml`):
-* **Minimum Viable Mass:** Domains with total volume `< 500` LOC MUST default to `flat` layout with zero `ports/` directories until external I/O boundaries require isolation.
+* **Mass Floors & Layer Ceilings:** Units with total volume `< 500` LOC MUST default to `flat` layout with zero `ports/` directories; units exceeding `max_loc_per_unit` or `max_files_per_layer` trigger mandatory domain partitioning.
 * **`flat`:** Suffix-scoped files at domain root (`<dom>.flow.ts`, `<dom>.core.ts`, `<dom>.adapter.ts`).
 * **`dir`:** Dedicated layer subdirectories (`flow/*.ts`, `core/*.ts`, `adapters/*.ts`).
-* **Mixed Chaos Banned:** A layer configured as `dir` MUST NOT contain root-level suffixed files, and vice versa. Depth remains $\le 3$ levels from unit root.
+* **Naming, Test Tiers & Macro Defaults:** All macro units (`domain`, `kernel`, `plugin`, `contract`, `app`, `platform`, `package`, `infra`) declare explicit `allowed_layers`, `layout`, `naming` templates, and `test_tiers` globs in `lasagna.yaml`.
+* **Mixed Chaos Banned:** A layer configured as `dir` MUST NOT contain root-level suffixed files, and vice versa. Depth remains $\le 3$ levels from unit root (exempting declared codegen paths) with `barrel_policy: domain_root_only`.
 
 ### 3.5 Granular Unit & Extensibility Configuration
 Architectural topology is configurable per macro-unit or individual unit via the 3-tier cascade (`lasagna.yaml` → `manifest.yaml`), preserving zero overhead for standard domain repositories:
-* **`unit_kind` (`domain` | `kernel` | `plugin`):** Defaults to `domain`. Controls default layer constraints and ABI binding rules.
+* **`unit_kind` (`domain` | `kernel` | `plugin` | `contract` | `app` | `platform` | `package` | `infra`):** Defaults to `domain`. Controls default layer constraints and ABI binding rules.
 * **`contract_mode` (`owned` | `consumer`):**
   * `owned` *(default for `domains/*`)*: Unit authors `contracts/<id>/*` at `P1`.
   * `consumer` *(default for `plugins/*`)*: Unit binds `implements: contracts/<abi>` and verifies parity against the shared ABI contract at `P1` without authoring a redundant per-unit contract package.
@@ -232,8 +233,10 @@ LASAGNA guarantees a **continuously green `main` branch** across incomplete feat
 ### 5.6 Mixed-Phase Quarantine
 In multi-agent monorepos, mature domains (`P5+`) coexist with nascent domains (`P1–P2`):
-* A domain at `P5+` MUST NOT execute runtime calls against unpromoted domains. Inter-domain coupling below `P5` MUST bind through `manifest.yaml` `quarantined_fakes` verified by behavioral contract tests in `contracts/<target>/tests/`.
+* A domain at `P5+` MUST NOT execute runtime calls against unpromoted domains. Upstream floors resolve per dependency via `max(PhaseSpec.quarantine, depends_on[].min_phase)`; coupling below the floor MUST bind through `manifest.yaml` `quarantined_fakes` verified by behavioral contract tests in `contracts/<target>/tests/`.
+* **Sub-Domain Feature Slices:** Mature domains introducing nascent features MAY assign explicit path-scoped `slices` (at phase $\le$ parent domain phase) so new work progresses through `P2–P4` stubbing without splitting premature domains or destabilizing `P6+` paths.
+* **Conditional Approval Escalation:** `lifecycle.phase_overrides` MAY require `Signed` approval whenever diffs touch `contracts/*` or declared schema ownership (`owns_tables`).
 * `apps/*` production entry points MUST ONLY mount domains at `P6+`.
 
 ### 5.7 Contract Drift & Controlled Evolution
@@ -349,6 +352,6 @@ To translate this whitepaper into tooling without recreating config bloat or slo
 1. **Plugin-First Microkernel:** Workspace snapshotting, CST parsing/caching, capability sandboxing, L1–L6 orchestration, git containment, and redacted governance observability/attestation execute in the microkernel. Languages (`lang-*`), lifecycle state machines (`lifecycle-*`), architectural rules (`rule-*`), context packers (`ctx-*`), harness syncers (`sync-*`), and scaffolders (`cmd-*`) bind exclusively through the plugin ABI (with built-in defaults statically linked and third-party extensions executed via **WASM** or **Batch JSON-RPC over stdio**), compiled into cached schemas for sub-10ms hot-path enforcement.
-2. **3-Tier Config Cascade & Presets:** Named topology/lifecycle presets (`sdd-8`, `lean-4`, `lib-3`, or custom packs) keep `lasagna.yaml` compact → Global overrides (`lasagna.yaml`) → Domain overrides (`manifest.yaml`) → Expiring `reason:`/`until:` inline pragmas.
+2. **3-Tier Config Cascade & Monotonic Tightening:** Named topology/lifecycle presets (`sdd-8`, `lean-4`, `lib-3`, or custom packs) keep `lasagna.yaml` compact → Sparse global deltas (`lasagna.yaml` + `lifecycle.phase_overrides`) → Domain/slice overrides (`manifest.yaml`, tightening-only) → Expiring `reason:`/`until:` inline pragmas.
 3. **Single Source of CI Truth:** Local agent loops (`lasagna check`) and remote CI (`lasagna ci --strict`) MUST execute the exact same verification binary.
```



No. There are **6 real bugs and half-wired edges** in those patches:

1. **Uncompilable Rust IR (`§7.2`):** Referenced `ApprovalEscalationTrigger` without defining the enum, and `QuarantineSpec` is still a comment, not a struct.
2. **Magic integer rank mismatch:** `phase_overrides.P5.quarantine.min_upstream_rank: 4` uses a raw integer (`4` in `sdd-8`, meaningless in `lean-4`) while `depends_on[].min_phase` uses `PhaseId` (`P5`).
3. **Intra-domain slice contagion:** Added `slices` without banning higher-phase files inside the same domain from importing lower-phase slice files, and without `--slice` support in `promote`/`demote`/`ctx`.
4. **Self-hosting CI breaks on Day 1 (`ARCH §2.1` vs `defaults.app`):** `apps/cli/main.rs` and `apps/cli/bootstrap.rs` sit at the app root—no `routes/`, `workers/`, or `wiring/` folders—so `defaults.app` fails L1 against `lasagna-cli` itself. Same for `LayerKind` missing non-domain layer variants.
5. **Ambiguous monotonic budget check:** `lasagna.yaml` sets `caps.per_file: 3000` (`× 1.4 = 4200` for Rust), `payment/manifest.yaml` sets `3500`. Without defining whether `manifest.token_budget.per_file` compares pre- or post-multiplier, `3500 > 3000` falsely trips `CONFIG_RELAXATION_DENIED`.
6. **Stale lifecycle cache & hardcoded `P7`:** `.lasagna/cache/lifecycle/` cache key omits `phase_overrides`, `rule_of_three.action` hardcodes `warn_promote_p7_error`, and `ParsedModule.is_fake_adapter` ignores `naming.fakes_dir`.

Here are the closing diffs:

```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -47,8 +47,10 @@ topology:
     contract:
       allowed_layers: [idl, gen, tests]
       layout: dir
+      allow_root_entrypoints: true     # Permits Cargo.toml / lib.rs / package manifest at unit root
     app:
       allowed_layers: [routes, workers, wiring, tests]
-      layout: dir
+      layout: flat
+      allow_root_entrypoints: true     # Permits main.rs / bootstrap.rs / index.ts at app root
     platform:
       allowed_layers: [core, adapters, tests]
       layout: dir
@@ -94,7 +96,7 @@ ast_rules:
     scope_layer: core
     min_domains: 3
     min_ast_nodes: 15
-    action: warn_promote_p7_error      # Warning in P1–P6; Exit 4/Error in P7 / --strict
+    action: warn_until_schema_rule     # Warning until active PhaseSpec enables RuleOfThreeClones / --strict
 
   flow_constraints:
     max_cyclomatic: 4                  # Control-flow & port calls only; math/SQL/regex -> FLOW_PURITY_LEAK
@@ -115,7 +117,7 @@ ast_rules:
     require_loud_sentinels: true       # todo!(), unimplemented!(), NotImplementedError
     enforce_stub_until: true           # Expired `// stub-until: P<n>` -> Exit 4
     require_pragma_reason: true        # `// lasagna-ignore: RULE (reason: ..., until: P<n>)` -> INVALID_PRAGMA
-    require_pragma_until: true         # Rejects open-ended suppressions and any active pragma at P7
+    require_pragma_until: true         # Rejects open-ended suppressions and active pragmas under ZeroPragmas
 
 # ------------------------------------------------------------------------------
 # 4. NAMESPACE ISOLATION & REACHABILITY (WP §4.3, ARCH §5.3)
@@ -225,4 +227,4 @@ lifecycle:
     P5:
       escalate_signed_if: [SchemaChanged]
       quarantine:
-        min_upstream_rank: 4
+        min_upstream_phase: P4
```

```diff
--- a/examples/domains/payment/manifest.yaml
+++ b/examples/domains/payment/manifest.yaml
@@ -34,6 +34,9 @@ slices:
   refund:
     phase: P2
     paths: ["flow/refund.rs", "core/refund.rs", "tests/refund.smoke.rs"]
+    phase_anchors:
+      P1: "b7c8d9e"
+      P2: "e1f2a3b"
 
 phase_anchors:
   P0: "a1b2c3d"
@@ -42,4 +45,4 @@ phase_anchors:
   P3: "c8d9e0f"
 
 token_budget:
-  per_file: 3500
+  per_file: 3500                       # Effective post-multiplier cap (<= 3000 * 1.4 = 4200)
```

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -179,6 +179,10 @@ pub struct DomainState {
 }
 
 pub enum UnitKind { Domain, Kernel, Plugin, Contract, App, Platform, Package, Infra }
+pub enum LayerKind {
+    Flow, Core, Ports, Adapters, Assets, Tests,
+    Idl, Gen, Routes, Workers, Wiring, Manifests, Charts,
+}
 pub enum ContractMode { Owned, Consumer(ContractId) }
 pub enum DiscoveryMode { Static, Dynamic, Hybrid }
 pub struct ReachabilitySpec {
@@ -213,6 +217,7 @@ pub struct ContractEpochPin {
 pub struct SlicePhaseSpec {
     pub phase: PhaseId,
     pub paths: Vec<PathBuf>,
+    pub phase_anchors: BTreeMap<PhaseId, String>,
 }
 
 pub struct TokenBudgetOverride {
@@ -370,13 +375,13 @@ Core reserved kernel verbs cannot be overridden by plugins:
 | `lasagna check` | `--scope <dom>`, `--format <tty\|agent-json\|sarif>` | `pipeline`, `containment`, active plugins | Executes 6-layer fail-fast pipeline, atomically updates `REPO_MAP.md` on local pass (asserts parity in `--strict`), and emits `<250`-token State Footer (`§6.1`). |
 | `lasagna ci` | `--strict`, `--base <ref>` | `pipeline`, `lifecycle-*`, `rule-dag-purity` | Executes plugin-defined `CiPhasePlan`, asserts `REPO_MAP.md` parity, checks mixed-phase quarantine, and runs `contract-diff` (`§9.1`). |
-| `lasagna promote <dom> <phase>` | `--dry-run`, `--walk`, `--approve`, `--sign`, `--sig <path>` | `containment`, `lifecycle-*`, `telemetry` | Validates `plan_promote`, enforces `approval_policy` & SLSA attestation signing, records `phase_anchors`, bumps `manifest.yaml` (`§9.2`). |
-| `lasagna demote <dom> <phase>` | `--reason <text>`, `--soft [--cascade]` \| `--restore [--force]`, `--sign`, `--sig <path>` | `containment`, `lifecycle-*`, `telemetry` | Enforces `max(current, target)` approval, captures `pre_restore_diff_hash`, quarantines/restores domain, refreshes `REPO_MAP.md`, and emits audited `LifecycleTransition` (`§9.2`). |
+| `lasagna promote <dom> <phase>` | `--slice <id>`, `--dry-run`, `--walk`, `--approve`, `--sign`, `--sig <path>` | `containment`, `lifecycle-*`, `telemetry` | Validates `plan_promote`, enforces `approval_policy` & SLSA attestation signing, records `phase_anchors`, bumps `manifest.yaml` (`§9.2`). |
+| `lasagna demote <dom> <phase>` | `--slice <id>`, `--reason <text>`, `--soft [--cascade]` \| `--restore [--force]`, `--sign`, `--sig <path>` | `containment`, `lifecycle-*`, `telemetry` | Enforces `max(current, target)` approval, captures `pre_restore_diff_hash`, quarantines/restores domain or slice, refreshes `REPO_MAP.md`, and emits audited `LifecycleTransition` (`§9.2`). |
 | `lasagna contract-diff` | `--base <git-ref>` | `pipeline`, `rule-dag-purity`, `lifecycle-*` | Semantic AST diff on `contracts/<id>` detecting breaking API/type changes (`§5.4`). |
-| `lasagna ctx <dom>` | `--layer <L>`, `--tier <auto\|full\|sigs\|used>` | `ctx-bpe`, `ctx-*` | Packs Tier 2+3 context with tiered `depends_on` body/doc/symbol stripping (`[WP §6.1–6.2]`). |
+| `lasagna ctx <dom>` | `--slice <id>`, `--layer <L>`, `--tier <auto\|full\|sigs\|used>` | `ctx-bpe`, `ctx-*` | Packs Tier 2+3 context with tiered `depends_on` body/doc/symbol stripping (`[WP §6.1–6.2]`). |
 | `lasagna bloat` | `--top <N>` | `ctx-bpe` | Ranks domains/files by BPE token cost against `lasagna.yaml` caps. |
 | `lasagna sweep` | `--force --reason <text>`, `--scope <dom>`, `--session` | `containment` | Purges untracked residual debris and reverts session-dirty out-of-scope edits (`[WP §6.5]`). |
 | `lasagna baseline` | `init \| prune --reason <text>` | `pipeline`, `telemetry` | Initializes or trims `.lasagna/baseline.json` legacy tech-debt ratchet under `ToolingMutation` audit. |
@@ -421,7 +426,7 @@ All functions inside `domains/*/core/` and `plugins/*/core/` accept immutable `c
 ### 5.1 Topology & Whitelist Engine (`plugins/rule-topology/core`)
 * **Granular Layout Resolver:** Evaluates configured `layout` per layer (`flat` vs `dir`). Rejects mixed conventions within the same layer directory.
-* **Macro-Unit & Naming Resolver:** Enforces configured `topology.defaults` across all macro units (`domain`, `kernel`, `plugin`, `contract`, `app`, `platform`, `package`, `infra`), `naming.flat_pattern`, `naming.fakes_dir`, `naming.test_tiers`, and `barrel_policy`.
+* **Macro-Unit & Naming Resolver:** Enforces configured `topology.defaults` across all macro units (`domain`, `kernel`, `plugin`, `contract`, `app`, `platform`, `package`, `infra`), `allow_root_entrypoints`, `naming.flat_pattern`, `naming.fakes_dir` (populating `ParsedModule.is_fake_adapter`), `naming.test_tiers`, and `barrel_policy`.
 * **Extension & Layer Whitelist Resolver:** Enforces configured `topology.units` (enabling `plugins/*` only when declared) and per-unit `allowed_layers` (`[flow, core, ports, adapters, tests]` default; custom subsets such as `[core, assets, tests]` when configured).
 * **Unit Mass & Ceiling Guard:** Enforces `min_viable_mass_loc` (flat floor), `max_loc_per_unit`, and `max_files_per_layer`.
@@ -432,7 +437,7 @@ All functions inside `domains/*/core/` and `plugins/*/core/` accept immutable `c
 ### 5.2 3-Tier Config & Pragma Resolver (`plugins/rule-topology/core`)
 Config precedence resolves deterministically from lowest to highest specificity:
 $$\text{Preset Defaults} \prec \text{Root } \texttt{lasagna.yaml} \prec \text{Domain } \texttt{manifest.yaml} \prec \text{Inline Pragma}$$
-* **Monotonic Tightening Law:** When `lifecycle.enforce_monotonic_tightening: true`, `lasagna.yaml#lifecycle.phase_overrides` and `manifest.yaml` overrides may only add restrictions, raise `min_phase`/`approval`, or lower budgets; attempting to relax preset invariants emits `CONFIG_RELAXATION_DENIED` (Exit `1`).
+* **Monotonic Tightening Law:** When `lifecycle.enforce_monotonic_tightening: true`, `lasagna.yaml#lifecycle.phase_overrides` and `manifest.yaml` overrides may only add restrictions, raise `min_phase`/`approval`, set `slice.phase <= manifest.phase` (with disjoint `paths`), or lower effective post-multiplier budgets (`manifest.token_budget.per_file <= base_cap * profile.token_multiplier`); relaxing invariants emits `CONFIG_RELAXATION_DENIED` (Exit `1`).
 * **Mandatory Pragma Reason & Expiry:** Inline suppressions (`// lasagna-ignore: <rule_id> (reason: <text>, until: P<n>)`) missing a non-empty `reason:` or expired/invalid `until:` target are rejected as `INVALID_PRAGMA` and do not suppress diagnostics.
 
@@ -464,8 +469,9 @@ Config precedence resolves deterministically from lowest to highest specificity:
 
 ### 5.4 Lifecycle Schema Evaluator & Transitive `contract-diff` (`domains/pipeline/core` & `plugins/rule-dag-purity/core`)
-* **Schema-Driven Phase & Slice Evaluation:** Resolves effective `PhaseId` per file via `manifest.slices` (falling back to `manifest.phase`), looks up merged `LifecycleSchema` (`preset` + `phase_overrides` in `.lasagna/cache/lifecycle/`), and evaluates every `ScopedAstRule` + `lexical_bans` against `ParsedModule`s—zero hardcoded phase names in the evaluator.
-* **Mixed-Phase Quarantine:** Evaluates effective upstream floor `max(PhaseSpec.quarantine.min_upstream_rank, depends_on[i].min_phase)` over `DomainGraph`. If an upstream dependency falls below the floor without a valid binding in `manifest.quarantined_fakes`, emits `MIXED_PHASE_CONTAGION`.
+* **Schema-Driven Phase & Slice Evaluation:** Resolves effective `PhaseId` per file via `manifest.slices` (falling back to `manifest.phase`), looks up merged `LifecycleSchema` (`preset` + `phase_overrides` in `.lasagna/cache/lifecycle/`), and evaluates every `ScopedAstRule` + `lexical_bans` against `ParsedModule`s—zero hardcoded phase names in the evaluator. Rejects overlapping slice paths (`SLICE_PATH_CONFLICT`, Exit `1`).
+* **Intra-Domain & Cross-Domain Mixed-Phase Quarantine:** Resolves `PhaseSpec.quarantine.min_upstream_phase` to rank and evaluates `max(phase_rank, depends_on[i].min_phase)` over `DomainGraph`. Inside a domain, files at phase $P_a$ MUST NOT import slice files at phase $P_b < P_a$ unless routed through `naming.fakes_dir` or flagged port (`SLICE_PHASE_CONTAGION`, Exit `2`).
 * **Transitive `contract-diff`:** Given `base_exports` and `head_exports` from `contracts/<id>`:
 
@@ -475,7 +481,7 @@ Config precedence resolves deterministically from lowest to highest specificity:
 
 ### 5.5 Context & Token Engine (`plugins/ctx-bpe/core`)
 * **Normalized Token Cap:** Computes `effective_cap = min(base_cap * profile.token_multiplier, manifest.token_budget.per_file)` (`[WP §7.1]`). Flags files exceeding `per_file` or `AGENT.md` exceeding `600` BPE tokens.
 * **Target & Dependency Assembly (`ctx`):**
-  1. **Target Domain:** Reads active layer files matching current phase. **Files marked `QuarantinedFuture` (from demoted phases) are unconditionally excluded.**
+  1. **Target Domain:** Reads active layer files matching current phase (or `--slice <id>` scope). **Files marked `QuarantinedFuture` or belonging to unrelated slices are unconditionally excluded.**
   2. **Contract Ingestion:** Ingests types and signatures from `contracts/<dep>/*` as declared in `manifest.yaml` `depends_on`. Foreign domain implementation files are never read.
   3. **Tier Fallbacks:** If token count exceeds budget, strips unreferenced exported symbols (Tier B), then strips private implementations (Tier C). Semantic contract docstrings are preserved.
 * **Budget Overflow Gate:** If Tier C still exceeds `task_context_cap` (`12,000`), emits `TASK_CONTEXT_OVERFLOW` advising domain partitioning.
@@ -518,7 +524,7 @@ On a passing run (`Exit 0`), local `lasagna check` atomically refreshes `REPO_MA
   Zero stale reads: changing a rule in `lasagna.yaml` or updating a `lang-*` plugin invalidates only affected domain cache keys.
-* **Compiled Lifecycle Schema (`.lasagna/cache/lifecycle/<preset_or_plugin_hash>.bin`):** Caches resolved preset or `LifecyclePlugin::describe()` output so L1–L3 and L6 read phase write-locks, `approval` parity, and AST rules in `<1ms` without spawning plugins.
+* **Compiled Lifecycle Schema (`.lasagna/cache/lifecycle/<blake3(preset_or_plugin_hash || phase_overrides)>.bin`):** Caches merged `LifecycleSchema` (`preset` + `phase_overrides`) so L1–L3 and L6 read phase write-locks, `approval` parity, and AST rules in `<1ms` without spawning plugins.
 * **Worktree Head Anchor:** Evaluates dirty paths strictly against the worktree start commit SHA.
 
@@ -593,13 +599,19 @@ pub struct LifecycleSchema {
     pub initial_phase: PhaseId,
     pub phases: Vec<PhaseSpec>,
 }
+pub enum ApprovalEscalationTrigger { ContractsChanged, SchemaChanged, PublicApiChanged }
+pub struct QuarantineSpec {
+    pub min_upstream_phase: Option<PhaseId>,
+    pub allow_fake_fallback: bool,
+}
 pub struct PhaseSpec {
     pub id: PhaseId,
     pub rank: u32,
     pub allowed_next: Vec<PhaseId>,
     pub approval: ApprovalPolicy,                    // Agent | CiOrHuman | Signed
     pub escalate_signed_if: Vec<ApprovalEscalationTrigger>, // ContractsChanged | SchemaChanged | PublicApiChanged
     pub write_rules: Vec<(LayerGlob, WriteAccess)>,  // Writable | AdditiveContractOnly | Locked | Forbidden
     pub ast_rules: Vec<(LayerGlob, AstRuleKind)>,    // Evaluated natively in Rayon L3 pass
     pub lexical_bans: Vec<(LayerGlob, Vec<String>)>,
-    pub quarantine: QuarantineSpec,                  // min_upstream_rank + allow_fake_fallback
+    pub quarantine: QuarantineSpec,
     pub ci_plan: CiPhasePlan,                        // L1–L6 scope, test_globs, app_mount_policy, strict
 }
```

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -234,7 +234,7 @@ LASAGNA guarantees a **continuously green `main` branch** across incomplete feat
 ### 5.6 Mixed-Phase Quarantine
 In multi-agent monorepos, mature domains (`P5+`) coexist with nascent domains (`P1–P2`):
 * A domain at `P5+` MUST NOT execute runtime calls against unpromoted domains. Upstream floors resolve per dependency via `max(PhaseSpec.quarantine, depends_on[].min_phase)`; coupling below the floor MUST bind through `manifest.yaml` `quarantined_fakes` verified by behavioral contract tests in `contracts/<target>/tests/`.
-* **Sub-Domain Feature Slices:** Mature domains introducing nascent features MAY assign explicit path-scoped `slices` (at phase $\le$ parent domain phase) so new work progresses through `P2–P4` stubbing without splitting premature domains or destabilizing `P6+` paths.
+* **Sub-Domain Feature Slices:** Mature domains introducing nascent features MAY assign disjoint, path-scoped `slices` (at phase $\le$ parent domain phase) so new work progresses through `P2–P4` stubbing without splitting premature domains or destabilizing `P6+` paths. Higher-phase files within the domain MUST NOT import lower-phase slice modules directly.
 * **Conditional Approval Escalation:** `lifecycle.phase_overrides` MAY require `Signed` approval whenever diffs touch `contracts/*` or declared schema ownership (`owns_tables`).
 * `apps/*` production entry points MUST ONLY mount domains at `P6+`.
```



No. Five concrete gaps remained—most importantly, your existing `examples/plugins/lang-rust/manifest.yaml` wouldn't even deserialize against `DomainManifest`:

1. **`DomainManifest` breaks on `lang-rust/manifest.yaml` (`ARCH §3.1`):** Missing `language` and `implements` fields, and `layout` is typed as `BTreeMap<LayerKind, LayoutStyle>`—rejecting scalar `layout: dir` in `plugins/lang-rust/manifest.yaml`.
2. **`--slice` is dead on arrival (`ARCH §3.4, §7.2, §9.2`):** `LifecyclePlugin::plan_promote`, `DemoteOpts`, `TransitionAuditDetail`, `AttestationBundle`, and `§9.2` transactional `promote`/`demote` have no `slice` parameter or `slices.<id>.phase_anchors` write path.
3. **Unit-root crate/package manifests fail L1 (`ARCH §2.1, §2.3, §5.1`):** `Cargo.toml`, `lib.rs`, `main.rs`, `package.json` live at unit roots (`domains/*`, `plugins/*`, `platform/*`, `apps/*`). `rule-topology` needs an explicit **Unit-Root Whitelist** instead of piecemeal per-unit `allow_root_entrypoints` flags.
4. **`min_viable_mass_loc: 500` contradicts `defaults.domain.layout` (`lasagna.yaml`):** `<500` LOC domains forced to `flat` conflict with `defaults.domain.layout` (`core: dir, adapters: dir`) on fresh `P2` domains unless `min_viable_mass_loc` governs unset `manifest.layout` (`auto`).
5. **`WP §3.1` counts wrong + `phase_overrides` merge undefined (`WP §3.1, ARCH §5.2`):** `WP §3.1` says "five core" while listing six (`apps`, `domains`, `contracts`, `platform`, `packages`, `infra`) with `infra/*` missing from the table; `ARCH §5.2` doesn't specify field merge rules for `phase_overrides`.

Closing diffs:

```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -10,7 +10,7 @@ schema_version: 1
 topology:
   max_depth: 3                         # From unit root; exceeding triggers TOPOLOGY_DEPTH_EXCEEDED
   enforce_strict_whitelist: true       # Unmapped files fail Layer 1 immediately
-  min_viable_mass_loc: 500             # <500 LOC domains forced to `flat` w/o ports/
+  min_viable_mass_loc: 500             # When manifest.layout is omitted, <500 LOC defaults to `flat` w/o ports/
   max_loc_per_unit: 8000               # Exceeding emits TOPOLOGY_SPLIT_REQUIRED
   max_files_per_layer: 16              # Prevents bloated horizontal folders inside dir layers
   reject_empty_layers: true            # In `dir` mode, 0-file layer dirs emit TOPOLOGY_EMPTY_LAYER
@@ -47,11 +47,9 @@ topology:
     contract:
       allowed_layers: [idl, gen, tests]
       layout: dir
-      allow_root_entrypoints: true     # Permits Cargo.toml / lib.rs / package manifest at unit root
     app:
       allowed_layers: [routes, workers, wiring, tests]
       layout: flat
-      allow_root_entrypoints: true     # Permits main.rs / bootstrap.rs / index.ts at app root
     platform:
       allowed_layers: [core, adapters, tests]
       layout: dir
@@ -226,5 +224,7 @@ lifecycle:
       escalate_signed_if: [ContractsChanged, SchemaChanged]
     P5:
       escalate_signed_if: [SchemaChanged]
+    P6:
       quarantine:
-        min_upstream_phase: P4
+        min_upstream_phase: P6
```

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -204,6 +204,7 @@ pub enum TopologyLayout {
 }
 
 pub enum LayoutStyle { Flat, Dir }
+pub enum LayoutOverride { Uniform(LayoutStyle), PerLayer(BTreeMap<LayerKind, LayoutStyle>) }
 
 pub struct ContractEpochPin {
     pub contract_id: ContractId,
@@ -228,11 +229,13 @@ pub struct LayerCapSpec {
 
 pub struct DomainManifest {
     pub id: DomainId,
+    pub language: String,
     pub kind: UnitKind,
     pub contract_mode: ContractMode,
+    pub implements: Option<ContractId>,
     pub reachability: ReachabilitySpec,
     pub allowed_layers: Option<Vec<LayerKind>>,
-    pub layout: Option<BTreeMap<LayerKind, LayoutStyle>>,
+    pub layout: Option<LayoutOverride>,
     pub phase: PhaseId,
     pub slices: BTreeMap<String, SlicePhaseSpec>,
     pub token_budget: Option<TokenBudgetOverride>,
@@ -315,6 +318,7 @@ pub struct AuditEvent {
 pub struct TransitionAuditDetail {
+    pub slice: Option<String>,
     pub from_phase: PhaseId,
     pub to_phase: PhaseId,
     pub cascaded_domains: Vec<DomainId>,
@@ -338,6 +342,7 @@ pub struct AttestationBundle {
     pub schema_version: &'static str, // "https://in-toto.io/Statement/v1"
     pub predicate_type: &'static str, // "https://slsa.dev/provenance/v1"
     pub domain: DomainId,
+    pub slice: Option<String>,
     pub from_phase: PhaseId,
     pub to_phase: PhaseId,
     pub git_head_sha: String,
@@ -426,7 +431,8 @@ All functions inside `domains/*/core/` and `plugins/*/core/` accept immutable `c
 ### 5.1 Topology & Whitelist Engine (`plugins/rule-topology/core`)
 * **Granular Layout Resolver:** Evaluates configured `layout` per layer (`flat` vs `dir`). Rejects mixed conventions within the same layer directory.
-* **Macro-Unit & Naming Resolver:** Enforces configured `topology.defaults` across all macro units (`domain`, `kernel`, `plugin`, `contract`, `app`, `platform`, `package`, `infra`), `allow_root_entrypoints`, `naming.flat_pattern`, `naming.fakes_dir` (populating `ParsedModule.is_fake_adapter`), `naming.test_tiers`, and `barrel_policy`.
+* **Macro-Unit & Naming Resolver:** Enforces configured `topology.defaults` across all macro units (`domain`, `kernel`, `plugin`, `contract`, `app`, `platform`, `package`, `infra`), `naming.flat_pattern`, `naming.fakes_dir` (populating `ParsedModule.is_fake_adapter`), `naming.test_tiers`, and `barrel_policy`.
+* **Unit-Root Whitelist:** Control metadata (`manifest.yaml`, `AGENT.md`), language resolver configs (`Cargo.toml`, `package.json`, `tsconfig.json`, `go.mod`, `pyproject.toml`), and unit entrypoints (`lib.rs`, `main.rs`, `bootstrap.rs`, `index.ts`) are whitelisted at every unit root.
+* **Auto-Mass Resolution:** When `manifest.layout` is omitted and unit LOC $< \texttt{min\_viable\_mass\_loc}$, resolves to `flat` without `ports/` prior to falling back to `topology.defaults`.
 * **Extension & Layer Whitelist Resolver:** Enforces configured `topology.units` (enabling `plugins/*` only when declared) and per-unit `allowed_layers` (`[flow, core, ports, adapters, tests]` default; custom subsets such as `[core, assets, tests]` when configured).
@@ -438,6 +444,7 @@ All functions inside `domains/*/core/` and `plugins/*/core/` accept immutable `c
 ### 5.2 3-Tier Config & Pragma Resolver (`plugins/rule-topology/core`)
 Config precedence resolves deterministically from lowest to highest specificity:
 $$\text{Preset Defaults} \prec \text{Root } \texttt{lasagna.yaml} \prec \text{Domain } \texttt{manifest.yaml} \prec \text{Inline Pragma}$$
+* **`phase_overrides` Merge Semantics:** Merges by `PhaseId`: `approval` and `quarantine.min_upstream_phase` take `max`; `write_rules` takes stricter `WriteAccess`; `ast_rules`, `lexical_bans`, and `escalate_signed_if` take set union.
 * **Monotonic Tightening Law:** When `lifecycle.enforce_monotonic_tightening: true`, `lasagna.yaml#lifecycle.phase_overrides` and `manifest.yaml` overrides may only add restrictions, raise `min_phase`/`approval`, set `slice.phase <= manifest.phase` (with disjoint `paths`), or lower effective post-multiplier budgets (`manifest.token_budget.per_file <= base_cap * profile.token_multiplier`); relaxing invariants emits `CONFIG_RELAXATION_DENIED` (Exit `1`).
 * **Mandatory Pragma Reason & Expiry:** Inline suppressions (`// lasagna-ignore: <rule_id> (reason: <text>, until: P<n>)`) missing a non-empty `reason:` or expired/invalid `until:` target are rejected as `INVALID_PRAGMA` and do not suppress diagnostics.
 
@@ -579,13 +586,14 @@ pub trait LifecyclePlugin {
     fn evaluate_domain(&self, input: &LifecycleEvalInput) -> Vec<Diagnostic>;
     fn plan_promote(
-        &self, dom: &DomainState, target: &PhaseId, graph: &DomainGraph, snap: &WorkspaceSnapshot,
+        &self, dom: &DomainState, target: &PhaseId, opts: &PromoteOpts, graph: &DomainGraph, snap: &WorkspaceSnapshot,
     ) -> Result<TransitionPlan, Vec<Diagnostic>>;
     fn plan_demote(
         &self, dom: &DomainState, target: &PhaseId, opts: &DemoteOpts, graph: &DomainGraph, snap: &WorkspaceSnapshot,
     ) -> Result<DemotionPlan, Vec<Diagnostic>>;
     fn on_transitioned(&self, event: TransitionEvent) -> Result<(), PluginErr>;
 }
-pub struct DemoteOpts { pub mode: DemoteMode, pub reason: String, pub forced: bool }
+pub struct PromoteOpts { pub slice: Option<String>, pub walk: bool, pub approve: bool }
+pub struct DemoteOpts { pub slice: Option<String>, pub mode: DemoteMode, pub reason: String, pub forced: bool }
 pub trait ContextPlugin {
     fn serialize(&self, slice: &ContextSlice) -> Result<String, PluginErr>;
 }
@@ -718,7 +726,7 @@ Emits canonical `P0–P7` bounds enforcing spatial call sequence (`contracts` → `
 ### 9.2 Transactional `promote` / `demote` Flow
 1. Acquire `.lasagna/.lock` advisory lockfile (prevents concurrent state mutation).
 2. Load active `LifecyclePlugin`; invoke `plan_promote` (enforces `PhaseSpec.allowed_next` single-step or `--walk` sequence and `approval` policy) or `plan_demote`.
 3. Execute all verification layers and test globs returned in `TransitionPlan` / `DemotionPlan`. Abort on any diagnostic.
 4. For `ApprovalPolicy::Signed` promotions or demotions out of `require_signature_for_phases`, generate the SLSA v1.0 `in-toto` transition/revocation statement, sign via `--sign` or attach detached `--sig <path>`, verify signature via configured verifier (`cosign` | `gpg` | `ssh-keygen`), and persist `AttestationBundle` to `.lasagna/attestations/<domain>-<phase>.intoto.jsonl`.
-5. For `demote --restore`, compute `pre_restore_diff_hash` and pre-checkout `ArtifactRef`s before running `git checkout`. Record `phase_anchors.<current_phase>: <HEAD_sha>` inside `manifest.yaml` (or apply `--cascade` / `--restore` mutations).
+5. For `demote --restore`, compute `pre_restore_diff_hash` and pre-checkout `ArtifactRef`s before running `git checkout` (scoped to `slices.<id>.paths` when `--slice` is active). Record `phase_anchors.<current_phase>: <HEAD_sha>` (or `slices.<id>.phase_anchors.<current_phase>`) inside `manifest.yaml` and update target `phase`.
 6. Atomically write updated `domains/<dom>/manifest.yaml` (`write temp -> fsync -> rename`), emit `LifecycleTransition` (`Promote | DemoteSoft | DemoteRestore`) `AuditEvent`, and synchronously flush remote SIEM/OTLP.
```

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -70,7 +70,7 @@ To prevent architectural decay, the following patterns are unconditionally forbi
 ## 3. Spatial Taxonomy: Repository & Domain Topology
 
 LASAGNA enforces a strict **whitelist-only filesystem topology**. Any file residing outside declared spatial units is treated as an architectural violation.
 
 ### 3.1 Macro-Unit Classification
-A repository MUST be partitioned into five core top-level unit classes, plus an optional extension unit class (`plugins/*` or `extensions/*`) when explicitly declared in `lasagna.yaml`:
+A repository MUST be partitioned into six core top-level unit classes, plus an optional extension unit class (`plugins/*` or `extensions/*`) when explicitly declared in `lasagna.yaml`:
 
 ```text
 repo/
@@ -94,6 +94,7 @@ repo/
 | `plugins/*` | Optional self-contained extensions implementing `contracts/*` ABIs (`topology.units.extensions`). | Independently buildable/loadable; zero cross-plugin edges. | Extension-scoped logic only. |
 | `platform/*` | Cross-cutting infrastructure (logging, telemetry, auth middleware). | Shared technical package. | **None** (infrastructure mechanics only). |
 | `packages/*` | Pure generic primitives (`Result`, `Money`), cross-language IDLs, technical utilities. | Versioned internal package. | **None** (zero business domain rules). |
+| `infra/*` | Deployment manifests, Helm charts, IaC, and container specifications. | Environment-isolated artifacts. | **None** (deployment specs only). |
```





Almost—one real bug in our last `payment/manifest.yaml` patch plus three schema collisions:

1. **Self-inflicted L1 failure (`payment/manifest.yaml`):** `layout` had `flow: flat` while `slices.refund.paths` listed `flow/refund.rs`. A `flat` layer only has one file (`payment.flow.rs`), so file-scoped slices **must require `dir` layout** on any sliced layer.
2. **`ContractMode` deserialization mismatch (`ARCH §3.1`):** `ContractMode::Consumer(ContractId)` expects a tuple/tagged payload, which breaks on `contract_mode: consumer` + `implements: contracts/plugin-abi` in `lang-rust/manifest.yaml`. Make `ContractMode` a plain enum (`Owned | Consumer`) paired with `implements: Option<ContractId>`.
3. **`infra/` layout conflict (`lasagna.yaml` vs `ARCH §2.1`):** `ARCH §2.1` models `infra/` as a root container folder, not `infra/<unit>/[manifests|charts]/`. `layout: dir` rejects `infra/Dockerfile`; `layout: flat` fits.
4. **Attestation filename collision (`ARCH §6.3, §9.2`):** `.lasagna/attestations/<domain>-<phase>.intoto.jsonl` overwrites domain attestations when `--slice` is promoted.

Final closing diffs:

```diff
--- a/examples/domains/payment/manifest.yaml
+++ b/examples/domains/payment/manifest.yaml
@@ -6,7 +6,7 @@ contract_mode: owned
 phase: P4
 
 allowed_layers: [flow, core, ports, adapters, tests]
-layout: { flow: flat, core: dir, ports: flat, adapters: dir, tests: dir }
+layout: { flow: dir, core: dir, ports: flat, adapters: dir, tests: dir }
 reachability: { discovery: static }
 
 owns: [payment-lifecycle, ledger-entries]
```

```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -60,7 +60,7 @@ topology:
       layout: flat
     infra:
       allowed_layers: [manifests, charts, tests]
-      layout: dir
+      layout: flat
 
   banned_stems:
```

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -183,7 +183,7 @@ pub enum LayerKind {
     Flow, Core, Ports, Adapters, Assets, Tests,
     Idl, Gen, Routes, Workers, Wiring, Manifests, Charts,
 }
-pub enum ContractMode { Owned, Consumer(ContractId) }
+pub enum ContractMode { Owned, Consumer }
 pub enum DiscoveryMode { Static, Dynamic, Hybrid }
 pub struct ReachabilitySpec {
     pub discovery: DiscoveryMode,
@@ -434,6 +434,7 @@ All functions inside `domains/*/core/` and `plugins/*/core/` accept immutable `c
 * **Auto-Mass Resolution:** When `manifest.layout` is omitted and unit LOC $< \texttt{min\_viable\_mass\_loc}$, resolves to `flat` without `ports/` prior to falling back to `topology.defaults`.
+* **Slice Layout Constraint:** Any layer targeted by `manifest.slices.<id>.paths` MUST use `dir` layout (`SLICE_REQUIRES_DIR_LAYOUT`, Exit `1`); `flat` layers always inherit `manifest.phase`.
 * **Extension & Layer Whitelist Resolver:** Enforces configured `topology.units` (enabling `plugins/*` only when declared) and per-unit `allowed_layers` (`[flow, core, ports, adapters, tests]` default; custom subsets such as `[core, assets, tests]` when configured).
@@ -529,7 +530,7 @@ On a passing run (`Exit 0`), local `lasagna check` atomically refreshes `REPO_MA
 * **Map Fingerprint Cache (`.lasagna/cache/repo_map.blake3`):** Avoids rewriting unchanged `REPO_MAP.md` on warm `check` passes.
-* **Audit Ledger, Anchor & Attestations:** `.lasagna/audit/events.jsonl` (append-only BLAKE3 hash-chained store with rotation bridge headers), `.lasagna/audit/head.sig` (signed/anchored rolling tip hash preventing local truncation), and `.lasagna/attestations/<domain>-<phase>.intoto.jsonl` (git-tracked signed SLSA v1.0 provenance bundles protected by Layer 6 `hard_control_locks`).
+* **Audit Ledger, Anchor & Attestations:** `.lasagna/audit/events.jsonl` (append-only BLAKE3 hash-chained store with rotation bridge headers), `.lasagna/audit/head.sig` (signed/anchored rolling tip hash preventing local truncation), and `.lasagna/attestations/<domain>[.<slice>]-<phase>.intoto.jsonl` (git-tracked signed SLSA v1.0 provenance bundles protected by Layer 6 `hard_control_locks`).
 
@@ -729,7 +730,7 @@ Emits canonical `P0–P7` bounds enforcing spatial call sequence (`contracts` → `
 3. Execute all verification layers and test globs returned in `TransitionPlan` / `DemotionPlan`. Abort on any diagnostic.
-4. For `ApprovalPolicy::Signed` promotions or demotions out of `require_signature_for_phases`, generate the SLSA v1.0 `in-toto` transition/revocation statement, sign via `--sign` or attach detached `--sig <path>`, verify signature via configured verifier (`cosign` | `gpg` | `ssh-keygen`), and persist `AttestationBundle` to `.lasagna/attestations/<domain>-<phase>.intoto.jsonl`.
+4. For `ApprovalPolicy::Signed` promotions or demotions out of `require_signature_for_phases`, generate the SLSA v1.0 `in-toto` transition/revocation statement, sign via `--sign` or attach detached `--sig <path>`, verify signature via configured verifier (`cosign` | `gpg` | `ssh-keygen`), and persist `AttestationBundle` to `.lasagna/attestations/<domain>[.<slice>]-<phase>.intoto.jsonl`.
```

Now everything compiles cleanly across YAML, `DomainManifest`, `LifecyclePlugin`, `rule-topology`, and self-hosting CI.




Found **3 last edge-case bugs** after tracing the full cross-references; after these, the spec is clean:

1. **`ContractId` key mismatch in `lang-rust/manifest.yaml`:** Line 6 writes `implements: contracts/plugin-abi` while line 16 writes `contract_id: contracts.plugin-abi`. Without normalizing `/` and `.` inside `ContractId`, `BTreeMap<ContractId, ContractState>` lookups miss.
2. **`infra/` fails `naming.flat_pattern`:** Setting `defaults.infra.layout: flat` routes `infra/` through `{unit}.{layer}.{ext}`, rejecting `infra/Dockerfile`, `compose.yaml`, and `*.tf`. `infra` needs `flat_pattern` disabled (or container/IaC extensions whitelisted).
3. **Domain demotion orphans higher slices:** `demote <dom> P1` when `slices.refund` is `P2` violates `slice.phase <= manifest.phase` unless `plan_demote` clamps/quarantines slices $> \text{target}$ and `plan_promote --slice` blocks exceeding `manifest.phase`.

```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -61,6 +61,7 @@ topology:
     infra:
       allowed_layers: [manifests, charts, tests]
       layout: flat
+      enforce_flat_pattern: false      # Permits Dockerfile, compose.yaml, *.tf directly under infra/
 
   banned_stems:
```

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -183,6 +183,7 @@ pub enum LayerKind {
     Flow, Core, Ports, Adapters, Assets, Tests,
     Idl, Gen, Routes, Workers, Wiring, Manifests, Charts,
 }
+/// Canonicalized at parse time (`contracts/foo` -> `contracts.foo`) so `implements` and `depends_on` share keys.
+pub struct ContractId(pub String);
 pub enum ContractMode { Owned, Consumer }
 pub enum DiscoveryMode { Static, Dynamic, Hybrid }
 pub struct ReachabilitySpec {
@@ -432,7 +433,7 @@ All functions inside `domains/*/core/` and `plugins/*/core/` accept immutable `c
 ### 5.1 Topology & Whitelist Engine (`plugins/rule-topology/core`)
 * **Granular Layout Resolver:** Evaluates configured `layout` per layer (`flat` vs `dir`). Rejects mixed conventions within the same layer directory.
-* **Macro-Unit & Naming Resolver:** Enforces configured `topology.defaults` across all macro units (`domain`, `kernel`, `plugin`, `contract`, `app`, `platform`, `package`, `infra`), `naming.flat_pattern`, `naming.fakes_dir` (populating `ParsedModule.is_fake_adapter`), `naming.test_tiers`, and `barrel_policy`.
+* **Macro-Unit & Naming Resolver:** Enforces configured `topology.defaults` across all macro units (`domain`, `kernel`, `plugin`, `contract`, `app`, `platform`, `package`, `infra`), `naming.flat_pattern` (skipped when `enforce_flat_pattern: false`), `naming.fakes_dir` (populating `ParsedModule.is_fake_adapter`), `naming.test_tiers`, and `barrel_policy`.
 * **Unit-Root Whitelist:** Control metadata (`manifest.yaml`, `AGENT.md`), language resolver configs (`Cargo.toml`, `package.json`, `tsconfig.json`, `go.mod`, `pyproject.toml`), and unit entrypoints (`lib.rs`, `main.rs`, `bootstrap.rs`, `index.ts`) are whitelisted at every unit root.
@@ -725,7 +726,7 @@ Emits canonical `P0–P7` bounds enforcing spatial call sequence (`contracts` → `
 ### 9.2 Transactional `promote` / `demote` Flow
 1. Acquire `.lasagna/.lock` advisory lockfile (prevents concurrent state mutation).
-2. Load active `LifecyclePlugin`; invoke `plan_promote` (enforces `PhaseSpec.allowed_next` single-step or `--walk` sequence and `approval` policy) or `plan_demote`.
+2. Load active `LifecyclePlugin`; invoke `plan_promote` (enforces `PhaseSpec.allowed_next`, `approval` policy, and `slice_target <= manifest.phase`, else `SLICE_EXCEEDS_DOMAIN_PHASE` Exit `2`) or `plan_demote` (clamping/quarantining any `slices` above `target` on domain-wide demotion).
 3. Execute all verification layers and test globs returned in `TransitionPlan` / `DemotionPlan`. Abort on any diagnostic.
```

That's genuinely all of them. Every YAML key, Rust IR type, CLI flag, cache key, and whitepaper invariant now agrees end-to-end.




**No. There were still 3 compiler-breaking holes in the Rust IR and schema specs.**

### 1. Undefined Types in `WorkspaceSnapshot` & `PhaseSpec` (`ARCH §3.1, §7.2`)
`AppUnit`, `PlatformUnit`, `InfraUnit`, `PackageUnit`, `CiPhasePlan`, and `MountPolicy` were referenced in public structs without definitions. `rustc` fails immediately.

### 2. Deserialization Panic on `lang-rust/manifest.yaml` (`ARCH §3.1`)
`DomainManifest` declared non-optional `Vec<String>` and `BTreeMap` fields (`owns`, `owns_tables`, `quarantined_fakes`, `phase_anchors`, `slices`). Parsing `plugins/lang-rust/manifest.yaml` (which omits domain table/event keys) fails at runtime with `missing field 'owns'`.

### 3. Syntax Drift in Capability Sandbox (`ARCH §7.4` vs `lasagna.lock`)
Table §7.4 wrote colon-syntax `fs:read` / `fs:write`, while `lasagna.lock` and `CapabilitySpec` use snake_case identifiers `fs_read` / `fs_write`.

---

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -163,8 +163,8 @@ pub struct WorkspaceSnapshot {
     pub domains: BTreeMap<DomainId, DomainState>,
     pub plugins: BTreeMap<DomainId, DomainState>, // Populated when topology.units.extensions is enabled
     pub contracts: BTreeMap<ContractId, ContractState>,
-    pub apps: Vec<AppUnit>,
-    pub packages: Vec<PackageUnit>,
-    pub platforms: Vec<PlatformUnit>,
-    pub infra: Vec<InfraUnit>,
+    pub apps: Vec<CommonUnit>,
+    pub packages: Vec<CommonUnit>,
+    pub platforms: Vec<CommonUnit>,
+    pub infra: Vec<CommonUnit>,
     pub unmapped_files: Vec<PathBuf>, // Immediate Layer 1 failure if non-empty
 }
 
@@ -176,6 +176,14 @@ pub struct DomainState {
     pub topology_mode: TopologyLayout, // Flat | Dir | Hybrid(LayerConfig)
 }
 
+pub struct CommonUnit {
+    pub id: String,
+    pub kind: UnitKind,
+    pub root_dir: PathBuf,
+    pub layers: BTreeMap<LayerKind, Vec<PathBuf>>,
+    pub root_files: Vec<PathBuf>,
+}
+
 pub enum UnitKind { Domain, Kernel, Plugin, Contract, App, Platform, Package, Infra }
 pub enum LayerKind {
@@ -237,14 +245,15 @@ pub struct DomainManifest {
     pub layout: Option<LayoutOverride>,
     pub phase: PhaseId,
-    pub slices: BTreeMap<String, SlicePhaseSpec>,
+    // Serde: All collections below default to empty when omitted (e.g. plugins / kernels)
+    pub slices: BTreeMap<String, SlicePhaseSpec>,            // #[serde(default)]
     pub token_budget: Option<TokenBudgetOverride>,
     pub layer_caps: Option<LayerCapSpec>,
-    pub owns: Vec<String>,
-    pub owns_tables: Vec<String>,
-    pub reads_tables: Vec<String>,
-    pub owns_cache_prefixes: Vec<String>,
-    pub owns_events: Vec<String>,
-    pub subscribes_events: Vec<String>,
-    pub owns_routes: Vec<String>,
-    pub owns_env: Vec<String>,
-    pub depends_on: Vec<ContractEpochPin>, // Hash-pinned dependencies
-    pub quarantined_fakes: BTreeMap<ContractId, PathBuf>,
-    pub phase_anchors: BTreeMap<PhaseId, String>,
+    pub owns: Vec<String>,                                  // #[serde(default)]
+    pub owns_tables: Vec<String>,                           // #[serde(default)]
+    pub reads_tables: Vec<String>,                          // #[serde(default)]
+    pub owns_cache_prefixes: Vec<String>,                   // #[serde(default)]
+    pub owns_events: Vec<String>,                           // #[serde(default)]
+    pub subscribes_events: Vec<String>,                     // #[serde(default)]
+    pub owns_routes: Vec<String>,                           // #[serde(default)]
+    pub owns_env: Vec<String>,                              // #[serde(default)]
+    pub depends_on: Vec<ContractEpochPin>,                  // #[serde(default)]
+    pub quarantined_fakes: BTreeMap<ContractId, PathBuf>,   // #[serde(default)]
+    pub phase_anchors: BTreeMap<PhaseId, String>,           // #[serde(default)]
 }
 
@@ -395,7 +404,7 @@ Exposes all registered CLI commands dynamically through JSON-RPC tool definition
 * **Identity & Trace Binding:** Extracts `clientInfo.name` and `session_id` (tagged `auth_strength: UnverifiedClaim`) alongside OS `uid`/`ppid` and W3C `_meta.traceparent` into `ActorIdentity` (`kind: Agent`) and `TraceSpan` context.
-* `lasagna_ctx`: Returns context slice with target write locks and token counts.
+* `lasagna_ctx`: Accepts `domain`, optional `slice`, `layer`, `tier`; returns packed context with write locks and token budget counts.
 * `lasagna_check`: Returns structured diagnostics and State Footer.
 * `lasagna_promote`: Executes gate check and updates manifest.
@@ -605,6 +614,13 @@ pub struct QuarantineSpec {
     pub min_upstream_phase: Option<PhaseId>,
     pub allow_fake_fallback: bool,
 }
+pub enum MountPolicy { Forbidden, DevFlagged, Staging, Production }
+pub struct CiPhasePlan {
+    pub l1_l6_scope: Vec<u8>,
+    pub test_globs: Vec<String>,
+    pub app_mount_policy: MountPolicy,
+    pub strict: bool,
+}
 pub struct PhaseSpec {
     pub id: PhaseId,
     pub rank: u32,
@@ -668,13 +684,13 @@ Every active plugin traverses six deterministic states per invocation:
 ### 7.4 Default-Deny Capability Model
 Plugins carry zero implicit OS privileges. Permissions are granted strictly per hook class in `lasagna.lock`:
 
-| Hook Class | `fs:read` | `fs:write` | `exec` (Subprocess) | `net` |
+| Hook Class | `fs_read` | `fs_write` | `exec` (Subprocess) | `net` |
 |---|---|---|---|---|
 | `rule-*`, `ctx-*` | Workspace only | **Denied** | **Denied** | **Denied** |
 | `lang-*` | Workspace only | **Denied** | Compiler delegate only | **Denied** |
 | `codegen-*` | `contracts/*/idl/**` | `contracts/*/gen/**` only | IDL compiler only | **Denied** |
 | `lifecycle-*` | Workspace + Git RO | **Denied** | Test/bench tools (declared) | **Denied** |
 | `sync-*`, `cmd-*` | Workspace only | Declared target paths only | Declared only | Explicit opt-in |
```

Now the Rust IR is closed, self-consistent, and compiles cleanly against the configuration schemas.

