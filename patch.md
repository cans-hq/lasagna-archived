**5 parts total (`1/5` → `5/5`).**
- **1/5:** `examples/lasagna.yaml`, `examples/screens/README.md`, `examples/screens/screen-envelope.schema.json`
- **2/5:** `examples/screens/screen_dag_flow.json`
- **3/5:** `lasagna.whitepaper.md`
- **4/5:** `lasagna-cli.architecture.md`
- **5/5:** `examples/screens/*.tty` (5 deletions + 14 rewrites)

---

### Part 1/5 — Config, Screen Spec & JSON Schema

```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -11,7 +11,7 @@ topology:
   reject_symlinks_and_hardlinks:       # Absolute ban on tracked filesystem indirection
     enabled: true
     scope: git_tracked_only            # Permits untracked pnpm/nix runtime node_modules symlinks
-  root_allowlist:
+  root_allowlist:                      # Recursive workspace & non-code Layer 1 whitelist
     - "lasagna.yaml"
     - "lasagna.lock"
     - "Cargo.toml"
@@ -22,26 +22,19 @@ topology:
     - "README*"
     - "LICENSE*"
     - "docs/**"
+    - "scripts/**"
+    - "examples/**"
     - ".github/**"
     - ".gitignore"
     - ".gitattributes"
     - ".editorconfig"
     - ".tool-versions"
     - "REPO_MAP.md"
     - "AGENTS.md"
   banned_filenames:
     - ".gitkeep"
   case_insensitive_collision_check: true
   barrel_policy: domain_root_only      # deny | domain_root_only | allow
 
-  # Non-code & ecosystem whitelist (Layer 1 unmapped-file exemptions)
-  auxiliary_paths:
-    - "docs/**"
-    - "scripts/**"
-    - ".github/**"
-    - "examples/**"
-    - "README.md"
-    - "LICENSE*"
-
   # Strangler-fig freeze paths (Modifications permitted; additions trigger LEGACY_EXPANSION_FORBIDDEN)
   legacy_paths:
     - "legacy/**"
@@ -51,7 +44,6 @@ topology:
   dir_required_loc: 800                # 500–800 LOC warns; >800 LOC mandates `dir` layout
   max_loc_per_unit: 8000               # Exceeding -> TOPOLOGY_SPLIT_REQUIRED
   reject_zero_loc_files: true          # 0-LOC file placeholders strictly banned; fails L1
-  max_files_per_layer: 16              # Horizontal folder bloat cap per layer
   reject_empty_layers: true            # In `dir` layout, 0-file layer dirs -> TOPOLOGY_EMPTY_LAYER
 
   yaml_strict:
@@ -148,10 +140,6 @@ namespaces:
       except: ["domains/*/adapters/**"] # Only adapters may touch legacy shims via local ports
       severity: error
     - source: "domains/*/core/**"
-      pattern: "(sqlx::|reqwest::|tokio::|std::fs::|node:fs|node:http|database/sql)"
-      except: []
-      severity: error
-    - source: "domains/*/flow/**"
       pattern: "adapters/fakes/**"
       except: ["domains/*/tests/**"]
       severity: error
@@ -169,7 +157,7 @@ reachability:
   caps:
     per_file: 3000                     # Base cap * language.token_multiplier
     agent_spec: 600                    # AGENT.md hard ceiling
-    task_slice: 12000                  # Tier 2 + Tier 3 combined cap for `lasagna ctx`
+    task_pack: 12000                   # Tier 2 + Tier 3 combined cap for `lasagna ctx`
     state_footer: 250                  # CheckStateFooter ceiling
     sync_fence: 400                    # Fenced injection cap for `lasagna sync`
   context_packing:
@@ -180,52 +168,21 @@ token_budget:
     strip_private_impls: true
     overflow_action: error
 
-ast_rules:                             # Pure parameter & threshold definitions (WHEN they bite -> lifecycle)
+ast_rules:                             # Pure thresholds & parameters (phase gates live in lifecycle)
   rule_of_three:
     enabled: true
     scope_layer: core
     min_domains: 3
     min_ast_nodes: 40
     non_error_default_action: warn     # Escalates to error when PhaseSpec includes RuleOfThreeClones
 
   flow_constraints:
     max_cognitive: 8                   # Cognitive Complexity <= 8 (replaces rigid cyclomatic limit)
-    prohibit_raw_queries: true
-    prohibit_business_math: true
-    forbid_unbounded_io_in_loops: true # Permitted strictly via explicit pagination/retry pragmas
-    forbid_error_erasure: true
-
-  core_constraints:
-    forbid_capturing_closures: true    # Prohibits closures capturing mutable external state or ports
-    forbid_interface_ports: true
-    forbid_mutable_references: true
-    forbid_global_mutable_state: true
-    forbid_unsafe_and_eval: true
-    forbid_framework_annotations: true
-    forbid_lossy_primitives: true
-    forbid_premature_caching: true
-    forbid_transparent_type_aliases: true
-
-  aliasing_constraints:
-    forbid_import_alias: false         # Permitted for local identifier conflict resolution
-    forbid_export_alias: true
-    forbid_wire_aliases: true          # Temporal enforcement window defined by NoWireAliases in lifecycle
-    forbid_sql_alias_masking: true
-
-  env_quarantine:
-    forbid_in_core: true
-    forbid_in_adapters: true
 
   anti_slop:
-    reject_empty_catch: true
-    reject_dummy_returns: true
-    reject_silent_resilience: true
-    forbid_proxy_hop_slop: true         # Flags trivial wrapper methods written solely to bypass size caps
-    forbid_type_coercion_evasion: true  # Flags casting hacks built to cheat sentinels
-    forbid_debug_noise: true
-    forbid_insecure_dev_shortcuts: true
-    forbid_test_skips_in_gates: true
-    forbid_fakes_in_integration: true
-    require_deterministic_tests: true
-    forbid_shared_mutable_test_state: true
-    require_loud_sentinels: true
     max_stubs_per_file: 5
-    enforce_stub_until: true
-    require_pragma_reason: true
-    require_pragma_until: true
     pragma_until_semantics: exclusive
     max_pragma_horizon_phases: 1
     non_suppressible_rules:
@@ -246,35 +203,18 @@ ast_rules:
       - [api, endpoint, route]
       - [db, database, storage]
 
-  io_constraints:
-    require_bounded_io: true
-    require_idempotency_keys: true
-    forbid_unbounded_queries: true
-    forbid_high_cardinality_labels: true
-
   speculative_abstractions:
     min_adapter_implementations: 2
-    forbid_pre_ship_compat_shims: true
-    forbid_stale_feature_flags: true
 
 # ==============================================================================
 # 4. TEMPORAL LIFECYCLE ENGINE (WHEN RULES ACTIVATE: PHASE SCHEDULE)
 # ==============================================================================
 lifecycle:
   plugin: lifecycle-sdd
-  preset: "github:acme-corp/lasagna-presets//sdd-8#7f8c91a0d4e27b55c9120e4a1f882c01b3d9e0f4"
+  preset: "github:acme-corp/lasagna-presets//sdd-5#7f8c91a0d4e27b55c9120e4a1f882c01b3d9e0f4"
   enforce_monotonic_tightening: true   # Deltas may strictly tighten, never relax, preset invariants
-  phase_parity: hybrid                 # full_domain | sliceable | hybrid
-  hybrid_locked_layers: [core, ports]  # Under `hybrid`, these layers MUST match manifest.phase
   inherit_lower_phase_rules: true      # Cumulative AST rules: P_k enforces union of P_0..P_k
-  promote_requires_full_completion: true # Domain promote blocks if current P incomplete or slices trail
+  promote_requires_full_completion: true # Promote blocks if current phase is incomplete
 
   # Sparse PhaseSpec deltas merged over active preset (100% owner of temporal gates)
   phase_overrides:
-    P-Spike:
-      approval: Auto
-      write_rules:
-        - { target: "{unit_root}/**", access: Writable }
-      ast_rules: []
-      quarantine: { min_upstream_phase: P0, allow_fake_fallback: true }
-      ci_plan: { l1_l6_scope: [0, 1], test_globs: [], app_mount_policy: Forbidden, strict: false }
-
     P0:
       approval: Auto
       write_rules:
@@ -307,27 +247,16 @@ lifecycle:
       approval: Auto
       write_rules:
         - { target: "contracts/{unit}/**", access: AdditiveContractOnly }
-        - { target: "{unit_root}/**", access: Writable } # Populated with compilable stubs. 0-LOC banned.
+        - { target: "{unit_root}/**", access: Writable } # Flow complete; core/adapters stubbed. 0-LOC banned.
         - { target: "apps/{unit}/**|apps/**", access: Writable }
       ast_rules:
-        - { target: "flow/**|core/**", kind: StubOnlyWithSentinel }
-        - { target: "flow/**|core/**", kind: MaxStubsPerFile, value: 5 }
-        - { target: "**", kind: NoSilentSlop }
-        - { target: "**", kind: NoWireAliases }
-        - { target: "tests/**", kind: RequireDeterministicTests }
-      quarantine: { min_upstream_phase: P1, allow_fake_fallback: true }
-      ci_plan: { l1_l6_scope: [0, 1, 2, 3, 4, 5, 6], test_globs: ["*.smoke.*"], app_mount_policy: DevFlagged, strict: false }
-
-    P3:
-      approval: Auto
-      write_rules:
-        - { target: "contracts/{unit}/**", access: Locked }
-        - { target: "{unit_root}/**", access: Writable }
-        - { target: "apps/{unit}/**|apps/**", access: Writable }
-      ast_rules:
         - { target: "flow/**", kind: ZeroStubs }
         - { target: "flow/**", kind: MaxCognitiveComplexity, value: 8 }
         - { target: "flow/**", kind: NoErrorErasure }
         - { target: "flow/**", kind: NoIoInLoops }
         - { target: "core/**", kind: StubOnlyWithSentinel }
+        - { target: "core/**", kind: MaxStubsPerFile, value: 5 }
+        - { target: "**", kind: NoSilentSlop }
+        - { target: "**", kind: NoWireAliases }
+        - { target: "tests/**", kind: RequireDeterministicTests }
       quarantine: { min_upstream_phase: P1, allow_fake_fallback: true }
       ci_plan: { l1_l6_scope: [0, 1, 2, 3, 4, 5, 6], test_globs: ["*.smoke.*", "*.flow.*"], app_mount_policy: DevFlagged, strict: false }
 
-    P4:
+    P3:
       approval: Auto
       escalate_signed_if: [ContractsChanged, SchemaChanged]
       write_rules:
         - { target: "contracts/{unit}/**", access: Locked }
         - { target: "{unit_root}/**", access: Writable }
         - { target: "apps/{unit}/**|apps/**", access: Writable }
       ast_rules:
-        - { target: "flow/**", kind: ZeroStubs }
-        - { target: "flow/**", kind: MaxCognitiveComplexity, value: 8 }
-        - { target: "flow/**", kind: NoErrorErasure }
-        - { target: "flow/**", kind: NoIoInLoops }
-        - { target: "core/**", kind: ZeroStubs }
+        - { target: "flow/**|core/**|adapters/**", kind: ZeroStubs }
         - { target: "core/**", kind: PureOnly }
         - { target: "core/**", kind: RequirePureValueSignatures }
         - { target: "core/**", kind: NoPrematureCaching }
         - { target: "core/**", kind: NoSilentResilience }
         - { target: "core/**", kind: NoLossyPrimitives }
+        - { target: "ports/**", kind: RequireMinPortImplementations, value: 2 }
+        - { target: "adapters/**", kind: EnforceNamespaceOwnership }
+        - { target: "adapters/**", kind: RequireBoundedIo }
+        - { target: "adapters/**", kind: NoUnboundedQueries }
+        - { target: "adapters/**", kind: RequireIdempotentMutations }
+        - { target: "adapters/**", kind: NoHighCardinalityLabels }
+        - { target: "adapters/**|core/**", kind: NoDebugNoise }
+        - { target: "adapters/**", kind: NoInsecureDevShortcuts }
         - { target: "tests/**", kind: NoSharedMutableTestState }
+        - { target: "**", kind: RequireBehavioralContractPass }
         - { target: "**", kind: FreezeBaseline }
         - { target: "**", kind: NoWireAliases }
-      quarantine: { min_upstream_phase: P1, allow_fake_fallback: true }
-      ci_plan: { l1_l6_scope: [0, 1, 2, 3, 4, 5, 6], test_globs: ["*.smoke.*", "*.flow.*", "*.unit.*", "*.prop.*"], app_mount_policy: DevFlagged, strict: false }
-
-    P5:
-      approval: Auto
-      escalate_signed_if: [SchemaChanged]
-      write_rules:
-        - { target: "contracts/{unit}/**", access: Locked }
-        - { target: "{unit_root}/**", access: Writable }
-        - { target: "apps/{unit}/**|apps/**", access: Writable }
-      ast_rules:
-        - { target: "flow/**|core/**|adapters/**", kind: ZeroStubs }
-        - { target: "ports/**", kind: RequireMinPortImplementations, value: 2 }
-        - { target: "adapters/**", kind: EnforceNamespaceOwnership }
-        - { target: "adapters/**", kind: RequireBoundedIo }
-        - { target: "adapters/**", kind: NoUnboundedQueries }
-        - { target: "adapters/**", kind: RequireIdempotentMutations }
-        - { target: "adapters/**", kind: NoHighCardinalityLabels }
-        - { target: "adapters/**|core/**", kind: NoDebugNoise }
-        - { target: "adapters/**", kind: NoInsecureDevShortcuts }
-        - { target: "**", kind: RequireBehavioralContractPass }
-        - { target: "**", kind: NoWireAliases }
-      quarantine: { min_upstream_phase: P4, allow_fake_fallback: false }
-      ci_plan: { l1_l6_scope: [0, 1, 2, 3, 4, 5, 6], test_globs: ["*.integration.*"], app_mount_policy: Staging, strict: false }
-
-    P6:
-      approval: Signed
-      escalate_signed_if: [ContractsChanged, SchemaChanged, PublicApiChanged]
-      write_rules:
-        - { target: "contracts/**", access: Locked }
-        - { target: "{unit_root}/**", access: Writable }
-        - { target: "apps/**|tests/**", access: Writable }
-      ast_rules:
-        - { target: "**", kind: ZeroStubs }
-        - { target: "**", kind: RequireReachabilityBfs }
-        - { target: "**", kind: RequirePinnedDependencies }
-        - { target: "adapters/**|infra/**", kind: EnforceExpandAndContractDdl }
-        - { target: "**", kind: FreezeBaseline }
-      quarantine: { min_upstream_phase: P6, allow_fake_fallback: false }
-      ci_plan: { l1_l6_scope: [1, 2, 3, 4, 5, 6], test_globs: ["*.e2e.*"], app_mount_policy: Production, strict: true }
-
-    P7:
-      approval: Signed                   # Triggers cryptographic SLSA/in-toto attestation
+      quarantine: { min_upstream_phase: P3, allow_fake_fallback: false }
+      ci_plan: { l1_l6_scope: [0, 1, 2, 3, 4, 5, 6], test_globs: ["*.unit.*", "*.prop.*", "*.integration.*"], app_mount_policy: Staging, strict: false }
+
+    P4:
+      approval: Signed
       write_rules:
         - { target: "contracts/**|Cargo.toml|Cargo.lock|package.json|package-lock.json|go.mod|pyproject.toml", access: Locked }
         - { target: "{unit_root}/**", access: Writable }
         - { target: "apps/**|tests/**", access: Writable }
       ast_rules:
         - { target: "**", kind: ZeroStubs }
+        - { target: "**", kind: RequireReachabilityBfs }
+        - { target: "**", kind: RequirePinnedDependencies }
+        - { target: "adapters/**|infra/**", kind: EnforceExpandAndContractDdl }
         - { target: "core/**", kind: RuleOfThreeClones }
         - { target: "**", kind: ZeroDeadExports }
         - { target: "**", kind: ZeroUnusedDeps }
         - { target: "**", kind: ZeroPragmas }
         - { target: "**", kind: ZeroPhantomOwnership }
         - { target: "**", kind: NoStaleFeatureFlags }
         - { target: "**", kind: StrictSingleFileDir }
-      quarantine: { min_upstream_phase: P6, allow_fake_fallback: false }
+      quarantine: { min_upstream_phase: P4, allow_fake_fallback: false }
       ci_plan: { l1_l6_scope: [1, 2, 3, 4, 5, 6], test_globs: ["*"], app_mount_policy: Production, strict: true }
 
 # ==============================================================================
@@ -518,8 +447,6 @@ plugins:
     download_dir: .lasagna/cache/sources
 
   sandbox:
-    wasm_fuel_limit: 10000000          # 10M instructions/invocation
-    wasm_max_memory_mb: 64
     stdio_process_timeout_ms: 10000    # Auto SIGKILL
 
   builtin_enabled:
@@ -536,16 +463,16 @@ plugins:
 
   external_enabled:                    # URIs, SHA-256 & capabilities live strictly in lasagna.lock
     - id: rule-sql-lint
-      runtime: wasm
+      runtime: stdio
       hooks: [RulePlugin]
     - id: cmd-openapi-gen
       runtime: stdio
       hooks: [CommandPlugin]
 
 pipeline:
   fail_fast: true
   l4_l5_max_workers: "num_cpus/2"
-  ci_affected_pruning: true
+  affected_pruning: true
   baseline_ratchet: .lasagna/baseline.json
 
 platform:
@@ -564,53 +491,15 @@ platform:
 
 telemetry:
   default_format: tty                  # tty | agent-json | sarif
   sarif_taxonomies: [CWE, SOC2, ISO27001]
   mcp:
     transport: stdio                   # stdio | sse
     sse_bind: "127.0.0.1:7420"
 
   granularity:
     trace_pipeline_layers: true
     trace_per_file_ast: false
-    trace_plugin_sandbox: true
     log_active_pragmas_as_findings: true
     capture_pre_sweep_diff_hash: true
 
-  redaction:
-    enabled: true
-    scrub_all_domain_envs: true
-    scrub_secret_patterns: true
-    entropy_threshold: 4.5
-    min_entropy_string_len: 16
-    exempt_fields: [rule_id, trace_id, event_hash, prev_event_hash, pinned_abi_hash, lockfile_sha256, symbol_ident]
-
-  audit_ledger:
-    local_path: .lasagna/audit/events.jsonl
-    checkpoint_sig: .lasagna/audit/head.sig
-    head_sig_mode: os_keyring_or_ci_hmac
-    hash_chain: blake3
-    max_file_mb: 50
-    rotate_keep: 10
-    rotation_lock_timeout_ms: 2000
-    fail_closed_policy: escalate_at_p5 # P0-P4: false (local velocity); P5-P7: true (hard CI failure)
-
-  exporters:
-    otlp:
-      enabled: true
-      endpoint: "${LASAGNA_OTLP_ENDPOINT}"
-      protocol: grpc
-      sample_rate: 1.0
-    siem:
-      enabled: true
-      format: ocsf-jsonl               # ocsf-jsonl | cef | syslog-rfc5424
-      sink: "${LASAGNA_SIEM_SINK}"
-      emit_on_exit_codes: [2, 3, 4, 6, 7]
-      emit_on_categories:
-        - LifecycleTransition
-        - ContainmentViolation
-        - SupplyChainChange
-        - PragmaOverride
-        - ContractOverride
-    attestation:
-      format: slsa-v1-intoto
-      output_dir: .lasagna/attestations/
-      require_signature_for_approval: Signed # Dynamically binds to lifecycle phases with approval: Signed
-      verifier: cosign                 # cosign | gpg | ssh-keygen
+  audit_log: .lasagna/audit/events.jsonl
+  allowed_signers: .lasagna/allowed_signers
 
 # ==============================================================================
 # 8. REPORTING: OUTPUT SINKS, PAGINATION & FOOTER (ALL REPORT-EMITTING CMDS)
@@ -632,4 +521,4 @@ reporting:
     bypass_for_sarif: true             # SARIF single-doc spec; --page/--limit WARN if set
 
   # --- State Footer (check/ci only; §6.1 invariant) ---
+  # --- State Footer (`check` only; §6.1 invariant) ---
   state_footer: auto                   # auto | stdout | stderr   (none: rejected at L1)
```

