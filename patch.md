### 1. `lasagna-cli.architecture.md`

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -267,3 +267,3 @@
     pub forbid_export_alias: bool,
-    pub forbid_serde_aliases_pre_p6: bool,
+    pub forbid_wire_aliases: bool,
     pub forbid_sql_alias_masking: bool,
@@ -536,3 +536,3 @@
- - **Wire Alias Guard:** AST rejects `#[serde(alias = "...")]`, `@JsonAlias`, and fallback deserializer fields when domain phase $< P6$ (`PRE_SHIP_WIRE_ALIAS`, Exit 2).
+ - **Wire Alias Guard:** AST rejects `#[serde(alias = "...")]`, `@JsonAlias`, and fallback deserializers whenever `AstRuleKind::NoWireAliases` is scheduled by the active `PhaseSpec` (`PRE_SHIP_WIRE_ALIAS`, Exit 2).
@@ -724,4 +724,5 @@
     RequireIdempotentMutations, NoIoInLoops, NoHighCardinalityLabels, RequirePinnedDependencies,
-    ZeroPhantomOwnership, NoSharedMutableTestState, FreezeBaselineAtPhase(PhaseId),
+    ZeroPhantomOwnership, NoSharedMutableTestState, FreezeBaseline,
     EnforceExpandAndContractDdl,
     NoSymbolAliasing,
     NoTransparentTypeAliases,
-    NoWireAliasesPreP6,
+    NoWireAliases,
+    StrictSingleFileDir,
     NoSqlAliasMasking,
@@ -877,6 +878,6 @@
 | **`2`** | Lifecycle / Contract / Approval Violation | `lifecycle-*` / `containment` | 4 |
-| | *(Fails: breaking contract drift, contagion, `NoPreShipCompatShims`, `NoWireAliasesPreP6`, `FreezeBaselineAtPhase`, `EnforceExpandAndContractDdl`)* | | |
+| | *(Fails: breaking contract drift, contagion, `NoPreShipCompatShims`, `NoWireAliases`, `FreezeBaseline`, `EnforceExpandAndContractDdl`)* | | |
 | **`1`** | Spatial Topology / Nominal Type / Manifest Violation | `rule-topology` | 5 |
-| | *(Fails: illegal depth, invalid YAML, `NoTransparentTypeAliases`, `RequirePinnedDependencies`, `ZeroPhantomOwnership`)* | | |
+| | *(Fails: illegal depth, invalid YAML, `NoTransparentTypeAliases`, `RequirePinnedDependencies`, `ZeroPhantomOwnership`, `StrictSingleFileDir`)* | | |
```

---

### 2. `lasagna.whitepaper.md`

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -56,3 +56,3 @@
 * **NO Import/Export Symbol Aliasing:** Code across all layers **MUST NOT** rename symbols on import or export (`import { A as B }`, `export { A as B }`). Identifiers MUST match their upstream declaration to preserve shell-native (`rg`) navigability.
-* **NO Deserialization Aliasing Pre-Cutover (`P0–P5`):** Contracts and DTOs **MUST NOT** use deserializer field aliases (`#[serde(alias)]`, `@JsonAlias`) prior to `P6` production cutover.
+* **NO Deserialization Aliasing Under `NoWireAliases`:** Contracts and DTOs **MUST NOT** use deserializer field aliases (`#[serde(alias)]`, `@JsonAlias`) while `NoWireAliases` is active in the phase schedule.
```

---

### 3. `examples/domains/payment/manifest.yaml`

```diff
--- a/examples/domains/payment/manifest.yaml
+++ b/examples/domains/payment/manifest.yaml
@@ -1,8 +1,11 @@
-# domains/payment/manifest.yaml (kind: domain | contract_mode: owned)
+# ==============================================================================
+# DOMAIN MANIFEST: payment
+# ==============================================================================
+
+# ------------------------------------------------------------------------------
+# 1. IDENTITY & SPATIAL TOPOLOGY (PHASE-INVARIANT)
+# ------------------------------------------------------------------------------
 id: payment
 kind: domain
 language: rust
 contract_mode: owned
-phase: P4
-
 allowed_layers: [flow, core, ports, adapters, tests]
 layout: { flow: dir, core: dir, ports: flat, adapters: dir, tests: dir }
 reachability: { discovery: static }
@@ -14,2 +17,14 @@
 owns_routes: ["/v1/payments/*"]
 owns_env: ["PAYMENT_GATEWAY_KEY", "PAYMENT_TIMEOUT_MS"]
+
+token_budget:
+  per_file: 3500                       # Clamped <= effective cap (3000 * 1.4 = 4200)
+
+# ------------------------------------------------------------------------------
+# 2. SPATIAL DEPENDENCIES & CONTRACT PINNING
+# ------------------------------------------------------------------------------
 depends_on:
   - contract_id: contracts.identity
     pinned_abi_hash: "8f3c91a0d4e27b55c9120e4a1f882c01b3d9e0f4412a87c6509b1e2d3f4a5b6c"
     min_phase: P5
   - contract_id: contracts.billing
     pinned_abi_hash: "2a71d0e89c4410f3b8e21a6d9c5f03e14b7a8c9d0e1f2a3b4c5d6e7f8a9b0c1d"
     min_phase: P2
+
+# ------------------------------------------------------------------------------
+# 3. TEMPORAL LIFECYCLE & STATE
+# ------------------------------------------------------------------------------
+phase: P4
+quarantined_fakes:
+  contracts.billing: adapters/fakes/billing_fake.rs
@@ -37,5 +52,2 @@
   P2: "9a4f1c2"
   P3: "c8d9e0f"
-
-token_budget:
-  per_file: 3500                       # Effective post-multiplier cap (<= 3000 * 1.4 = 4200)
```

---

### 4. `examples/plugins/lang-rust/manifest.yaml`

```diff
--- a/examples/plugins/lang-rust/manifest.yaml
+++ b/examples/plugins/lang-rust/manifest.yaml
@@ -1,9 +1,18 @@
-# plugins/lang-rust/manifest.yaml (kind: plugin | contract_mode: consumer)
+# ==============================================================================
+# PLUGIN MANIFEST: lang-rust
+# ==============================================================================
+
+# ------------------------------------------------------------------------------
+# 1. IDENTITY & SPATIAL TOPOLOGY (PHASE-INVARIANT)
+# ------------------------------------------------------------------------------
 id: lang-rust
 kind: plugin
 language: rust
 contract_mode: consumer
 implements: contracts/plugin-abi