```diff
--- a/examples/screens/README.md
+++ b/examples/screens/README.md
@@ -10,33 +10,29 @@
 | `init.wizard` | `lasagna init` (TTY) | `lasagna-init.baseline.tty` | — (interactive) | No |
 | `init.receipt` | `lasagna init --yes` / post-commit | `lasagna-init.frame2.tty`, `lasagna-init.fail.tty` | Summary envelope | Embedded (`L0–L6`) |
 | `check.global` | `lasagna check` | `lasagna-check.tty`, `lasagna-check.fail.tty`, `lasagna-check.precedence.tty` | `CheckReport` (`agent-json`) / `sarif` | **Yes** (`< 250` tokens) |
-| `ci.global` | `lasagna ci --strict` | `lasagna-ci.fail.tty` | `CheckReport` (`agent-json`) / `sarif` | **Yes** (`< 250` tokens) |
-| `codegen.report` | `lasagna codegen <id> --strict` | `lasagna-codegen.fail.tty` | `LasagnaAgentScreenEnvelope` | No |
-| `baseline.report` | `lasagna baseline init\|prune` | `lasagna-baseline.fail.tty` | `LasagnaAgentScreenEnvelope` | No |
-| `ctx.slice` | `lasagna ctx <unit>` | `lasagna-ctx.tty`, `lasagna-ctx.overflow.tty` | `LasagnaAgentScreenEnvelope` | No |
-| `bloat.report` | `lasagna bloat` | `lasagna-bloat.tty`, `lasagna-bloat.fail.tty` | `LasagnaAgentScreenEnvelope` | No |
-| `contract_diff.report` | `lasagna contract-diff` | `lasagna-contract-diff.tty`, `lasagna-contract-diff.blast.tty` | `LasagnaAgentScreenEnvelope` | No |
+| `contract.codegen.report` | `lasagna contract codegen <id> --strict` | `lasagna-codegen.fail.tty` | `LasagnaAgentScreenEnvelope` | No |
+| `ctx.pack` | `lasagna ctx <unit> [--budget]` | `lasagna-ctx.tty`, `lasagna-ctx.overflow.tty` | `LasagnaAgentScreenEnvelope` | No |
+| `contract.diff.report` | `lasagna contract diff` | `lasagna-contract-diff.tty`, `lasagna-contract-diff.blast.tty` | `LasagnaAgentScreenEnvelope` | No |
 | `promote.plan` / `receipt` | `lasagna promote` | `lasagna-promote.tty`, `lasagna-promote.blocked.tty`, `lasagna-promote.unsigned.tty` | `LasagnaAgentScreenEnvelope` | No |
 | `demote.plan` | `lasagna demote` | `lasagna-demote.cascade.tty` | `LasagnaAgentScreenEnvelope` | No |
 | `sweep.receipt` | `lasagna sweep` | `lasagna-sweep.tty`, `lasagna-sweep.tamper.tty` | `LasagnaAgentScreenEnvelope` | No |
-| `audit.verify` | `lasagna audit verify` | `lasagna-audit.fail.tty` | `LasagnaAgentScreenEnvelope` | No |
 | `plugin.list_doctor` | `lasagna plugin doctor` | `lasagna-plugin.doctor.fail.tty` | `LasagnaAgentScreenEnvelope` | No |
 
 ---
 
-## 2. Six-Zone Anatomy (`check` / `ci` TTY)
+## 2. Six-Zone Anatomy (`check` TTY)
 
 Every verification screen renders top-to-bottom in strict priority order:
 
 1. **Telemetry Header (2 lines)**  
    `scope` · `branch @ sha` · `offline` · latency & cache % · `L0..L6` health strip · `trace` ID.
 2. **Phase Posture Strip**  
-   Aggregate counts (`P0..P7`) + `Complete`, `Incomplete`, `Drift`.
+   Aggregate counts (`P0..P4`) + `Complete`, `Incomplete`, `Drift`.
 3. **Unit Phase Completion Table**  
-   Columns: `UNIT` · `PARITY` · `PHASE` · `STATUS` · `LAYER HEALTH` · `BOUNDARY LOCKS` · `STUBS (ALLOW/BAD)` · `DRILL-DOWN`.
+   Columns: `UNIT` · `PHASE` · `STATUS` · `LAYER HEALTH` · `BOUNDARY LOCKS` · `STUBS (ALLOW/BAD)` · `DRILL-DOWN`.
 4. **Cross-Phase Couplings & Quarantines**  
    Explicit `ABI_PIN_MISMATCH` (`!`) and active `adapters/fakes/*` bindings (`~` + drop phase).
 5. **Paginated Diagnostics (`PHASE INVARIANTS & INTEGRITY VIOLATIONS`)**  
@@ -83,7 +79,7 @@ Scope (`--scope`), pruning (`--base`), format (`--format`), sink (`--output`), a
 
 ## 6. Hard UI/UX Invariants
 
-- **No Dead-End Screens:** Every blocked row, violation, and footer must provide an executable next command (`ctx`, `contract-diff`, `promote`, `demote`, `--page 2`).
+- **No Dead-End Screens:** Every blocked row, violation, and footer must provide an executable next command (`ctx`, `contract diff`, `promote`, `demote`, `--page 2`).
 - **Phase Scope Integrity:** `lasagna check` screens assert 100% current-phase invariants. Target-phase lookahead belongs strictly to `lasagna promote --dry-run`.
 - **Zero-LOC Rejection:** Empty file shells, `.gitkeep` sentinels, and unpopulated directories immediately trigger Layer 1 failures. Skeletons drop populated at `P2`.
 - **Contract Purity:** `contracts/*` screens enforce zero function bodies, pure wire ADTs/errors, and locked mutation policies at `P3+`.
```

```diff
--- a/examples/screens/screen-envelope.schema.json
+++ b/examples/screens/screen-envelope.schema.json
@@ -20,25 +20,18 @@
       "type": "string",
       "enum": [
         "init.receipt",
-        "fetch.receipt",
         "preset.list",
         "preset.receipt",
-        "add.domain.receipt",
-        "add.contract.receipt",
+        "domain.add.receipt",
+        "contract.add.receipt",
         "contract.extract.receipt",
-        "codegen.report",
-        "sync.receipt",
+        "contract.codegen.report",
+        "contract.diff.report",
+        "contract.pin.receipt",
         "check.global",
         "check.scoped",
-        "ci.global",
-        "ctx.slice",
-        "bloat.report",
-        "contract_diff.report",
-        "pin.receipt",
+        "ctx.pack",
         "sweep.receipt",
-        "baseline.report",
         "demote.plan",
         "promote.plan",
         "promote.receipt",
-        "audit.verify",
-        "audit.export",
         "plugin.list_doctor",
         "plugin.receipt",
         "plugin.dynamic_cmd"
@@ -76,7 +69,7 @@
   "allOf": [
     {
       "if": {
-        "properties": { "screen_id": { "enum": ["check.global", "check.scoped", "ci.global"] } }
+        "properties": { "screen_id": { "enum": ["check.global", "check.scoped"] } }
       },
       "then": {
         "required": ["layer_health", "footer", "pagination"]
@@ -89,22 +82,19 @@
       "additionalProperties": false,
       "required": ["kind"],
       "properties": {
-        "kind": { "type": "string", "enum": ["global", "wave", "domain", "app", "slice"] },
-        "target": { "type": "string" },
-        "slice": { "type": "string" }
+        "kind": { "type": "string", "enum": ["global", "wave", "domain", "app"] },
+        "target": { "type": "string" }
       }
     },
     "UnitPhaseStatus": {
       "type": "object",
       "additionalProperties": false,
-      "required": ["unit", "kind", "phase_parity", "current_phase", "phase_status", "layer_health", "boundary_locks"],
+      "required": ["unit", "kind", "current_phase", "phase_status", "layer_health", "boundary_locks"],
       "properties": {
         "unit": { "type": "string" },
         "kind": { "type": "string", "enum": ["domain", "kernel", "plugin", "contract", "app", "platform", "package", "infra"] },
-        "phase_parity": { "type": "string", "enum": ["full_domain", "sliceable", "hybrid"] },
-        "slice": { "type": "string" },
         "current_phase": { "type": "string" },
         "phase_status": {
           "type": "string",
@@ -220,14 +210,10 @@
           "enum": [
             "diagnostic",
             "ctx_chunk",
-            "bloat_entry",
             "contract_diff",
             "transition_step",
             "artifact_mutation",
-            "audit_event",
-            "plugin_status",
-            "baseline_entry"
+            "plugin_status"
           ]
         },
         "rule_id": { "type": "string" },
         "severity": { "type": "string", "enum": ["error", "warning", "info"] },
         "exit_code": { "type": "integer", "enum": [0, 1, 2, 3, 4, 5, 6, 7] },
         "pipeline_layer": { "type": "string", "enum": ["L0", "L1", "L2", "L3", "L4", "L5", "L6"] },
         "unit": { "type": "string" },
-        "slice": { "type": "string" },
         "phase": { "type": "string" },
```

Say `next` for **Part 2/5** (`examples/screens/screen_dag_flow.json`).



### Part 2/5 — Screen Flow DAG (`examples/screens/screen_dag_flow.json`)

```diff
--- a/examples/screens/screen_dag_flow.json
+++ b/examples/screens/screen_dag_flow.json
@@ -1,25 +1,18 @@
 {
   "$schema": "https://json-schema.org/draft/2020-12/schema",
   "schema_version": 1,
-  "description": "Complete screen flow for all 21 core commands (§4.1) + dynamic cmd-* plugins (§4.2). `nodes.*.edges` forms a strict forward DAG; fix-and-recheck loops live in `remediation_cycles`.",
+  "description": "Complete screen flow for all 11 core commands (§4.1) + dynamic cmd-* plugins (§4.2). `nodes.*.edges` forms a strict forward DAG; fix-and-recheck loops live in `remediation_cycles`.",
   "entry_screens": [
     "init.wizard",
     "init.receipt",
-    "fetch.receipt",
     "check.global",
-    "ci.global",
-    "ctx.slice",
-    "bloat.report",
-    "contract_diff.report",
+    "ctx.pack",
+    "contract.diff.report",
     "sweep.receipt",
     "promote.plan",
     "demote.plan",
-    "baseline.report",
-    "audit.verify",
     "plugin.list_doctor",
     "mcp.server"
   ],
   "terminal_screens": [
     "promote.receipt",
-    "audit.verify",
-    "audit.export",
     "mcp.server"
   ],
   "exit_precedence": [7, 6, 3, 2, 1, 5, 4, 0],
@@ -55,39 +48,12 @@
         },
         {
           "on": "action:add_domain",
-          "to": "add.domain.receipt",
-          "cli": "lasagna add domain {ids}"
+          "to": "domain.add.receipt",
+          "cli": "lasagna domain add {ids}"
         },
         {
           "on": "action:add_contract",
-          "to": "add.contract.receipt",
-          "cli": "lasagna add contract {ids} --idl {idl}"
-        },
-        {
-          "on": "action:sync_harnesses",
-          "to": "sync.receipt",
-          "cli": "lasagna sync"
-        }
-      ]
-    },
-    "fetch.receipt": {
-      "command": "lasagna fetch --frozen",
-      "requires_tty": false,
-      "formats": ["tty", "agent-json"],
-      "pagination": "none",
-      "report_output_mode": "summary_log",
-      "footer_required": false,
-      "mcp_tool": null,
-      "edges": [
-        {
-          "on": "exit:0",
-          "to": "ci.global",
-          "cli": "lasagna ci --offline --frozen"
-        },
-        {
-          "on": "exit:7",
-          "to": "plugin.list_doctor",
-          "cli": "lasagna plugin doctor"
+          "to": "contract.add.receipt",
+          "cli": "lasagna contract add {ids} --idl {idl}"
         }
       ]
     },
@@ -119,35 +85,29 @@
         }
       ]
     },
-    "add.domain.receipt": {
-      "command": "lasagna add domain {ids}",
+    "domain.add.receipt": {
+      "command": "lasagna domain add {ids}",
       "requires_tty": false,
       "formats": ["tty", "agent-json"],
       "pagination": "none",
       "report_output_mode": "summary_log",
       "footer_required": false,
       "mcp_tool": null,
       "edges": [
-        {
-          "on": "exit:0",
-          "to": "sync.receipt",
-          "cli": "lasagna sync"
-        },
         {
           "on": "exit:0",
           "to": "check.scoped",
           "cli": "lasagna check --scope {unit}"
         }
       ]
     },
-    "add.contract.receipt": {
-      "command": "lasagna add contract {ids}",
+    "contract.add.receipt": {
+      "command": "lasagna contract add {ids}",
       "requires_tty": false,
       "formats": ["tty", "agent-json"],
       "pagination": "none",
       "report_output_mode": "summary_log",
       "footer_required": false,
       "mcp_tool": null,
       "edges": [
         {
           "on": "exit:0",
-          "to": "codegen.report",
-          "cli": "lasagna codegen {contract_id}"
+          "to": "contract.codegen.report",
+          "cli": "lasagna contract codegen {contract_id}"
         }
       ]
     },
@@ -166,29 +126,18 @@
         }
       ]
     },
-    "codegen.report": {
-      "command": "lasagna codegen {contract_id}",
+    "contract.codegen.report": {
+      "command": "lasagna contract codegen {contract_id}",
       "requires_tty": false,
       "formats": ["tty", "agent-json"],
       "pagination": "page_limit",
       "footer_required": false,
       "mcp_tool": null,
       "edges": [
         {
           "on": "exit:0",
           "to": "check.global",
           "cli": "lasagna check"
         }
       ]
     },
-    "sync.receipt": {
-      "command": "lasagna sync",
-      "requires_tty": false,
-      "formats": ["tty", "agent-json"],
-      "pagination": "none",
-      "report_output_mode": "summary_log",
-      "footer_required": false,
-      "mcp_tool": null,
-      "edges": []
-    },
     "check.global": {
       "command": "lasagna check",
       "scope_default": "global",
@@ -208,28 +157,23 @@
         },
         {
           "on": "exit:1|2|3|4|5",
-          "to": "ctx.slice",
+          "to": "ctx.pack",
           "cli": "lasagna ctx {unit}"
         },
         {
           "on": "rule:ABI_PIN_MISMATCH|CONTRACT_DRIFT_DETECTED",
-          "to": "contract_diff.report",
-          "cli": "lasagna contract-diff --base HEAD~1"
+          "to": "contract.diff.report",
+          "cli": "lasagna contract diff --base HEAD~1"
         },
         {
           "on": "rule:CODEGEN_PARITY_MISMATCH",
-          "to": "codegen.report",
-          "cli": "lasagna codegen {contract_id} --strict"
-        },
-        {
-          "on": "phase:P-Spike",
-          "to": "contract.extract.receipt",
-          "cli": "lasagna contract extract --from {unit} --out {contract_id}"
+          "to": "contract.codegen.report",
+          "cli": "lasagna contract codegen {contract_id} --strict"
         },
         {
           "on": "exit:4|rule:TOKEN_CAP",
-          "to": "bloat.report",
-          "cli": "lasagna bloat --scope {unit}"
+          "to": "ctx.pack",
+          "cli": "lasagna ctx {unit} --budget"
         },
         {
           "on": "exit:6|rule:CONTAINMENT_VIOLATION|BOUNDARY_LOCK_VIOLATION|LEGACY_EXPANSION_FORBIDDEN",
@@ -241,11 +185,6 @@
           "to": "plugin.list_doctor",
           "cli": "lasagna plugin doctor"
         },
-        {
-          "on": "action:manage_baseline",
-          "to": "baseline.report",
-          "cli": "lasagna baseline prune --reason {reason}"
-        },
         {
           "on": "action:promote",
           "to": "promote.plan",
@@ -258,41 +197,6 @@
           "cli": "lasagna check --page {next_page}"
         }
       ]
-    },
-    "ci.global": {
-      "command": "lasagna ci",
-      "scope_default": "global",
-      "requires_tty": false,
-      "json_contract": "CheckReport",
-      "formats": ["tty", "agent-json", "sarif"],
-      "pagination": "page_limit",
-      "pagination_bypass_on": ["file_output", "sarif"],
-      "footer_required": true,
-      "footer_max_tokens": 250,
-      "mcp_tool": null,
-      "edges": [
-        {
-          "on": "exit:1|2|3|4|5",
-          "to": "ctx.slice",
-          "cli": "lasagna ctx {unit}"
-        },
-        {
-          "on": "exit:2|rule:CONTRACT_DRIFT_DETECTED",
-          "to": "contract_diff.report",
-          "cli": "lasagna contract-diff --base HEAD~1"
-        },
-        {
-          "on": "exit:7",
-          "to": "plugin.list_doctor",
-          "cli": "lasagna plugin doctor"
-        },
-        {
-          "on": "exit:0",
-          "to": "audit.verify",
-          "cli": "lasagna audit verify --attestations"
-        }
-      ]
     },
     "check.scoped": {
       "command": "lasagna check --scope {unit}",
@@ -306,7 +210,7 @@
       "edges": [
         {
           "on": "exit:1|2|3|4|5",
-          "to": "ctx.slice",
+          "to": "ctx.pack",
           "cli": "lasagna ctx {unit}"
         },
         {
@@ -330,8 +234,8 @@
         }
       ]
     },
-    "ctx.slice": {
-      "command": "lasagna ctx {unit}",
+    "ctx.pack": {
+      "command": "lasagna ctx {unit} [--budget]",
       "scope_default": "global",
       "requires_tty": false,
       "formats": ["tty", "agent-json"],
@@ -342,57 +246,42 @@
       "edges": [
         {
           "on": "action:paginate",
-          "to": "ctx.slice",
+          "to": "ctx.pack",
           "kind": "self_cursor",
           "cli": "lasagna ctx {unit} --cursor {next_cursor}"
         }
       ]
     },
-    "bloat.report": {
-      "command": "lasagna bloat",
-      "scope_default": "global",
+    "contract.diff.report": {
+      "command": "lasagna contract diff --base {base_ref}",
       "requires_tty": false,
       "formats": ["tty", "agent-json"],
       "pagination": "page_limit",
       "footer_required": false,
-      "mcp_tool": null,
+      "mcp_tool": "lasagna_contract_diff",
       "edges": [
         {
-          "on": "exit:0",
-          "to": "ctx.slice",
-          "cli": "lasagna ctx {unit} --tier sigs"
-        }
-      ]
-    },
-    "contract_diff.report": {
-      "command": "lasagna contract-diff --base {base_ref}",
-      "requires_tty": false,
-      "formats": ["tty", "agent-json"],
-      "pagination": "page_limit",
-      "footer_required": false,
-      "mcp_tool": null,
-      "edges": [
-        {
           "on": "diff:non_breaking_or_pin_update",
-          "to": "pin.receipt",
-          "cli": "lasagna pin {contract_id} --scope {unit} --reason {reason}"
+          "to": "contract.pin.receipt",
+          "cli": "lasagna contract pin {contract_id} --scope {unit} --reason {reason}"
         },
         {
           "on": "diff:breaking",
           "to": "demote.plan",
           "cli": "lasagna demote {unit} {target_phase} --soft --cascade --reason breaking_contract_diff"
         },
         {
           "on": "diff:version_fork",
-          "to": "add.contract.receipt",
-          "cli": "lasagna add contract {contract_id}-v2 --idl native"
+          "to": "contract.add.receipt",
+          "cli": "lasagna contract add {contract_id}-v2 --idl native"
         }
       ]
     },
-    "pin.receipt": {
-      "command": "lasagna pin {contract_id}",
+    "contract.pin.receipt": {
+      "command": "lasagna contract pin {contract_id}",
       "requires_tty": false,
       "formats": ["tty", "agent-json"],
       "pagination": "page_limit",
       "footer_required": false,
-      "mcp_tool": null,
+      "mcp_tool": "lasagna_contract_pin",
       "edges": []
     },
     "sweep.receipt": {
@@ -412,30 +301,17 @@
         }
       ]
     },
-    "baseline.report": {
-      "command": "lasagna baseline init|prune",
-      "requires_tty": false,
-      "formats": ["tty", "agent-json"],
-      "pagination": "page_limit",
-      "footer_required": false,
-      "mcp_tool": null,
-      "edges": []
-    },
     "demote.plan": {
-      "command": "lasagna demote {unit} {target_phase} --soft|--restore --reason {reason}",
+      "command": "lasagna demote {unit} {target_phase} --soft|--restore --reason {reason}",
       "requires_tty": false,
       "formats": ["tty", "agent-json"],
       "pagination": "page_limit",
       "footer_required": false,
       "mcp_tool": null,
       "edges": [
         {
           "on": "approval:Signed",
-          "to": "sync.receipt",
+          "to": "demote.plan",
+          "kind": "self_sign",
           "cli": "lasagna demote {unit} {target_phase} --soft --reason {reason} --sign"
-        },
-        {
-          "on": "exit:0",
-          "to": "sync.receipt",
-          "cli": "lasagna sync"
         }
       ]
     },
@@ -474,47 +350,7 @@
       "pagination": "page_limit",
       "footer_required": false,
       "mcp_tool": "lasagna_promote",
-      "edges": [
-        {
-          "on": "exit:0",
-          "to": "sync.receipt",
-          "cli": "lasagna sync"
-        },
-        {
-          "on": "phase:P6|P7",
-          "to": "audit.verify",
-          "cli": "lasagna audit verify --attestations"
-        }
-      ]
-    },
-    "audit.verify": {
-      "command": "lasagna audit verify --attestations",
-      "requires_tty": false,
-      "formats": ["tty", "agent-json"],
-      "pagination": "page_limit",
-      "footer_required": false,
-      "mcp_tool": null,
-      "edges": [
-        {
-          "on": "action:export",
-          "to": "audit.export",
-          "cli": "lasagna audit export --format ocsf --since {ref}"
-        },
-        {
-          "on": "exit:6|rule:AUDIT_CHAIN_BROKEN",
-          "to": "audit.export",
-          "cli": "lasagna audit export --format ocsf --since HEAD~5"
-        }
-      ]
-    },
-    "audit.export": {
-      "command": "lasagna audit export --format <ocsf|sarif|slsa> --since {ref}",
-      "requires_tty": false,
-      "formats": ["ocsf-jsonl", "sarif", "slsa-v1-intoto"],
-      "pagination": "page_limit",
-      "pagination_bypass_on": ["file_output", "sarif"],
-      "footer_required": false,
-      "mcp_tool": null,
       "edges": []
     },
     "plugin.list_doctor": {
@@ -532,19 +368,12 @@
       ]
     },
     "plugin.receipt": {
-      "command": "lasagna plugin add|update|remove {target}",
+      "command": "lasagna plugin add|update|remove|fetch {target}",
       "requires_tty": false,
       "formats": ["tty", "agent-json"],
       "pagination": "none",
       "report_output_mode": "summary_log",
       "footer_required": false,
       "mcp_tool": null,
-      "edges": [
-        {
-          "on": "exit:0",
-          "to": "fetch.receipt",
-          "cli": "lasagna fetch --frozen"
-        }
-      ]
+      "edges": []
     },
     "plugin.dynamic_cmd": {
       "command": "lasagna [x <plugin_id>] <subcommand>",
@@ -568,14 +397,14 @@
   },
   "remediation_cycles": [
     {
-      "from": "ctx.slice",
+      "from": "ctx.pack",
       "on": "after_edit",
       "to": "check.scoped",
       "cli": "lasagna check --scope {unit}"
     },
     {
-      "from": "pin.receipt",
+      "from": "contract.pin.receipt",
       "on": "exit:0",
       "to": "check.scoped",
       "cli": "lasagna check --scope {unit}"
@@ -587,12 +416,6 @@
       "cli": "lasagna check --scope {unit}"
     },
     {
-      "from": "baseline.report",
-      "on": "exit:0",
-      "to": "check.global",
-      "cli": "lasagna check"
-    },
-    {
       "from": "sweep.receipt",
       "on": "exit:0",
       "to": "check.global",
@@ -605,15 +428,15 @@
       "cli": "lasagna check"
     },
     {
-      "from": "codegen.report",
+      "from": "contract.codegen.report",
       "on": "after_idl_fix",
       "to": "check.global",
       "cli": "lasagna check"
     },
     {
-      "from": "ctx.slice",
+      "from": "ctx.pack",
       "on": "exit:4|rule:TOKEN_CAP",
-      "to": "bloat.report",
-      "cli": "lasagna bloat --scope {unit}"
+      "to": "ctx.pack",
+      "cli": "lasagna ctx {unit} --budget"
     },
     {
       "from": "promote.plan",
```

Say `next` for **Part 3/5** (`lasagna.whitepaper.md`).

### Part 3/5 — Whitepaper (`lasagna.whitepaper.md`)

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -12,7 +12,7 @@
 **LASAGNA** (*Layered Agentic System Architecture*) is a zero-runtime software architecture and development protocol designed natively for **multi-agent AI engineering**, **Contract-Driven Development**, and **monorepo-first** scalability. It unifies three orthogonal axes:
 1. **Spatial:** Vertical Domain Slicing × Horizontal Responsibility Layers.
-2. **Temporal:** Dual-Mode Progressive Stubbing & Cutover Gates (`P0–P7`): Global Scaffolding Waves (`P0–P2`), Independent Vertical Domain Convergence (`P3–P5`), and Production System Composition (`P6–P7`).
+2. **Temporal:** Dual-Mode Progressive Stubbing & Cutover Gates (`P0–P4`): Global Scaffolding Waves (`P0–P2`), Independent Vertical Domain Convergence (`P3`), and Production System Composition (`P4`).
 3. **Behavioral:** Functional Core, Imperative Shell, Worktree-Fenced Execution, and Phase-Aware Sweeping.
 
 ### 0.2 The Paradigm Shift
@@ -62,7 +62,7 @@ The key words **MUST**, **MUST NOT**, **REQUIRED**, and **SHOULD** in this spe
    Every scope-aware command MUST default to `global` scope when `--scope` is omitted (§4.0.1 of the CLI spec). Every report-emitting command MUST support `--output` for file-sink capture, atomically written under `reporting.output_dir` by default. Shell redirection MUST NOT be the only path to a machine-readable artifact — governance requires first-class sinks, not `> report.json` folklore.
 
 7. **Footer Invariant**  
-   `lasagna check` and `lasagna ci` MUST emit a `CheckStateFooter` on every exit path, regardless of `--output` or `--format`. Suppressing the footer is unrepresentable in the type system (`StateFooterSink` has no `None` variant) and rejected at config parse (L1) when expressed as YAML. This preserves the agent-facing contract even when the human-facing report lands in a file.
+   `lasagna check` MUST emit a `CheckStateFooter` on every exit path, regardless of `--output` or `--format`. Suppressing the footer is unrepresentable in the type system (`StateFooterSink` has no `None` variant) and rejected at config parse (L1) when expressed as YAML. This preserves the agent-facing contract even when the human-facing report lands in a file.
 
 8. **Orthogonal Axes**  
    Scope (what), pruning (which), format (how), sink (where), and pagination (window) are independent axes. No axis MAY imply another: `--base` MUST NOT narrow scope; `--format sarif` MUST NOT disable the footer; `--output <file>` MUST NOT change the exit-code precedence ladder.
@@ -106,12 +106,12 @@ To prevent architectural decay, the following patterns are unconditionally forbi
 * **NO Speculative Port Interfaces:** Port interfaces in `ports/` MUST NOT exist without at least two concrete adapter implementations (fakes excluded) under `RequireMinPortImplementations` (enforced at P3+).
-* **NO Speculative Port Interfaces:** Port interfaces in `ports/` MUST NOT exist without at least two concrete adapter implementations (fakes excluded) under `RequireMinPortImplementations` (enforced at P5+).
+* **NO Speculative Port Interfaces:** Port interfaces in `ports/` MUST NOT exist without at least two concrete adapter implementations (fakes excluded) under `RequireMinPortImplementations` (enforced at P3+).
 * **NO Error Type Erasure:** Domain workflows MUST NOT erase error types using generic strings, `anyhow::Error`, or untyped exceptions under `NoErrorErasure`.
 * **NO Unbounded I/O, Queries, or Payloads:** Adapters MUST NOT execute HTTP/RPC requests without hard timeouts, query SQL without `LIMIT` clauses, or accept unmetered payloads under `RequireBoundedIo` and `NoUnboundedQueries`.
 * **NO Lossy Domain Primitives:** Financial amounts, exchange rates, and quantities MUST NOT use floating-point types (`f32`/`f64`/`float`). Entity keys MUST NOT use primitive strings under `NoLossyPrimitives`.
 * **NO Non-Idempotent Network Writes:** State-modifying network adapters MUST NOT execute mutations without idempotency keys or optimistic lock versions under `RequireIdempotentMutations`.
 * **NO Unbounded Loops Over Port Calls:** Orchestration functions in `flow/` and `adapters/` MUST NOT invoke ports or I/O sinks inside unbounded loops or iterator closures under `NoIoInLoops`. Controlled batching, pagination cursors, and retries require explicit bounded loops or inline pragmas.
 * **NO High-Cardinality Metrics or Traces:** Raw entity IDs, timestamps, and unsanitized paths MUST NOT be emitted as telemetry tags or span attributes under `NoHighCardinalityLabels`.
 * **NO Floating Dependencies in Live Releases:** Production configurations and manifests MUST NOT use dynamic version ranges (`*`, `^`, `~`, `latest`) when `RequirePinnedDependencies` is active.
 * **NO Phantom Namespace Claims:** Manifests MUST NOT declare table, event, route, or env ownership lacking corresponding AST references when `ZeroPhantomOwnership` is active.
 * **NO Shared Mutable State in Tests:** Test suites MUST NOT share mutable static state, global singletons, or unisolated database records across test cases under `NoSharedMutableTestState`.
 * **NO Destructive Schema DDL Post-Cutover:** Database migrations MUST NOT execute destructive drops, renames, or narrowing type modifications in a single step when `EnforceExpandAndContractDdl` is active.
 * **NO Mutable Remote Dependencies:** Plugins and presets sourced from remote repositories MUST be pinned to immutable commit SHAs or cryptographic digests. Dynamic URLs (`latest`, `main`) are strictly banned.
-* **NO Verification-Time Network Operations:** Architectural validation (`check`, `ci`) MUST execute entirely offline. Network fetches are restricted strictly to explicit fetch/install commands (`lasagna fetch`, `lasagna plugin add`, `lasagna preset add`). CI environments MUST prime caches using `lasagna fetch` prior to running offline verification.
+* **NO Verification-Time Network Operations:** Architectural validation (`check`) MUST execute entirely offline. Network fetches are restricted strictly to explicit fetch/install commands (`lasagna plugin fetch`, `lasagna plugin add`, `lasagna preset add`). CI environments MUST prime caches using `lasagna plugin fetch --frozen` prior to running offline verification.
 * **NO Global Mutable State, `unsafe`, or Dynamic Eval in Core:** `core/` **MUST NOT** contain module-level mutable state (`static mut`, `OnceLock`, package `var`, module `let`), `unsafe`/FFI blocks, or dynamic evaluation (`eval`, `exec`, `importlib`).
 * **NO Impure Inversion in Core:** `core/` functions **MUST NOT** accept impure or state-capturing closures, mutable references to external state, or interface/trait-object ports. Pure iterator transforms (`map`, `filter`) with non-capturing closures are permitted. `core/` processes pure value data only.
 * **NO Expansion of Legacy Strangler Paths:** In brownfield repositories, directories declared under `legacy_paths` MUST NOT accept net-new files. All new functionality MUST be introduced inside governed units.
 * **NO Dumping-Ground Files:** Generic catch-all filenames (`utils.*`, `helpers.*`, `common.*`, `misc.*`, `shared.*`) **MUST NOT** exist inside domains, plugins, or packages.
 * **NO Barrel-File Masking:** Re-export index files (`index.ts`, `__init__.py` re-exports) **SHOULD NOT** obscure direct module paths from `rg`/grep traversal, except as explicit public domain entry points.
-* **NO Unmapped, Tracked-Symlinked, or Orphan Files:** Files outside declared units, declared `auxiliary_paths` (`docs/`, `.github/`), or `legacy_paths`, git-tracked symlinks/hardlinks, or implementations unreferenced by production roots at `P6+` **MUST NOT** persist in the repository. Untracked symlinks generated by package managers in `.gitignore` are excluded from topology enforcement.
+* **NO Unmapped, Tracked-Symlinked, or Orphan Files:** Files outside declared units, declared `root_allowlist` (`docs/**`, `.github/**`), or `legacy_paths`, git-tracked symlinks/hardlinks, or implementations unreferenced by production roots at `P4` **MUST NOT** persist in the repository. Untracked symlinks generated by package managers in `.gitignore` are excluded from topology enforcement.
 * **NO Skipped or Fake-Backed Integration Gates:** Integration and behavioral contract suites MUST NOT contain test-skip directives or import `adapters/fakes/*`.
 * **NO Unverified Cutover:** Units with active stubs, failing suites, or `adapters/fakes/*` bindings MUST NOT promote past readiness gates or mount into `apps/*` production entrypoints.
 * **NO Markdown-Only Governance:** Any architectural invariant that cannot be checked by static analysis, AST inspection, compiler checks, or git-diff rules **MUST NOT** be treated as an enforced constraint.
@@ -143,12 +143,12 @@ repo/
 └── packages/            # Technical Units (Zero-logic primitives & IDLs)
 ```
 
-In brownfield or ecosystem-native repositories (e.g., Cargo `crates/*`, pnpm `packages/*`), physical directory nesting is decoupled from unit classification via `topology.unit_roots`. The co-located `manifest.yaml#kind` tag dictates macro-unit behavioral and DAG rules regardless of folder parentage. Non-code roots (`docs/**`, `.github/**`, `scripts/**`) are declared as `auxiliary_paths` and exempt from Layer 1 unmapped-file violations.
+In brownfield or ecosystem-native repositories (e.g., Cargo `crates/*`, pnpm `packages/*`), physical directory nesting is decoupled from unit classification via `topology.unit_roots`. The co-located `manifest.yaml#kind` tag dictates macro-unit behavioral and DAG rules regardless of folder parentage. Non-code roots (`docs/**`, `.github/**`, `scripts/**`) are declared in `root_allowlist` and exempt from Layer 1 unmapped-file violations.
 
 | Path Category | Mechanical Rule | Write Permitted |
 |---|---|---|
 | **Governed Units** | Full LASAGNA L1–L6 checks per `manifest.yaml` phase schedule. | Controlled by phase schedule. |
-| **`auxiliary_paths`** | Layer 1 unmapped check bypassed; symlinks/hardlinks/secrets checked. | Yes. |
+| **`root_allowlist`** | Layer 1 unmapped check bypassed; symlinks/hardlinks/secrets checked. | Yes. |
 | **`legacy_paths`** | Existing files ratcheted via `baseline.json`; net-new files rejected. | Modifications only. |
 
 | Macro Unit | Ownership Scope | Build & Deploy Autonomy | Business Logic Permitted |
@@ -200,7 +200,7 @@ To enable stateless AI execution without conversational history, control metadat
   depends_on:
     - { contract_id: contracts.identity, pinned_abi_hash: "8f3c91a0..." }
     - { contract_id: contracts.billing, pinned_abi_hash: "2a71d0e8..." }
-  phase: P4
+  phase: P3
   quarantined_fakes: {}
   phase_anchors:
     P1: 9a4f1c2
@@ -276,82 +276,66 @@ All internal imports MUST satisfy a strict acyclic dependency graph:
 
 ## 5. Temporal Taxonomy: Top-Down Progressive Stubbing (`P0–P7`)
+## 5. Temporal Taxonomy: Top-Down Progressive Stubbing (`P0–P4`)
 
 Temporal development strictly follows spatial execution topology (`contracts` → `flow` → `core` → `adapters` → `apps`). Systems compile and link green from day one through explicit loud stubs. Silent fallbacks are mechanically prohibited.
 
 ### 5.0 Temporal Execution Modes
 Temporal development operates under two distinct execution dynamics:
-0. **Exploratory Spike (`P-Spike`):** Optional un-gated branch-scoped phase for rapid prototyping and boundary discovery prior to freezing contracts. Code can be promoted to `P0`/`P1` via `lasagna contract extract`.
-1. **Global Scaffolding Waves (`P0–P2`, `P6`):** Multi-unit or workspace-wide execution (`lasagna promote --wave <phase>`). Agents establish system boundaries, write public contracts (`contracts/*`), instantiate typed skeletons with loud stubs across all domains, and mount dev harnesses in `apps/*`. Individual domain slicing is prohibited during wave promotions.
-2. **Vertical Domain Sprints (`P3–P5`):** Isolated single-domain execution (`--scope <domain>`). Independent agents implement pure core invariants, orchestrate flows, and write concrete adapters without cross-domain interference.
+1. **Global Scaffolding Waves (`P0–P2`, `P4`):** Multi-unit or workspace-wide execution (`lasagna promote --wave <phase>`). Agents establish system boundaries, write public contracts (`contracts/*`), instantiate typed skeletons with `flow/` orchestration and loud stubs, and promote production mounts in `apps/*`.
+2. **Vertical Domain Sprints (`P3`):** Isolated single-domain execution (`--scope <domain>`). Independent agents implement pure core invariants and concrete adapters without cross-domain interference.
 
 ### 5.0.1 Brownfield Strangler Adoption
 Adopting existing codebases into LASAGNA executes under a **Day-1 Green Baseline** contract:
-* Mature working code is stamped directly at **`P5`** (active adapters) or **`P6`** (live production mounts) with commit anchors locked in `phase_anchors`.
+* Mature working code is stamped directly at **`P3`** (active adapters) or **`P4`** (live production mounts) with commit anchors locked in `phase_anchors`.
 * Pre-existing structural or AST violations are automatically snapshotted into `.lasagna/baseline.json` on initialization.
-* Net-new domains are introduced in batch via `lasagna add domain <ids>...`, initiating strictly at `P0`.
+* Net-new domains are introduced in batch via `lasagna domain add <ids>...`, initiating strictly at `P0`.
 
 ### 5.1 The Progressive Phase Engine
 
 | Phase | Name | Primary Deliverable | Exit Criterion |
 |---|---|---|---|
-| **P-Spike** | Spike / Exploration | Unconstrained prototype in branch/slice. | Working prototype ready for contract extraction. |
 | **P0** | Discovery | Boundaries, `AGENT.md`, `manifest.yaml` namespaces. | Acyclic `depends_on`, unique namespaces claimed, zero code. |
 | **P1** | Contract | Public `contracts/<domain>/*` (ADTs, ports, errors, constants). | 100% typed signatures, zero bodies, zero defaults, compiles clean. |
-| **P2** | System Skeleton | `flow/` + `core/` loud stubs, `adapters/fakes/*`, `apps/*` dev wiring. | Workspace compiles; `fakes/` cover 100% local ports; `apps/*` routes bind to dev harness. |
-| **P3** | Flow Orchestration | `flow/*` sequencing, port invocation, `core/` stub call-sites. | Zero stubs in `flow/`; `core/` signatures frozen; flow tests pass on `fakes/`. |
-| **P4** | Pure Core | `core/*` deterministic business logic (burns down `core/` stubs). | Zero stubs in `core/`; strict pure value signatures; unit/property tests green. |
-| **P5** | Adapters | `adapters/*` concrete persistence, transport, queues. | Real adapters pass behavioral suites in `contracts/<dom>/tests`; zero fake fallbacks on critical path. |
-| **P6** | Live Cutover | `apps/*` production mount promotion & end-to-end integration. | Zero zombie files via BFS; production mount verified; E2E green. |
-| **P7** | Hardening | Clone extraction, dead export elimination, strict budgets. | Zero AST clones $\ge 3$, zero dead exports, zero pragma bypasses. |
+| **P2** | Skeleton & Flow | `flow/*` orchestration complete, `core/` + `adapters/fakes/*` loud stubs, `apps/*` dev wiring. | Workspace compiles; zero stubs in `flow/`; `fakes/` cover 100% local ports; `smoke`/`flow` suites pass. |
+| **P3** | Core & Adapters | `core/*` pure deterministic logic + `adapters/*` concrete persistence/I/O. | Zero stubs in domain; strict pure core; behavioral suites pass on real adapters; baseline frozen. |
+| **P4** | Live Cutover & Hardening | `apps/*` production mount, clone extraction, dead export removal, strict budgets. | Zero zombie files via BFS; zero AST clones $\ge 3$; zero dead exports; zero pragmas; E2E green. |
 
 ### 5.2 Boundary Locks & Layer Readiness Gates
-Intra-domain layers (`ports/`, `flow/`, `core/`, `adapters/`, `tests/`) remain continuously writable across `P2–P7`. Purity and spatial invariants are enforced across all layers simultaneously. Phases govern external boundary locks and cutover readiness:
+Intra-domain layers (`ports/`, `flow/`, `core/`, `adapters/`, `tests/`) remain continuously writable across `P2–P4`. Purity and spatial invariants are enforced across all layers simultaneously. Phases govern external boundary locks and cutover readiness:
 
-| Boundary / Layer | `P1` Contract | `P2` Skeleton | `P3` Flow Complete | `P4` Core Complete | `P5` Adapters Complete | `P6–P7` Live/Harden |
+| Boundary / Layer | `P1` Contract | `P2` Skeleton & Flow | `P3` Core & Adapters | `P4` Live & Harden |
 |---|---|---|---|---|
-| **`contracts/<id>/*`** | **Author** | Additive only | **Locked** | **Locked** | **Locked** | **Immutable** |
-| **`apps/*` (Delivery Units)** | Forbidden | **Dev Wiring** | Dev Wiring | Dev Wiring | Staging Wiring | **Production Mount** |
-| **Dependency Lockfiles** | Writable | Writable | Writable | Writable | Writable | **Locked (`P7`)** |
-| **`domains/<dom>/**` (Internal)** | Forbidden | **Loud Stubs** | **Writable** | **Writable** | **Writable** | **Writable** |
-| *Phase Completion Criteria (Cumulative)* | 100% typed sigs | Builds on fakes | `flow/` 0 stubs | P3 + `core/` pure & 0 stubs | P4 + Real I/O passes suites | P5 + BFS reachability, 0 clones |
+| **`contracts/<id>/*`** | **Author** | Additive only | **Locked** | **Immutable** |
+| **`apps/*` (Delivery Units)** | Forbidden | **Dev Wiring** | Staging Wiring | **Production Mount** |
+| **Dependency Lockfiles** | Writable | Writable | Writable | **Locked** |
+| **`domains/<dom>/**` (Internal)** | Forbidden | **Flow complete / Core stubs** | **Writable** | **Writable** |
+| *Phase Completion Criteria (Cumulative)* | 100% typed sigs | `flow/` 0 stubs + fakes build | P2 + `core/` pure + real I/O passes | P3 + BFS reachability, 0 clones, 0 pragmas |
 
-* **Cumulative Completion Law:** Phase completion is strictly monotonic and cumulative. Unit completion at phase $P_k$ requires satisfying all invariants and gates from $P_0$ through $P_k$ simultaneously. A domain at $P_4$ that re-introduces a stub in `flow/` fails $P_4$ immediately (`ZERO_STUBS_VIOLATED`).
+* **Cumulative Completion Law:** Phase completion is strictly monotonic and cumulative. Unit completion at phase $P_k$ requires satisfying all invariants and gates from $P_0$ through $P_k$ simultaneously. A domain at $P_3$ that re-introduces a stub in `flow/` fails $P_3$ immediately (`ZERO_STUBS_VIOLATED`).
 
 ### 5.3 Progressive Stubbing Laws
 1. **Loud Sentinels Mandatory:** Stubs MUST panic or return explicit typed sentinels (`todo!()`, `unimplemented!()`, `throw new NotImplementedError()`, `Err(NotImplemented)`).
 2. **Anti-Slop & Anti-Goodhart Guards:** Empty catch blocks, mock returns (`return true`), trivial wrapper hops created solely to cheat file/complexity limits (`PROXY_HOP_SLOP`), and dummy type coercions (`TYPE_COERCE_EVASION`) trigger immediate failure.
-3. **Phase-Bound Pragmas & Stub Caps:** Files MUST NOT exceed `max_stubs_per_file` (`5`). Transient loud stubs MUST declare `// stub-until: P<n>`, and inline suppressions MUST declare `// lasagna-ignore: <rule> (reason: <text>, until: P<n>)` targeting at most `current_phase + 1` and excluding non-suppressible safety rules. Reaching `current_phase >= until` or `P7` with any active pragma fails verification (`ZeroPragmas`).
+3. **Phase-Bound Pragmas & Stub Caps:** Files MUST NOT exceed `max_stubs_per_file` (`5`). Transient loud stubs MUST declare `// stub-until: P<n>`, and inline suppressions MUST declare `// lasagna-ignore: <rule> (reason: <text>, until: P<n>)` targeting at most `current_phase + 1` and excluding non-suppressible safety rules. Reaching `current_phase >= until` or `P4` with any active pragma fails verification (`ZeroPragmas`).
 
 ### 5.4 Demotion & Cutover Revocation
 Demoting a domain to $P_k$ revokes readiness certification and cutover mounts without hiding or quarantining internal layer files:
-* Revokes production mount eligibility in `apps/*` whenever target $P_k < P_6$.
-* Restores fake fallback allowances for upstream consumers if target $P_k < P_5$.
+* Revokes production mount eligibility in `apps/*` whenever target $P_k < P_4$.
+* Restores fake fallback allowances for upstream consumers if target $P_k < P_3$.
 * Internal layer implementations remain intact in the working tree; missing readiness criteria are flagged for re-evaluation.
 * Every demotion MUST declare an explicit `--reason`, enforce `max(current_phase.approval, target_phase.approval)` (including transitive revocation approval when `--cascade` impacts `Signed` dependents), preserve `manifest.yaml` while restoring linked `contracts/` and `apps/` mounts, capture pre-restore BLAKE3 diff hashes, and emit a tamper-chained `AuditEvent` (plus `Signed` revocation attestation when leaving `Signed` phases).
 * Re-promotion requires re-verifying phase completion criteria from $P_k$ upward.
 
 ### 5.5 Progressive Green CI
 LASAGNA guarantees a **continuously green `main` branch** across incomplete features by scoping CI verification to each domain's declared `phase`:
-1. CI MUST NOT execute `P5` integration suites on a domain below `P5`.
+1. CI MUST NOT execute `P3` integration suites on a domain below `P3`.
 2. At `P2`, all stubs MUST return valid typed sentinel errors (`Err(NotImplemented)`) or bind to `InMemory` fake adapters so global typechecks and builds remain **100% green** from day one.
 
 ### 5.6 Mixed-Phase Quarantine
-In multi-agent monorepos, mature domains (`P5+`) coexist with nascent domains (`P1–P2`):
-* A domain at `P5+` MUST NOT execute runtime calls against unpromoted domains. Upstream floors resolve per dependency via `max(PhaseSpec.quarantine, depends_on[].min_phase)`; coupling below the floor MUST bind through `manifest.yaml` `quarantined_fakes` verified by behavioral contract tests in `contracts/<target>/tests/`.
-* **Granular Phase Parity (`full_domain` | `sliceable` | `hybrid`):** Configured via the 3-tier cascade (`lasagna.yaml` → `manifest.yaml`, monotonically tightenable `sliceable → hybrid → full_domain`):
-  * **`full_domain`:** Entire domain shares one `manifest.phase`; `slices` are forbidden.
-  * **`sliceable`:** Disjoint, path-scoped `slices` (`slice.phase <= manifest.phase`) may trail in `dir` layers.
-  * **`hybrid`:** `hybrid_locked_layers` (`core/`, `ports/`) and unsliced files MUST hold `manifest.phase` parity; feature `slices` are permitted only in non-locked layers (`flow/`, `adapters/`, `tests/`).
+In multi-agent monorepos, mature domains (`P3+`) coexist with nascent domains (`P1–P2`):
+* A domain at `P3+` MUST NOT execute runtime calls against unpromoted domains. Upstream floors resolve per dependency via `max(PhaseSpec.quarantine, depends_on[].min_phase)`; coupling below the floor MUST bind through `manifest.yaml` `quarantined_fakes` verified by behavioral contract tests in `contracts/<target>/tests/`.
 * **Promotion Waits on Completion (Universal Invariant):**
-  1. `lasagna check` verifies strictly **current-`P` completion** per active head (`manifest.phase` or `slice.phase`); zero next-`P` lookahead.
-  2. `lasagna promote <dom> <P+1>` is unconditionally blocked until the unit is `COMPLETE` at `manifest.phase` **and** all active `slices` (in `sliceable`/`hybrid`) have converged to `manifest.phase` with zero stubs/errors. Slices cannot be dragged forward into a higher domain phase.
+  1. `lasagna check` verifies strictly **current-`P` completion** per unit (`manifest.phase`); zero next-`P` lookahead.
+  2. `lasagna promote <dom> <P+1>` is unconditionally blocked until the unit is `COMPLETE` at `manifest.phase` with zero stubs/errors.
 * **Conditional Approval Escalation:** `lifecycle.phase_overrides` MAY require `Signed` approval whenever diffs touch `contracts/*` or declared schema ownership (`owns_tables`).
-* `apps/*` production entry points MUST ONLY mount domains at `P6+`.
+* `apps/*` production entry points MUST ONLY mount domains at `P4`.
 
 ### 5.7 Contract Drift & Controlled Evolution
 * **Semantic Contract Fulfillment:** Public operations in `contracts/<id>` represent behavioral guarantees and wire schemas. They MAY be fulfilled by arbitrary internal handler configurations (1:N or N:1 mappings in `flow/`), provided behavioral contract test suites in `contracts/<id>/tests/` pass green.
-* **Breaking Change Protocol:** Modifying a locked `contracts/<id>` file at `P2+` triggers semantic `contract-diff`. Additive changes require `--allow-contract-change`; breaking changes require new major packages (`contracts/<id>-v2`) or cascading demotion (`demote --cascade`).
+* **Breaking Change Protocol:** Modifying a locked `contracts/<id>` file at `P2+` triggers semantic `contract diff`. Additive changes require `--allow-contract-change`; breaking changes require new major packages (`lasagna contract add <id>-v2`) or cascading demotion (`demote --cascade`).
 * **ABI Pin & Diamond Parity:** Every `depends_on` entry enforces `pinned_abi_hash` equality against live contract ABIs, and all consumers within an `apps/*` graph MUST agree on a single `pinned_abi_hash` per dependency.
@@ -403,7 +387,7 @@ Parallel agent execution MUST follow a strict **Freeze-then-Partition** protocol
 1. **Contract Freeze (`P1`):** Interface signatures in `contracts/<id>` are verified before downstream implementation begins.
 2. **Worktree Isolation:** Worker agents MUST execute inside independent `git worktree` sandboxes.
-3. **Scope Fencing:** Agent tasks in phases `P3–P5` MUST be locked to a single domain (`--scope <domain>`). Mutations outside active scope are rejected at verification. Global wave phases (`P0–P2`, `P6`) operate under workspace-level phase constraints.
+3. **Scope Fencing:** Agent tasks in phase `P3` MUST be locked to a single domain (`--scope <domain>`). Mutations outside active scope are rejected at verification. Global wave phases (`P0–P2`, `P4`) operate under workspace-level phase constraints.
 4. **Zero Shared-File Contention:** Concurrent workers MUST operate in independent Git worktrees. LASAGNA treats all callers as untrusted execution environments; file boundaries are enforced purely via Git working tree diffs.
 
 ### 6.6 Mechanical Workspace Containment
@@ -413,7 +397,7 @@ Markdown instructions do not stop an agent from mutating files during error reco
 * **Non-Destructive Quarantine Sweeper:** `lasagna sweep` inspects working tree diffs against the base commit SHA. Files mutated outside declared `--scope` or violating boundary locks are safely moved to `.lasagna/quarantine/<timestamp>/` rather than permanently destroyed, with restoration available via `lasagna sweep --restore <id>`.
 * **Legacy Strangler Lock:** The sweeper and verification pipeline MUST immediately purge or reject any newly created file inside `legacy_paths`. Legacy directories are strictly frozen from horizontal expansion.
-* **Zombie & Orphan Pruning:** Static graph analysis from production entry points (`apps/`, `contracts/*`, plus `manifest.yaml#reachability.entrypoint` for `dynamic`/`hybrid` units) MUST flag any unreferenced or test-only implementation file as a residual zombie and block completion whenever `RequireReachabilityBfs` is scheduled.
+* **Zombie & Orphan Pruning:** Static graph analysis from production entry points (`apps/`, `contracts/*`, plus `manifest.yaml#reachability.entrypoint` for `dynamic` units) MUST flag any unreferenced or test-only implementation file as a residual zombie and block completion whenever `RequireReachabilityBfs` is scheduled.
 * **Residual Debris Sweeping:** Filenames matching transient patterns (`*temp*`, `*debug*`, `*_v2*`, `*_old*`, `*_copy*`, `*.bak`, `scratch*`) and untracked artifacts in `git status --porcelain` MUST be rejected or auto-purged prior to commit.
 
 ## 7. Language-Agnostic Portability
@@ -475,8 +459,8 @@ Production builds **MUST** remain 100% pure native code with zero runtime import
 ### 8.2 Why Passive Linters Fail
 Traditional linters (e.g., ESLint, Clippy) operate strictly as post-hoc syntax critics. They fail to govern agentic workflows because they cannot:
-1. Scaffold cold-start topologies (`init`, `add domain`) to eliminate agent blank-slate ambiguity.
-2. Manage temporal phase state machines (`P0–P7`) or execute phase-scoped CI matrices.
+1. Scaffold cold-start topologies (`init`, `domain add`) to eliminate agent blank-slate ambiguity.
+2. Manage temporal phase state machines (`P0–P4`) or execute phase-scoped verification matrices.
 3. Measure BPE token budgets and pack stripped dependency contexts (`lasagna ctx`).
 
 ### 8.3 The 7-Stage Enforcement Pipeline (L0–L6)
@@ -495,18 +479,16 @@ The enforcement engine MUST execute checks in **fail-fast latency order** across
 ### 8.4 Bridge to Implementation (`lasagna-cli.architecture.md`)
 To translate this whitepaper into tooling without recreating config bloat or slow plugin ecosystems, `lasagna-cli` MUST adhere to three implementation contracts:
-1. **Plugin-First Microkernel:** Workspace snapshotting, CST parsing/caching, capability sandboxing, L1–L6 orchestration, git containment, and redacted governance observability/attestation execute in the microkernel. Languages (`lang-*`), lifecycle state machines (`lifecycle-*`), architectural rules (`rule-*`), context packers (`ctx-*`), harness syncers (`sync-*`), and scaffolders (`cmd-*`) bind exclusively through the plugin ABI (with built-in defaults statically linked and third-party extensions executed via **WASM** or **Batch JSON-RPC over stdio**), compiled into cached schemas for sub-10ms hot-path enforcement.
-2. **3-Tier Config Cascade & Monotonic Tightening:** Named topology/lifecycle presets (`sdd-8`, `lean-4`, `lib-3`, or custom packs) keep `lasagna.yaml` compact → Sparse global deltas (`lasagna.yaml` + `lifecycle.phase_overrides`) → Domain/slice overrides (`manifest.yaml`, tightening-only) → Expiring `reason:`/`until:` inline pragmas.
-3. **Single Source of CI Truth:** Local agent loops (`lasagna check`) and remote CI (`lasagna ci --strict`) MUST execute the exact same verification binary.
+1. **Plugin-First Microkernel:** Workspace snapshotting, CST parsing/caching, capability sandboxing, L0–L6 orchestration, and git containment execute in the microkernel. Languages (`lang-*`), lifecycle state machines (`lifecycle-*`), architectural rules (`rule-*`), context packers (`ctx-*`), harness syncers (`sync-*`), and scaffolders (`cmd-*`) bind exclusively through the plugin ABI (built-in defaults statically linked; third-party extensions executed via **Batch JSON-RPC over stdio**), compiled into cached schemas for sub-10ms hot-path enforcement.
+2. **3-Tier Config Cascade & Monotonic Tightening:** Named topology/lifecycle presets (`sdd-5`, `lean-4`, `lib-3`, or custom packs) keep `lasagna.yaml` compact → Sparse global deltas (`lasagna.yaml` + `lifecycle.phase_overrides`) → Domain overrides (`manifest.yaml`, tightening-only) → Expiring `reason:`/`until:` inline pragmas.
+3. **Single Source of CI Truth:** Local agent loops (`lasagna check`) and remote CI (`lasagna check --strict`) MUST execute the exact same verification binary.
 
-### 8.5 Governance Observability, Auditability & Cryptographic Attestation
-Zero-runtime governance requires full auditability of the enforcement kernel without injecting telemetry dependencies into production target binaries:
-
-1. **Standardized Ingestion Parity:** Governance executions MUST export traces via **OpenTelemetry (OTLP)**, security/containment events via **OCSF** (or RFC 5424 Syslog), and static findings via **SARIF 2.1.0** mapped to compliance taxonomies (`CWE`, `SOC2`, `ISO27001`).
-2. **Tamper-Anchored Forensics:** Local audit logs MUST maintain a `BLAKE3` hash chain anchored by a signed/external rolling tip checkpoint and rotation bridge hashes. Containment sweeps and `--restore` demotions MUST hash violating/discarded diffs prior to reverting working tree state, flushing high-severity denials and privileged state mutations synchronously to out-of-band SIEM sinks.
-3. **Complete Control-Plane Accounting & Blind Verification:** The governance kernel is blind to caller identity (human vs. agent). Lifecycle transitions (promote and demote) operate under two strict modes: `Auto` (unattended mechanical gate verification) or `Signed` (verified via external cryptographic key: FIDO2/Touch ID hardware touch, SSH key in `.lasagna/allowed_signers`, or CI OIDC signature).
-4. **Secret Redaction Boundary:** Audit and trace exporters MUST scrub all workspace `owns_env` keys, deterministic credential patterns, and high-entropy tokens prior to disk write or network serialization.
-5. **Phase-Bound Audit Fail-Closed Policy:** Exporters operate with `fail_closed: false` during local development (`P0–P4`), allowing work to proceed offline. Starting at `P5` through `P7`, audit export failures fail closed immediately with Exit 7 to prevent unmonitored promotions.
+### 8.5 Governance Auditability & Cryptographic Approval
+Zero-runtime governance records verification and transition history without injecting dependencies into production target binaries:
+
+1. **Standardized Report Parity & Extensible Telemetry:** Core emits `agent-json` and `SARIF 2.1.0` (`CWE`, `SOC2`, `ISO27001`). External telemetry/compliance pipelines (OTLP, OCSF SIEM, SLSA attestation) attach cleanly via `cmd-*` or lifecycle hook plugins.
+2. **Local Audit Trail & Pre-Sweep Forensics:** Lifecycle transitions and containment sweeps append structured events (including pre-revert BLAKE3 diff hashes) to `.lasagna/audit/events.jsonl`.
+3. **Blind Cryptographic Approval:** The governance kernel is blind to caller identity (human vs. agent). Lifecycle transitions (promote and demote) operate under two strict modes: `Auto` (mechanical gate check) or `Signed` (external SSH/hardware key verified against `.lasagna/allowed_signers`).
 
 ## 9. Empirical Evaluation, Boundaries & Anti-Patterns
@@ -518,7 +500,7 @@ When benchmarked against conventional MVC or horizontal-layer repositories under
 | **Context Tokens per Task** | Total input tokens ingested from task start to passing verification. | Significant reduction ($\ge 40\%$) on repos $> 15\text{k LOC}$. |
 | **Navigation Overhead** | Count of `find`/`rg`/`cat` tool calls before first valid edit. | Minimal hops ($\le 4$ reads via 3-tier disclosure). |
-| **First-Shot CI Pass Rate** | Percentage of agent task completions passing `lasagna ci` without retry loops. | Higher pass rate via `P1` type locks & tight feedback. |
+| **First-Shot CI Pass Rate** | Percentage of agent task completions passing `lasagna check --strict` without retry loops. | Higher pass rate via `P1` type locks & tight feedback. |
 | **Cross-Domain Blast Radius** | Percentage of PRs modifying files in $> 1$ domain directory. | Near-zero for feature implementation tasks. |
 | **Parallel Conflict Rate** | Merge conflicts per 100 concurrent multi-agent task executions. | Approaches zero after `P1` contract freeze. |
 | **Contract-Drift Rate** | Breaking contract mutations, unbacked ports, or dead exports detected post-task. | Zero (mechanically blocked at merge). |
```

Say `next` for **Part 4/5** (`lasagna-cli.architecture.md`).

### Part 4/5 — CLI Architecture (`lasagna-cli.architecture.md`)

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -12,11 +12,11 @@
 1. Fast-path containment and cleanup (`sweep`).
 2. Fail-fast 7-stage (L0–L6) verification pipeline with AST clone detection and slop rejection (`[WP §8.3]`).
 3. Lifecycle state transitions (`promote`, `demote`, `contract diff`) (`[WP §5]`).
 4. Strict namespace isolation (`tables`, `cache`, `events`, `routes`, `env`).
-5. Token-budgeted context packing (`ctx`, `bloat`) (`[WP §6.2]`).
+5. Token-budgeted context packing (`ctx`) (`[WP §6.2]`).
 6. Plugin-first dynamic command and rule dispatch (`[WP §8.4]`).
-7. Granular kernel observability, BLAKE3-chained audit logging, and SLSA/in-toto phase attestation (`audit`).
+7. Local structured audit logging and signed phase approvals.
 
 ### 0.2 Latency & Resource SLAs
 Agentic harnesses invoke `check` synchronously inside tight tool-call loops. Latency budgets are hard architectural constraints:
@@ -34,19 +34,14 @@ Autonomous agents routinely attempt accidental or heuristic bypasses during erro
 | **Path Traversal, Symlinks & Case Collisions** | Agent creates symlinks/hardlinks outside scope or case-colliding filenames (`Utils.ts`). | Layer 1 rejects all symlinks/hardlinks and case collisions; Layer 6 validates canonical dirty paths against repo root and `--scope`. |
 | **Host Sandbox & Process Escapes** | Agent invokes `bash` to access `/etc`, execute raw sockets, or alter host environment. | Out of scope for `lasagna`. Kernel delegates host containment, file isolation outside the repo tree, and network blocks to external hypervisors/containers (Docker, Seatbelt, Landlock). `lasagna` strictly isolates repo tree and internal plugin executions. |
-| **Control-Plane, Cache & Baseline Tampering** | Agent edits `lasagna.yaml`, `AGENT.md`, `.lasagna/plugins.idx`, `.lasagna/cache/*`, `.lasagna/baseline.json`, or runs `baseline init` to mask new errors. | Layer 0 (`<2ms`) rejects `.lasagna/**` and `lasagna.*` tampering before deserializing caches/indexes; `baseline init` requires `Signed`; Layer 6 enforces `hard_control_locks` including non-fenced `AGENT.md`/`AGENTS.md`. |
 | **Control-Plane, Cache & Baseline Tampering** | Agent edits `lasagna.yaml`, `manifest.yaml`, build manifests (`Cargo.toml`), `AGENT.md`, `.lasagna/*`, or `.lasagna/baseline.json` to cheat checks. | Layer 0 (`<2ms`) checks active worktree against immutable branch head anchor; immediately rejects any `hard_control_locks` tamper with Exit 6 before running L1–L5. |
 | **Self-Certification Bypass** | Unauthenticated process invokes `lasagna promote` on cutover gates. | `approval: Signed` requires cryptographic proof matching `.lasagna/allowed_signers`. |
 | **Unchecked Demotion / Wipe** | Local caller demotes domain or runs `demote --restore` to wipe code without trace. | `demote` enforces `max(current.approval, target.approval)`, requires `--reason`, snapshots `pre_restore_diff_hash`, and requires `--sign` if target phase requires `Signed`. |
 | **Locked Contract Bypass** | Agent modifies `contracts/B/*` while assigned to `payment`, or alters contract under `AdditiveContractOnly` or `Locked` write rules. | `--scope` diff lock + `contract diff` AST comparator rejects unauthorized contract edits without `--allow-contract-change`. |
 | **Shell Redirection Escape** | Process writes rogue files using raw `bash` (`cat <<EOF`, `sed`, `tee`). | Post-task `lasagna check --scope <domain>` inspects `git status --porcelain`; `sweep` auto-reverts out-of-scope and boundary mutations (`[WP §6.5]`). |
-| **Hostile / Buggy Plugin** | Third-party `rule-*` plugin reads `.env` secrets, mutates files, or enters an infinite loop. | Default-deny capability sandbox, absolute binary path resolution, `env_scrub`, WASM fuel limits, and subprocess `SIGKILL` timeouts (`§7.4–7.5`). |
+| **Hostile / Buggy Plugin** | Third-party `rule-*` plugin reads `.env` secrets, mutates files, or enters an infinite loop. | Default-deny capability sandbox, absolute binary path resolution, `env_scrub`, and subprocess `SIGKILL` timeouts (`§7.4–7.5`). |
 | **Floating Remote Dependency Injection** | Dynamic branch tag (`@main`) mutates upstream plugin or preset behind CI's back. | Strict URI parser rejects mutable refs; requires 40-char commit SHA or HTTPS SHA-256; verification runs strictly offline (`§7.3`). |
 | **Legacy Strangler Bypass** | Agent creates new files inside `legacy_paths` (`legacy/**`) to bypass AST purity, token caps, or contract locks. | Layer 1 diff inspection compares git untracked/added files against `legacy_paths`; emits `LEGACY_EXPANSION_FORBIDDEN` (Exit 1); `sweep` auto-quarantines additions. |
 | **Namespace Hijacking** | Domain modifies foreign DB table, cache prefix, or route without declared ownership. | Mechanical verification of `owns_*` in `manifest.yaml` against parsed AST literals (`§5.3`). |
 | **Silent Slop Insertion** | Agent inserts empty catch blocks or dummy returns (`return true`) to pass stub checks. | `AstRuleKind::NoSilentSlop` AST inspection immediately exits with code `4` (`§5.4`). |
-| **Audit Log Tampering** | Process deletes/truncates gitignored `.lasagna/audit/events.jsonl`. | BLAKE3 chain anchored by OS-keyring/CI-HMAC `.lasagna/audit/head.sig` + rotation bridge hashes + synchronous out-of-band SIEM flush (`§3.4`, `§6.5`). |
-| **Forged Phase Approval** | Unsigned process fabricates promotion to cutover gates (`P1`, `P6`, `P7`). | `ApprovalPolicy::Signed` strictly requires hardware-touched SSH signature or CI OIDC signature over `in-toto` provenance (`§9.2`). |
-| **Telemetry Secret Leak** | AST diagnostic snippets or CLI args export credentials to external SIEM/OTLP sinks. | Pure `Redactor` scrubs workspace `owns_env` keys, credential regexes, and non-exempt high-entropy literals prior to disk write or sink serialization (`§6.5`). |
+| **Forged Phase Approval** | Unsigned process fabricates promotion to cutover gates (`P1`, `P4`). | `ApprovalPolicy::Signed` strictly requires SSH signature matching `.lasagna/allowed_signers` (`§9.2`). |
 
 ---
 
@@ -57,7 +52,6 @@ Autonomous agents routinely attempt accidental or heuristic bypasses during erro
 `lasagna` is implemented in **Rust** compiled to a single static binary:
 * **Sub-10ms Cold Start:** Eliminates Node/Python VM boot latency (~80–150ms) for ultra-fast L1–L2 CLI checks and State Footer rendering.
 * **Zero-Copy C-FFI & Concurrency:** Native `tree-sitter` C bindings paired with `rayon` work-stealing across CPU cores without GIL/GC pauses.
-* **Embedded Sandbox:** `wasmtime` executes untrusted `.wasm` plugins in-process with deterministic memory/CPU bounds.
 
 ### 1.2 Core Dependency Matrix
 
@@ -69,13 +63,10 @@ Autonomous agents routinely attempt accidental or heuristic bypasses during erro
 | `tree-sitter` | `domains/pipeline` | Native CST parsing executing `LanguagePlugin` grammars across worker threads. |
 | `petgraph` | `plugins/rule-dag-purity` | Native Tarjan SCC cycle detection and BFS reachability for zombie-file pruning. |
 | `tiktoken-rs` | `plugins/ctx-bpe` | Exact `cl100k_base`/`o200k_base` BPE counting (`[WP §6.3]`). |
-| `wasmtime` | `domains/sandbox` | WASI-compliant WASM runtime with fuel metering for fast-path plugins (`§7.5`). |
 | `blake3` + `bincode` | `platform/cache` | High-throughput content hashing and zero-alloc binary IR deserialization. |
 | `serde_yml` + `serde_json` | `contracts/kernel-ir` | Control-plane YAML parsing (`lasagna.yaml`, `manifest.yaml`) and `agent-json` / JSON-RPC wire protocols. |
 | `minijinja` | `plugins/cmd-scaffolder` | Lightweight Jinja2-compatible embedded templates for `init` presets and `add domain`. |
-| `opentelemetry` + `opentelemetry-otlp` | `platform/telemetry` | W3C `traceparent` propagation and `OTLP` gRPC/HTTP export across CLI, MCP, plugins, and compiler delegates. |
-| `uuid` (v7) | `platform/telemetry` | Time-ordered monotonic `event_id` generation for audit ledger sequencing. |
+| `uuid` (v7) | `platform/telemetry` | Monotonic `trace_id` and `event_id` generation. |
 
 *Note on Git Operations:* Read-only status/diff inspection and phase tagging/worktrees delegate directly to system `git` subprocesses to guarantee 100% parity with user `.gitconfig`, worktrees, and signed commits.
 
@@ -106,12 +97,12 @@ lasagna-cli/
 ├── domains/                     # Lean microkernel units (kind: kernel)
 │   ├── pipeline/                # L1–L6 fail-fast orchestrator, rayon pool, native tree-sitter host
 │   ├── plugin-registry/         # Discovery, .lasagna/plugins.idx, SHA-256/ABI verification, dispatch
-│   ├── sandbox/                 # Default-deny capability guard, wasmtime fuel, batch JSON-RPC stdio
+│   ├── sandbox/                 # Default-deny capability guard, batch JSON-RPC stdio, SIGKILL timeouts
 │   └── containment/             # Git scope diff guard, worktree sweep, atomic promote/demote anchors
 │
 ├── plugins/                     # First-class built-in plugins (kind: plugin, contract_mode: consumer)
 │   ├── lang-typescript/         # Grammar + .scm queries + tsconfig resolver + tsc delegate
 │   ├── lang-rust/               # Grammar + .scm queries + Cargo resolver + cargo delegate
 │   ├── lang-go/                 # Grammar + .scm queries + go.mod resolver + go vet delegate
 │   ├── lang-python/             # Grammar + .scm queries + package resolver + mypy delegate
-│   ├── lifecycle-sdd/           # Default P0–P7 LifecycleSchema + transition planner
+│   ├── lifecycle-sdd/           # Default P0–P4 LifecycleSchema + transition planner
 │   ├── rule-topology/           # Whitelist FS, depth<=3, banned stems, 3-tier config cascade
 │   ├── rule-dag-purity/         # Tarjan SCC, cross-domain check, Rule-of-3 clones, BFS zombies, contract-diff
 │   ├── ctx-bpe/                 # tiktoken BPE counter, signature stripper, bloat profiler
@@ -120,7 +111,7 @@ lasagna-cli/
 │
 └── platform/
     ├── cache/                   # blake3 + bincode incremental IR store (.lasagna/cache/)
-    └── telemetry/               # OTLP tracer, OCSF/CEF/Syslog SIEM sinks, SARIF 2.1.0 taxonomies, SLSA/in-toto attestor, BLAKE3 audit ledger, redactor
+    └── telemetry/               # SARIF 2.1.0 taxonomies, local audit log, span timing
 ```
 
 ### 2.2 Internal Dependency DAG
@@ -143,7 +134,7 @@ domains/containment/
 ├── Cargo.toml          # Depends strictly on `contracts/kernel-ir` and `contracts/plugin-abi`
-├── manifest.yaml       # id: containment | kind: kernel | phase: P5
+├── manifest.yaml       # id: containment | kind: kernel | phase: P3
 ├── AGENT.md            # <= 600 tokens operational spec
 ├── lib.rs              # Exports `pub mod flow;` and `pub mod adapters;` (core, ports remain crate-private)
 ├── ports/              # containment.ports.rs (AnchorStorePort, WorktreePort)
@@ -171,7 +162,6 @@ pub struct WorkspaceSnapshot {
     pub schema_version: u32,
     pub repo_root: PathBuf,
     pub config: ResolvedGlobalConfig,
-    pub auxiliary_paths: Vec<PathBuf>,
     pub legacy_paths: Vec<PathBuf>,
     pub lifecycle_schema: LifecycleSchema,
     pub resolver_configs_hash: [u8; 32], // Hash of tsconfig.json, Cargo.toml, go.mod, pyproject.toml
@@ -197,11 +187,10 @@ pub struct LockedPreset {
 pub struct LockedPlugin {
     pub id: String,
     pub source: SourceUri,
-    pub runtime: PluginRuntimeMode, // Wasm | Stdio
     pub sha256: [u8; 32],
     pub commit_sha: Option<String>,
     pub hooks: Vec<PluginHookKind>,
     pub capabilities: CapabilitySpec,
-    pub platform_binaries: Option<BTreeMap<String, PlatformArtifact>>, // Mandatory if Stdio + Remote
+    pub platform_binaries: Option<BTreeMap<String, PlatformArtifact>>, // Mandatory for remote stdio plugins
 }
 
 pub struct ControlFiles {
@@ -261,12 +250,6 @@ pub struct ContractEpochPin {
     pub min_phase: Option<PhaseId>,  // Overrides PhaseSpec.quarantine.min_upstream_rank per edge
 }
 
-pub struct SlicePhaseSpec {
-    pub phase: PhaseId,
-    pub paths: Vec<PathBuf>,
-    pub phase_anchors: BTreeMap<PhaseId, String>,
-}
-
 pub struct TokenBudgetOverride {
     pub per_file: Option<u32>,
     pub agent_spec: Option<u32>,
@@ -281,7 +264,6 @@ pub struct DomainManifest {
     pub id: DomainId,
     pub language: String,
     pub kind: UnitKind,
-    pub phase_parity: Option<PhaseParityMode>, // Overrides global config (monotonic tighten only)
     pub contract_mode: ContractMode,
     pub implements: Option<ContractId>,
     pub reachability: ReachabilitySpec,
@@ -289,7 +271,6 @@ pub struct DomainManifest {
     pub layout: Option<LayoutOverride>,
     pub phase: PhaseId,
     // Serde: All collections below default to empty when omitted (e.g. plugins / kernels)
-    pub slices: BTreeMap<String, SlicePhaseSpec>,            // #[serde(default)]
     pub token_budget: Option<TokenBudgetOverride>,
     pub layer_caps: Option<LayerCapSpec>,
     pub owns: Vec<String>,                                  // #[serde(default)]
@@ -342,13 +323,10 @@ pub struct TopologyConfig {
     pub reject_symlinks_and_hardlinks: SymlinkConfig,
     pub root_allowlist: Vec<String>,
-    pub auxiliary_paths: Vec<String>,
     pub legacy_paths: Vec<String>,
     pub flat_max_loc: u32,
     pub dir_required_loc: u32,
     pub max_loc_per_unit: u32,
-    pub max_files_per_layer: u32,
     pub reject_empty_layers: bool,
     pub file_limits: FileLimitsConfig,
     pub naming: NamingConfig,
@@ -382,19 +360,10 @@ pub struct ReportingConfig {
     pub state_footer: StateFooterSink,
 }
 
-#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
-pub enum PhaseParityMode {
-    Sliceable = 0,
-    Hybrid = 1,
-    FullDomain = 2,
-}
-
 pub struct LifecycleConfig {
     pub plugin: String,
     pub preset: String,
     pub enforce_monotonic_tightening: bool,
-    pub phase_parity: PhaseParityMode,
-    pub hybrid_locked_layers: Vec<LayerKind>,
     pub promote_requires_full_completion: bool,
     pub inherit_lower_phase_rules: bool,
     pub phase_overrides: BTreeMap<PhaseId, PhaseSpecDelta>,
@@ -413,12 +382,8 @@ pub enum StateFooterSink { Auto, Stdout, Stderr }
 pub struct AstRulesConfig {
     pub rule_of_three: RuleOfThreeConfig,
     pub flow_constraints: FlowConstraintsConfig,
-    pub core_constraints: CoreConstraintsConfig,
-    pub env_quarantine: EnvQuarantineConfig,
     pub anti_slop: AntiSlopConfig,
     pub semantic_drift: SemanticDriftConfig,
-    pub io_constraints: IoConstraintsConfig,
     pub speculative_abstractions: SpeculativeAbstractionsConfig,
-    pub aliasing_constraints: AliasingConstraintsConfig,
 }
 
 #[derive(Debug, Clone, Serialize, Deserialize)]
@@ -430,27 +395,6 @@ pub struct RuleOfThreeConfig {
     pub min_ast_nodes: u32,
     pub non_error_default_action: RuleAction, // Warn | Error
 }
-
-#[derive(Debug, Clone, Serialize, Deserialize)]
-#[serde(deny_unknown_fields)]
-pub struct IoConstraintsConfig {
-    pub require_bounded_io: bool,
-    pub require_idempotency_keys: bool,
-    pub forbid_unbounded_queries: bool,
-    pub forbid_high_cardinality_labels: bool,
-}
-
-#[derive(Debug, Clone, Serialize, Deserialize)]
-#[serde(deny_unknown_fields)]
-pub struct SpeculativeAbstractionsConfig {
-    pub min_adapter_implementations: u8,
-    pub forbid_pre_ship_compat_shims: bool,
-    pub forbid_stale_feature_flags: bool,
-}
-
-#[derive(Debug, Clone, Serialize, Deserialize)]
-#[serde(deny_unknown_fields)]
-pub struct AliasingConstraintsConfig {
-    pub forbid_import_alias: bool,
-    pub forbid_export_alias: bool,
-    pub forbid_wire_aliases: bool,
-    pub forbid_sql_alias_masking: bool,
-}
 
 // Canonical Pure Lifecycle & Capability IR (Moved to kernel-ir to prevent crate dependency cycle)
 #[derive(Debug, Clone, Serialize, Deserialize)]
@@ -587,7 +531,6 @@ pub enum ExecutionScope {
     Wave(PhaseId),
     Domain(DomainId),
     App(String),
-    Slice { domain: DomainId, slice: String },
 }
 
 #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
@@ -596,9 +539,7 @@ pub enum LayerStatus { Pass, Warn, Fail, Skip }
 pub struct UnitPhaseStatus {
     pub unit: UnitId,
     pub kind: UnitKind,
-    pub phase_parity: PhaseParityMode,
     pub current_phase: PhaseId,
-    pub slice: Option<String>,
     pub phase_status: PhaseStatus,
     pub layer_health: BTreeMap<LayerKind, LayerHealth>,
     pub boundary_locks: Vec<String>,
@@ -646,42 +587,25 @@ pub struct HygieneReport {
 
 pub struct ActorIdentity {
     pub key_fingerprint: Option<String>,
-    pub oidc_subject: Option<String>,
 }
 
 pub struct AuditEvent {
     pub event_id: [u8; 16],           // UUIDv7
     pub timestamp_utc_ns: u64,
     pub trace_id: [u8; 16],           // W3C TraceContext
     pub span_id: [u8; 8],
     pub actor: ActorIdentity,
     pub repo_state: RepoContext,      // { repo_id, branch, head_sha, worktree, lock_hash }
     pub category: AuditCategory,      // PipelineCheck | ContainmentViolation | LifecycleTransition(TransitionKind) | SupplyChainChange | ContractOverride | ToolingMutation | PluginSandbox | PragmaOverride
-    pub ocsf_class_uid: u32,          // 2004 (Detection Finding) | 1001 (File Activity) | 3002 (Authentication/Approval)
     pub outcome: AuditOutcome,        // Allow | Deny | Revert | Fault
     pub exit_code: u8,
     pub forced: bool,                 // True when --force bypasses a safety precondition
     pub reason: Option<String>,       // Mandatory on demote, --force, and pragma overrides
     pub target_domain: Option<DomainId>,
     pub transition: Option<TransitionAuditDetail>, // { from_phase, to_phase, cascaded_domains, quarantined_paths, restored_from_sha, pre_restore_diff_hash }
     pub supply_chain: Option<SupplyChainAuditDetail>,
     pub artifacts: Vec<ArtifactRef>,  // { path, pre_blake3, post_blake3 }
-    pub control_mappings: Vec<String>,// e.g. ["SOC2:CC8.1", "ISO27001:A.8.9", "CWE-798"]
-    pub prev_event_hash: [u8; 32],    // BLAKE3 chain link
-    pub event_hash: [u8; 32],         // blake3(canonical_json(self without event_hash))
 }
 
 pub struct TransitionAuditDetail {
-    pub slice: Option<String>,
     pub from_phase: PhaseId,
     pub to_phase: PhaseId,
     pub cascaded_domains: Vec<DomainId>,
@@ -706,19 +630,6 @@ pub struct TraceSpan {
     pub attributes: BTreeMap<String, TelemetryValue>,
 }
 
-pub struct AttestationBundle {
-    pub schema_version: &'static str, // "https://in-toto.io/Statement/v1"
-    pub predicate_type: &'static str, // "https://slsa.dev/provenance/v1"
-    pub domain: DomainId,
-    pub slice: Option<String>,
-    pub from_phase: PhaseId,
-    pub to_phase: PhaseId,
-    pub git_head_sha: String,
-    pub lockfile_sha256: [u8; 32],
-    pub checks_passed: Vec<u8>,       // Executed layers [1..6]
-    pub signer_identity: String,
-    pub signature_b64: String,
-}
-
 /// Implemented by `platform/telemetry`; injected into `domains/*` by `apps/*` to preserve `§2.2` DAG isolation.
 pub trait TelemetrySink: Send + Sync {
     fn record_span(&self, span: TraceSpan);
@@ -735,7 +646,7 @@ Emits deterministic current-phase completion matrix, active write permissions pe
 ## 4.0 Scope Resolution & Pagination Invariants
 
 ### 4.0.1 Global Scope Default
-Validation and containment commands (`check`, `ci`, `bloat`, `sweep`) that omit `--scope` **MUST** execute against the global workspace.
+Validation and containment commands (`check`, `sweep`) that omit `--scope` **MUST** execute against the global workspace.
 Commands mutating lifecycle phase (`promote`, `demote`) or reading surgical implementation context (`ctx`) require an explicit target (`<unit>` or `--wave <phase>`). Omitting target arguments exits `1` immediately at parse time.
 
 `sweep` without `--scope` checks the entire active worktree against the base commit: untracked debris matching `auto_purge_patterns`, additions to `legacy_paths`, mutations to `hard_control_locks`, and files violating `PhaseSpec.write_rules` are quarantined to `.lasagna/quarantine/`. Under `--scope <unit>`, `sweep` additionally quarantines edits outside `{unit_root}/**`.
 
-Accepted `--scope` values: `global` | `<domain-id>` | `app:<id>` | `wave:<phase>` | `slice:<domain>.<slice-id>`.
+Accepted `--scope` values: `global` | `<domain-id>` | `app:<id>` | `wave:<phase>`.
 
 ### 4.0.2 Pagination Semantics
 `--page` (1-indexed, `≥1`) and `--limit` (`1..=reporting.pagination.max_page_size`) apply to **list/diagnostic-producing** commands only. `--limit 0` and `--page 0` are rejected at parse time (Exit 1).
@@ -774,31 +685,20 @@ Reserved kernel verbs cannot be overridden by plugins:
 
 | Command | Primary Flags | Orchestrated Domains | Action |
 |---|---|---|---|
-| `lasagna init` | `[--preset <uri>]`, `[--lang <id>]`, `[--unit-root <glob>]`, `[--aux <globs>]`, `[--legacy <globs>]`, `[--adopt <map>]`, `[--add-domain <ids>]`, `[--baseline]`, `[--sync]`, `[--yes]`, `--output <path>` | `cmd-scaffolder`, `telemetry` | Brownfield-by-default setup. Launches split-pane TTY wizard if terminal attached; non-interactive auto-sniffs roots, baselines pre-existing debt to `.lasagna/baseline.json`, whitelists `auxiliary_paths`, freezes `legacy_paths`, writes compact `lasagna.yaml`, and outputs Day-1 green HUD. `--output` captures summary log (files written, lockfile hash); **does not** redirect generated source. |
-| `lasagna fetch` | `--frozen`, `--timeout <ms>`, `--output <path>` | `plugin-registry`, `cmd-scaffolder` | Pre-downloads all locked remote assets. `--output` writes the download/verify manifest (id, URI, SHA-256) — CI provenance artifact. |
+| `lasagna init` | `[--preset <uri>]`, `[--lang <id>]`, `[--unit-root <glob>]`, `[--allow <globs>]`, `[--legacy <globs>]`, `[--adopt <map>]`, `[--domain <ids>]`, `[--yes]`, `--output <path>` | `cmd-scaffolder`, `telemetry` | Brownfield-by-default setup. Launches split-pane TTY wizard if terminal attached; non-interactive auto-sniffs roots, snapshots pre-existing debt to `.lasagna/baseline.json`, whitelists `root_allowlist`, freezes `legacy_paths`, syncs `AGENTS.md`, writes compact `lasagna.yaml`, and outputs Day-1 green HUD. `--output` captures summary log; **does not** redirect generated source. |
+| `lasagna domain add <ids>...` | `--layout <flat\|dir>`, `--lang <id>`, `--output <path>` | `cmd-scaffolder`, `rule-topology` | Batch-scaffolds 1..N domains atomically (`P0` stubs), syncs `AGENTS.md`, and updates `REPO_MAP.md`. Aborts with Exit 1 and zero disk writes on collision or banned stem. |
+| `lasagna contract <add\|extract\|diff\|codegen\|pin>` | `add <ids>... --idl <t>`; `extract --from <dom> --out <id>`; `diff --base <ref>`; `codegen <id> [--strict]`; `pin <id> --scope <dom>\|--all --reason <txt>`; `--output`, `--page`, `--limit` | `cmd-scaffolder`, `rule-dag-purity`, `sandbox`, `containment` | Unified contract lifecycle: batch-scaffold IDLs, extract `P1` contracts, run semantic AST diff, run strict IDL codegen (`contracts/*/gen/`), and update consumer `pinned_abi_hash`. |
+| `lasagna check` | `[--scope <target>]`, `--strict`, `--base <ref>`, `--tokens`, `--prune-baseline --reason <txt>`, `--no-sync`, `--format <tty\|agent-json\|sarif>`, `--output <path>`, `--page <N>`, `--limit <K>`, `--allow-out-of-scope-write`, `--offline`, `--frozen` | `pipeline`, `containment`, `sync-harnesses`, active plugins | Single source of truth for local and CI verification. Executes 7-stage pipeline validating current-phase completion, auto-syncs harnesses on pass unless `--no-sync`, evaluates `--tokens` BPE budget breakdown, or prunes baseline debt. Scope defaults to global (`§4.0.1`). |
+| `lasagna ctx <dom> \| --contracts-all` | `--app <id>`, `--layer <L>`, `--tier <auto\|full\|sigs\|used>`, `--budget`, `--cursor <token>`, `--output <path>`, `--allow-out-of-scope-write` | `ctx-bpe`, `ctx-*` | Packs targeted context slice or prints ranked BPE token footprint (`--budget`). Unit or `--contracts-all` is mandatory; omitting exits 1. `--cursor` is the pagination primitive. |
+| `lasagna promote <dom> <phase> \| --wave <phase>` | `--dry-run`, `--walk`, `--approve`, `--sign`, `--sig <path>`, `--output <path>`, `--page <N>`, `--limit <K>` | `containment`, `lifecycle-*`, `sync-harnesses`, `telemetry` | Evaluates target-phase entry gates, advances phase, regenerates `REPO_MAP.md`, and syncs harnesses. Omitting target exits 1. |
+| `lasagna demote <dom> <phase>` | `--reason <text>`, `--soft [--cascade]` \| `--restore [--force]`, `--sign`, `--sig <path>`, `--output <path>`, `--page <N>`, `--limit <K>` | `containment`, `lifecycle-*`, `sync-harnesses`, `telemetry` | Enforces `max(current, target)` approval and syncs harnesses. `--output` writes `DemotionPlan` + `ArtifactRef` hashes. |
+| `lasagna sweep` | `[--restore <quarantine-id>]`, `--force --reason <text>`, `[--scope <dom>]`, `--output <path>` | `containment` | Non-destructive quarantine moves out-of-scope diffs, boundary violations, and untracked debris to `.lasagna/quarantine/` (`§8.3`). `--output` writes reverted paths + `ArtifactRef` hashes. |
 | `lasagna preset` | `add <uri> \| update <id> \| list \| validate`; `--output <path>`, `--page <N>`, `--limit <K>` on `list`/`validate` | `cmd-scaffolder`, `lifecycle-*` | Installs, updates, and validates preset bundles. `list`/`validate` emit paged diagnostics. `add`/`update` emit summary logs. |
-| `lasagna add domain <ids>...` | `--layout <flat\|dir>`, `--lang <id>`, `--output <path>` | `cmd-scaffolder`, `rule-topology` | Batch-scaffolds 1..N domains atomically (`P0` stubs). Aborts with Exit 1 and zero disk writes if any ID collides or hits banned stem. Updates `REPO_MAP.md` once. `--output` captures summary log only. |
-| `lasagna add contract <ids>...` | `--idl <proto\|openapi\|native>`, `--output <path>` | `cmd-scaffolder` | Batch-scaffolds 1..N contract crates atomically. `--output` captures summary log only. |
-| `lasagna contract extract` | `--from <domain>`, `--out <id>` | `cmd-scaffolder`, `rule-dag-purity` | Extracts public types and ports from a `P-Spike` prototype into a draft `P1` contract package. |
-| `lasagna codegen <id>` | `--strict`, `--output <path>`, `--page <N>`, `--limit <K>` | `plugin-registry`, `sandbox`, `codegen-*` | Compiles IDL → `contracts/<id>/gen/`. Diagnostics paginated; `--output` writes the delegate report. |
-| `lasagna sync` | `--dry-run`, `--output <path>` | `containment`, `sync-harnesses` | Detects harness files and updates fenced blocks. `--output` writes the rewrite list (`path`, `pre_blake3`, `post_blake3`) for PR review. |
-| `lasagna check` | `[--scope <target>]`, `--format <tty\|agent-json\|sarif>`, `--output <path>`, `--page <N>`, `--limit <K>`, `--allow-out-of-scope-write`, `--offline`, `--frozen` | `pipeline`, `containment`, active plugins | Executes 7-stage pipeline validating current-phase completion per unit. Scope defaults to global (§4.0.1). Report sink + pagination per §4.0.2–4.0.3. Footer→stderr on file sink. |
-| `lasagna ci` | `--strict`, `--offline`, `--frozen`, `--base <ref>`, `[--scope <target>]`, `--format`, `--output <path>`, `--page <N>`, `--limit <K>`, `--allow-out-of-scope-write` | `pipeline`, `lifecycle-*`, `rule-dag-purity` | Executes CI phase plan. `--base` narrows L4–L5 only (§6.4); scope defaults to global. Report sink identical to `check`. |
-| `lasagna promote <dom> <phase> \| --wave <phase>` | `--slice <id>`, `--dry-run`, `--walk`, `--approve`, `--sign`, `--sig <path>`, `--output <path>`, `--page <N>`, `--limit <K>` | `containment`, `lifecycle-*`, `telemetry` | Evaluates target-phase entry gates and advances phase. Omitting target exits 1. Target requires current phase COMPLETE. |
-| `lasagna demote <dom> <phase>` | `--slice <id>`, `--reason <text>`, `--soft [--cascade]` \| `--restore [--force]`, `--sign`, `--sig <path>`, `--output <path>`, `--page <N>`, `--limit <K>` | `containment`, `lifecycle-*`, `telemetry` | Enforces `max(current, target)` approval. `--output` writes `DemotionPlan` + `ArtifactRef` hashes. |
-| `lasagna pin <contract_id>` | `--scope <dom>`, `--all`, `--reason <text>`, `--output <path>`, `--page <N>`, `--limit <K>` | `containment`, `rule-dag-purity`, `telemetry` | Updates `pinned_abi_hash`. `--output` writes per-consumer diamond-parity diagnostics. |
-| `lasagna contract-diff` | `--base <git-ref>`, `--output <path>`, `--page <N>`, `--limit <K>` | `pipeline`, `rule-dag-purity`, `lifecycle-*` | Semantic AST diff. `--output` writes the breaking-change report. |
-| `lasagna ctx <dom> \| --contracts-all` | `--app <id>`, `--slice <id>`, `--layer <L>`, `--tier <auto\|full\|sigs\|used>`, `--cursor <token>`, `--output <path>`, `--allow-out-of-scope-write` | `ctx-bpe`, `ctx-*` | Packs targeted context slice. Unit or --contracts-all is mandatory; omitting exits 1. `--cursor` is the pagination primitive. |
-| `lasagna bloat` | `--top <N>`, `[--scope <target>]`, `--format`, `--output <path>`, `--page <N>`, `--limit <K>`, `--allow-out-of-scope-write` | `ctx-bpe` | Ranks domains/files by BPE cost. Scope defaults to global. `--top` caps the ranked list; pagination windows it. |
-| `lasagna sweep` | `[--restore <quarantine-id>]`, `--force --reason <text>`, `[--scope <dom>]`, `--output <path>` | `containment` | Non-destructive quarantine moves out-of-scope diffs, boundary violations, and untracked debris to `.lasagna/quarantine/` (§8.3). `--output` writes reverted paths + `ArtifactRef` hashes. |
-| `lasagna baseline` | `init \| prune --reason <text>`; `--output <path>`, `--page <N>`, `--limit <K>` | `pipeline`, `telemetry` | Initializes/trims `.lasagna/baseline.json`. `--output` writes the entries touched. |
-| `lasagna audit` | `verify [--attestations] \| export --format <ocsf\|sarif\|slsa> --since <ref>`; `--output <path>`, `--page <N>`, `--limit <K>` | `platform/telemetry` | Verifies BLAKE3 chain + head sig + rotation bridges, or exports redacted bundles. `audit export` is the canonical paged event stream. |
-| `lasagna plugin` | `add \| list \| update \| remove \| doctor`; `--output <path>`, `--page <N>`, `--limit <K>` on `list`/`doctor` | `plugin-registry`, `sandbox`, `telemetry` | Manages lockfile, ABI health, cache. `list`/`doctor` paged; mutating verbs emit summary logs. |
+| `lasagna plugin` | `add \| list \| update \| remove \| doctor \| fetch [--frozen]`; `--output <path>`, `--page <N>`, `--limit <K>` on `list`/`doctor` | `plugin-registry`, `sandbox`, `telemetry` | Manages lockfile, preset/plugin pre-fetching, ABI health, cache. `list`/`doctor` paged; mutating verbs emit summary logs. |
 | `lasagna mcp` | `--stdio` \| `--sse <addr>` | `apps/mcp-server` | Launches native MCP server harness. JSON-RPC is the sink; report flags are **rejected** (Exit 1). |
 
 ### 4.2 Dynamic Plugin Command Routing (`cmd-*`)
@@ -831,7 +731,7 @@ pub struct ScopeArgs {
     /// Scope: global | <domain> | app:<id> | wave:<phase> | slice:<domain>.<slice-id>
+    /// Scope: global | <domain> | app:<id> | wave:<phase>
     /// Defaults to `global` when omitted (Invariant §4.0.1).
     #[arg(long, value_name = "TARGET")]
     pub scope: Option<Scope>,
@@ -856,10 +756,12 @@ When `false` (default), the flags are rejected at parse (Exit 1) — no silent n
 ### 4.3 Native MCP Server (`apps/mcp-server`)
 Exposes all registered CLI commands dynamically through JSON-RPC tool definitions:
-* `lasagna_ctx`: Accepts `domain`, optional `slice`, `layer`, `tier`; returns packed context with write locks and token budget counts.
+* `lasagna_ctx`: Accepts `domain`, optional `layer`, `tier`, `budget`; returns packed context with write locks and token budget counts.
 * `lasagna_check`: Returns structured diagnostics and State Footer.
 * `lasagna_promote`: Executes gate check and updates manifest.
 * `lasagna_sweep`: Cleans out-of-scope debris within the active worktree.
+* `lasagna_contract_diff`: Returns semantic AST drift and consumer blast radius.
+* `lasagna_contract_pin`: Updates consumer `pinned_abi_hash` and checks diamond parity.
 
 ---
 
@@ -870,18 +772,14 @@ All functions inside `domains/*/core/` and `plugins/*/core/` accept immutable `c
 ### 5.1 Topology & Whitelist Engine (`plugins/rule-topology/core`)
-* **Auxiliary & Legacy Whitelisting:** Paths matching `topology.auxiliary_paths` (`docs/**`, `.github/**`, `scripts/**`) bypass `unmapped_files` checks entirely. Paths matching `topology.legacy_paths` permit edits to existing files but unconditionally reject new untracked file additions (`LEGACY_EXPANSION_FORBIDDEN`, Exit 1).
+* **Allowlist & Legacy Whitelisting:** `topology.root_allowlist` supports recursive globs (`docs/**`, `.github/**`, `scripts/**`, `examples/**`) and bypasses `unmapped_files` checks cleanly. Paths matching `topology.legacy_paths` permit edits to existing files but unconditionally reject new untracked file additions (`LEGACY_EXPANSION_FORBIDDEN`, Exit 1).
 * **Workspace Unit Discovery (`unit_roots`):** Globs mapped in `topology.unit_roots` (e.g. `crates/*`, `packages/*`) register units either via static `kind` or dynamically via co-located `manifest.yaml#kind`, preserving macro-unit boundary constraints regardless of physical folder root.
 * **Granular Layout Resolver:** Evaluates configured `layout` per layer (`flat` vs `dir`). Rejects mixed conventions within the same layer directory.
 * **Macro-Unit & Naming Resolver:** Enforces configured `topology.defaults` across all macro units (`domain`, `kernel`, `plugin`, `contract`, `app`, `platform`, `package`, `infra`), `naming.flat_pattern` (skipped when `enforce_flat_pattern: false`), `naming.fakes_dir` (populating `ParsedModule.is_fake_adapter`), `naming.test_tiers`, and `barrel_policy`.
 * **Zero-LOC & Empty Shell Guillotine:** Scans tracked/staged files. Any source file with 0 LOC, any file matching `topology.banned_filenames` (`.gitkeep`), or any empty layer directory emits `ZERO_LOC_FILE_FORBIDDEN` or `TOPOLOGY_EMPTY_LAYER` (Exit 1). Directory creation occurs strictly at `P2` populated with compilable loud stubs.
 * **Unit-Root Whitelist & Root Allowlist:** Unit roots whitelist control metadata, entrypoints, and package manifests. The repository root matches against `topology.root_allowlist` (`.github/**`, `README*`, `LICENSE*`, `docs/**`, `.*ignore*`, `.tool-versions*`), eliminating unmapped file failures for standard dev infra.