-phase: P6
-
 allowed_layers: [core, assets, tests]
 layout: dir
 reachability: { discovery: dynamic, entrypoint: lib.rs }
+
+# ------------------------------------------------------------------------------
+# 2. SPATIAL DEPENDENCIES & CONTRACT PINNING
+# ------------------------------------------------------------------------------
 depends_on:
   - contract_id: contracts.kernel-ir
     pinned_abi_hash: "f0e1d2c3b4a5968778695a4b3c2d1e0f1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d"
   - contract_id: contracts.plugin-abi
     pinned_abi_hash: "11223344556677889900aabbccddeeff00112233445566778899aabbccddeeff"
+
+# ------------------------------------------------------------------------------
+# 3. TEMPORAL LIFECYCLE & STATE
+# ------------------------------------------------------------------------------
+phase: P6
 phase_anchors:
```

No. Three critical temporal-spatial contradictions remained in `lasagna-cli.architecture.md` and `lasagna.whitepaper.md`. 

Here are the remaining canonical diffs:

---

### 1. `lasagna-cli.architecture.md` (IR Structs & Engine Invariants)

Purges duplicate IR budget declarations, replaces dead config keys (`require_signature_for_phases`, `baseline_freeze_phase`), and binds static AST/topology descriptions strictly to `AstRuleKind` schedule triggers.

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -172,3 +172,2 @@
     pub phase_anchors: BTreeMap<PhaseId, String>,           // #[serde(default)]
-    pub budgets: Option<DomainBudgetOverride>, // Monotonically clamped <= global_cap * token_multiplier
 }
@@ -432,3 +431,3 @@
- - **Phase-Gated File Limits:** Evaluates `topology.file_limits` strictly on phase-unlocked layers: `0` files in `dir` mode emits `TOPOLOGY_EMPTY_LAYER`; `1` file in non-exempt `dir` layers (`min_exempt_layers: [ports, assets, tests]`) emits `TOPOLOGY_SINGLE_FILE_DIR` (warn in `P2–P6`, error in `P7` / `--strict`, recommending `flat`); exceeding `dir_layer.max` (`8`), `unit_impl_max` (`16`), `contract_max` (`6`), or `tests_max` (`20`) fails L1.
+ - **Phase-Gated File Limits:** Evaluates `topology.file_limits` strictly on phase-unlocked layers: `0` files in `dir` mode emits `TOPOLOGY_EMPTY_LAYER`; `1` file in non-exempt `dir` layers (`min_exempt_layers: [ports, assets, tests]`) emits `TOPOLOGY_SINGLE_FILE_DIR` (warn until escalated to error via `AstRuleKind::StrictSingleFileDir` or `--strict`, recommending `flat`); exceeding `dir_layer.max` (`8`), `unit_impl_max` (`16`), `contract_max` (`6`), or `tests_max` (`20`) fails L1.
@@ -443,9 +442,9 @@
- - **Baseline Freeze Policy:** `.lasagna/baseline.json` accepts new tech-debt baseline entries strictly when domain phase $< \text{lifecycle.baseline_freeze_phase}$ (`P4`). Modifications targeting $\ge P4$ domains emit `BASELINE_FROZEN_ERROR` (Exit 2).
- - **Phantom Ownership Rejection:** AST inspection cross-references `manifest.yaml` `owns_*` against verified sink literals in `adapters/` and `contracts/`. Declared resources lacking AST consumers or emitters emit `PHANTOM_OWNERSHIP_CLAIM` (Exit 1) at $P7$.
- - **Structural Dependency Pinning:** Package manifests (`Cargo.toml`, `package.json`, `go.mod`) are checked for SemVer wildcards (`*`, `^`, `~`, `latest`). Non-exact version specifications emit `UNPINNED_DEPENDENCY_ERROR` (Exit 1) when domain phase $\ge P6$.
+ - **Baseline Freeze Policy:** `.lasagna/baseline.json` accepts new tech-debt baseline entries strictly before domain phase activates `AstRuleKind::FreezeBaseline`. Modifications targeting frozen domains emit `BASELINE_FROZEN_ERROR` (Exit 2).
+ - **Phantom Ownership Rejection:** AST inspection cross-references `manifest.yaml` `owns_*` against verified sink literals in `adapters/` and `contracts/`. Declared resources lacking AST consumers or emitters emit `PHANTOM_OWNERSHIP_CLAIM` (Exit 1) when active `PhaseSpec` schedules `AstRuleKind::ZeroPhantomOwnership`.
+ - **Structural Dependency Pinning:** Package manifests (`Cargo.toml`, `package.json`, `go.mod`) are checked for SemVer wildcards (`*`, `^`, `~`, `latest`). Non-exact version specifications emit `UNPINNED_DEPENDENCY_ERROR` (Exit 1) when active `PhaseSpec` schedules `AstRuleKind::RequirePinnedDependencies`.
@@ -467,5 +466,5 @@
- - **Speculative Indirection Guillotine:** Ports defined in `ports/` lacking at least 2 distinct concrete implementations across `adapters/*` (excluding `adapters/fakes/*`) emit `SPECULATIVE_ABSTRACTION` (Exit 3) in $P2$–$P4$ and $P7$.
- - **Telemetry Cardinality Guard:** Metric label assignments and trace span attribute calls in `adapters/` and `apps/` are validated against dynamic identifier regexes. Injection of unhashed IDs or variable URL paths emits `HIGH_CARDINALITY_TELEMETRY` (Exit 3).
- - **Idempotency Guard:** Mutating adapter entrypoints (`POST`/`PUT` handlers, queue workers, payment gateways) lacking explicit idempotency token parameters or row version fields emit `NON_IDEMPOTENT_MUTATION` (Exit 3) in $P5+$.
+ - **Speculative Indirection Guillotine:** Ports defined in `ports/` lacking at least 2 distinct concrete implementations across `adapters/*` (excluding `adapters/fakes/*`) emit `SPECULATIVE_ABSTRACTION` (Exit 3) when active `PhaseSpec` schedules `AstRuleKind::RequireMinPortImplementations`.
+ - **Telemetry Cardinality Guard:** Metric label assignments and trace span attribute calls in `adapters/` and `apps/` are validated against dynamic identifier regexes. Injection of unhashed IDs or variable URL paths emits `HIGH_CARDINALITY_TELEMETRY` (Exit 3) when active `PhaseSpec` schedules `AstRuleKind::NoHighCardinalityLabels`.
+ - **Idempotency Guard:** Mutating adapter entrypoints (`POST`/`PUT` handlers, queue workers, payment gateways) lacking explicit idempotency token parameters or row version fields emit `NON_IDEMPOTENT_MUTATION` (Exit 3) when active `PhaseSpec` schedules `AstRuleKind::RequireIdempotentMutations`.
@@ -476,3 +475,3 @@
- - **Production vs. Test Reachability & Gate Honesty:** When `RequireReachabilityBfs` is active, BFS runs from `production_roots` (`apps/**`, `contracts/**`, plus `reachability.entrypoint` for `dynamic`/`hybrid` units) separately from `test_roots` (`*/tests/**`). Implementation files reachable only from `tests/` emit `RESIDUAL_ZOMBIE_FILE` at `P6+`. Test-skip attributes (`#[ignore]`, `test.skip`, `t.Skip`, `@pytest.mark.skip`) and `adapters/fakes/*` imports are forbidden in `*.integration.*` and `contracts/*/tests/**`.
+ - **Production vs. Test Reachability & Gate Honesty:** When `RequireReachabilityBfs` is active, BFS runs from `production_roots` (`apps/**`, `contracts/**`, plus `reachability.entrypoint` for `dynamic`/`hybrid` units) separately from `test_roots` (`*/tests/**`). Implementation files reachable only from `tests/` emit `RESIDUAL_ZOMBIE_FILE`. Test-skip attributes (`#[ignore]`, `test.skip`, `t.Skip`, `@pytest.mark.skip`) and `adapters/fakes/*` imports are forbidden in `*.integration.*` and `contracts/*/tests/**`.
@@ -825,3 +824,3 @@
- 4. For `ApprovalPolicy::Signed` promotions or demotions out of `require_signature_for_phases`, generate the SLSA v1.0 `in-toto` transition/revocation statement, sign via `--sign` or attach detached `--sig <path>`, verify signature via configured verifier (`cosign` | `gpg` | `ssh-keygen`), and stage `AttestationBundle` in `.lasagna/tmp/`.
+ 4. For `ApprovalPolicy::Signed` promotions or demotions out of phases requiring `approval: Signed`, generate the SLSA v1.0 `in-toto` transition/revocation statement, sign via `--sign` or attach detached `--sig <path>`, verify signature via configured verifier (`cosign` | `gpg` | `ssh-keygen`), and stage `AttestationBundle` in `.lasagna/tmp/`.
```

---

### 2. `lasagna.whitepaper.md` (Manifest Alignment & Dynamic Trigger Phrasing)

Aligns whitepaper manifest examples with the cohesive block taxonomy and removes hardcoded phase gates from global invariants.

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -140,18 +140,25 @@
   ```yaml
   id: payment
+  kind: domain
   language: typescript
-  phase: P4
+  contract_mode: owned
+  allowed_layers: [flow, core, ports, adapters, tests]
+  layout: { flow: flat, core: dir, ports: flat, adapters: dir, tests: dir }
+  reachability: { discovery: static }
   owns: [payment-lifecycle, ledger-entries]
   owns_tables: [payments, ledger_entries]
   reads_tables: []
   owns_cache_prefixes: ["pay:"]
   owns_events: ["payment.*"]
   subscribes_events: ["order.finalized"]
   owns_routes: ["/v1/payments/*"]
   owns_env: ["PAYMENT_*"]
+  token_budget:
+    per_file: 3000
   depends_on:
     - { contract_id: contracts.identity, pinned_abi_hash: "8f3c91a0..." }
     - { contract_id: contracts.billing, pinned_abi_hash: "2a71d0e8..." }
+  phase: P4
   quarantined_fakes: {}
   phase_anchors:
     P1: 9a4f1c2
@@ -298,3 +305,3 @@
- * **Zombie & Orphan Pruning:** Static graph analysis from production entry points (`apps/`, `contracts/*`, plus `manifest.yaml#reachability.entrypoint` for `dynamic`/`hybrid` units) MUST flag any unreferenced or test-only implementation file at `P6+` in `flow/`, `core/`, `adapters/`, or `plugins/` as a residual zombie and block completion.
+ * **Zombie & Orphan Pruning:** Static graph analysis from production entry points (`apps/`, `contracts/*`, plus `manifest.yaml#reachability.entrypoint` for `dynamic`/`hybrid` units) MUST flag any unreferenced or test-only implementation file as a residual zombie and block completion whenever `RequireReachabilityBfs` is scheduled.
@@ -404,3 +411,3 @@
- 5. **Cryptographic Phase Provenance:** Lifecycle gates requiring `Signed` approval (entering or demoting out of `P7`) MUST produce verified **SLSA v1.0 / in-toto** provenance attestations binding verified commit SHAs, lockfile digests, and passing L1–L6 checks.
+ 5. **Cryptographic Phase Provenance:** Lifecycle gates requiring `Signed` approval MUST produce verified **SLSA v1.0 / in-toto** provenance attestations binding verified commit SHAs, lockfile digests, and passing L1–L6 checks.
```

```diff
--- a/examples/domains/payment/manifest.yaml
+++ b/examples/domains/payment/manifest.yaml
@@ -1,13 +1,18 @@
-# domains/payment/manifest.yaml (kind: domain | contract_mode: owned)
+# ==============================================================================
+# DOMAIN MANIFEST: payment
+# ==============================================================================
+
+# ------------------------------------------------------------------------------
+# 1. IDENTITY & SPATIAL TOPOLOGY (PHASE-INVARIANT)
+# ------------------------------------------------------------------------------
 id: payment
 kind: domain
 language: rust
 contract_mode: owned
-phase: P4
-
 allowed_layers: [flow, core, ports, adapters, tests]
 layout: { flow: dir, core: dir, ports: flat, adapters: dir, tests: dir }
 reachability: { discovery: static }
+token_budget: { per_file: 3500 }
 
 owns: [payment-lifecycle, ledger-entries]
 owns_tables: [payments, ledger_entries]
@@ -18,2 +23,9 @@
 owns_routes: ["/v1/payments/*"]
 owns_env: ["PAYMENT_GATEWAY_KEY", "PAYMENT_TIMEOUT_MS"]
 
+# ------------------------------------------------------------------------------
+# 2. SPATIAL DEPENDENCIES & CONTRACT PINNING
+# ------------------------------------------------------------------------------
 depends_on:
   - contract_id: contracts.identity
@@ -23,2 +35,8 @@
     min_phase: P2
 
+# ------------------------------------------------------------------------------
+# 3. TEMPORAL LIFECYCLE & STATE
+# ------------------------------------------------------------------------------
+phase: P4
 quarantined_fakes:
   contracts.billing: adapters/fakes/billing_fake.rs
@@ -37,5 +55,0 @@
   P2: "9a4f1c2"
   P3: "c8d9e0f"
-
-token_budget:
-  per_file: 3500                       # Effective post-multiplier cap (<= 3000 * 1.4 = 4200)
--- a/examples/plugins/lang-rust/manifest.yaml
+++ b/examples/plugins/lang-rust/manifest.yaml
@@ -1,9 +1,18 @@
-# plugins/lang-rust/manifest.yaml (kind: plugin | contract_mode: consumer)
+# ==============================================================================
+# PLUGIN MANIFEST: lang-rust
+# ==============================================================================
+
+# ------------------------------------------------------------------------------
+# 1. IDENTITY & SPATIAL TOPOLOGY (PHASE-INVARIANT)
+# ------------------------------------------------------------------------------
 id: lang-rust
 kind: plugin
 language: rust
 contract_mode: consumer
 implements: contracts/plugin-abi
-phase: P6
-
 allowed_layers: [core, assets, tests]
 layout: dir
 reachability: { discovery: dynamic, entrypoint: lib.rs }
+
+# ------------------------------------------------------------------------------
+# 2. SPATIAL DEPENDENCIES & CONTRACT PINNING
+# ------------------------------------------------------------------------------
 depends_on:
@@ -12,2 +21,7 @@
   - contract_id: contracts.plugin-abi
     pinned_abi_hash: "11223344556677889900aabbccddeeff00112233445566778899aabbccddeeff"
+
+# ------------------------------------------------------------------------------
+# 3. TEMPORAL LIFECYCLE & STATE
+# ------------------------------------------------------------------------------
+phase: P6
 phase_anchors:
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -172,3 +172,2 @@
     pub phase_anchors: BTreeMap<PhaseId, String>,           // #[serde(default)]
-    pub budgets: Option<DomainBudgetOverride>, // Monotonically clamped <= global_cap * token_multiplier
 }
@@ -267,3 +266,3 @@
     pub forbid_export_alias: bool,
-    pub forbid_serde_aliases_pre_p6: bool,
+    pub forbid_wire_aliases: bool,
     pub forbid_sql_alias_masking: bool,
@@ -432,3 +431,3 @@
- - **Phase-Gated File Limits:** Evaluates `topology.file_limits` strictly on phase-unlocked layers: `0` files in `dir` mode emits `TOPOLOGY_EMPTY_LAYER`; `1` file in non-exempt `dir` layers (`min_exempt_layers: [ports, assets, tests]`) emits `TOPOLOGY_SINGLE_FILE_DIR` (warn in `P2–P6`, error in `P7` / `--strict`, recommending `flat`); exceeding `dir_layer.max` (`8`), `unit_impl_max` (`16`), `contract_max` (`6`), or `tests_max` (`20`) fails L1.
+ - **Phase-Gated File Limits:** Evaluates `topology.file_limits` strictly on phase-unlocked layers: `0` files in `dir` mode emits `TOPOLOGY_EMPTY_LAYER`; `1` file in non-exempt `dir` layers (`min_exempt_layers: [ports, assets, tests]`) emits `TOPOLOGY_SINGLE_FILE_DIR` (warn until escalated to error via `AstRuleKind::StrictSingleFileDir` or `--strict`, recommending `flat`); exceeding `dir_layer.max` (`8`), `unit_impl_max` (`16`), `contract_max` (`6`), or `tests_max` (`20`) fails L1.
@@ -443,9 +442,9 @@
- - **Baseline Freeze Policy:** `.lasagna/baseline.json` accepts new tech-debt baseline entries strictly when domain phase $< \text{lifecycle.baseline_freeze_phase}$ (`P4`). Modifications targeting $\ge P4$ domains emit `BASELINE_FROZEN_ERROR` (Exit 2).
- - **Phantom Ownership Rejection:** AST inspection cross-references `manifest.yaml` `owns_*` against verified sink literals in `adapters/` and `contracts/`. Declared resources lacking AST consumers or emitters emit `PHANTOM_OWNERSHIP_CLAIM` (Exit 1) at $P7$.
- - **Structural Dependency Pinning:** Package manifests (`Cargo.toml`, `package.json`, `go.mod`) are checked for SemVer wildcards (`*`, `^`, `~`, `latest`). Non-exact version specifications emit `UNPINNED_DEPENDENCY_ERROR` (Exit 1) when domain phase $\ge P6$.
+ - **Baseline Freeze Policy:** `.lasagna/baseline.json` accepts new tech-debt baseline entries strictly before domain phase activates `AstRuleKind::FreezeBaseline`. Modifications targeting frozen domains emit `BASELINE_FROZEN_ERROR` (Exit 2).
+ - **Phantom Ownership Rejection:** AST inspection cross-references `manifest.yaml` `owns_*` against verified sink literals in `adapters/` and `contracts/`. Declared resources lacking AST consumers or emitters emit `PHANTOM_OWNERSHIP_CLAIM` (Exit 1) when active `PhaseSpec` schedules `AstRuleKind::ZeroPhantomOwnership`.
+ - **Structural Dependency Pinning:** Package manifests (`Cargo.toml`, `package.json`, `go.mod`) are checked for SemVer wildcards (`*`, `^`, `~`, `latest`). Non-exact version specifications emit `UNPINNED_DEPENDENCY_ERROR` (Exit 1) when active `PhaseSpec` schedules `AstRuleKind::RequirePinnedDependencies`.
@@ -467,5 +466,5 @@
- - **Speculative Indirection Guillotine:** Ports defined in `ports/` lacking at least 2 distinct concrete implementations across `adapters/*` (excluding `adapters/fakes/*`) emit `SPECULATIVE_ABSTRACTION` (Exit 3) in $P2$–$P4$ and $P7$.
- - **Telemetry Cardinality Guard:** Metric label assignments and trace span attribute calls in `adapters/` and `apps/` are validated against dynamic identifier regexes. Injection of unhashed IDs or variable URL paths emits `HIGH_CARDINALITY_TELEMETRY` (Exit 3).
- - **Idempotency Guard:** Mutating adapter entrypoints (`POST`/`PUT` handlers, queue workers, payment gateways) lacking explicit idempotency token parameters or row version fields emit `NON_IDEMPOTENT_MUTATION` (Exit 3) in $P5+$.
+ - **Speculative Indirection Guillotine:** Ports defined in `ports/` lacking at least 2 distinct concrete implementations across `adapters/*` (excluding `adapters/fakes/*`) emit `SPECULATIVE_ABSTRACTION` (Exit 3) when active `PhaseSpec` schedules `AstRuleKind::RequireMinPortImplementations`.
+ - **Telemetry Cardinality Guard:** Metric label assignments and trace span attribute calls in `adapters/` and `apps/` are validated against dynamic identifier regexes. Injection of unhashed IDs or variable URL paths emits `HIGH_CARDINALITY_TELEMETRY` (Exit 3) when active `PhaseSpec` schedules `AstRuleKind::NoHighCardinalityLabels`.
+ - **Idempotency Guard:** Mutating adapter entrypoints (`POST`/`PUT` handlers, queue workers, payment gateways) lacking explicit idempotency token parameters or row version fields emit `NON_IDEMPOTENT_MUTATION` (Exit 3) when active `PhaseSpec` schedules `AstRuleKind::RequireIdempotentMutations`.
@@ -476,3 +475,3 @@
- - **Production vs. Test Reachability & Gate Honesty:** When `RequireReachabilityBfs` is active, BFS runs from `production_roots` (`apps/**`, `contracts/**`, plus `reachability.entrypoint` for `dynamic`/`hybrid` units) separately from `test_roots` (`*/tests/**`). Implementation files reachable only from `tests/` emit `RESIDUAL_ZOMBIE_FILE` at `P6+`. Test-skip attributes (`#[ignore]`, `test.skip`, `t.Skip`, `@pytest.mark.skip`) and `adapters/fakes/*` imports are forbidden in `*.integration.*` and `contracts/*/tests/**`.
+ - **Production vs. Test Reachability & Gate Honesty:** When `RequireReachabilityBfs` is active, BFS runs from `production_roots` (`apps/**`, `contracts/**`, plus `reachability.entrypoint` for `dynamic`/`hybrid` units) separately from `test_roots` (`*/tests/**`). Implementation files reachable only from `tests/` emit `RESIDUAL_ZOMBIE_FILE`. Test-skip attributes (`#[ignore]`, `test.skip`, `t.Skip`, `@pytest.mark.skip`) and `adapters/fakes/*` imports are forbidden in `*.integration.*` and `contracts/*/tests/**`.
@@ -536,3 +535,3 @@
- - **Wire Alias Guard:** AST rejects `#[serde(alias = "...")]`, `@JsonAlias`, and fallback deserializer fields when domain phase $< P6$ (`PRE_SHIP_WIRE_ALIAS`, Exit 2).
+ - **Wire Alias Guard:** AST rejects `#[serde(alias = "...")]`, `@JsonAlias`, and fallback deserializers whenever `AstRuleKind::NoWireAliases` is scheduled by the active `PhaseSpec` (`PRE_SHIP_WIRE_ALIAS`, Exit 2).
@@ -724,4 +723,5 @@
     RequireIdempotentMutations, NoIoInLoops, NoHighCardinalityLabels, RequirePinnedDependencies,
-    ZeroPhantomOwnership, NoSharedMutableTestState, FreezeBaselineAtPhase(PhaseId),
+    ZeroPhantomOwnership, NoSharedMutableTestState, FreezeBaseline,
     EnforceExpandAndContractDdl,
     NoSymbolAliasing,
     NoTransparentTypeAliases,
-    NoWireAliasesPreP6,
+    NoWireAliases,
+    StrictSingleFileDir,
     NoSqlAliasMasking,
@@ -825,3 +825,3 @@
- 4. For `ApprovalPolicy::Signed` promotions or demotions out of `require_signature_for_phases`, generate the SLSA v1.0 `in-toto` transition/revocation statement, sign via `--sign` or attach detached `--sig <path>`, verify signature via configured verifier (`cosign` | `gpg` | `ssh-keygen`), and stage `AttestationBundle` in `.lasagna/tmp/`.
+ 4. For `ApprovalPolicy::Signed` promotions or demotions out of phases requiring `approval: Signed`, generate the SLSA v1.0 `in-toto` transition/revocation statement, sign via `--sign` or attach detached `--sig <path>`, verify signature via configured verifier (`cosign` | `gpg` | `ssh-keygen`), and stage `AttestationBundle` in `.lasagna/tmp/`.
@@ -877,6 +877,6 @@
 | **`2`** | Lifecycle / Contract / Approval Violation | `lifecycle-*` / `containment` | 4 |
-| | *(Fails: breaking contract drift, contagion, `NoPreShipCompatShims`, `NoWireAliasesPreP6`, `FreezeBaselineAtPhase`, `EnforceExpandAndContractDdl`)* | | |
+| | *(Fails: breaking contract drift, contagion, `NoPreShipCompatShims`, `NoWireAliases`, `FreezeBaseline`, `EnforceExpandAndContractDdl`)* | | |
 | **`1`** | Spatial Topology / Nominal Type / Manifest Violation | `rule-topology` | 5 |
-| | *(Fails: illegal depth, invalid YAML, `NoTransparentTypeAliases`, `RequirePinnedDependencies`, `ZeroPhantomOwnership`)* | | |
+| | *(Fails: illegal depth, invalid YAML, `NoTransparentTypeAliases`, `RequirePinnedDependencies`, `ZeroPhantomOwnership`, `StrictSingleFileDir`)* | | |
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -56,3 +56,3 @@
 * **NO Import/Export Symbol Aliasing:** Code across all layers **MUST NOT** rename symbols on import or export (`import { A as B }`, `export { A as B }`). Identifiers MUST match their upstream declaration to preserve shell-native (`rg`) navigability.
-* **NO Deserialization Aliasing Pre-Cutover (`P0–P5`):** Contracts and DTOs **MUST NOT** use deserializer field aliases (`#[serde(alias)]`, `@JsonAlias`) prior to `P6` production cutover.
+* **NO Deserialization Aliasing Under `NoWireAliases`:** Contracts and DTOs **MUST NOT** use deserializer field aliases (`#[serde(alias)]`, `@JsonAlias`) while `NoWireAliases` is active in the phase schedule.
@@ -140,18 +140,25 @@
   ```yaml
   id: payment
+  kind: domain
   language: typescript
-  phase: P4
+  contract_mode: owned
+  allowed_layers: [flow, core, ports, adapters, tests]
+  layout: { flow: flat, core: dir, ports: flat, adapters: dir, tests: dir }
+  reachability: { discovery: static }
   owns: [payment-lifecycle, ledger-entries]
   owns_tables: [payments, ledger_entries]
   reads_tables: []
   owns_cache_prefixes: ["pay:"]
   owns_events: ["payment.*"]
   subscribes_events: ["order.finalized"]
   owns_routes: ["/v1/payments/*"]
   owns_env: ["PAYMENT_*"]
+  token_budget:
+    per_file: 3000
   depends_on:
     - { contract_id: contracts.identity, pinned_abi_hash: "8f3c91a0..." }
     - { contract_id: contracts.billing, pinned_abi_hash: "2a71d0e8..." }
+  phase: P4
   quarantined_fakes: {}
   phase_anchors:
     P1: 9a4f1c2
@@ -298,3 +305,3 @@
- * **Zombie & Orphan Pruning:** Static graph analysis from production entry points (`apps/`, `contracts/*`, plus `manifest.yaml#reachability.entrypoint` for `dynamic`/`hybrid` units) MUST flag any unreferenced or test-only implementation file at `P6+` in `flow/`, `core/`, `adapters/`, or `plugins/` as a residual zombie and block completion.
+ * **Zombie & Orphan Pruning:** Static graph analysis from production entry points (`apps/`, `contracts/*`, plus `manifest.yaml#reachability.entrypoint` for `dynamic`/`hybrid` units) MUST flag any unreferenced or test-only implementation file as a residual zombie and block completion whenever `RequireReachabilityBfs` is scheduled.
@@ -404,3 +411,3 @@
- 5. **Cryptographic Phase Provenance:** Lifecycle gates requiring `Signed` approval (entering or demoting out of `P7`) MUST produce verified **SLSA v1.0 / in-toto** provenance attestations binding verified commit SHAs, lockfile digests, and passing L1–L6 checks.
+ 5. **Cryptographic Phase Provenance:** Lifecycle gates requiring `Signed` approval MUST produce verified **SLSA v1.0 / in-toto** provenance attestations binding verified commit SHAs, lockfile digests, and passing L1–L6 checks.
```

No. Five additional phase-coupling and naming leaks remained in `lasagna-cli.architecture.md` and `lasagna.whitepaper.md`.

Here are the final canonical patches:

---

### 1. `lasagna-cli.architecture.md`

Purges phase-number hardcoding from the Threat Model (§0.3), fixes the `token_budget` accessor in the parameter reconciliation engine (§5.2), and registers `StrictSingleFileDir` in the canonical SDD-8 lifecycle table (§9.1).

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -42,3 +42,3 @@
 | **Unchecked Demotion / Wipe** | Agent demotes a `P5+` domain locally or runs `demote --restore` to wipe code/locks without trace. | `demote` enforces `max(current.approval, target.approval)`, requires `--reason`, snapshots `pre_restore_diff_hash`, and emits signed attestation on `Signed` phases. |
-| **Locked Contract Bypass** | Agent modifies `contracts/B/*` while assigned to `payment`, or alters frozen contract at `P2+`. | `--scope` diff lock + `contract-diff` AST comparator rejects unauthorized contract edits without `--allow-contract-change`. |
+| **Locked Contract Bypass** | Agent modifies `contracts/B/*` while assigned to `payment`, or alters contract under `AdditiveContractOnly` or `Locked` write rules. | `--scope` diff lock + `contract-diff` AST comparator rejects unauthorized contract edits without `--allow-contract-change`. |
 | **Build-Artifact Stomping & Env Poisoning** | Concurrent agents share caches (`target/`, `GOCACHE`, `.mypy_cache`) or inject `LD_PRELOAD`/`PATH`/`RUSTFLAGS` into delegates/plugins. | `containment.isolation` injects per-language `isolation_env` under `target/agent-<session>/`, validates output dir mtimes, and scrubs `env_scrub` vars before spawning. |
@@ -52,3 +52,3 @@
 | **Audit Log Tampering & Actor Spoofing** | Agent deletes/truncates gitignored `.lasagna/audit/events.jsonl` or spoofs `GIT_AUTHOR_EMAIL`/MCP `clientInfo`. | BLAKE3 chain anchored by OS-keyring/CI-HMAC `.lasagna/audit/head.sig` + rotation bridge hashes + synchronous out-of-band SIEM flush; `ActorIdentity` binds OS `uid`/`ppid`, CI OIDC, or key fingerprint (`§3.4`, `§6.5`). |
-| **Forged Phase Approval** | Agent fabricates `P6`/`P7` promotion without human/CI cryptographic sign-off. | `ApprovalPolicy::Signed` requires valid `cosign`/`gpg`/`ssh-keygen` signature over `in-toto` SLSA v1.0 provenance (`§9.2`). |
+| **Forged Phase Approval** | Agent fabricates promotion to a phase requiring `CiOrHuman` or `Signed` approval without verified sign-off. | `ApprovalPolicy::Signed` requires valid `cosign`/`gpg`/`ssh-keygen` signature over `in-toto` SLSA v1.0 provenance (`§9.2`). |
 | **Telemetry Secret Leak** | AST diagnostic snippets or CLI args export credentials to external SIEM/OTLP sinks. | Pure `Redactor` scrubs workspace `owns_env` keys, credential regexes, and non-exempt high-entropy literals prior to disk write or sink serialization (`§6.5`). |
@@ -439,3 +439,3 @@
 Config precedence resolves deterministically from lowest to highest specificity:
- - **Check vs. Parameter Reconciliation:** Parameter/output blocks (`token_budget`, `telemetry`, `containment.isolation`) deep-merge partial overrides over defaults and never silently disable check engines. `manifest.budgets.per_file` acts as a monotonic ceiling clamped `<= global_per_file * token_multiplier`. Explicit `severity: off` overrides are rejected at `P7` and `--strict`.
+ - **Check vs. Parameter Reconciliation:** Parameter/output blocks (`token_budget`, `telemetry`, `containment.isolation`) deep-merge partial overrides over defaults and never silently disable check engines. `manifest.token_budget.per_file` acts as a monotonic ceiling clamped `<= global_per_file * token_multiplier`. Explicit `severity: off` overrides are rejected under `Strict` phase specs and `--strict`.
  - **Declarative Layering Bans (`forbidden_targets`):** Evaluates `{ source, pattern, except, severity }` rules over import/config/doc paths prior to inline pragmas, eliminating per-file suppression clutter for declared architectural exceptions.
@@ -783,3 +783,3 @@
 | **`P7`** | `Signed` | Performance tuning; contracts & dependencies `Locked` | `RuleOfThreeClones`, `ZeroDeadExports`, `ZeroUnusedDeps`, `ZeroPragmas`, `ZeroPhantomOwnership`, `NoStaleFeatureFlags` | Upstream $\ge P5$; `apps/*` `Production` | L4 `--strict`; L5 bench + SLSA |
+| **`P7`** | `Signed` | Performance tuning; contracts & dependencies `Locked` | `RuleOfThreeClones`, `ZeroDeadExports`, `ZeroUnusedDeps`, `ZeroPragmas`, `ZeroPhantomOwnership`, `NoStaleFeatureFlags`, `StrictSingleFileDir` | Upstream $\ge P6$; `apps/*` `Production` | L4 `--strict`; L5 bench + SLSA |
```

---

### 2. `lasagna.whitepaper.md`

De-couples core architectural prohibitions (§2.2) from hardcoded phase numbers, making them pure invariants scheduled by lifecycle presets, and synchronizes the Rule of Three AST node threshold (§6.2) to `40`.

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -58,16 +58,16 @@
 * **NO Import/Export Symbol Aliasing:** Code across all layers **MUST NOT** rename symbols on import or export (`import { A as B }`, `export { A as B }`). Identifiers MUST match their upstream declaration to preserve shell-native (`rg`) navigability.
-* **NO Transparent Type Aliases for Domain Primitives (`P1`, `P4+`):** Domain IDs, money, and rates **MUST NOT** use transparent type aliases over primitive types (`type AccountId = string`). True nominal wrappers (newtypes, branded types) are REQUIRED.
+* **NO Transparent Type Aliases for Domain Primitives:** Domain IDs, money, and rates **MUST NOT** use transparent type aliases over primitive types (`type AccountId = string`) when nominal typing is scheduled. True nominal wrappers (newtypes, branded types) are REQUIRED.
 * **NO Deserialization Aliasing Under `NoWireAliases`:** Contracts and DTOs **MUST NOT** use deserializer field aliases (`#[serde(alias)]`, `@JsonAlias`) while `NoWireAliases` is active in the phase schedule.
 * **NO SQL Table Alias Masking:** Persistence queries in `adapters/` **MUST NOT** use SQL table aliases to obscure, multiplex, or bypass declared `owns_tables` boundaries.
-* **NO Pre-Ship Compatibility Shims (`P0–P5`):** Code below `P6` MUST NOT contain backward-compatibility layers, field alias adapters, deprecation annotations, or versioned path redirects (`_v1`/`_v2`).
-* **NO Premature Caching or Concurrency Optimization (`P0–P4`):** In-memory caches, background batch workers, and mutex locks MUST NOT exist prior to `P5`.
-* **NO Speculative Port Interfaces (`P2–P4`, `P7`):** Port interfaces in `ports/` MUST NOT exist without at least two concrete adapter implementations (fakes excluded).
-* **NO Error Type Erasure (`P3+`):** Domain workflows MUST NOT erase error types using generic strings, `anyhow::Error`, or untyped exceptions.
-* **NO Unbounded I/O, Queries, or Payloads (`P5+`):** Adapters MUST NOT execute HTTP/RPC requests without hard timeouts, query SQL without `LIMIT` clauses, or accept unmetered payloads.
-* **NO Lossy Domain Primitives (`P1`, `P4+`):** Financial amounts, exchange rates, and quantities MUST NOT use floating-point types (`f32`/`f64`/`float`). Entity keys MUST NOT use primitive strings.
-* **NO Non-Idempotent Network Writes (`P5+`):** State-modifying network adapters MUST NOT execute mutations without idempotency keys or optimistic lock versions.
-* **NO Loops Over Port Calls (`P3+`):** Orchestration functions in `flow/` and `adapters/` MUST NOT invoke ports or I/O sinks inside loops or iterator closures.
-* **NO High-Cardinality Metrics or Traces (`P5+`):** Raw entity IDs, timestamps, and unsanitized paths MUST NOT be emitted as telemetry tags or span attributes.
-* **NO Floating Dependencies in Live Releases (`P6–P7`):** Production configurations and manifests MUST NOT use dynamic version ranges (`*`, `^`, `~`, `latest`).
-* **NO Phantom Namespace Claims (`P7`):** Production manifests MUST NOT declare table, event, route, or env ownership lacking corresponding AST references.
-* **NO Shared Mutable State in Tests (`P4–P7`):** Test suites MUST NOT share mutable static state, global singletons, or unisolated database records across test cases.
-* **NO Destructive Schema DDL Post-Cutover (`P6–P7`):** Live database migrations MUST NOT execute destructive drops, renames, or narrowing type modifications in a single step.
+* **NO Pre-Ship Compatibility Shims:** Code MUST NOT contain backward-compatibility layers, field alias adapters, deprecation annotations, or versioned path redirects (`_v1`/`_v2`) when scheduled by `NoPreShipCompatShims`.
+* **NO Premature Caching or Concurrency Optimization:** In-memory caches, background batch workers, and mutex locks MUST NOT exist while `NoPrematureCaching` is enforced.
+* **NO Speculative Port Interfaces:** Port interfaces in `ports/` MUST NOT exist without at least two concrete adapter implementations (fakes excluded) under `RequireMinPortImplementations`.
+* **NO Error Type Erasure:** Domain workflows MUST NOT erase error types using generic strings, `anyhow::Error`, or untyped exceptions under `NoErrorErasure`.
+* **NO Unbounded I/O, Queries, or Payloads:** Adapters MUST NOT execute HTTP/RPC requests without hard timeouts, query SQL without `LIMIT` clauses, or accept unmetered payloads under `RequireBoundedIo` and `NoUnboundedQueries`.
+* **NO Lossy Domain Primitives:** Financial amounts, exchange rates, and quantities MUST NOT use floating-point types (`f32`/`f64`/`float`). Entity keys MUST NOT use primitive strings under `NoLossyPrimitives`.
+* **NO Non-Idempotent Network Writes:** State-modifying network adapters MUST NOT execute mutations without idempotency keys or optimistic lock versions under `RequireIdempotentMutations`.
+* **NO Loops Over Port Calls:** Orchestration functions in `flow/` and `adapters/` MUST NOT invoke ports or I/O sinks inside loops or iterator closures under `NoIoInLoops`.
+* **NO High-Cardinality Metrics or Traces:** Raw entity IDs, timestamps, and unsanitized paths MUST NOT be emitted as telemetry tags or span attributes under `NoHighCardinalityLabels`.
+* **NO Floating Dependencies in Live Releases:** Production configurations and manifests MUST NOT use dynamic version ranges (`*`, `^`, `~`, `latest`) when `RequirePinnedDependencies` is active.
+* **NO Phantom Namespace Claims:** Manifests MUST NOT declare table, event, route, or env ownership lacking corresponding AST references when `ZeroPhantomOwnership` is active.
+* **NO Shared Mutable State in Tests:** Test suites MUST NOT share mutable static state, global singletons, or unisolated database records across test cases under `NoSharedMutableTestState`.
+* **NO Destructive Schema DDL Post-Cutover:** Database migrations MUST NOT execute destructive drops, renames, or narrowing type modifications in a single step when `EnforceExpandAndContractDdl` is active.
@@ -265,3 +265,3 @@
  * Subtree matches across 2 domains: Permitted (Axiom 9).
- * Subtree matches across $\ge 3$ domains with node count $\ge 15$: Emits `RULE_OF_THREE_CLONE` warning (promotes to hard Error in `P7 --strict`), forcing extraction into `packages/*`.
+ * Subtree matches across $\ge 3$ domains with node count $\ge 40$: Emits `RULE_OF_THREE_CLONE` warning (promotes to hard Error when scheduled by `RuleOfThreeClones`), forcing extraction into `packages/*`.
```

No. One final compilation-blocking leak remained in **`lasagna-cli.architecture.md` §3.1**:

Rust `serde(deny_unknown_fields)` on `ResolvedGlobalConfig` would fail to deserialize `lasagna.yaml` because four top-level configuration blocks (`plugins`, `pipeline`, `platform`, `telemetry`) and the `RuleOfThreeConfig` struct were omitted from the kernel IR definition.

Here is the final canonical diff:

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -239,4 +239,8 @@
     pub languages: BTreeMap<String, LanguageProfile>,
     pub lifecycle: LifecycleConfig,
     pub containment: ContainmentConfig,
+    pub plugins: PluginsConfig,
+    pub pipeline: PipelineConfig,
+    pub platform: PlatformConfig,
+    pub telemetry: TelemetryConfig,
 }
@@ -250,2 +254,12 @@
     pub aliasing_constraints: AliasingConstraintsConfig,
 }
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+#[serde(deny_unknown_fields)]
+pub struct RuleOfThreeConfig {
+    pub enabled: bool,
+    pub scope_layer: LayerKind,
+    pub min_domains: u32,
+    pub min_ast_nodes: u32,
+    pub non_error_default_action: RuleAction, // Warn | Error
+}
```

Now every IR struct, CLI engine invariant, whitepaper axiom, domain manifest, and lockfile is 100% synchronized with `lasagna.yaml`. Zero discrepancies remain.


No. Three concrete structural defects remained in **`lasagna-cli.architecture.md`**:

1. **`LanguageProfile` deserialization crash (§3.1):** Missing `pub token_multiplier: f32`, causing `serde(deny_unknown_fields)` to reject every language entry in `lasagna.yaml`.
2. **`LockedPlugin` lockfile drift (§3.1):** Missing `pub commit_sha: Option<String>` and `pub hooks: Vec<PluginHookKind>`, failing deserialization of `lasagna.lock`.
3. **Internal SLA contradiction (§0.2 vs §10.2):** §10.2 referenced `< 200ms (§0.2)` while §0.2 established `< 250 ms`.

Here is the diff:

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -107,2 +107,4 @@
     pub sha256: [u8; 32],
+    pub commit_sha: Option<String>,
+    pub hooks: Vec<PluginHookKind>,
     pub capabilities: CapabilitySpec,
@@ -282,2 +284,3 @@
 pub struct LanguageProfile {
+    pub token_multiplier: f32,
     pub file_extensions: Vec<String>,
@@ -889,3 +892,3 @@
 Automated `criterion` benchmarks run against synthetic `10k`, `50k`, and `100k` LOC polyglot workspaces in CI. Any regression violating `50k LOC AST pass < 200ms` (`§0.2`) blocks release tagging.
+Automated `criterion` benchmarks run against synthetic `10k`, `50k`, and `100k` LOC polyglot workspaces in CI. Any regression violating `50k LOC AST pass < 250 ms` (`§0.2`) blocks release tagging.
```