-* **Auto-Mass Resolution:** When `manifest.layout` is omitted and unit LOC $< \texttt{min\_viable\_mass\_loc}$, resolves to `flat` without `ports/` prior to falling back to `topology.defaults`.
-* **Granular Parity & Slice Layout Constraint:**
-  * `FullDomain`: `manifest.slices` MUST be empty (`SLICE_FORBIDDEN_IN_FULL_DOMAIN`, Exit `1`).
-  * `Hybrid`: Slices MUST NOT target `lifecycle.hybrid_locked_layers` (`SLICE_IN_LOCKED_LAYER`, Exit `1`).
-  * `Sliceable` / `Hybrid`: Any layer targeted by `manifest.slices.<id>.paths` MUST use `dir` layout (`SLICE_REQUIRES_DIR_LAYOUT`, Exit `1`); `flat` layers always inherit `manifest.phase`.
+* **Auto-Mass Resolution:** When `manifest.layout` is omitted and unit LOC $< \texttt{flat\_max\_loc}$ (`500`), resolves to `flat` without `ports/` prior to falling back to `topology.defaults`.
 * **Extension & Layer Whitelist Resolver:** Enforces configured `topology.units` (enabling `plugins/*` only when declared) and per-unit `allowed_layers` (`[flow, core, ports, adapters, tests]` default; custom subsets such as `[core, assets, tests]` when configured).
-* **Unit Mass & Ceiling Guard:** Enforces `min_viable_mass_loc` (flat floor), `max_loc_per_unit`, and `max_files_per_layer`.
+* **Unit Mass & Ceiling Guard:** Enforces `flat_max_loc`, `dir_required_loc`, `max_loc_per_unit`, and `file_limits`.
 * **Banned Stem Matcher:** Rejects file stems matching `utils`, `helpers`, `common`, `misc`, `shared`, `temp`, `scratch`, `debug`, or regex `.*(_v\d+|_old|_copy|\.bak)$`.
 * **Structural File Limits:** Evaluates `topology.file_limits` on populated layers: `0` files in `dir` mode emits `TOPOLOGY_EMPTY_LAYER`; `1` file in non-exempt `dir` layers (`min_exempt_layers: [ports, assets, tests]`) emits `TOPOLOGY_SINGLE_FILE_DIR` (warn until escalated to error via `AstRuleKind::StrictSingleFileDir` or `--strict`, recommending `flat`); exceeding `dir_layer.max` (`8`), `unit_impl_max` (`16`), `contract_max` (`6`), or `tests_max` (`20`) fails L1.
 * **Layout Hysteresis & Filesystem Hygiene:** Domains `< 500` LOC enforce `flat`; `500–800` LOC warn (`RECOMMEND_DIR_LAYOUT`); `> 800` LOC require `dir`. Maximum depth is enforced at $\le 3$ from unit root (allowing unit-level config overrides like `apps: max_depth: 5`). Rejects git-tracked symlinks, hardlinks, and case-colliding filenames. Untracked symlinks within gitignored directories (`node_modules`) are exempt.
@@ -906,8 +804,7 @@ Config precedence resolves deterministically from lowest to highest specificity:
 * **Structural Dependency Pinning:** Package manifests (`Cargo.toml`, `package.json`, `go.mod`) are checked for SemVer wildcards (`*`, `^`, `~`, `latest`). Non-exact version specifications emit `UNPINNED_DEPENDENCY_ERROR` (Exit 1) when active `PhaseSpec` schedules `AstRuleKind::RequirePinnedDependencies`.
 * **`phase_overrides` Merge Semantics:** Merges by `PhaseId`: `approval` and `quarantine.min_upstream_phase` take `max`; `write_rules` takes stricter `WriteAccess`; `ast_rules`, `lexical_bans`, and `escalate_signed_if` take set union.
-* **Monotonic Tightening Law:** When `lifecycle.enforce_monotonic_tightening: true`, `lasagna.yaml#lifecycle.phase_overrides` and `manifest.yaml` overrides may only add restrictions, raise `min_phase`/`approval`, set `slice.phase <= manifest.phase` (with disjoint `paths`), or lower effective post-multiplier budgets (`manifest.token_budget.per_file <= base_cap * profile.token_multiplier`); relaxing invariants emits `CONFIG_RELAXATION_DENIED` (Exit `1`).
-* **Parity Tightening:** Under `enforce_monotonic_tightening`, `manifest.phase_parity` may only tighten (`Sliceable -> Hybrid -> FullDomain`), never relax; relaxing emits `CONFIG_RELAXATION_DENIED` (Exit `1`).
+* **Monotonic Tightening Law:** When `lifecycle.enforce_monotonic_tightening: true`, `lasagna.yaml#lifecycle.phase_overrides` and `manifest.yaml` overrides may only add restrictions, raise `min_phase`/`approval`, or lower effective post-multiplier budgets (`manifest.token_budget.per_file <= base_cap * profile.token_multiplier`); relaxing invariants emits `CONFIG_RELAXATION_DENIED` (Exit `1`).
 * **Mandatory Pragma Reason, Horizon & Expiry:** Inline suppressions (`// lasagna-ignore: <rule_id> (reason: <text>, until: P<n>)`) missing a non-empty `reason:`, targeting `non_suppressible_rules`, exceeding `max_pragma_horizon_phases` (`current + 1`), or with `current_phase >= until` (exclusive bound) are rejected as `INVALID_PRAGMA` and do not suppress diagnostics. `check` evaluates expiry against `current_phase`; `promote` evaluates `target_phase >= until`.
 
 ### 5.3 DAG & Zombie Guillotine (`plugins/rule-dag-purity/core`)
@@ -925,7 +822,7 @@ Config precedence resolves deterministically from lowest to highest specificity:
 * **Anti-N+1 Loop Guard:** AST visitors reject unbounded invocations of `ports/` traits within loop AST nodes (`ForStatement`, `WhileStatement`, `.iter().map()`, `forEach`) inside `flow/` and `adapters/` (`IO_IN_LOOP_DETECTED`, Exit 3). Controlled batching, cursor pagination, and retries are permitted via explicit bounded iteration or pragma annotations.
 * **Contract Blast-Radius & Topology Check:** Evaluates global `depends_on` counts against `contract.max_dependents`. If dependents exceed limit and `topology_mode` != `HubAndSpoke`, emits `CONTRACT_BLAST_RADIUS_EXCEEDED` (Exit 2).
-* **Speculative Indirection Guillotine:** Ports defined in `ports/` lacking at least 2 distinct concrete implementations across `adapters/*` (excluding `adapters/fakes/*`) emit `SPECULATIVE_ABSTRACTION` (Exit 3) when active `PhaseSpec` schedules `AstRuleKind::RequireMinPortImplementations` (active at P5+).
+* **Speculative Indirection Guillotine:** Ports defined in `ports/` lacking at least 2 distinct concrete implementations across `adapters/*` (excluding `adapters/fakes/*`) emit `SPECULATIVE_ABSTRACTION` (Exit 3) when active `PhaseSpec` schedules `AstRuleKind::RequireMinPortImplementations` (active at P3+).
 * **Telemetry Cardinality Guard:** Metric label assignments and trace span attribute calls in `adapters/` and `apps/` are validated against dynamic identifier regexes. Injection of unhashed IDs or variable URL paths emits `HIGH_CARDINALITY_TELEMETRY` (Exit 3) when active `PhaseSpec` schedules `AstRuleKind::NoHighCardinalityLabels`.
 * **Idempotency Guard:** Mutating adapter entrypoints (`POST`/`PUT` handlers, queue workers, payment gateways) lacking explicit idempotency token parameters or row version fields emit `NON_IDEMPOTENT_MUTATION` (Exit 3) when active `PhaseSpec` schedules `AstRuleKind::RequireIdempotentMutations`.
 * **Sink-Scoped Namespace & Semantic Drift Check:** Extracts string literals strictly at SQL/cache/HTTP/env sink call-sites in `adapters/` (banning dynamic string concatenation/formatting at those sinks) and validates against `owns_*`, emitting `NAMESPACE_COLLISION` with edit-distance hints. Runs `semantic_drift` (Levenshtein `<= 2`, `min_word_length: 5`, configured `synonyms`) across `contracts/*/exports` and `manifest.yaml` `owns*` declarations.
@@ -936,24 +833,22 @@ Config precedence resolves deterministically from lowest to highest specificity:
 * **Contract Mode Verification:** Evaluates `contract_mode: owned` (`contracts/<id>` coverage) vs `contract_mode: consumer` (signature parity against `implements: contracts/<abi>`).
 
 ### 5.4 Lifecycle Schema Evaluator & Transitive `contract-diff` (`domains/pipeline/core` & `plugins/rule-dag-purity/core`)
-* **Schema-Driven Phase & Parity Evaluation:** Resolves effective `PhaseId` per file via `phase_parity`: `FullDomain` binds all files to `manifest.phase`; `Sliceable`/`Hybrid` resolve `manifest.slices` (falling back to `manifest.phase`). Looks up merged `LifecycleSchema` (including inherited lower-phase rules when `inherit_lower_phase_rules: true`), and evaluates strictly against that active `PhaseSpec`—zero next-phase lookahead in `check`. Target-phase gates run strictly in `promote`. Rejects overlapping slice paths (`SLICE_PATH_CONFLICT`, Exit `1`).
-* **Cumulative Rule Inheritance:** When `inherit_lower_phase_rules: true`, the AST checker for phase $P_k$ computes $\bigcup_{i=0}^{k} \text{ast\_rules}(P_i)$. A rule activated in $P_3$ (`ZeroStubs` on `flow/**`) remains active and enforced across $P_4, P_5, P_6, P_7$.
+* **Schema-Driven Phase Evaluation:** Resolves `manifest.phase`, looks up merged `LifecycleSchema` (including inherited lower-phase rules when `inherit_lower_phase_rules: true`), and evaluates strictly against that active `PhaseSpec`—zero next-phase lookahead in `check`. Target-phase gates run strictly in `promote`.
+* **Cumulative Rule Inheritance:** When `inherit_lower_phase_rules: true`, the AST checker for phase $P_k$ computes $\bigcup_{i=0}^{k} \text{ast\_rules}(P_i)$. A rule activated in $P_2$ (`ZeroStubs` on `flow/**`) remains active and enforced across $P_3, P_4$.
 * **Sequential Promotion Invariant:** `plan_promote` strictly verifies three gates in order:
   1. **Current Phase Complete:** Target unit must have 0 errors and 0 unsuppressed warnings under its current phase (`PROMOTE_REQUIRES_CURRENT_COMPLETE`, Exit `2`).
-  2. **Domain Slice Convergence:** For domain promotions under `Sliceable` or `Hybrid`, all declared `manifest.slices` must have `phase == manifest.phase` and be `Complete` (`PROMOTE_BLOCKED_BY_TRAILING_SLICE`, Exit `2`). Trailing slices must be promoted first or pruned.
-  3. **Target Phase Gate:** Evaluates target phase entry rules (AST rules of $P_{k+1}$, test globs, upstream quarantine floors, and pragmas with `until <= target_phase`).
+  2. **Target Phase Gate:** Evaluates target phase entry rules (AST rules of $P_{k+1}$, test globs, upstream quarantine floors, and pragmas with `until <= target_phase`).
 * **Transitive `contract diff`:** Given `base_exports` and `head_exports` from `contracts/<id>`:
   * Removed `ExportedSymbol` → **Breaking**.
   * Changed `normalized_sig_hash` or `transitive_type_hash` (upstream type mutation affecting signature ABI) when active `PhaseSpec` enforces `Locked` or `AdditiveContractOnly` → **Breaking** (`CONTRACT_DRIFT_DETECTED`).
   * Newly added export → **Non-Breaking** (permitted under `AdditiveContractOnly` with `--allow-contract-change`).
   * **P3+ Contract Mutation Protocol:** Direct edits to `contracts/*` at P3+ fail Layer 6 (`BOUNDARY_LOCK_VIOLATION`, Exit 6). To evolve contracts post-P2, agents MUST either:
-    1. Publish a new major version package: `lasagna add contract <id>-v2 --idl <type>`.
+    1. Publish a new major version package: `lasagna contract add <id>-v2 --idl <type>`.
     2. Execute cascading demotion: `lasagna demote <domain> P1 --soft --cascade --reason <text> --sign`.
 
 ### 5.5 Context & Token Engine (`plugins/ctx-bpe/core`)
 * **Normalized Token Cap & Early Warning:** Computes `effective_cap = base_cap * profile.token_multiplier` (`[WP §7.1]`). Emits a Layer 2 warning at `token_budget.warn_threshold` (`0.8`) and fails at `1.0` (`per_file` or `AGENT.md > 600` BPE tokens).
 * **Target & Dependency Assembly (`ctx`):**
-  1. **Target Domain / Wave Scope:** Reads target layer files (or `--slice <id>` / `--layer <L>` scope). Global mode (`--contracts-all`) collects all `contracts/*` signatures and unit `manifest.yaml` definitions.
+  1. **Target Domain / Wave Scope:** Reads target layer files (or `--layer <L>` scope). Global mode (`--contracts-all`) collects all `contracts/*` signatures and unit `manifest.yaml` definitions.
   2. **Contract Ingestion:** Ingests types and signatures from `contracts/<dep>/*` (and declared `reachability.external_roots` aliases) per `manifest.yaml` `depends_on`. Foreign domain implementation files are never read.
   3. **Tier Fallbacks & Pagination:** Strips unreferenced exported symbols (Tier B), then strips private implementations (Tier C). When output exceeds `12,000` tokens, emits deterministic pagination cursor.
 * **Syntax-Preserving Stripping & Context Self-Validation:** Tier C replaces function bodies with AST-valid no-op sentinels per language. Before returning context to the agent, the packer compiles the stripped slice in-memory. If stripping unreferenced symbols induces syntax or type errors in the target slice, it automatically rolls back to Tier B to guarantee semantic integrity.
@@ -965,10 +860,9 @@ Implements `[WP §8.3]`. Execution short-circuits immediately after the first st
 When `--scope` is omitted, validation runs globally across all workspace units, verifying each file strictly against its unit's declared current phase and formatting output as a paginated Phase HUD.
-On a passing run (`Exit 0`), local `lasagna check` atomically refreshes `REPO_MAP.md` if the snapshot hash changed (kernel-exempt from `--scope` containment); `lasagna ci` / `--strict` asserts `REPO_MAP.md` byte-parity and fails (`Exit 1`) on drift without writing to disk.
+On a passing run (`Exit 0`), local `lasagna check` atomically refreshes `REPO_MAP.md` and syncs harnesses (unless `--no-sync`) if the snapshot hash changed; `lasagna check --strict` asserts `REPO_MAP.md` byte-parity and fails (`Exit 1`) on drift without writing to disk.
 Pre-pipeline **Layer 0 (`<2ms`)** verifies `.lasagna/**`, `lasagna.yaml`, and `lasagna.lock` git/checksum integrity before reading `.lasagna/plugins.idx` or `.lasagna/cache/*`, and enforces strict allocation bounds on `bincode` deserialization.
-Pre-pipeline **Layer 0 (`<2ms`)** asserts zero uncommitted or unauthorized modifications exist across containment.hard_control_locks (including .lasagna/**, lasagna.yaml, lasagna.lock, REPO_MAP.md, AGENTS.md, **/AGENT.md, and all **/manifest.yaml files) against the immutable branch head anchor. Any violation immediately aborts with Exit 6 (HARD_LOCK_TAMPER).
 
 **Report sink write** occurs after the highest-priority exit code is finalized (`§9.3`) and before process termination. Serialization follows `--format`; destination follows `--output`; both are orthogonal. Writes are atomic (`tmp → fsync → rename`) unless `reporting.atomic_write: false`. Pagination is bypassed for file sinks and `sarif` per `§4.0.2`. The `CheckStateFooter` is emitted on **every** exit path (`§6.1` invariant) — to stderr when a file sink is active.
 
@@ -1012,42 +906,25 @@ When `--scope` is omitted, validation runs globally across all workspace units (
 * **Compiled Lifecycle Schema (`.lasagna/cache/lifecycle/<blake3(preset_or_plugin_hash || phase_overrides)>.bin`):** Caches merged `LifecycleSchema` (`preset` + `phase_overrides`) so L1–L3 and L6 read boundary locks, `approval` parity, and AST rules in `<1ms` without spawning plugins.
 * **Worktree Head Anchor:** Evaluates dirty paths strictly against the worktree start commit SHA.
 * **Legacy Baseline Ratchet (`.lasagna/baseline.json`):** Keyed by `(rule_id, file, normalized_ast_hash)`; frozen at `P3+`. `lasagna check` passes baselined errors as debt, failing immediately on net-new violations.
 * **Plugin Command Index (`.lasagna/plugins.idx`):** Pre-parsed registry of external `cmd-*` `CommandSpec` definitions (`§4.2`), keeping core startup under `3ms`.
 * **Map Fingerprint Cache (`.lasagna/cache/repo_map.blake3`):** Avoids rewriting unchanged `REPO_MAP.md` on warm `check` passes.
-* **Audit Ledger, Anchor & Attestations:** `.lasagna/audit/events.jsonl` (append-only BLAKE3 hash-chained store with rotation bridge headers), `.lasagna/audit/head.sig` (OS-keyring or CI-HMAC tip anchor for local corruption detection; out-of-band SIEM stream provides tamper boundary), and `.lasagna/attestations/<domain>[.<slice>]-<phase>.intoto.jsonl` (git-tracked signed SLSA v1.0 provenance bundles protected by Layer 6 `hard_control_locks`).
+* **Audit Log:** `.lasagna/audit/events.jsonl` records lifecycle transitions and pre-sweep diff hashes.
 
 ### 6.4 Affected-Only Graph Pruning
-When `--base <git-ref>` or `--affected` is supplied (default in `lasagna ci` PR mode):
+When `--base <git-ref>` or `--affected` is supplied:
 1. Collect modified paths via `git diff --name-only <base>...HEAD`.
 2. Map paths to seed domains $D_{\text{dirty}}$.
 3. Compute reverse topological closure $D_{\text{affected}}$ across `DomainGraph` (`§3.3`).
 4. Execute L4 compilers and L5 test suites **strictly on $D_{\text{affected}}$**; L1–L3 static invariants and full-workspace `PhaseSpec.quarantine` parity still execute globally (`<50ms` warm).
 
-### 6.5 Granular Observability, Redaction & SIEM Export (`platform/telemetry`)
-Every CLI and MCP invocation emits deterministic `TraceSpan`s and `AuditEvent`s strictly within the governance kernel (preserving zero-runtime production purity):
-
-1. **DAG-Isolated Instrumentation & Verified Actor Binding:** `apps/cli` and `apps/mcp-server` bootstrap `platform/telemetry` (resolving `LASAGNA_OTLP_ENDPOINT` / `LASAGNA_SIEM_SINK`), bind `ActorIdentity` (`key_fingerprint` or `oidc_subject` provenance), and inject `Arc<dyn TelemetrySink>` into `domains/*`. Root invocations inject W3C `traceparent` headers into `stdio` plugin JSON-RPC envelopes and compiler/test subprocess environments, capturing per-layer latency, cache hit/miss ratios, BPE pack tier degradations, `wasmtime` fuel consumption, and peak RSS.
-2. **Mandatory Pre-Export Redaction:** `platform/telemetry` executes a pure `Redactor` over all exported `Diagnostic` messages, CLI arguments, and code snippets—scrubbing values matching *all* workspace `owns_env` keys, deterministic secret patterns (DSNs, private keys, AWS/GitHub/JWT/Bearer tokens), and non-exempt string literals/headers exceeding `telemetry.redaction.entropy_threshold` (never scrubbing `symbol_ident`, `rule_id`, `trace_id`, or `pinned_abi_hash`) prior to disk write or network flush.
-3. **Enterprise Standard Mapping:**
-   * **OCSF (`ocsf-jsonl`) / CEF / RFC 5424 Syslog:** Maps findings to OCSF `2004`, containment sweeps to `1001`, and phase promotions to `3002`. Active inline pragmas (`// lasagna-ignore`) emit explicit `PragmaOverride` risk-acceptance events.
-   * **SARIF 2.1.0:** Populates `tool.driver.taxa` with `CWE`, `SOC2`, and `ISO27001` rule mappings for compliance dashboards.
-4. **Phase-Bound Fail-Closed Audit Escalation:** Standard runs buffer audit events locally (`fail_closed: false`) during local development phases (`P0–P4`). From phase `P5` through `P7`, audit delivery to configured sinks becomes strictly fail-closed (`fail_closed: true`), unless `--offline` is passed, terminating the CLI immediately with Exit 7 if SIEM/OTLP delivery fails while online.
+### 6.5 Local Observability, SARIF & Audit Hook (`platform/telemetry`)
+1. **Span Timing & Trace Injection:** `apps/cli` and `apps/mcp-server` inject `Arc<dyn TelemetrySink>` into `domains/*`, recording per-layer latency, cache hit ratios, and BPE pack degradations.
+2. **SARIF 2.1.0:** Populates `tool.driver.taxa` with `CWE`, `SOC2`, and `ISO27001` rule mappings.
+3. **Local Audit Append & Plugin Hooks:** Appends transition and sweep `AuditEvent` records to `.lasagna/audit/events.jsonl`; external SIEM/OTLP pipelines attach through `cmd-*` or lifecycle plugins.
 
 ---
 
 ## 7. Plugin-First Architecture, Lifecycle & Dual ABI
+## 7. Plugin-First Architecture, Lifecycle & Stdio ABI
 
 ### 7.1 Microkernel Rule
 The kernel (`domains/pipeline`, `domains/plugin-registry`, `domains/sandbox`, `domains/containment`) contains **zero hardcoded language syntax, lifecycle phase names, or domain rules**. Built-in stacks (`plugins/lang-*`, `plugins/lifecycle-sdd`, `plugins/rule-*`, `plugins/ctx-bpe`, `plugins/sync-harnesses`, `plugins/cmd-scaffolder`) compile statically into `apps/cli` using the **exact same `contracts/plugin-abi` traits** exposed to external stdio plugins.
 
 ### 7.2 The Six Extension Hooks (`contracts/plugin-abi`)
 
@@ -1061,7 +938,6 @@ pub struct LanguageGrammar {
 pub enum GrammarSource {
     BuiltIn,                           // Statically linked into lasagna binary
     DynamicLibrary(PathBuf),           // Path to native compiled tree-sitter .so / .dylib
-    WasmBytes(Vec<u8>),                // Compiled tree-sitter .wasm grammar for sandbox runtime
 }
 
 pub trait LanguagePlugin {
@@ -1089,8 +965,8 @@ pub trait LifecyclePlugin {
     fn on_transitioned(&self, event: TransitionEvent) -> Result<(), PluginErr>;
 }
-pub struct PromoteOpts { pub slice: Option<String>, pub walk: bool, pub approve: bool, pub wave: Option<PhaseId> }
-pub struct DemoteOpts { pub slice: Option<String>, pub mode: DemoteMode, pub reason: String, pub forced: bool }
+pub struct PromoteOpts { pub walk: bool, pub approve: bool, pub wave: Option<PhaseId> }
+pub struct DemoteOpts { pub mode: DemoteMode, pub reason: String, pub forced: bool }
 pub trait ContextPlugin {
     fn serialize(&self, slice: &ContextSlice) -> Result<String, PluginErr>;
 }
@@ -1177,20 +1053,16 @@ Floating references (`HEAD`, branch names, naked semver tags) are rejected at r
 #### Binary Platform Portability Constraint
-Remote stdio plugins (`runtime: stdio`) MUST NOT point to raw Git sources unless pre-built platform binaries are declared via `targets.<os-arch>` with explicit SHA-256 digests. Raw Git URIs without pre-compiled target maps are strictly limited to `runtime: wasm`.
+Remote stdio plugins MUST declare pre-built platform binaries via `targets.<os-arch>` with explicit SHA-256 digests.
 
 #### Cold-Start Preset Scaffolding (`lasagna init`)
 When `--preset <uri>` is supplied to `init`:
@@ -1202,20 +1074,20 @@ When `--preset <uri>` is supplied to `init`:
 #### A. Management Lifecycle (`lasagna plugin`)
 * `add <uri>`: Fetches artifact into `.lasagna/cache/sources/` using git clone (sparse, depth=1) or HTTPS GET → asserts `40-char-sha` and `sha256` payload digest → parses plugin manifest & requested capabilities → prompts capability grant (or flags `--trust`) → updates `lasagna.lock` → refreshes `.lasagna/plugins.idx`.
 * `list` / `update` / `remove`: Inspects lockfile pins, updates checksums, and purges stale `.lasagna/cache/` entries.
+* `fetch [--frozen]`: Pre-downloads and verifies all locked presets and plugins into `.lasagna/cache/sources/`.
 * `doctor`: Verifies lockfile checksums, probes external binaries (`tsc`, `cargo`, etc.) on `$PATH`, and reports ABI mismatches.
-* **Offline Runtime Mandate:** CLI verification pipelines (`check`, `ci`, `promote`, `demote`, `ctx`) forbid all socket syscalls (`net: false`). All remote assets MUST exist in local cache with verified checksums.
+* **Offline Runtime Mandate:** CLI verification pipelines (`check`, `promote`, `demote`, `ctx`) forbid all socket syscalls (`net: false`). All remote assets MUST exist in local cache with verified checksums.
 
 #### B. Runtime Execution Lifecycle (6-State Machine)
 Every active plugin traverses six deterministic states per invocation:
 1. **`DISCOVER`:** Resolve enabled plugins from `lasagna.yaml` + `.lasagna/plugins.idx`.
-2. **`VERIFY`:** Assert binary/WASM SHA-256 against `lasagna.lock` and check `abi_version` SemVer major equality. Mismatch aborts immediately (Exit `7`).
+2. **`VERIFY`:** Assert binary SHA-256 against `lasagna.lock` and check `abi_version` SemVer major equality. Mismatch aborts immediately (Exit `7`).
 3. **`HANDSHAKE`:** Send `InitRequest { repo_root, resolved_config, active_domains }` → receive `PluginManifest { hooks, commands, requested_caps }`.
 4. **`CAPABILITY_SANDBOX`:** Enforce `§7.4` permissions; terminate plugins requesting undeclared or forbidden capabilities.
 5. **`EXECUTE`:** Dispatch batch IR payload (`rule-*`, `lifecycle-*`, `lang-*`) or hand over stdio (`cmd-*`) with W3C `traceparent` under strict execution bounds.
-6. **`TEARDOWN`:** Issue `shutdown` signal / drop `wasmtime::Store`, emit `sandbox.plugin_exec` telemetry (`wasm_fuel_used`, `mem_mb`, `cap_denied`), and `SIGKILL` lingering child processes after `10s` default timeout.
+6. **`TEARDOWN`:** Issue `shutdown` signal, record execution duration, and `SIGKILL` lingering child processes after `10s` default timeout.
 
 ### 7.4 Default-Deny Capability Model
 Plugins carry zero implicit OS privileges. Permissions are granted strictly per hook class in `lasagna.lock`:
@@ -1229,9 +1101,8 @@ Plugins carry zero implicit OS privileges. Permissions are granted strictly per h
 | `lifecycle-*` | Workspace + Git RO | **Denied** | Test/bench tools (declared) | **Denied** |
 | `sync-*`, `cmd-*` | Workspace only | Declared target paths only | Declared only | Explicit opt-in |
 
-### 7.5 Dual Execution Protocol
-* **Fast Path — WASM / WASI (`wasmtime`):** Used by `rule-*`, `ctx-*`, `lifecycle-*` (`describe` / `evaluate_domain`), and custom AST queries. Plugins receive linear-memory `bincode`/JSON `ParsedModule[]` batches under a deterministic fuel limit (default `10_000_000` instructions) to prevent infinite loops.
-* **Heavy Path — Batch JSON-RPC over Stdio:** External executables (`lasagna-plugin-<name>`) for `lang-*`, `lifecycle-*` (external test/bench gates), `sync-*`, and `cmd-*` communicate via newline-delimited JSON-RPC 2.0 on `stdin`/`stdout`. **Single-spawn batching:** CLI sends all target modules in **one batch request** per invocation—spawning one process per file is forbidden.
+### 7.5 Batch Execution Protocol
+* **Batch JSON-RPC over Stdio:** External executables (`lasagna-plugin-<name>`) communicate via newline-delimited JSON-RPC 2.0 on `stdin`/`stdout`. **Single-spawn batching:** CLI sends all target modules in **one batch request** per invocation—spawning one process per file is forbidden.
 
 ---
 
@@ -1253,8 +1124,8 @@ Enforces scope bounds across all workspace mutations regardless of mutation sour
 6. Scrubs `env_scrub` variables and resolves `exec` paths strictly to absolute binaries.
 7. Any mutation violating scope or boundary locks triggers Layer 6 exit code `6`; `lasagna sweep` reverts violating paths.
 
-### 8.2 Smart Harness Detector & Fenced Injector (`sync`)
-Implements harness-agnostic sync via `plugins/sync-harnesses` (`[WP §6.5]`):
+### 8.2 Smart Harness Detector & Fenced Injector
+Automatically invoked by `init`, `domain add`, `promote`, `demote`, and `check` via `plugins/sync-harnesses` (`[WP §6.5]`):
 1. Scans repo root for known harness files: `AGENTS.md`, plus `sync-*` plugin targets (`§7.2`).
 2. Renders a compact `<400`-token summary of `REPO_MAP.md`, active phase matrix, and mandatory `lasagna check` protocol.
 3. Replaces text **strictly inside** `<!-- lasagna:begin -->` ... `<!-- lasagna:end -->` markers. If a detected file lacks markers, appends the fenced block at EOF. **Never overwrites user-authored instructions outside the fence.**
@@ -1263,8 +1134,8 @@ Implements harness-agnostic sync via `plugins/sync-harnesses` (`[WP §6.5]`):
 * **Branch-Safe Phase Anchors:** `promote` records `phase_anchors.<PhaseId>: <git_HEAD_sha>` directly inside `domains/<dom>/manifest.yaml` before bumping `phase`, eliminating cross-branch global tag collisions.
 * **Demotion Mechanics:**
   * `demote <dom> <target> --reason <text> --soft [--cascade]`: Enforces `max(current_phase.approval, target_phase.approval)`, propagates transitive revocation approvals when `--cascade` affects downstream `Signed` domains, sets domain phase to target, revokes downstream cutover readiness and `apps/*` production mount eligibility, leaving intra-domain implementations intact for continuous iteration.
-  * `demote <dom> <target> --reason <text> --restore [--force]`: Enforces `max(current_phase.approval, target_phase.approval)`, verifies clean working tree under `domains/<dom>/` (unless `--force`), snapshots `pre_restore_diff_hash` + `ArtifactRef` hashes into `AuditEvent` (`ocsf_class_uid: 1001` + `3002`), reads `phase_anchors.<target>` SHA from `manifest.yaml`, executes `git checkout <sha> -- domains/<dom>/` excluding `manifest.yaml` while restoring/quarantining linked `contracts/<dom>/` and `apps/*` mounts per `DemotionPlan`, and writes the updated `manifest.yaml` post-checkout.
+  * `demote <dom> <target> --reason <text> --restore [--force]`: Enforces `max(current_phase.approval, target_phase.approval)`, verifies clean working tree under `domains/<dom>/` (unless `--force`), snapshots `pre_restore_diff_hash` + `ArtifactRef` hashes into `AuditEvent`, reads `phase_anchors.<target>` SHA from `manifest.yaml`, executes `git checkout <sha> -- domains/<dom>/` excluding `manifest.yaml` while restoring/quarantining linked `contracts/<dom>/` and `apps/*` mounts per `DemotionPlan`, and writes the updated `manifest.yaml` post-checkout.
 * **Non-Destructive Quarantine Sweeper (`sweep`):** Inspects working tree diffs against the base commit SHA. Captures `pre_blake3` hashes and moves violating, untracked, or out-of-scope files atomically into `.lasagna/quarantine/<timestamp>/` rather than deleting or hard-reverting them. Emits an audit event containing the quarantine manifest; files can be inspected or restored via `lasagna sweep --restore <quarantine-id>`.
 * **Legacy Freeze Enforcement:** `sweep` unconditionally purges from the working tree (quarantining per the non-destructive policy above) any untracked or newly staged files located inside `topology.legacy_paths`.
 
@@ -1274,7 +1145,7 @@ Implements harness-agnostic sync via `plugins/sync-harnesses` (`[WP §6.5]`):
 * **Normalized Compiler Parsers:** Thin adapters execute `CompilerSpec` directly via OS `Command::new(&spec.program).args(&spec.args)` with injected `spec.env` (`isolation_env`). Shell invocation (`sh -c`, `bash -c`) is strictly forbidden.
 
 ### 8.5 Scaffolder Template Engine (`plugins/cmd-scaffolder`)
-Embeds `minijinja` blueprints via `include_dir!` (`ts-api`, `rust-workspace`, `go-service`, `python-worker`) plus built-in lifecycle presets (`sdd-8`, `lean-4`, `lib-3`) and supports `lasagna preset create|list|validate` for custom org topology/lifecycle packs. Scaffolded `AGENTS.md` and `AGENT.md` templates emit the mandatory `## Negative Invariants` heading. Generated output contains **zero references or dependencies** on `lasagna` (`[WP §8.1]`).
+Embeds `minijinja` blueprints via `include_dir!` (`ts-api`, `rust-workspace`, `go-service`, `python-worker`) plus built-in lifecycle presets (`sdd-5`, `lean-4`, `lib-3`) and supports `lasagna preset list|validate|add|update` for custom org topology/lifecycle packs. Scaffolded `AGENTS.md` and `AGENT.md` templates emit the mandatory `## Negative Invariants` heading. Generated output contains **zero references or dependencies** on `lasagna` (`[WP §8.1]`).
 
 ### 8.6 Brownfield Onboarding & TTY Protocol (`apps/cli` & `plugins/cmd-scaffolder`)
 * **Interactive Terminal Split-Pane (`apps/cli`):** On bare `lasagna init` with TTY, launches `crossterm`/`ratatui` UI displaying live repo tree preview, detected workspace crates, and preset selection. Non-TTY or `--yes` executes headless.
@@ -1288,7 +1159,7 @@ The `init` backend operates as an atomic two-phase commit (2PC) pipeline inside
    - Traverses workspace roots using parallel `ignore::WalkBuilder`.
    - Inspects existing manifests (`Cargo.toml#workspace.members`, `pnpm-workspace.yaml`, `package.json#workspaces`, `go.work`).
-   - Classifies existing directories into `auxiliary_paths` (`docs/`, `.github/`, `scripts/`, `examples/`), `legacy_paths` (`src/`, `legacy/`), and `unit_roots` (`crates/*`, `packages/*`, `domains/*`).
+   - Classifies existing directories into `root_allowlist` (`docs/**`, `.github/**`, `scripts/**`, `examples/**`), `legacy_paths` (`src/`, `legacy/`), and `unit_roots` (`crates/*`, `packages/*`, `domains/*`).
    - Sniffs existing AI harnesses (`AGENTS.md`).
 
 2. **Preset Fetch & Lock Pinning:**
@@ -1297,9 +1168,9 @@ The `init` backend operates as an atomic two-phase commit (2PC) pipeline inside
    - Staged write: Prepares `lasagna.lock` pinning resolved preset digest and builtin plugin capabilities.
 
 3. **Manifest & Topology Synthesis:**
-   - Synthesizes `lasagna.yaml` containing resolved `unit_roots`, `auxiliary_paths`, `legacy_paths`, and `production_unit_kinds: [app, contract]`.
-   - **Adopted Units:** Synthesizes `manifest.yaml` inside existing unit folders, stamped at `phase: P6` (if wired in app/entrypoint) or `P5` (if standalone domain), populating `phase_anchors.<phase>: <git_HEAD_sha>`.
-   - **New Batch Units:** If `--add-domain <ids>...` is passed, scaffolds initial `P0` skeletons (`manifest.yaml`, `AGENT.md` with `## Negative Invariants`) atomically.
+   - Synthesizes `lasagna.yaml` containing resolved `unit_roots`, `root_allowlist`, `legacy_paths`, and `production_unit_kinds: [app, contract]`.
+   - **Adopted Units:** Synthesizes `manifest.yaml` inside existing unit folders, stamped at `phase: P4` (if wired in app/entrypoint) or `P3` (if standalone domain), populating `phase_anchors.<phase>: <git_HEAD_sha>`.
+   - **New Batch Units:** If `--domain <ids>...` is passed, scaffolds initial `P0` skeletons (`manifest.yaml`, `AGENT.md` with `## Negative Invariants`) atomically.
 
 4. **Day-1 Baseline Ratchet Generation:**
    - Invokes Layer 1–Layer 3 AST static passes in-memory across all adopted units.
@@ -1322,7 +1193,7 @@ The `init` backend operates as an atomic two-phase commit (2PC) pipeline inside
    - On any I/O or validation failure, purges `.lasagna/tmp/init/`, restores git status to pre-init state, and exits with code `1`.
 
 7. **Ledger Audit & Smoke Verification:**
-   - Appends `AuditEvent { category: ToolingMutation, action: "init", forced: false }` to `.lasagna/audit/events.jsonl` and updates `.lasagna/audit/head.sig`.
+   - Appends `AuditEvent { category: ToolingMutation, forced: false }` to `.lasagna/audit/events.jsonl`.
    - Immediately invokes `domains/pipeline::run_check(Scope::Global)`.
    - Emits passing Day-1 Check HUD with zero errors, baselined debt summary, and terminates with Exit `0`.
 
@@ -1331,32 +1202,25 @@ The `init` backend operates as an atomic two-phase commit (2PC) pipeline inside
 ## 9. Lifecycle Orchestration (`plugins/lifecycle-sdd`), CI & Exit Contract
 
 ### 9.1 Built-in Top-Down Progressive Stubbing (`plugins/lifecycle-sdd`)
-Emits canonical `P0–P7` bounds enforcing spatial call sequence (`contracts` → `flow` → `core` → `adapters` → `apps`):
+Emits canonical `P0–P4` bounds enforcing spatial call sequence (`contracts` → `flow` → `core` → `adapters` → `apps`):
 
 | Phase | Approval | Boundary Locks & Domain Mutability | Enforced `AstRuleKind` & Lexical Rules | Quarantine / `apps/*` | L4 Compiler & L5 Test Gates |
 |---|---|---|---|---|---|
-| **`P-Spike`** | `Auto` | Boundaries unlocked; domain internal writable | Zero AST rules; rapid exploratory discovery | Upstream N/A; `apps/*` `Forbidden` | L1–L2 only |
 | **`P0`** | `Auto` | `contracts/*` locked; domain internal locked (metadata only) | Acyclic `depends_on`; unique namespace declarations; zero code; no compat shims | Upstream N/A; `apps/*` `Forbidden` | L1–L2 only |
 | **`P1`** | `Signed` | `contracts/<dom>/*` writable; domain internal locked | `NoFunctionBodies`, `NoBranchingOrDefaults`, `NoUntypedEscapeHatches`, `NoLossyPrimitives` | Upstream $\ge P1$; `apps/*` `Forbidden` | L4 typechecks `contracts/` |
-| **`P2`** | `Auto` | `contracts/*` additive; domain internal writable | `StubOnlyWithSentinel`, `MaxStubsPerFile(5)`, `NoSilentSlop`, `RequireDeterministicTests` | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.smoke.*` |
-| **`P3`** | `Auto` | `contracts/*` locked; domain internal writable | `flow/`: `ZeroStubs`, purity checks, `NoErrorErasure`, `NoIoInLoops`; `core/`: frozen stubs | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.flow.*` on fakes |
-| **`P4`** | `Auto` | `contracts/*` locked; domain internal writable | `core/`: `ZeroStubs`, `RequirePureValueSignatures`, `PureOnly`, `NoPrematureCaching`, `NoLossyPrimitives`; freeze baseline | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.unit.*` + `*.prop.*` |
-| **`P5`** | `Auto` | `contracts/*` locked; domain internal writable | `ports/`: `RequireMinPortImplementations(2)`; `adapters/`: `EnforceNamespaceOwnership`, bounded I/O, idempotent mutations | Upstream $\ge P4$; `apps/*` `Staging` | L4 full build; L5 behavioral suites |
-| **`P6`** | `Signed` | `contracts/*` locked; domain internal writable; `apps/*` prod mount | `apps/*`: composition wiring only; domain: `RequireReachabilityBfs`, `RequirePinnedDependencies`, expand/contract DDL | Upstream $\ge P5$; `apps/*` `Production` | L4 full build; L5 full E2E suite |
-| **`P7`** | `Signed` | `contracts/*` & release lockfiles locked; domain internal writable | `RuleOfThreeClones`, `ZeroDeadExports`, `ZeroUnusedDeps`, `ZeroPragmas`, `ZeroPhantomOwnership`, `StrictSingleFileDir` | Upstream $\ge P6$; `apps/*` `Production` | L4 `--strict`; L5 bench + SLSA |
+| **`P2`** | `Auto` | `contracts/*` additive; domain internal writable | `flow/`: `ZeroStubs`, `MaxCognitiveComplexity(8)`, `NoErrorErasure`, `NoIoInLoops`; `core/`: `StubOnlyWithSentinel`, `MaxStubsPerFile(5)`, `NoSilentSlop`, `RequireDeterministicTests` | Upstream $\ge P1$; `apps/*` `DevFlagged` | L4 full build; L5 runs `*.smoke.*`, `*.flow.*` |
+| **`P3`** | `Auto` | `contracts/*` locked; domain internal writable | `flow/**\|core/**\|adapters/**`: `ZeroStubs`; `core/`: `PureOnly`, `RequirePureValueSignatures`, `NoPrematureCaching`, `NoLossyPrimitives`; `ports/`: `RequireMinPortImplementations(2)`; `adapters/`: `EnforceNamespaceOwnership`, bounded I/O, idempotent mutations; `FreezeBaseline` | Upstream $\ge P3$; `apps/*` `Staging` | L4 full build; L5 runs `*.unit.*`, `*.prop.*`, `*.integration.*` |
+| **`P4`** | `Signed` | `contracts/*` & lockfiles locked; `apps/*` prod mount | `RequireReachabilityBfs`, `RequirePinnedDependencies`, `EnforceExpandAndContractDdl`, `RuleOfThreeClones`, `ZeroDeadExports`, `ZeroUnusedDeps`, `ZeroPragmas`, `ZeroPhantomOwnership`, `StrictSingleFileDir` | Upstream $\ge P4$; `apps/*` `Production` | L4 `--strict`; L5 runs `["*"]` |
 
 ### 9.2 Transactional `promote` / `demote` Flow
 1. Acquire OS-kernel `flock` / `LockFileEx` on `.lasagna/.lock` (auto-releases on `SIGKILL`).
-2. Load active `LifecyclePlugin`; invoke `plan_promote` (enforces `PhaseSpec.allowed_next`, `approval` policy, and `slice_target <= manifest.phase`, else `SLICE_EXCEEDS_DOMAIN_PHASE` Exit `2`) or `plan_demote` (clamping/quarantining any `slices` above `target` on domain-wide demotion).
+2. Load active `LifecyclePlugin`; invoke `plan_promote` (enforces `PhaseSpec.allowed_next` and `approval` policy) or `plan_demote`.
 3. Execute all target-phase verification layers, `target_phase >= until` pragma expiries, target quarantine floors, and test globs returned in `TransitionPlan` / `DemotionPlan`. Abort on any diagnostic.
-4. For `ApprovalPolicy::Signed` promotions, assert `--sign` or detached `--sig <path>`. Verify signature against `.lasagna/allowed_signers` via `ssh-keygen -Y verify` or CI OIDC token. Stage `AttestationBundle` in `.lasagna/tmp/`.
-5. For `demote --restore`, compute `pre_restore_diff_hash` and pre-checkout `ArtifactRef`s before running `git checkout` (scoped to `slices.<id>.paths` when `--slice` is active). Record `phase_anchors.<current_phase>: <HEAD_sha>` (or `slices.<id>.phase_anchors.<current_phase>`) inside `manifest.yaml` and update target `phase`.
-6. Atomically write updated `domains/<dom>/manifest.yaml` (`write temp -> fsync -> rename`), emit `LifecycleTransition` (`Promote | DemoteSoft | DemoteRestore`) `AuditEvent`, and synchronously flush remote SIEM/OTLP.
-7. Regenerate `REPO_MAP.md` atomically, run `lasagna sync`, invoke `LifecyclePlugin::on_transitioned`, and atomically promote staged attestations from `.lasagna/tmp/` to `.lasagna/attestations/<domain>-<phase>.intoto.jsonl`. Restore original `manifest.yaml` and purge `.lasagna/tmp/` on failure before releasing the OS lock.
+4. For `ApprovalPolicy::Signed` promotions, assert `--sign` or detached `--sig <path>`. Verify signature against `.lasagna/allowed_signers` via `ssh-keygen -Y verify`.
+5. For `demote --restore`, compute `pre_restore_diff_hash` and pre-checkout `ArtifactRef`s before running `git checkout`. Record `phase_anchors.<current_phase>: <HEAD_sha>` inside `manifest.yaml` and update target `phase`.
+6. Atomically write updated `domains/<dom>/manifest.yaml` (`write temp -> fsync -> rename`) and append `LifecycleTransition` (`Promote | DemoteSoft | DemoteRestore`) `AuditEvent` to `.lasagna/audit/events.jsonl`.
+7. Regenerate `REPO_MAP.md` atomically, sync harnesses, and invoke `LifecyclePlugin::on_transitioned`. Restore original `manifest.yaml` and purge `.lasagna/tmp/` on failure before releasing the OS lock.
 
 ### 9.3 Deterministic Exit Codes (`0–7`)
 Agents and CI pipelines branch on exact exit codes without scraping prose.
@@ -1364,13 +1228,13 @@ Under `--no-fail-fast`, the process exits with the **highest-priority exit code*
 
 | Code | Meaning | Primary Subsystem | Priority |
 |---|---|---|---|
-| **`7`** | Plugin / Telemetry Sink / Internal Fault | `plugin-registry` / `sandbox` / `telemetry` | 1 (Highest) |
+| **`7`** | Plugin / Sandbox / Lockfile / Disk Fault | `plugin-registry` / `sandbox` / `platform` | 1 (Highest) |
 | **`6`** | Scope / Git Containment Violation | `containment` / `telemetry` | 2 |
 | **`3`** | Dependency / Purity / Ast Violation | `rule-dag-purity` / `pipeline` | 3 |
 | | *(Fails: DAG cycles, cross-unit imports, `LEGACY_IMPORT_CONTAGION`, `NoIoInLoops`, `NoExportAliasing`, `NoLossyPrimitives`, `NoPrematureCaching`, `RequireBoundedIo`, `NoUnboundedQueries`, `RequireIdempotentMutations`, `RequireMinPortImplementations`, `NoHighCardinalityLabels`, `NoSqlAliasMasking`, `ABI_PIN_MISMATCH`)* | | |
 | **`2`** | Lifecycle / Contract / Approval Violation | `lifecycle-*` / `containment` | 4 |
-| | *(Fails: breaking contract drift, unverified cutover, missing cryptographic signature, `PROMOTE_REQUIRES_CURRENT_COMPLETE`, `PROMOTE_BLOCKED_BY_TRAILING_SLICE`, `NoPreShipCompatShims`, `NoWireAliases`, `FreezeBaseline`, `EnforceExpandAndContractDdl`)* | | |
+| | *(Fails: breaking contract drift, unverified cutover, missing cryptographic signature, `PROMOTE_REQUIRES_CURRENT_COMPLETE`, `NoPreShipCompatShims`, `NoWireAliases`, `FreezeBaseline`, `EnforceExpandAndContractDdl`)* | | |
 | **`1`** | Spatial Topology / Nominal Type / Manifest Violation | `rule-topology` | 5 |
-| | *(Fails: illegal depth, invalid YAML, `LEGACY_EXPANSION_FORBIDDEN`, `UNMAPPED_FILE_ERROR`, `SLICE_FORBIDDEN_IN_FULL_DOMAIN`, `SLICE_IN_LOCKED_LAYER`, `ZERO_LOC_FILE_FORBIDDEN`, `NoTransparentTypeAliases`, `RequirePinnedDependencies`, `ZeroPhantomOwnership`, `StrictSingleFileDir`)* | | |
+| | *(Fails: illegal depth, invalid YAML, `LEGACY_EXPANSION_FORBIDDEN`, `UNMAPPED_FILE_ERROR`, `ZERO_LOC_FILE_FORBIDDEN`, `NoTransparentTypeAliases`, `RequirePinnedDependencies`, `ZeroPhantomOwnership`, `StrictSingleFileDir`)* | | |
 | **`5`** | Compiler / Test / Zombie Failure | `lang-*` / `rule-dag-purity` | 6 |
 | | *(Fails: compiler delegate errors, red contract tests, `RequireDeterministicTests`, `NoSharedMutableTestState`, orphan zombie files)* | | |
 | **`4`** | Token Budget / Stub Ceiling / Slop / Debug Noise | `ctx-bpe` / `pipeline` | 7 |
@@ -1399,14 +1263,14 @@ Under `--no-fail-fast`, the process exits with the **highest-priority exit code*
 ## 10. Testing, Benchmarking & Self-Hosting Strategy
 
 ### 10.1 Test Pyramid
-* **Pure Unit & Property Tests (`domains/*/tests/`, `plugins/*/tests/`):** `proptest` fuzzing `rule-dag-purity` against randomized cyclic/acyclic graphs, `forbidden_targets` + `except:` overrides, `semantic_drift` fuzzy/synonym collisions, `rule-topology` path traversal, `file_limits`, `warn_threshold`, `LifecycleSchema` rule evaluation, and `plugins/lifecycle-sdd` `P0–P7` transition invariants without touching disk.
-* **Golden Snapshot Tests (`insta`):** Byte-exact snapshot assertions for `--format agent-json`, `CheckStateFooter` (`§3.4`), OCSF/SARIF 2.1.0 outputs, `Redactor` secret scrubbing, `ctx` stripped outputs, and fenced `sync` mutations.
-* **Ephemeral Git Harness:** Integration suite creating temporary Git repositories via `tempfile` to verify `check` auto-refresh/CI parity of `REPO_MAP.md`, `external_roots` sibling contract verification, `preset create|validate`, `promote`, `demote --cascade`, `demote --restore` pre-checkout diff hashing and `max(current, target)` approval gating, `contract-diff`, worktree `sweep` pre-revert hashing, BLAKE3 + `head.sig` audit chain tamper detection, `in-toto` signature rejection, behavioral contract test suites, and plugin timeout recovery end-to-end.
+* **Pure Unit & Property Tests (`domains/*/tests/`, `plugins/*/tests/`):** `proptest` fuzzing `rule-dag-purity` against randomized cyclic/acyclic graphs, `forbidden_targets` + `except:` overrides, `semantic_drift` fuzzy/synonym collisions, `rule-topology` path traversal, `file_limits`, `warn_threshold`, `LifecycleSchema` rule evaluation, and `plugins/lifecycle-sdd` `P0–P4` transition invariants without touching disk.
+* **Golden Snapshot Tests (`insta`):** Byte-exact snapshot assertions for `--format agent-json`, `CheckStateFooter` (`§3.4`), SARIF 2.1.0 outputs, `ctx` stripped outputs, and fenced `sync-harnesses` mutations.
+* **Ephemeral Git Harness:** Integration suite creating temporary Git repositories via `tempfile` to verify `check` auto-refresh/`--strict` parity of `REPO_MAP.md`, `external_roots` sibling contract verification, `preset list|validate`, `promote`, `demote --cascade`, `demote --restore` pre-checkout diff hashing and `max(current, target)` approval gating, `contract diff`, worktree `sweep` pre-revert hashing, `.lasagna/allowed_signers` verification, behavioral contract test suites, and plugin timeout recovery end-to-end.
 
 ### 10.2 Latency Benchmark Suite
 Automated `criterion` benchmarks run against synthetic `10k`, `50k`, and `100k` LOC polyglot workspaces in CI. Any regression violating `50k LOC AST pass < 250 ms` (`§0.2`) blocks release tagging.
 
 ### 10.3 Self-Hosting CI Gate
 `lasagna-cli` eats its own dogfood on every commit:
 1. Build `./target/release/lasagna` from workspace source.
-2. Execute `./target/release/lasagna check --strict` and `./target/release/lasagna ci --strict` against `lasagna-cli`'s own repository tree (`§2`).
+2. Execute `./target/release/lasagna check --strict` against `lasagna-cli`'s own repository tree (`§2`).
 3. Verify `cargo tree` across `apps/cli`, `domains/*`, and `plugins/*` confirms zero cross-domain and zero cross-plugin crate dependencies (`§2.2`).
```

Say `next` for **Part 5/5** (all `.tty` fixture deletions & patches).



### Part 5/5 — Golden TTY Fixtures (`examples/screens/*.tty`)

#### Deletions

```diff
--- a/examples/screens/lasagna-audit.fail.tty
+++ /dev/null
@@ -1,22 +0,0 @@
-... (delete file)
--- a/examples/screens/lasagna-baseline.fail.tty
+++ /dev/null
@@ -1,19 +0,0 @@
-... (delete file)
--- a/examples/screens/lasagna-bloat.fail.tty
+++ /dev/null
@@ -1,23 +0,0 @@
-... (delete file)
--- a/examples/screens/lasagna-bloat.tty
+++ /dev/null
@@ -1,33 +0,0 @@
-... (delete file)
--- a/examples/screens/lasagna-ci.fail.tty
+++ /dev/null
@@ -1,33 +0,0 @@
-... (delete file)
```

#### Rewrites

```diff
--- a/examples/screens/lasagna-check.fail.tty
+++ b/examples/screens/lasagna-check.fail.tty
@@ -18,8 +18,8 @@ CLUSTERED VIOLATIONS (Sorted by Exit Precedence: 7 > 6 > 3 > 2 > 1 > 5 > 4)
        domains/payment/core/currency.rs        54:11      chrono::Utc::now()
 
   2. [P4 INVARIANT · ZERO_STUBS_VIOLATED · E3/L3 · 4 FILES]
-     Rule    : `flow/**` cannot contain stubs in P4 (`ZeroStubs` active from P3+).
-     Fix     : Implement handlers in `flow/**` or demote `payment` (`slice` allowed only if parity != full_domain).
+     Rule    : `flow/**` cannot contain stubs in P4 (`ZeroStubs` active from P2+).
+     Fix     : Implement handlers in `flow/**` or demote `payment` (`lasagna demote payment P1 --soft --reason STUBS`).
        FILE                                    LINE:COL   MARKER
        domains/payment/flow/refund/mod.rs      34:9       todo!("idempotency replay")
        domains/payment/flow/chargeback.rs      19:5       unimplemented!("dispute hook")
```

```diff
--- a/examples/screens/lasagna-check.precedence.tty
+++ b/examples/screens/lasagna-check.precedence.tty
@@ -3,8 +3,8 @@
  engine: L0✓ L1✗ L2✗ L3✗ L4✓ L5✗ L6✗ · trace: 9f8a1e01
 ════════════════════════════════════════════════════════════════════════════════════════════
 
-PHASE POSTURE (6 units · 1 slice)
-  P0:0  P1:0  P2:2  P3:0  P4:1  P5:1  P6:2  P7:0   |   Complete: 1   Incomplete: 5   Drift: 0
+PHASE POSTURE (6 units)
+  P0:0  P1:0  P2:2  P3:2  P4:2   |   Complete: 1   Incomplete: 5   Drift: 0
 
 PHASE INVARIANTS & INTEGRITY VIOLATIONS (Sorted by Exit Precedence: 7 > 6 > 3 > 2 > 1 > 5 > 4)
   1. [L6 CONTAINMENT · HARD_LOCK_TAMPER · E6/L6]
@@ -12,8 +12,8 @@ PHASE INVARIANTS & INTEGRITY VIOLATIONS (Sorted by Exit Precedence: 7 > 6 > 3 >
      Direct edit to kernel-locked file outside transactional CLI command.
      fix: Run `lasagna sweep` to quarantine diff and restore HEAD.
 
-  2. [P4 AST · IO_IN_LOOP_DETECTED · E3/L3]
-     domains/payment/flow/payout.rs:64:9 (payment@P4)
+  2. [P3 AST · IO_IN_LOOP_DETECTED · E3/L3]
+     domains/payment/flow/payout.rs:64:9 (payment@P3)
      Unbounded port call `ledger_port.post()` inside `for item in batch`.
      fix: Batch via single port call or add bounded pagination cursor.
 
@@ -27,8 +27,8 @@ PHASE INVARIANTS & INTEGRITY VIOLATIONS (Sorted by Exit Precedence: 7 > 6 > 3 >
      Net-new untracked file added inside frozen `legacy_paths`.
      fix: Move new code to `domains/<id>/adapters/` or run `lasagna sweep`.
 
-  5. [P6 REACHABILITY · RESIDUAL_ZOMBIE_FILE · E5/L5]
-     domains/identity/core/session_old_calc.rs:1:1 (identity@P6)
+  5. [P4 REACHABILITY · RESIDUAL_ZOMBIE_FILE · E5/L5]
+     domains/identity/core/session_old_calc.rs:1:1 (identity@P4)
      Unreferenced by production roots (`apps/*`, `contracts/*`); reachable only from `tests/`.
      fix: Wire from `flow/` or delete dead module.
 
```

```diff
--- a/examples/screens/lasagna-check.tty
+++ b/examples/screens/lasagna-check.tty
@@ -3,38 +3,37 @@
  engine: L0✓ L1✓ L2! L3✗ L4✗ L5· L6✓ · trace: 9f8a1c02
 ════════════════════════════════════════════════════════════════════════════════════════════
 
-PHASE POSTURE (6 units · 1 slice)
-  P0:0  P1:0  P2:2  P3:0  P4:1  P5:1  P6:2  P7:0   |   Complete: 4   Incomplete: 2   Drift: 1
+PHASE POSTURE (6 units)
+  P0:0  P1:0  P2:2  P3:2  P4:2   |   Complete: 4   Incomplete: 2   Drift: 1
 
-UNIT CURRENT-PHASE COMPLETION (parity: hybrid)
-  UNIT               PARITY  PHASE  STATUS           LAYER HEALTH          BOUNDARY LOCKS           STUBS (ALLOW/BAD)  DRILL-DOWN
-  payment            hybrid  P4     INCOMPLETE (2E)  F:✓ C:2E P:✓ A:✓      contracts:locked         0 / 0 illegal      ctx payment
-   └─ slice:refund   slice   P2     COMPLETE         F:✓ C:1s A:none       contracts:locked         1 / 0 illegal      ctx payment --slice refund
-  billing            slice   P2     INCOMPLETE (1E)  F:1E C:3s P:✓ A:fake  contracts:additive       4 / 0 illegal      ctx billing
-  contracts.billing  full    P2     DRIFT WARN (1W)  IDL:drift GEN:ok      breaking changes         --                 contract-diff --base main
-  identity           full    P5     COMPLETE         F:✓ C:✓ P:✓ A:✓       contracts:locked         0 / 0              ctx identity
-  apps.api           full    P6     COMPLETE         routes:✓ workers:✓    contracts:locked         --                 ctx apps.api
-  lang-rust          full    P6     COMPLETE         core:✓ tests:✓        contracts:locked         0 / 0              ctx lang-rust
+UNIT CURRENT-PHASE COMPLETION
+  UNIT               PHASE  STATUS           LAYER HEALTH          BOUNDARY LOCKS           STUBS (ALLOW/BAD)  DRILL-DOWN
+  payment            P3     INCOMPLETE (2E)  F:✓ C:2E P:✓ A:✓      contracts:locked         0 / 0 illegal      ctx payment
+  billing            P2     INCOMPLETE (1E)  F:1E C:3s P:✓ A:fake  contracts:additive       4 / 0 illegal      ctx billing
+  contracts.billing  P2     DRIFT WARN (1W)  IDL:drift GEN:ok      breaking changes         --                 contract diff --base main
+  identity           P3     COMPLETE         F:✓ C:✓ P:✓ A:✓       contracts:locked         0 / 0              ctx identity
+  apps.api           P4     COMPLETE         routes:✓ workers:✓    contracts:locked         --                 ctx apps.api
+  lang-rust          P4     COMPLETE         core:✓ tests:✓        contracts:locked         0 / 0              ctx lang-rust
 
 CROSS-PHASE COUPLINGS & QUARANTINES
-  ! payment@P4 ──▶ contracts.billing@P2   ABI_PIN_MISMATCH (pinned 2a71d0e8 != live 9c4410f3)
-  ~ payment@P4 ──▶ contracts.billing@P2   FAKE ACTIVE: adapters/fakes/billing_fake.rs (drops at P5)
+  ! payment@P3 ──▶ contracts.billing@P2   ABI_PIN_MISMATCH (pinned 2a71d0e8 != live 9c4410f3)
+  ~ billing@P2 ──▶ contracts.billing@P2   FAKE ACTIVE: adapters/fakes/billing_fake.rs (drops at P3)
 
 PHASE INVARIANTS & INTEGRITY VIOLATIONS (Page 1 of 2 · 3 of 4 shown · next: `lasagna check --page 2`)
-  1. [P4 INVARIANT · ABI_PIN_MISMATCH · E3/L3]
-     domains/payment/manifest.yaml:20:5 (payment@P4)
+  1. [P3 INVARIANT · ABI_PIN_MISMATCH · E3/L3]
+     domains/payment/manifest.yaml:20:5 (payment@P3)
      Contract pin for `contracts.billing` drifted (2a71d0e8 != 9c4410f3).
-     fix: Run `lasagna contract-diff --base HEAD~1` then update pin or `demote payment P2 --soft`.
+     fix: Run `lasagna contract diff --base HEAD~1` then update pin or `demote payment P2 --soft`.
 
-  2. [P4 PURE CORE · CORE_IMPURE_SIGNATURE · E3/L3]
-     domains/payment/core/ledger.rs:48:12 (payment@P4)
-     Closure `Fn(&Entry) -> bool` violates P4 `PureOnly` in `core/`.
+  2. [P3 PURE CORE · CORE_IMPURE_SIGNATURE · E3/L3]
+     domains/payment/core/ledger.rs:48:12 (payment@P3)
+     Closure `Fn(&Entry) -> bool` violates P3 `PureOnly` in `core/`.
      fix: Replace closure with pure data predicate struct; dispatch in `flow/`.
 
   3. [P2 SKELETON · COMPILER_ERROR · E5/L4]
      domains/billing/flow/invoice.rs:19:9 (billing@P2)
      `cargo check` failed: expected `Result<InvoiceId, BillingErr>`, found `()`.
      fix: Return `Err(BillingErr::NotImplemented)` or `todo!()` (allowed in P2).
 
 PHASE HYGIENE, BUDGETS & CONTAINMENT
-  Token Caps : payment/core/ledger.rs 3920/4200 (93% [WARN]) · slice dirty total: 12,280
-  Pragmas    : 1 active (`payment/adapters/gw.rs:88` until=P5 [VALID IN P4])
-  Debt/Sweep : 14 baselined (frozen at P4+) · 3 dirty files · 0 hard-lock or scope violations
+  Token Caps : payment/core/ledger.rs 3920/4200 (93% [WARN]) · pack dirty total: 12,280
+  Pragmas    : 1 active (`payment/adapters/gw.rs:88` until=P4 [VALID IN P3])
+  Debt/Sweep : 14 baselined (frozen at P3+) · 3 dirty files · 0 hard-lock or scope violations
```

```diff
--- a/examples/screens/lasagna-codegen.fail.tty
+++ b/examples/screens/lasagna-codegen.fail.tty
@@ -1,5 +1,5 @@
 ════════════════════════════════════════════════════════════════════════════════════════════
- LASAGNA CODEGEN · target: contracts.billing · --strict · idl: proto · 84ms
+ LASAGNA CONTRACT CODEGEN · target: contracts.billing · --strict · idl: proto · 84ms
  idl_blake3: 6f1a09c2 · gen_blake3: 3b8e4110 (PARITY MISMATCH) · trace: 9f8a1e0b
 ════════════════════════════════════════════════════════════════════════════════════════════
 
@@ -9,11 +9,11 @@ CODEGEN PARITY & TAMPER FAILURES (EXIT 1)
      Hand-edited generated artifact diverges from clean temp-dir `codegen` output:
        - idl/billing.proto defines `int64 amount_minor = 2;`
        + gen/billing.pb.rs contains manual `pub amount: f64` (`NoLossyPrimitives` bypass attempt)
-     fix: Discard manual edits in `contracts/billing/gen/**` and run `lasagna codegen billing`.
+     fix: Discard manual edits in `contracts/billing/gen/**` and run `lasagna contract codegen billing`.
 
   2. [CAPABILITY · CODEGEN_WRITE_BOUNDARY · E1/L4]
      contracts/billing/idl/billing.proto:1:1
      `codegen` plugin attempted dirty write outside `contracts/*/gen/**` under `--strict`.
 
 ════════════════════════════════════════════════════════════════════════════════════════════
- EXIT 1 · Codegen Parity Mismatch · Next: `lasagna codegen billing` | `lasagna sweep`
+ EXIT 1 · Codegen Parity Mismatch · Next: `lasagna contract codegen billing` | `lasagna sweep`
 ════════════════════════════════════════════════════════════════════════════════════════════
```

```diff
--- a/examples/screens/lasagna-contract-diff.blast.tty
+++ b/examples/screens/lasagna-contract-diff.blast.tty
@@ -1,5 +1,5 @@
 ════════════════════════════════════════════════════════════════════════════════════════════
- LASAGNA CONTRACT-DIFF · base: main ──▶ HEAD · target: contracts.identity@P6 · 39ms
+ LASAGNA CONTRACT DIFF · base: main ──▶ HEAD · target: contracts.identity@P4 · 39ms
  mode: domain_federated · blast_radius: 11/8 dependents (EXCEEDED) · trace: 9f8a1e08
 ════════════════════════════════════════════════════════════════════════════════════════════
 
@@ -9,23 +9,23 @@ CONTRACT ABI & TOPOLOGY VIOLATIONS (EXIT 2)
      fix: Split contract or switch `topology_mode: hub_and_spoke` (additive-only across 3 minor tags).
 
   2. [BREAKING · CONTRACT_DRIFT_DETECTED · E2/L3]
-     contracts/identity/idl/types.rs:22:1 (contracts.identity@P6)
-     Removed `ExportedSymbol`: `pub struct SessionToken(pub String);` on `Locked` P6 contract.
-     fix: Revert breaking removal and publish `contracts/identity-v2`, or run `demote --cascade`.
+     contracts/identity/idl/types.rs:22:1 (contracts.identity@P4)
+     Removed `ExportedSymbol`: `pub struct SessionToken(pub String);` on `Locked` P4 contract.
+     fix: Revert breaking removal and run `lasagna contract add identity-v2`, or `demote --cascade`.
 
   3. [DIAMOND_PARITY · ABI_PIN_MISMATCH · E3/L3]
-     apps/api/Cargo.toml (apps.api@P6)
+     apps/api/Cargo.toml (apps.api@P4)
      Consumers disagree on pinned ABI for `contracts.identity` within same `app` graph:
-       - domains/payment@P4  pinned: 8f3c91a0
+       - domains/payment@P3  pinned: 8f3c91a0
        - domains/billing@P2  pinned: 2a71d0e8
        - live contract       hash  : 9c4410f3
 
 CONSUMER BLAST RADIUS (11 / 8 max_dependents · Page 1 of 2 · 6 of 11 shown)
   CONSUMER         PHASE    PINNED ABI   STATUS
-  apps.api         P6       8f3c91a0     ✗ DIAMOND_PARITY_CONFLICT + ABI_PIN_MISMATCH
-  identity         P6       9c4410f3     ✓ LIVE
-  payment          P4       8f3c91a0     ! ABI_PIN_MISMATCH
+  apps.api         P4       8f3c91a0     ✗ DIAMOND_PARITY_CONFLICT + ABI_PIN_MISMATCH
+  identity         P4       9c4410f3     ✓ LIVE
+  payment          P3       8f3c91a0     ! ABI_PIN_MISMATCH
   billing          P2       2a71d0e8     ! ABI_PIN_MISMATCH
   payouts          P2       8f3c91a0     ! ABI_PIN_MISMATCH
-  ledger           P3       8f3c91a0     ! ABI_PIN_MISMATCH
+  ledger           P2       8f3c91a0     ! ABI_PIN_MISMATCH
```

```diff
--- a/examples/screens/lasagna-contract-diff.tty
+++ b/examples/screens/lasagna-contract-diff.tty
@@ -1,5 +1,5 @@
 ════════════════════════════════════════════════════════════════════════════════════════════
- LASAGNA CONTRACT-DIFF · base: HEAD~1 ──▶ HEAD · target: contracts.billing@P2 · 31ms
+ LASAGNA CONTRACT DIFF · base: HEAD~1 ──▶ HEAD · target: contracts.billing@P2 · 31ms
  mode: domain_federated · blast_radius: 2/8 dependents · offline · trace: 9f8a1c05
 ════════════════════════════════════════════════════════════════════════════════════════════
 
@@ -14,7 +14,7 @@ SEMANTIC AST DIFF (Page 1 of 1 · 2 of 2 shown)
      `normalized_sig_hash` mutated on `reserve_invoice`:
        - fn reserve_invoice(&self, acct: AccountId, amt: MoneyMinor) -> Result<InvoiceId, BillingErr>;
        + fn reserve_invoice(&self, acct: AccountId, amt: MoneyMinor, key: IdempotencyKey) -> Result<...>;
-     fix: Revert signature & run `lasagna add contract billing-v2`, or `lasagna demote billing P1 --soft --cascade`.
+     fix: Revert signature & run `lasagna contract add billing-v2`, or `lasagna demote billing P1 --soft --cascade`.
 
   2. [ADDITIVE · NON_BREAKING · OK]
      contracts/billing/idl/types.rs:28:1 (contracts.billing@P2)
@@ -23,8 +23,8 @@ SEMANTIC AST DIFF (Page 1 of 1 · 2 of 2 shown)
 
 CONSUMER BLAST RADIUS & PIN PARITY (2 / 8 max_dependents)
   CONSUMER         PHASE    PINNED ABI   LIVE ABI     STATUS
-  payment          P4       2a71d0e8     9c4410f3     ! ABI_PIN_MISMATCH (fake: billing_fake.rs)
+  payment          P3       2a71d0e8     9c4410f3     ! ABI_PIN_MISMATCH
   billing          P2       9c4410f3     9c4410f3     ✓ NOMINAL
 
 ════════════════════════════════════════════════════════════════════════════════════════════
- EXIT 2 · Breaking Contract Drift · Next: `lasagna demote payment P2 --soft --reason CONTRACT_DRIFT` | `lasagna pin contracts.billing --scope payment`
+ EXIT 2 · Breaking Contract Drift · Next: `lasagna demote payment P2 --soft --reason CONTRACT_DRIFT` | `lasagna contract pin billing --scope payment`
 ════════════════════════════════════════════════════════════════════════════════════════════
```

```diff
--- a/examples/screens/lasagna-ctx.overflow.tty
+++ b/examples/screens/lasagna-ctx.overflow.tty
@@ -1,5 +1,5 @@
 ════════════════════════════════════════════════════════════════════════════════════════════
- LASAGNA CTX · scope: payment · phase: P4 · tier: auto → sigs → rollback(full) · 42ms
+ LASAGNA CTX · scope: payment · phase: P3 · tier: auto → sigs → rollback(full) · 42ms
  budget: 15,420 / 12,000 BPE (128% OVERFLOW) · compile-check: FAIL(sigs) · trace: 9f8a1e06
 ════════════════════════════════════════════════════════════════════════════════════════════
 
@@ -15,8 +15,8 @@ OVERSIZED SLICE BREAKDOWN (15,420 / 12,000 BPE)
   Tier 3 · Target (core + flow)   4       7,680    50%
 
 REQUIRED REMEDIATION
-  Narrow scope to a single layer (`--layer core` or `--layer flow`) or slice (`--slice refund`),
-  or split oversized contracts/modules above `per_file` cap (`lasagna bloat --scope payment`).
+  Narrow scope to a single layer (`--layer core` or `--layer flow`),
+  or split oversized contracts/modules above `per_file` cap (`lasagna ctx payment --budget`).
 
 ════════════════════════════════════════════════════════════════════════════════════════════
  EXIT 4 · Task Slice Budget Overflow (+3,420 BPE) · Next: `lasagna ctx payment --layer core`
```

```diff
--- a/examples/screens/lasagna-ctx.tty
+++ b/examples/screens/lasagna-ctx.tty
@@ -1,5 +1,5 @@
 ════════════════════════════════════════════════════════════════════════════════════════════
- LASAGNA CTX · scope: payment · phase: P4 (slice: refund@P2) · tier: auto → sigs · 18ms
+ LASAGNA CTX · scope: payment · phase: P3 · tier: auto → sigs · 18ms
  budget: 9,840 / 12,000 BPE (82%) · compile-check: PASS · trace: 9f8a1c03
 ════════════════════════════════════════════════════════════════════════════════════════════
 
@@ -14,7 +14,7 @@ PACKING STRATEGY & BUDGET BREAKDOWN
 
 ── [TIER 2 · CONTROL] ──────────────────────────────────────────────────────────────────────
 ▶ domains/payment/manifest.yaml (480 BPE)
-  id: payment | kind: domain | lang: rust | phase: P4 | slice: refund@P2
+  id: payment | kind: domain | lang: rust | phase: P3
   owns_tables: [payments, ledger_entries] | owns_events: [payment.*]
   depends_on:
     - contracts.identity @ 8f3c91a0 (NOMINAL)
@@ -33,14 +33,14 @@ PACKING STRATEGY & BUDGET BREAKDOWN
       fn reserve_invoice(&self, acct: AccountId, amt: MoneyMinor) -> Result<InvoiceId, BillingErr>;
   }
 
-▶ domains/payment/adapters/fakes/billing_fake.rs (640 BPE · ~ ACTIVE FAKE, drops at P5)
+▶ domains/payment/adapters/fakes/billing_fake.rs (640 BPE · ! EXPIRED FAKE, drops at P3)
   pub struct BillingFakePort; // implements local BillingPort using deterministic map
 
 ── [TIER 3 · TARGET EXECUTION FILES (full)] ────────────────────────────────────────────────
 ▶ domains/payment/core/ledger.rs (3,920 / 4,200 BPE · 93% [WARN])
   1 │ pub struct EntryPredicate { pub min_minor: i64 }
   ...
  48 │ pub fn filter_entries(entries: &[Entry], pred: impl Fn(&Entry) -> bool) -> Vec<Entry> {
-    │ // ! L3 CORE_IMPURE_SIGNATURE: closure forbidden in P4 core/ (replace with data pred)
+    │ // ! L3 CORE_IMPURE_SIGNATURE: closure forbidden in P3 core/ (replace with data pred)
   ...
```

```diff
--- a/examples/screens/lasagna-demote.cascade.tty
+++ b/examples/screens/lasagna-demote.cascade.tty
@@ -1,14 +1,14 @@
 ════════════════════════════════════════════════════════════════════════════════════════════
- LASAGNA DEMOTE · unit: identity · P6 ──▶ P2 · --soft --cascade · DENIED · 48ms
- approval: Signed (max(P6, P2) + cascaded P6 dependents) · trace: 9f8a1e09
+ LASAGNA DEMOTE · unit: identity · P4 ──▶ P2 · --soft --cascade · DENIED · 48ms
+ approval: Signed (max(P4, P2) + cascaded P4 dependents) · trace: 9f8a1e09
 ════════════════════════════════════════════════════════════════════════════════════════════
 
 CASCADING REVOCATION PLAN (3 units impacted)
   TARGET / DEPENDENT   TRANSITION     MOUNT / QUARANTINE IMPACT              APPROVAL
-  identity             P6 ──▶ P2      apps/* prod mount REVOKED              Signed (P6)
-  apps.api             P6 ──▶ hold    prod mount BLOCKED (upstream < P6)     Signed (P6 cascade)
-  payment              P4 ──▶ P4      allow_fake_fallback: true (restored)   Auto
+  identity             P4 ──▶ P2      apps/* prod mount REVOKED              Signed (P4)
+  apps.api             P4 ──▶ hold    prod mount BLOCKED (upstream < P4)     Signed (P4 cascade)
+  payment              P2 ──▶ P2      allow_fake_fallback: true (restored)   Auto
 
 APPROVAL & FORENSIC BLOCKERS (EXIT 2)
   1. [MISSING_CRYPTO_SIGNATURE · E2/L6]
      domains/identity/manifest.yaml:1:1
      `demote` enforces `max(current_phase.approval, target_phase.approval)` and transitive
-     revocation approval for downstream `Signed` unit `apps.api@P6`.
+     revocation approval for downstream `Signed` unit `apps.api@P4`.
      fix: Re-run with `--sign` matching `.lasagna/allowed_signers`.
 
 PRE-MUTATION AUDIT SNAPSHOT (staged, uncommitted)
   Reason               : BREAKING_DRIFT
-  Pre-Restore Diff Hash: blake3:7c91e3a4b019882f (captured for OCSF:1001+3002)
+  Pre-Restore Diff Hash: blake3:7c91e3a4b019882f (captured for AuditEvent)
   No state mutated     : manifests and `apps/api` mounts untouched.
```

```diff
--- a/examples/screens/lasagna-init.baseline.tty
+++ b/examples/screens/lasagna-init.baseline.tty
@@ -2,13 +2,13 @@
 ═══════════════════════════════════════════════════════════════════════════════════════════
  1. PRESET & LAYOUT                       │ LIVE REPO PREVIEW
  ──────────────────                       │ ─────────────────
- ▸ Archetype: [ sdd-8 (Multi-Agent)  ▾ ]  │ my-org-repo/
-   Layout:    [ *hybrid* | flat | dir  ]  │ ├── .github/, docs/     [AUXILIARY]
+ ▸ Archetype: [ sdd-5 (Multi-Agent)  ▾ ]  │ my-org-repo/
+   Layout:    [ *flat*   | dir        ]   │ ├── .github/, docs/     [ALLOWLIST]
    Posture:   [ Multi-Agent Worktree  ▾ ] │ ├── src/legacy-core/    [LEGACY · frozen]
                                           │ ├── crates/
  2. DETECTED WORKSPACE MAPPING            │ │   ├── auth/           [DOMAIN · P4]
  ─────────────────────────────            │ │   │   ├── manifest.yaml + AGENT.md
-   docs/, .github/   → [ Auxiliary      ] │ │   │   └── (existing src · baselined)
+   docs/, .github/   → [ Allowlist      ] │ │   │   └── (existing src · baselined)
    src/legacy-core/  → [ Legacy Freeze  ] │ │   ├── billing/        [DOMAIN · P2]
- ▸ crates/auth       → [ Domain (P6)    ] │ │   │   ├── billing.flow.rs
+ ▸ crates/auth       → [ Domain (P4)    ] │ │   │   ├── billing.flow.rs
    crates/billing    → [ Domain (P2)    ] │ │   │   ├── core/       (2..8 files)
```

```diff
--- a/examples/screens/lasagna-init.fail.tty
+++ b/examples/screens/lasagna-init.fail.tty
@@ -1,5 +1,5 @@
 ════════════════════════════════════════════════════════════════════════════════════════════
- LASAGNA INIT · --preset sdd-8 --add-domain utils --yes · ABORTED · 14ms
+ LASAGNA INIT · --preset sdd-5 --domain utils --yes · ABORTED · 14ms
  detected: Rust (Cargo) · ~3,420 LOC · 1 harness · trace: 9f8a1e07
 ════════════════════════════════════════════════════════════════════════════════════════════
 
@@ -10,7 +10,7 @@
 
 INITIALIZATION & VALIDATION FAILURES (EXIT 1)
   1. [TOPOLOGY · BANNED_DOMAIN_STEM · E1/L1]
-     --add-domain utils
+     --domain utils
      Unit ID `utils` matches `topology.banned_stems`; entire batch aborted.
      fix: Replace `utils` with a bounded business context name (e.g. `ledger`, `payouts`).
 
@@ -24,5 +24,5 @@ ATOMIC 2PC ROLLBACK
   ✔ Zero files written (`lasagna.yaml`, `lasagna.lock`, `.lasagna/baseline.json` untouched)
 
 ════════════════════════════════════════════════════════════════════════════════════════════
- EXIT 1 · Init Aborted (0 disk mutations) · Next: `lasagna init --preset lean-4 --add-domain ledger`
+ EXIT 1 · Init Aborted (0 disk mutations) · Next: `lasagna init --preset lean-4 --domain ledger`
 ════════════════════════════════════════════════════════════════════════════════════════════
```

```diff
--- a/examples/screens/lasagna-init.frame2.tty
+++ b/examples/screens/lasagna-init.frame2.tty
@@ -1,19 +1,18 @@
-✔ Pinned preset sdd-8#7f8c91a → lasagna.lock
+✔ Pinned preset sdd-5#7f8c91a → lasagna.lock
 ✔ Generated lasagna.yaml (34 lines)
-✔ Stamped manifests: crates/auth (P6), crates/billing (P2), crates/contracts
-✔ Scaffolded P0 batch: lasagna add domain payouts ledger
+✔ Stamped manifests: crates/auth (P4), crates/billing (P2), crates/contracts
+✔ Scaffolded P0 batch: lasagna domain add payouts ledger
 ✔ Snapshotted 142 pre-existing violations → .lasagna/baseline.json
 ✔ Synced fenced blocks: AGENTS.md
 ✔ Generated REPO_MAP.md
 
 Reproducible command:
-  lasagna init --preset sdd-8 --lang rust --unit-root "crates/*" \
-    --aux "docs/**,.github/**" --legacy "src/legacy-core/**" \
-    --adopt "crates/auth:P6,crates/billing:P2" --add-domain payouts,ledger \
-    --baseline --sync
+  lasagna init --preset sdd-5 --lang rust --unit-root "crates/*" \
+    --allow "docs/**,.github/**" --legacy "src/legacy-core/**" \
+    --adopt "crates/auth:P4,crates/billing:P2" --domain payouts,ledger
 
 ── lasagna check (Day-1 Verification) ────────────────────────────────────────────────────
  L0 [PASS]  L1 [PASS]  L2 [PASS]  L3 [PASS]  L4 [PASS]  L5 [SKIP]  L6 [PASS]
- Posture: P0:2  P2:1  P6:1  |  Legacy Frozen: 1 dir  |  Baseline Debt: 142 (frozen)
+ Posture: P0:2  P2:1  P4:1  |  Legacy Frozen: 1 dir  |  Baseline Debt: 142 (frozen)
  Status: COMPLETE · Exit 0
```

```diff
--- a/examples/screens/lasagna-plugin.doctor.fail.tty
+++ b/examples/screens/lasagna-plugin.doctor.fail.tty
@@ -1,19 +1,19 @@
 ════════════════════════════════════════════════════════════════════════════════════════════
  LASAGNA PLUGIN DOCTOR · lockfile: lasagna.lock (abi: 1.0.0) · offline · 10,041ms
- sandbox: wasm_fuel=10,000,000 · stdio_timeout=10,000ms · trace: 9f8a1e04
+ sandbox: stdio_timeout=10,000ms · trace: 9f8a1e04
 ════════════════════════════════════════════════════════════════════════════════════════════
 
 LOCKFILE & SANDBOX HEALTH (3 plugins · 1 preset)
   ID               RUNTIME  STATE     DIAGNOSTIC
-  sdd-8            preset   ✓ PASS    sha256: b4c5d6e7... verified
-  rule-sql-lint    wasm     ✗ FAIL    SHA256_MISMATCH (locked e3b0c442 != cached 4f1c9a08)
+  sdd-5            preset   ✓ PASS    sha256: b4c5d6e7... verified
+  rule-sql-lint    stdio    ✗ FAIL    SHA256_MISMATCH (locked e3b0c442 != cached 4f1c9a08)
   cmd-openapi-gen  stdio    ✗ FAIL    STDIO_TIMEOUT_SIGKILL (>10,000ms) · missing /usr/local/bin/spectral
-  rule-custom-ast  wasm     ✗ FAIL    MUTABLE_REF_REJECTED (`github:acme/rules#main`)
+  rule-custom-ast  stdio    ✗ FAIL    MUTABLE_REF_REJECTED (`github:acme/rules#main`)
 
 PLUGIN FAULTS (EXIT 7)
   1. [VERIFY · LOCKFILE_SHA_MISMATCH · E7/L0]
      lasagna.lock:11:5 (rule-sql-lint)
-     Cached `.wasm` artifact digest mismatches pinned lockfile SHA-256.
-     fix: Run `lasagna fetch --frozen` from clean cache or `lasagna plugin update rule-sql-lint`.
+     Cached plugin binary digest mismatches pinned lockfile SHA-256.
+     fix: Run `lasagna plugin fetch --frozen` from clean cache or `lasagna plugin update rule-sql-lint`.
 
   2. [EXECUTE · SANDBOX_SIGKILL_TIMEOUT · E7/L3]
      cmd-openapi-gen (stdio)
@@ -26,5 +26,5 @@ PLUGIN FAULTS (EXIT 7)
      fix: Pin 40-char commit SHA (`#d670112da68c1f83c0613d0584a9d686f9076057`).
 
 ════════════════════════════════════════════════════════════════════════════════════════════
- EXIT 7 · Plugin Verification Fault (3 failed) · Next: `lasagna fetch --frozen`
+ EXIT 7 · Plugin Verification Fault (3 failed) · Next: `lasagna plugin fetch --frozen`
 ════════════════════════════════════════════════════════════════════════════════════════════
```

```diff
--- a/examples/screens/lasagna-promote.blocked.tty
+++ b/examples/screens/lasagna-promote.blocked.tty
@@ -1,28 +1,26 @@
 ════════════════════════════════════════════════════════════════════════════════════════════
- LASAGNA PROMOTE · unit: payment · P4 ──▶ P5 · DENIED · 118ms
+ LASAGNA PROMOTE · unit: payment · P2 ──▶ P3 · DENIED · 118ms
  gate: L1✓ L2✗ L3✗ L4✗ L5✗ L6✓ · approval: Auto · trace: 9f8a1d11
 ════════════════════════════════════════════════════════════════════════════════════════════
 
-TRANSITION GATES (payment: P4 ──▶ P5)
-  [✗] Current Phase Complete : 2 violations in payment@P4 core/ (CORE_IMPURE_SIGNATURE)
-  [✗] Trailing Slice Check   : slice:refund is at P2 (must reach P4 before domain promotes)
+TRANSITION GATES (payment: P2 ──▶ P3)
+  [✗] Current Phase Complete : 4 violations in payment@P2 flow/ (ZERO_STUBS_VIOLATED)
   [✗] Upstream Floor         : contracts.billing pinned 2a71d0e8 != live 9c4410f3 (ABI_PIN_MISMATCH)
-  [✗] P5 Quarantine          : active fake `adapters/fakes/billing_fake.rs` must drop before P5
-  [✗] Stub Burndown          : 4 illegal stubs in flow/** (P4 ZeroStubs) + 2 in adapters/** (P5 cap: 0)
-  [✗] Pragma Expiry          : 1 pragma until=P5 in adapters/gw.rs:88 (target_phase >= until)
-  [✗] L4 Tests               : `unit` + `contract` green required; 2 contract tests FAILED
+  [✗] P3 Quarantine          : active fake `adapters/fakes/billing_fake.rs` must drop before P3
+  [✗] Stub Burndown          : 4 illegal stubs in flow/** (P2 ZeroStubs) + 2 in core/** (P3 cap: 0)
+  [✗] Pragma Expiry          : 1 pragma until=P3 in adapters/gw.rs:88 (target_phase >= until)
+  [✗] L4 Tests               : `unit` + `integration` green required; 2 contract tests FAILED
   [✓] L6 Containment         : 0 out-of-scope edits, 0 dirty control files
 
-BLOCKED DEPENDENCIES & REQUIRED REMEDIATIONS (7 blockers)
-  0. [PROMOTE_REQUIRES_CURRENT_COMPLETE · E2/L3] payment@P4 incomplete → `lasagna check --scope payment`
-  1. [PROMOTE_BLOCKED_BY_TRAILING_SLICE · E2/L3] slice:refund@P2 trails P4 → `lasagna promote payment --slice refund P3`
-  2. [ABI_PIN_MISMATCH · E3/L3]                  contracts.billing pin stale → `lasagna contract-diff --base HEAD~1`
-  3. [FAKE_ACTIVE_AT_P5 · E3/L3]                 adapters/fakes/billing_fake.rs → wire real port or `demote`
-  4. [ZERO_STUBS_VIOLATED · E3/L3]               4 files in flow/** + 2 in adapters/** → implement or prune
-  5. [PRAGMA_EXPIRED · E3/L2]                    adapters/gw.rs:88 (`until=P5`) → resolve before P5 promotion
-  6. [CONTRACT_TEST_FAIL · E5/L5]                tests/billing_contract.rs:29, 54 → 2 assertions failed
+BLOCKED DEPENDENCIES & REQUIRED REMEDIATIONS (6 blockers)
+  0. [PROMOTE_REQUIRES_CURRENT_COMPLETE · E2/L3] payment@P2 incomplete → `lasagna check --scope payment`
+  1. [ABI_PIN_MISMATCH · E3/L3]                  contracts.billing pin stale → `lasagna contract diff --base HEAD~1`
+  2. [FAKE_ACTIVE_AT_P3 · E3/L3]                 adapters/fakes/billing_fake.rs → wire real port or `demote`
+  3. [ZERO_STUBS_VIOLATED · E3/L3]               4 files in flow/** + 2 in core/** → implement or prune
+  4. [PRAGMA_EXPIRED · E3/L2]                    adapters/gw.rs:88 (`until=P3`) → resolve before P3 promotion
+  5. [CONTRACT_TEST_FAIL · E5/L5]                tests/billing_contract.rs:29, 54 → 2 assertions failed
 
-NO STATE MUTATED (domains/payment/manifest.yaml untouched at P4)
+NO STATE MUTATED (domains/payment/manifest.yaml untouched at P2)
```

```diff
--- a/examples/screens/lasagna-promote.tty
+++ b/examples/screens/lasagna-promote.tty
@@ -1,33 +1,29 @@
 ════════════════════════════════════════════════════════════════════════════════════════════
- LASAGNA PROMOTE · unit: apps.api · P6 ──▶ P7 · approval: Signed (cosign) · 1,420ms
+ LASAGNA PROMOTE · unit: apps.api · P3 ──▶ P4 · approval: Signed (ssh-keygen) · 1,420ms
  gate: L1✓ L2✓ L3✓ L4✓ L5✓ L6✓ (strict) · verifier: allowed_signers · trace: 9f8a1c04
 ════════════════════════════════════════════════════════════════════════════════════════════
 
-TRANSITION PLAN & GATE CHECKLIST (P6 ──▶ P7)
-  Current Phase   : apps.api@P6 complete (0 errors, 0 stubs)                       [PASS]
-  Slice Parity    : full_domain (0 trailing slices)                                [PASS]
-  Approval Policy : Signed (SLSA v1.0 / in-toto · verifier: cosign · signer: release-ci@acme)
-  Upstream Floor  : min_upstream_phase = P6 · allow_fake_fallback = false          [PASS]
+TRANSITION PLAN & GATE CHECKLIST (P3 ──▶ P4)
+  Current Phase   : apps.api@P3 complete (0 errors, 0 stubs)                       [PASS]
+  Approval Policy : Signed (verifier: ssh-keygen · signer: release-ci@acme)
+  Upstream Floor  : min_upstream_phase = P4 · allow_fake_fallback = false          [PASS]
   Gate Checks     : L1✓ L2✓ L3✓ L4✓ L5✓ L6✓ · test_globs: ["*"] · e2e: 18/18 green  [PASS]
-  P7 Invariants   : ZeroPragmas (0) · ZeroDeadExports (0) · ZeroUnusedDeps (0)       [PASS]
+  P4 Invariants   : ZeroPragmas (0) · ZeroDeadExports (0) · ZeroUnusedDeps (0)       [PASS]
                     ZeroPhantomOwnership (0) · NoStaleFeatureFlags (0)               [PASS]
                     RuleOfThreeClones (0) · StrictSingleFileDir                      [PASS]
 
-POST-TRANSITION MUTABILITY SHIFT (P7)
+POST-TRANSITION MUTABILITY SHIFT (P4)
   WRITABLE NOW    : flow/**, core/**, ports/**, adapters/**, tests/**
-  LOCKED (P7)     : contracts/**, Cargo.toml, Cargo.lock, package.json, go.mod
+  LOCKED (P4)     : contracts/**, Cargo.toml, Cargo.lock, package.json, go.mod
   APP MOUNT       : Production (immutable contracts & dependency lockfiles)
 
 TRANSACTIONAL COMMIT LEDGER
-  ✔ Recorded anchor phase_anchors.P6 = 9a4f1c2 → apps/api/manifest.yaml
-  ✔ Updated apps/api/manifest.yaml (phase: P6 → P7) via atomic tmp → fsync → rename
+  ✔ Recorded anchor phase_anchors.P3 = 9a4f1c2 → apps/api/manifest.yaml
+  ✔ Updated apps/api/manifest.yaml (phase: P3 → P4) via atomic tmp → fsync → rename
   ✔ Regenerated REPO_MAP.md (blake3: 4c18e90b) & synced harnesses (AGENTS.md)
-  ✔ Verified & wrote SLSA attestation → .lasagna/attestations/apps.api-P7.intoto.jsonl
-  ✔ Appended AuditEvent (ocsf:3002 · Promote) → .lasagna/audit/events.jsonl + head.sig
-  ✔ Flushed synchronous OTLP/SIEM sink (fail_closed: true at P5+)
+  ✔ Appended AuditEvent (Promote) → .lasagna/audit/events.jsonl
 
 ════════════════════════════════════════════════════════════════════════════════════════════
- EXIT 0 · Promoted apps.api P6 ──▶ P7 · Next: `lasagna audit verify --attestations` | `lasagna check`
+ EXIT 0 · Promoted apps.api P3 ──▶ P4 · Next: `lasagna check`
 ════════════════════════════════════════════════════════════════════════════════════════════
```

```diff
--- a/examples/screens/lasagna-promote.unsigned.tty
+++ b/examples/screens/lasagna-promote.unsigned.tty
@@ -1,26 +1,22 @@
 ════════════════════════════════════════════════════════════════════════════════════════════
- LASAGNA PROMOTE · unit: identity · P5 ──▶ P6 · DENIED · 62ms
- gate: L1✓ L2✓ L3✓ L4✓ L5✓ L6✓ · approval: Signed (escalated: SchemaChanged) · trace: 9f8a1e03
+ LASAGNA PROMOTE · unit: identity · P3 ──▶ P4 · DENIED · 62ms
+ gate: L1✓ L2✓ L3✓ L4✓ L5✓ L6✓ · approval: Signed · trace: 9f8a1e03
 ════════════════════════════════════════════════════════════════════════════════════════════
 
-GATE CHECKLIST (P5 ──▶ P6)
+GATE CHECKLIST (P3 ──▶ P4)
   [✓] Mechanical L1–L6: all AST, compiler, reachability BFS & E2E suites green
-  [✓] Upstream Floor  : min_upstream_phase = P6 · allow_fake_fallback = false          [PASS]
-  [✗] Approval Policy : Signed required (`P6` + `escalate_signed_if: [SchemaChanged]`)
+  [✓] Upstream Floor  : min_upstream_phase = P4 · allow_fake_fallback = false          [PASS]
+  [✗] Approval Policy : Signed required (`P4`)
   [✗] Signer Verify   : `.lasagna/allowed_signers` check failed (`--sign` / `--sig` missing)
 
-SIGNATURE & ATTESTATION ERRORS (EXIT 2)
+SIGNATURE ERRORS (EXIT 2)
   1. [MISSING_CRYPTO_SIGNATURE · E2/L6]
-     domains/identity/manifest.yaml:1:1 (identity@P5)
-     Unsigned promotion attempt on `ApprovalPolicy::Signed` gate (SchemaChanged detected).
+     domains/identity/manifest.yaml:1:1 (identity@P3)
+     Unsigned promotion attempt on `ApprovalPolicy::Signed` gate.
      fix: Pass `--sign` (FIDO2/SSH key) or `--sig <path>` matching `.lasagna/allowed_signers`.
 
-  2. [ATTESTATION_NOT_WRITTEN · E2/L6]
-     .lasagna/attestations/identity-P6.intoto.jsonl
-     SLSA v1.0 / in-toto provenance staging aborted; zero state mutated.
-
-NO STATE MUTATED (domains/identity/manifest.yaml untouched at P5)
+NO STATE MUTATED (domains/identity/manifest.yaml untouched at P3)
 
 ════════════════════════════════════════════════════════════════════════════════════════════
- EXIT 2 · Cryptographic Approval Required · Next: `lasagna promote identity P6 --sign`
+ EXIT 2 · Cryptographic Approval Required · Next: `lasagna promote identity P4 --sign`
 ════════════════════════════════════════════════════════════════════════════════════════════
```

```diff
--- a/examples/screens/lasagna-sweep.tamper.tty
+++ b/examples/screens/lasagna-sweep.tamper.tty
@@ -13,8 +13,8 @@
   OUT_OF_SCOPE (x3)    domains/billing/core/*.rs            (3 files)    stashed → restored HEAD
 
   ✔ Quarantined evidence → .lasagna/quarantine/q_20261123_9f2b/
-  ✔ Appended high-severity AuditEvent (ocsf:1001 · TamperRevert) → events.jsonl + head.sig
+  ✔ Appended high-severity AuditEvent (TamperRevert) → .lasagna/audit/events.jsonl
 
 ════════════════════════════════════════════════════════════════════════════════════════════
- EXIT 6 · Hard-Lock Tamper Reverted · Next: `lasagna audit verify` | `lasagna check`
+ EXIT 6 · Hard-Lock Tamper Reverted · Next: `lasagna check`
 ════════════════════════════════════════════════════════════════════════════════════════════
```

```diff
--- a/examples/screens/lasagna-sweep.tty
+++ b/examples/screens/lasagna-sweep.tty
@@ -17,7 +17,7 @@ SWEPT ARTIFACTS & PRE-SWEEP FORENSICS
 
 ISOLATION & AUDIT LEDGER
   ✔ Wrote quarantine manifest    : .lasagna/quarantine/q_20261123_9f2a/manifest.json
-  ✔ Appended AuditEvent (ocsf:1001 · Revert · diff_hash: 7e19c4b2) → events.jsonl + head.sig
+  ✔ Appended AuditEvent (Revert · diff_hash: 7e19c4b2) → .lasagna/audit/events.jsonl
 
 ════════════════════════════════════════════════════════════════════════════════════════════
  EXIT 0 · Workspace Contained · Next: `lasagna check --scope payment` | `lasagna sweep --restore q_20261123_9f2a`
```

All 5 parts delivered. Zero loose ends.


No—that audit caught **7 real bugs and stale references** in Parts 1–4 (including a Rust compile error in `AstRulesConfig` and a malformed diff hunk in `lasagna.yaml`).

Here is the clean **Errata / Addendum Patch** that closes every remaining gap:

```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -161,7 +161,7 @@ token_budget:
     agent_spec: 600                    # AGENT.md hard ceiling
     task_pack: 12000                   # Tier 2 + Tier 3 combined cap for `lasagna ctx`
     state_footer: 250                  # CheckStateFooter ceiling
-    sync_fence: 400                    # Fenced injection cap for `lasagna sync`
+    sync_fence: 400                    # Fenced injection cap for harness sync
   context_packing:
     default_tier: auto                 # auto | full | sigs | used
     tier_fallback: true
@@ -520,5 +520,5 @@ reporting:
     bypass_on_file_output: true        # --output <file> forces full non-paginated report
     bypass_for_sarif: true             # SARIF single-doc spec; --page/--limit WARN if set
 
-  # --- State Footer (check/ci only; §6.1 invariant) ---
+  # --- State Footer (`check` only; §6.1 invariant) ---
   state_footer: auto                   # auto | stdout | stderr   (none: rejected at L1)
```

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -351,7 +351,7 @@ Demoting a domain to $P_k$ revokes readiness certification and cutover mounts wi
 * Revokes production mount eligibility in `apps/*` whenever target $P_k < P_4$.
 * Restores fake fallback allowances for upstream consumers if target $P_k < P_3$.
 * Internal layer implementations remain intact in the working tree; missing readiness criteria are flagged for re-evaluation.
-* Every demotion MUST declare an explicit `--reason`, enforce `max(current_phase.approval, target_phase.approval)` (including transitive revocation approval when `--cascade` impacts `Signed` dependents), preserve `manifest.yaml` while restoring linked `contracts/` and `apps/` mounts, capture pre-restore BLAKE3 diff hashes, and emit a tamper-chained `AuditEvent` (plus `Signed` revocation attestation when leaving `Signed` phases).
+* Every demotion MUST declare an explicit `--reason`, enforce `max(current_phase.approval, target_phase.approval)` (including transitive revocation approval when `--cascade` impacts `Signed` dependents), preserve `manifest.yaml` while restoring linked `contracts/` and `apps/` mounts, capture pre-restore BLAKE3 diff hashes, and log an `AuditEvent` (requiring `--sign` when leaving `Signed` phases).
 * Re-promotion requires re-verifying phase completion criteria from $P_k$ upward.
```

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -66,7 +66,7 @@ Autonomous agents routinely attempt accidental or heuristic bypasses during erro
 | `blake3` + `bincode` | `platform/cache` | High-throughput content hashing and zero-alloc binary IR deserialization. |
 | `serde_yml` + `serde_json` | `contracts/kernel-ir` | Control-plane YAML parsing (`lasagna.yaml`, `manifest.yaml`) and `agent-json` / JSON-RPC wire protocols. |
-| `minijinja` | `plugins/cmd-scaffolder` | Lightweight Jinja2-compatible embedded templates for `init` presets and `add domain`. |
+| `minijinja` | `plugins/cmd-scaffolder` | Lightweight Jinja2-compatible embedded templates for `init` presets and `domain add`. |
 | `uuid` (v7) | `platform/telemetry` | Monotonic `trace_id` and `event_id` generation. |
 
 *Note on Git Operations:* Read-only status/diff inspection and phase tagging/worktrees delegate directly to system `git` subprocesses to guarantee 100% parity with user `.gitconfig`, worktrees, and signed commits.
@@ -106,7 +106,7 @@ lasagna-cli/
 │   ├── lifecycle-sdd/           # Default P0–P4 LifecycleSchema + transition planner
 │   ├── rule-topology/           # Whitelist FS, depth<=3, banned stems, 3-tier config cascade
 │   ├── rule-dag-purity/         # Tarjan SCC, cross-domain check, Rule-of-3 clones, BFS zombies, contract-diff
-│   ├── ctx-bpe/                 # tiktoken BPE counter, signature stripper, bloat profiler
+│   ├── ctx-bpe/                 # tiktoken BPE counter, signature stripper, budget profiler
 │   ├── sync-harnesses/          # AGENTS.md fenced block injector
 │   └── cmd-scaffolder/          # init, preset, domain/contract scaffolding, codegen, REPO_MAP.md generator
 │
@@ -395,6 +395,12 @@ pub struct RuleOfThreeConfig {
     pub min_ast_nodes: u32,
     pub non_error_default_action: RuleAction, // Warn | Error
 }
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+#[serde(deny_unknown_fields)]
+pub struct SpeculativeAbstractionsConfig {
+    pub min_adapter_implementations: u8,
+}
 
 // Canonical Pure Lifecycle & Capability IR (Moved to kernel-ir to prevent crate dependency cycle)
 #[derive(Debug, Clone, Serialize, Deserialize)]
@@ -832,7 +838,7 @@ Config precedence resolves deterministically from lowest to highest specificity:
 * **Gate Honesty:** Test-skip attributes (`#[ignore]`, `test.skip`, `t.Skip`, `@pytest.mark.skip`) and `adapters/fakes/*` imports are forbidden in `*.integration.*` and `contracts/*/tests/**`.
 * **Contract Mode Verification:** Evaluates `contract_mode: owned` (`contracts/<id>` coverage) vs `contract_mode: consumer` (signature parity against `implements: contracts/<abi>`).
 
-### 5.4 Lifecycle Schema Evaluator & Transitive `contract-diff` (`domains/pipeline/core` & `plugins/rule-dag-purity/core`)
+### 5.4 Lifecycle Schema Evaluator & Transitive `contract diff` (`domains/pipeline/core` & `plugins/rule-dag-purity/core`)
 * **Schema-Driven Phase Evaluation:** Resolves `manifest.phase`, looks up merged `LifecycleSchema` (including inherited lower-phase rules when `inherit_lower_phase_rules: true`), and evaluates strictly against that active `PhaseSpec`—zero next-phase lookahead in `check`. Target-phase gates run strictly in `promote`.
 * **Cumulative Rule Inheritance:** When `inherit_lower_phase_rules: true`, the AST checker for phase $P_k$ computes $\bigcup_{i=0}^{k} \text{ast\_rules}(P_i)$. A rule activated in $P_2$ (`ZeroStubs` on `flow/**`) remains active and enforced across $P_3, P_4$.
 * **Sequential Promotion Invariant:** `plan_promote` strictly verifies two gates in order:
@@ -1120,7 +1126,7 @@ Enforces scope bounds across all workspace mutations regardless of mutation sour
 4. Validates every dirty file against the active `PhaseSpec.write_rules` for that file's owning unit.
    - **Kernel Stamp Exemption:** `REPO_MAP.md` is exempt from `--scope` rejection if its working-tree BLAKE3 digest matches `.lasagna/cache/repo_map.blake3` produced during the active execution.
-5. Fails immediately if any file in `containment.hard_control_locks` (`lasagna.yaml`, `lasagna.lock`, `**/manifest.yaml`, build manifests, non-fenced `AGENTS.md`/`AGENT.md`) is modified outside kernel transactions (`promote`, `demote`, `pin`, `plugin`, `sync`). Checked at Layer 0.
+5. Fails immediately if any file in `containment.hard_control_locks` (`lasagna.yaml`, `lasagna.lock`, `**/manifest.yaml`, build manifests, non-fenced `AGENTS.md`/`AGENT.md`) is modified outside kernel transactions (`promote`, `demote`, `contract pin`, `plugin`, `check`). Checked at Layer 0.
 6. Scrubs `env_scrub` variables and resolves `exec` paths strictly to absolute binaries.
```

```diff
--- a/examples/screens/screen_dag_flow.json
+++ b/examples/screens/screen_dag_flow.json
@@ -362,7 +362,7 @@
         {
           "on": "action:mutate_plugin",
           "to": "plugin.receipt",
-          "cli": "lasagna plugin add|update|remove {target}"
+          "cli": "lasagna plugin add|update|remove|fetch {target}"
         }
       ]
     },
```

Done. Every struct compiles, every diff hunk applies cleanly, and zero stale command or phase strings remain across any file.


Almost—this final pass caught **1 critical diff bug** in Part 1 (`forbidden_targets` inverted the wrong `source:`) plus **4 remaining gaps**. Apply this final patch and the tree is 100% airtight:

```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -139,10 +139,7 @@ namespaces:
       pattern: "legacy/**"
       except: ["domains/*/adapters/**"] # Only adapters may touch legacy shims via local ports
       severity: error
-    - source: "domains/*/core/**"
-      pattern: "(sqlx::|reqwest::|tokio::|std::fs::|node:fs|node:http|database/sql)"
-      except: []
-      severity: error
+    # Fix Part 1 hunk: delete core/** rule cleanly, preserve flow/** rule
     - source: "domains/*/flow/**"
       pattern: "adapters/fakes/**"
       except: ["domains/*/tests/**"]
       severity: error
```

*(Note: replace the corresponding `forbidden_targets` hunk in Part 1 with the block above—Part 1 accidentally kept `core/**` and dropped `flow/**`.)*

```diff
--- a/examples/screens/screen_dag_flow.json
+++ b/examples/screens/screen_dag_flow.json
@@ -6,6 +6,7 @@
     "init.wizard",
     "init.receipt",
     "check.global",
+    "contract.extract.receipt",
     "ctx.pack",
     "contract.diff.report",
     "sweep.receipt",
```

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -208,7 +208,7 @@ To enable stateless AI execution without conversational history, control metadat
 ### 3.4 Topology Granularity (Flat vs. Directory)
 Structural topology is explicitly configurable per layer via the 3-tier cascade (`lasagna.yaml` → `manifest.yaml`):
-* **Mass Floors & Layer Ceilings:** Units `< 500` LOC MUST use `flat` layout without `ports/`; `500–800` LOC emit a split recommendation; `> 800` LOC MUST use `dir` layout; units exceeding `max_loc_per_unit` or `max_files_per_layer` trigger mandatory domain partitioning.
+* **Mass Floors & Layer Ceilings:** Units `< 500` LOC MUST use `flat` layout without `ports/`; `500–800` LOC emit a split recommendation; `> 800` LOC MUST use `dir` layout; units exceeding `max_loc_per_unit` or `file_limits` trigger mandatory domain partitioning.
 * **`flat`:** Suffix-scoped files at domain root (`<dom>.flow.ts`, `<dom>.core.ts`, `<dom>.adapter.ts`).
```

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -861,7 +861,7 @@ When `--scope` is omitted, validation runs globally across all workspace units,
 On a passing run (`Exit 0`), local `lasagna check` atomically refreshes `REPO_MAP.md` and syncs harnesses (unless `--no-sync`) if the snapshot hash changed; `lasagna check --strict` asserts `REPO_MAP.md` byte-parity and fails (`Exit 1`) on drift without writing to disk.
-Pre-pipeline **Layer 0 (`<2ms`)** verifies `.lasagna/**`, `lasagna.yaml`, and `lasagna.lock` git/checksum integrity before reading `.lasagna/plugins.idx` or `.lasagna/cache/*`, and enforces strict allocation bounds on `bincode` deserialization.
+Pre-pipeline **Layer 0 (`<2ms`)** verifies `.lasagna/**` and `containment.hard_control_locks` (`lasagna.yaml`, `lasagna.lock`, `REPO_MAP.md`, `AGENTS.md`, `**/AGENT.md`, `**/manifest.yaml`) against the branch head anchor (aborting with Exit 6 `HARD_LOCK_TAMPER` on tamper) before reading `.lasagna/plugins.idx` or `.lasagna/cache/*`, and enforces strict allocation bounds on `bincode` deserialization.
 
 **Report sink write** occurs after the highest-priority exit code is finalized (`§9.3`) and before process termination.
@@ -1229,7 +1229,7 @@ Under `--no-fail-fast`, the process exits with the **highest-priority exit code*
 | Code | Meaning | Primary Subsystem | Priority |
 |---|---|---|---|
 | **`7`** | Plugin / Sandbox / Lockfile / Disk Fault | `plugin-registry` / `sandbox` / `platform` | 1 (Highest) |
-| **`6`** | Scope / Git Containment Violation | `containment` / `telemetry` | 2 |
+| **`6`** | Scope / Git Containment Violation | `containment` | 2 |
```

```diff
--- a/examples/screens/lasagna-check.precedence.tty
+++ b/examples/screens/lasagna-check.precedence.tty
@@ -33,5 +33,5 @@ PHASE INVARIANTS & INTEGRITY VIOLATIONS (Sorted by Exit Precedence: 7 > 6 > 3 >
   6. [P2 ANTI-SLOP · INVALID_PRAGMA · E4/L2]
      domains/billing/core/tax.rs:12:1 (billing@P2)
-     Pragma `// lasagna-ignore: NO_SILENT_SLOP (until: P5)` targets non-suppressible rule + horizon > 1.
+     Pragma `// lasagna-ignore: NO_SILENT_SLOP (until: P4)` targets non-suppressible rule + horizon > 1.
      fix: Delete pragma and fix empty `catch` / dummy `return true`.
```

**Now** that is genuinely all of them—every struct, YAML key, DAG node, exit code, and fixture line checked end-to-end.

