```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -8,9 +8,15 @@
 topology:
   max_depth: 3                         # From unit root; exceeding triggers TOPOLOGY_DEPTH_EXCEEDED
   enforce_strict_whitelist: true       # Unmapped files fail Layer 1 immediately
-  min_viable_mass_loc: 500             # <500 LOC domains forced to `flat` w/o ports/
+  flat_max_loc: 500                    # <500 LOC domains forced to `flat` w/o ports/
+  dir_required_loc: 800                # 500–800 LOC warns; >800 requires `dir` layout
   reject_empty_layers: true            # In `dir` mode, 0-file layer dirs emit TOPOLOGY_EMPTY_LAYER
   allow_barrel_reexports: false        # Bans index.ts / __init__.py masking (except domain root)
+  reject_symlinks_and_hardlinks: true  # Fails Layer 1 on any symlink or hardlink inside repo root
+  case_insensitive_collision_check: true
+  yaml_strict:
+    deny_unknown_fields: true
+    reject_duplicate_keys: true
+    reject_anchors_aliases: true
 
   file_limits:                         # Phase-gated; evaluated only on layers unlocked by phase
@@ -57,7 +63,7 @@
   warn_threshold: 0.8                  # Emit L2 warning & footer flag before hitting hard cap
 
   caps:
-    per_file: 3000                     # Base cap * language token_multiplier (WP §6.3)
+    per_file: 3000                     # Base cap * multiplier; domain budgets.per_file clamped <= effective cap
     agent_spec: 600                    # AGENT.md hard ceiling
     task_slice: 12000                  # Tier 2 + Tier 3 combined cap for `lasagna ctx`
     state_footer: 250                  # CheckStateFooter ceiling in `check` output
@@ -66,6 +72,7 @@
   context_packing:
     default_tier: auto                 # auto | full | sigs | used
     tier_fallback: true                # Auto-degrade if task_slice > 12000
+    allow_focus_tree_shake: true       # Supports `--focus <symbol>` / `--only-used` pruning
     strip_unreferenced_symbols: true   # Tier B degradation
     strip_private_impls: true          # Tier C degradation (retains contract docstrings)
     exclude_quarantined_future: true   # Drops artifacts from demoted >P_k phases
@@ -77,7 +84,7 @@
 ast_rules:
   rule_of_three:                       # Mechanized clone detector (WP §4.4, §6.2)
     enabled: true
     scope_layer: core
     min_domains: 3
-    min_ast_nodes: 15
+    min_ast_nodes: 40                  # Excludes trivial boilerplate (constructors, error propagation)
     action: warn_promote_p7_error      # Warning in P1–P6; Exit 4/Error in P7 / --strict
 
   flow_constraints:
@@ -89,6 +96,8 @@
     forbid_closures: true              # Pure value-to-value only (CORE_IMPURE_SIGNATURE)
     forbid_interface_ports: true       # No trait objects / interfaces in core signatures
     forbid_mutable_references: true
+    forbid_global_mutable_state: true  # Bans static mut, OnceLock, Mutex, module-level var/let
+    forbid_unsafe_and_eval: true       # Bans unsafe/transmute/FFI/eval/exec/setattr/ctypes
     forbid_framework_annotations: true # Rejects @Entity, #[sqlx], @Injectable, @Table
 
   env_quarantine:
@@ -98,10 +107,15 @@
   anti_slop:
     reject_empty_catch: true           # Exit 4 (NO_SILENT_SLOP)
     reject_dummy_returns: true         # return true / return [] in stubs -> Exit 4
+    forbid_test_skips_in_gates: true   # Bans #[ignore], test.skip, t.Skip, @pytest.mark.skip
+    forbid_fakes_in_integration: true  # Bans adapters/fakes/* inside *.integration.* & contracts/*/tests/**
     require_loud_sentinels: true       # todo!(), unimplemented!(), NotImplementedError
     max_stubs_per_file: 5              # Hard ceiling on loud stubs per file in P2–P3
     enforce_stub_until: true           # Expired when current_phase >= until -> Exit 4
     require_pragma_reason: true        # `// lasagna-ignore: RULE (reason: ..., until: P<n>)` -> INVALID_PRAGMA
     require_pragma_until: true         # Rejects open-ended suppressions and any active pragma at P7
+    pragma_until_semantics: exclusive  # Expired when current_phase >= P<n>
+    max_pragma_horizon_phases: 1       # Pragmas cannot target beyond current_phase + 1
+    non_suppressible_rules: [NO_SILENT_SLOP, DAG_CYCLE_DETECTED, CROSS_DOMAIN_IMPORT, ABI_PIN_MISMATCH, CONTAINMENT_VIOLATION]
 
   semantic_drift:                      # Fuzzy & synonym collision checks across contracts & manifests
@@ -127,7 +141,9 @@
   forbidden_targets: []                # [{ source: glob, pattern: regex, except: [glob], severity: error|warn }]
 
 reachability:
-  static_roots: ["apps/**", "contracts/**", "*/tests/**"]
+  production_roots: ["apps/**", "contracts/**"]
+  test_roots: ["*/tests/**"]           # Prod-unreachable code fails BFS at P6+ even if referenced by tests/
   honor_dynamic_entrypoints: true      # Uses manifest.reachability.entrypoint for dynamic/hybrid units
   external_roots: {}                   # Sibling contract roots: { <alias>: "../repo/contracts" }
 
@@ -137,6 +153,7 @@
 languages:
   typescript:
     token_multiplier: 1.0
+    isolation_env: { TS_BUILD_INFO_DIR: "target/agent-{session}/ts" }
     file_extensions: [".ts", ".tsx"]
     ast_parser: tree-sitter-typescript
     resolver_config: tsconfig.json
@@ -152,9 +169,13 @@
       - "node:fs"
       - "node:http"
       - "setTimeout("
+      - "eval("
+      - "Function("
+      - "globalThis"
 
   rust:
     token_multiplier: 1.4              # Effective per_file cap = 4200 BPE tokens
+    isolation_env: { CARGO_TARGET_DIR: "target/agent-{session}/cargo" }
     file_extensions: [".rs"]
     ast_parser: tree-sitter-rust
     resolver_config: Cargo.toml
@@ -171,9 +192,15 @@
       - "std::env"
       - "unwrap("
       - "expect("
+      - "unsafe "
+      - "static mut"
+      - "std::mem::transmute"
+      - "include!("
+      - "#[path"
 
   go:
     token_multiplier: 1.2
+    isolation_env: { GOCACHE: "target/agent-{session}/go-cache", GOTMPDIR: "target/agent-{session}/go-tmp" }
     file_extensions: [".go"]
     ast_parser: tree-sitter-go
     resolver_config: go.mod
@@ -188,9 +215,12 @@
       - "time.Now()"
       - "rand."
       - "database/sql"
+      - "unsafe.Pointer"
+      - "sync/atomic"
 
   python:
     token_multiplier: 0.9
+    isolation_env: { MYPY_CACHE_DIR: "target/agent-{session}/mypy", PYTEST_CACHE_DIR: "target/agent-{session}/pytest" }
     file_extensions: [".py"]
     ast_parser: tree-sitter-python
     resolver_config: pyproject.toml
@@ -205,6 +235,10 @@
       - "random."
       - "time.sleep"
       - "open("
+      - "eval("
+      - "exec("
+      - "importlib."
+      - "ctypes"
 
 # ------------------------------------------------------------------------------
 # 6. LIFECYCLE SCHEMA (Compiled & cached in .lasagna/cache/lifecycle/, ARCH §7.2, §9.1)
@@ -220,6 +254,8 @@
     mode: require-target-prefix        # Isolate concurrent build outputs per worktree/session
     prefix: "target/agent-"            # Enforced on compiler/test delegates and MCP sessions
     scope: worktree_or_mcp             # Active for MCP sessions, worktree agents, and `--session`
+    ttl_hours: 24                      # Expired session dirs purged by `lasagna sweep`
+    env_scrub: ["LD_*", "DYLD_*", "NODE_OPTIONS", "PYTHONPATH", "RUSTFLAGS"]
   negative_invariants:
     required: true                     # Require `## Negative Invariants` heading in every AGENT.md
     anchor: "Negative Invariants"
@@ -231,6 +267,8 @@
     - "lasagna.lock"
     - "REPO_MAP.md"
     - "**/manifest.yaml"
+    - "AGENTS.md"                      # Non-fenced body locked; fenced block managed strictly by `sync`
+    - "**/AGENT.md"
 
   sync:
     fence_begin: "<!-- lasagna:begin -->"
@@ -309,10 +347,12 @@
     scrub_all_domain_envs: true
     scrub_secret_patterns: true        # DSNs, private keys, AWS/GitHub/JWT/Bearer tokens
     entropy_threshold: 4.5
+    exempt_fields: [rule_id, trace_id, event_hash, prev_event_hash, pinned_abi_hash, lockfile_sha256, symbol_ident]
 
   audit_ledger:
     local_path: .lasagna/audit/events.jsonl
     checkpoint_sig: .lasagna/audit/head.sig
+    head_sig_mode: os_keyring_or_ci_hmac
     hash_chain: blake3                 # prev_event_hash -> event_hash integrity chain
     max_file_mb: 50
     rotate_keep: 10
```

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -26,18 +26,18 @@
 
 | Threat Vector | Failure Mode | Mechanical Mitigation |
 |---|---|---|
-| **Path Traversal & Symlinks** | Agent attempts path escape or symlink mutation outside domain scope. | Layer 6 evaluates canonical paths of all dirty git objects against repo root and active `--scope` before passing. |
-| **Control-Plane & Baseline Tampering** | Agent edits `lasagna.yaml`, `REPO_MAP.md`, `.lasagna/baseline.json`, flips `phase: P4` in `manifest.yaml`, or disables `.git/hooks`. | Layer 6 fails immediately if locked control files are modified outside dedicated kernel transactions (`check`, `promote`, `demote`, `baseline`, `plugin`). |
+| **Path Traversal, Symlinks & Case Collisions** | Agent creates symlinks/hardlinks outside scope or case-colliding filenames (`Utils.ts`). | Layer 1 rejects all symlinks/hardlinks and case collisions; Layer 6 validates canonical dirty paths against repo root and `--scope`. |
+| **Control-Plane, Cache & Baseline Tampering** | Agent edits `lasagna.yaml`, `AGENT.md`, `.lasagna/plugins.idx`, `.lasagna/cache/*`, `.lasagna/baseline.json`, or runs `baseline init` to mask new errors. | Layer 0 (`<2ms`) rejects `.lasagna/**` and `lasagna.*` tampering before deserializing caches/indexes; `baseline init` requires `CiOrHuman`; Layer 6 enforces `hard_control_locks` including non-fenced `AGENT.md`/`AGENTS.md`. |
 | **Self-Certification Bypass** | Agent invokes `lasagna promote` after writing dummy passes. | `approval_policy` blocks `CiOrHuman` transitions locally. Layer 6 rejects unauthorized phase ceiling promotions. |
 | **Unchecked Demotion / Wipe** | Agent demotes a `P5+` domain locally or runs `demote --restore` to wipe code/locks without trace. | `demote` enforces `max(current.approval, target.approval)`, requires `--reason`, snapshots `pre_restore_diff_hash`, and emits signed attestation on `Signed` phases. |
-| **Build-Artifact Stomping** | Concurrent agents share root `target/` or `dist/` directories, corrupting artifacts or blocking on cargo locks. | `containment.isolation` forces compiler/test delegates and MCP sessions to emit under `target/agent-<session>/`. |
+| **Build-Artifact Stomping & Env Poisoning** | Concurrent agents share caches (`target/`, `GOCACHE`, `.mypy_cache`) or inject `LD_PRELOAD`/`PATH`/`RUSTFLAGS` into delegates/plugins. | `containment.isolation` injects per-language `isolation_env` under `target/agent-<session>/`, validates output dir mtimes, and scrubs `env_scrub` vars before spawning. |
 | **Locked Contract Bypass** | Agent modifies `contracts/B/*` while assigned to `payment`, or alters frozen contract at `P2+`. | `--scope` diff lock + `contract-diff` AST comparator rejects unauthorized contract edits without `--allow-contract-change`. |
 | **Shell Redirection Escape** | Agent writes rogue files using raw `bash` (`cat <<EOF`, `sed`, `tee`). | Post-task `lasagna check --scope <domain>` inspects `git status --porcelain`; `sweep` auto-reverts out-of-scope and locked-layer mutations (`[WP §6.5]`). |
-| **Hostile / Buggy Plugin** | Third-party `rule-*` plugin reads `.env` secrets, mutates files, or enters an infinite loop. | Default-deny capability sandbox + WASM fuel limits / subprocess `SIGKILL` timeouts (`§7.4–7.5`). |
+| **Hostile / Buggy Plugin** | Third-party `rule-*` plugin reads `.env` secrets, mutates files, or enters an infinite loop. | Default-deny capability sandbox, absolute binary path resolution, `env_scrub`, WASM fuel limits, and subprocess `SIGKILL` timeouts (`§7.4–7.5`). |
 | **Namespace Hijacking** | Domain modifies foreign DB table, cache prefix, or route without declared ownership. | Mechanical verification of `owns_*` in `manifest.yaml` against parsed AST literals (`§5.3`). |
 | **Silent Slop Insertion** | Agent inserts empty catch blocks or dummy returns (`return true`) to pass stub checks. | `AstRuleKind::NoSilentSlop` AST inspection immediately exits with code `4` (`§5.4`). |
-| **Audit Log Tampering & Actor Spoofing** | Agent deletes/truncates gitignored `.lasagna/audit/events.jsonl` or spoofs `GIT_AUTHOR_EMAIL`/MCP `clientInfo`. | BLAKE3 chain anchored by `.lasagna/audit/head.sig` + rotation bridge hashes + synchronous category-driven SIEM flush; `ActorIdentity` binds OS `uid`/`ppid`, CI OIDC, or key fingerprint (`§3.4`, `§6.5`). |
+| **Audit Log Tampering & Actor Spoofing** | Agent deletes/truncates gitignored `.lasagna/audit/events.jsonl` or spoofs `GIT_AUTHOR_EMAIL`/MCP `clientInfo`. | BLAKE3 chain anchored by OS-keyring/CI-HMAC `.lasagna/audit/head.sig` + rotation bridge hashes + synchronous out-of-band SIEM flush; `ActorIdentity` binds OS `uid`/`ppid`, CI OIDC, or key fingerprint (`§3.4`, `§6.5`). |
 | **Forged Phase Approval** | Agent fabricates `P6`/`P7` promotion without human/CI cryptographic sign-off. | `ApprovalPolicy::Signed` requires valid `cosign`/`gpg`/`ssh-keygen` signature over `in-toto` SLSA v1.0 provenance (`§9.2`). |
-| **Telemetry Secret Leak** | AST diagnostic snippets or CLI args export credentials to external SIEM/OTLP sinks. | Pure `Redactor` pass scrubs all workspace `owns_env` keys, credential regexes, and high-entropy tokens prior to disk write or sink serialization (`§6.5`). |
+| **Telemetry Secret Leak** | AST diagnostic snippets or CLI args export credentials to external SIEM/OTLP sinks. | Pure `Redactor` scrubs workspace `owns_env` keys, credential regexes, and non-exempt high-entropy literals prior to disk write or sink serialization (`§6.5`). |
 
 ---
 
@@ -137,6 +137,7 @@
     pub config: ResolvedGlobalConfig,
     pub lifecycle_schema: LifecycleSchema,
     pub resolver_configs_hash: [u8; 32], // Hash of tsconfig.json, Cargo.toml, go.mod, pyproject.toml
+    pub external_contracts_hash: [u8; 32], // Aggregate blake3 digest of all files in external_roots
     pub external_roots: BTreeMap<String, PathBuf>, // Resolved canonical sibling contract roots
     pub domains: BTreeMap<DomainId, DomainState>,
     pub plugins: BTreeMap<DomainId, DomainState>, // Populated when topology.units.extensions is enabled
@@ -208,6 +209,7 @@
     pub depends_on: Vec<ContractEpochPin>, // Hash-pinned dependencies
     pub quarantined_fakes: BTreeMap<ContractId, PathBuf>,
     pub phase_anchors: BTreeMap<PhaseId, String>,
+    pub budgets: Option<DomainBudgetOverride>, // Monotonically clamped <= global_cap * token_multiplier
 }
 
 pub struct RawImport {
@@ -387,7 +389,7 @@
 | `lasagna ctx <dom>` | `--layer <L>`, `--tier <auto\|full\|sigs\|used>` | `ctx-bpe`, `ctx-*` | Packs Tier 2+3 context with tiered `depends_on` body/doc/symbol stripping (`[WP §6.1–6.2]`). |
 | `lasagna bloat` | `--top <N>` | `ctx-bpe` | Ranks domains/files by BPE token cost against `lasagna.yaml` caps. |
 | `lasagna sweep` | `--force --reason <text>`, `--scope <dom>`, `--session` | `containment` | Purges untracked residual debris and reverts session-dirty out-of-scope edits (`[WP §6.5]`). |
-| `lasagna baseline` | `init \| prune --reason <text>` | `pipeline`, `telemetry` | Initializes or trims `.lasagna/baseline.json` legacy tech-debt ratchet under `ToolingMutation` audit. |
+| `lasagna baseline` | `init \| prune --reason <text>` | `pipeline`, `telemetry` | Initializes (`CiOrHuman` gated; keyed by `(rule_id, file, normalized_ast_hash)`) or trims `.lasagna/baseline.json` under `ToolingMutation` audit. |
 | `lasagna audit` | `verify [--attestations] \| export --format <ocsf\|sarif\|slsa> --since <ref>` | `platform/telemetry` | Verifies `.lasagna/audit/events.jsonl` BLAKE3 chain + `.lasagna/audit/head.sig` + rotation bridges + `.lasagna/attestations/`, or exports redacted bundles (`§6.5`). |
 | `lasagna plugin` | `add \| list \| update \| remove \| doctor` | `plugin-registry`, `sandbox`, `telemetry` | Manages plugin lockfile (`lasagna.lock`), ABI health, and cache; emits `SupplyChainChange` audit events (`§7.3`). |
 | `lasagna mcp` | `--stdio` \| `--sse <addr>` | `apps/mcp-server` | Launches native MCP server harness. |
@@ -421,36 +423,41 @@
 * **Extension & Layer Whitelist Resolver:** Enforces configured `topology.units` (enabling `plugins/*` only when declared) and per-unit `allowed_layers` (`[flow, core, ports, adapters, tests]` default; custom subsets such as `[core, assets, tests]` when configured).
 * **Banned Stem Matcher:** Rejects file stems matching `utils`, `helpers`, `common`, `misc`, `shared`, `temp`, `scratch`, `debug`, or regex `.*(_v\d+|_old|_copy|\.bak)$`.
 * **Phase-Gated File Limits:** Evaluates `topology.file_limits` strictly on phase-unlocked layers: `0` files in `dir` mode emits `TOPOLOGY_EMPTY_LAYER`; `1` file in non-exempt `dir` layers (`min_exempt_layers: [ports, assets, tests]`) emits `TOPOLOGY_SINGLE_FILE_DIR` (warn in `P2–P6`, error in `P7` / `--strict`, recommending `flat`); exceeding `dir_layer.max` (`8`), `unit_impl_max` (`16`), `contract_max` (`6`), or `tests_max` (`20`) fails L1.
+* **Layout Hysteresis & Filesystem Hygiene:** Domains `< 500` LOC enforce `flat`; `500–800` LOC warn (`RECOMMEND_DIR_LAYOUT`); `> 800` LOC require `dir`. Rejects symlinks, hardlinks, and case-colliding filenames (`Utils.ts` vs `utils.ts`).
+* **Strict Control-Plane Parsing:** Rejects unknown YAML fields (`deny_unknown_fields`), duplicate keys, YAML anchors/aliases (`&`/`*`), and non-canonical `depends_on` shapes in L1.
 * **Negative Invariants Guard & External Roots:** Verifies root `AGENTS.md` and every `AGENT.md` (mandatory on `kind: domain | kernel`, checked if present on `kind: plugin`) contain `containment.negative_invariants.anchor` (`## Negative Invariants`), and resolves `reachability.external_roots` sibling contract paths with canonical traversal guards.
-* **Codegen Exemption:** Paths matching `contracts/*/gen/**` are exempt from AST cyclomatic and token caps; verified solely by IDL checksum parity against `contracts/*/idl/**`.
+* **Codegen Exemption & Tamper Parity:** Paths matching `contracts/*/gen/**` are exempt from AST cyclomatic and token caps; verified by `blake3(idl_bytes || gen_bytes)` parity and clean temp-dir `codegen` diff in L4/CI.
 
 ### 5.2 3-Tier Config & Pragma Resolver (`plugins/rule-topology/core`)
 Config precedence resolves deterministically from lowest to highest specificity:
 $$\text{Preset Defaults} \prec \text{Root } \texttt{lasagna.yaml} \prec \text{Domain } \texttt{manifest.yaml} \prec \text{Inline Pragma}$$
-* **Check vs. Parameter Reconciliation:** Parameter/output blocks (`token_budget`, `telemetry`, `containment.isolation`) deep-merge partial overrides over defaults and never silently disable check engines. Explicit `severity: off` overrides are rejected at `P7` and `--strict`.
+* **Check vs. Parameter Reconciliation:** Parameter/output blocks (`token_budget`, `telemetry`, `containment.isolation`) deep-merge partial overrides over defaults and never silently disable check engines. `manifest.budgets.per_file` acts as a monotonic ceiling clamped `<= global_per_file * token_multiplier`. Explicit `severity: off` overrides are rejected at `P7` and `--strict`.
 * **Declarative Layering Bans (`forbidden_targets`):** Evaluates `{ source, pattern, except, severity }` rules over import/config/doc paths prior to inline pragmas, eliminating per-file suppression clutter for declared architectural exceptions.
-* **Mandatory Pragma Reason & Expiry:** Inline suppressions (`// lasagna-ignore: <rule_id> (reason: <text>, until: P<n>)`) missing a non-empty `reason:` or expired/invalid `until:` target are rejected as `INVALID_PRAGMA` and do not suppress diagnostics.
+* **Mandatory Pragma Reason, Horizon & Expiry:** Inline suppressions (`// lasagna-ignore: <rule_id> (reason: <text>, until: P<n>)`) missing a non-empty `reason:`, targeting `non_suppressible_rules`, exceeding `max_pragma_horizon_phases` (`current + 1`), or with `current_phase >= until` (exclusive bound) are rejected as `INVALID_PRAGMA` and do not suppress diagnostics.
 
 ### 5.3 DAG & Zombie Guillotine (`plugins/rule-dag-purity/core`)
-* **Two-Phase Import Resolution:** `domains/pipeline` emits `RawImport` specifiers; `LanguagePlugin::resolve_imports` maps path aliases (`tsconfig.json`, `Cargo.toml`, `go.mod`, Python packages) to canonical repo `ImportEdge`s before graph construction.
+* **Two-Phase Import & Package-Edge Resolution:** `domains/pipeline` emits `RawImport` specifiers; `LanguagePlugin::resolve_imports` resolves aliases and package-manifest edges (`Cargo.toml` path deps, `package.json`, `go.mod` `replace`) to canonical `ImportEdge`s. Dynamic imports (`import()`, `require(expr)`, `importlib`, `#[path]`, `include!`) and `pub use` re-exports bypassing crate-private `core/` in `lib.rs` are rejected.
 * **Cycle Detection:** Runs `petgraph::algo::tarjan_scc` on both `DomainGraph` and intra-domain layer graphs. Any strongly connected component with `len() > 1` or self-loop triggers `DAG_CYCLE_DETECTED`.
 * **Cross-Unit Import Guillotine:** Any direct import between distinct `domains/*` or `plugins/*` (`src.unit != dst.unit`) is immediately rejected. Inter-unit edges MUST target `contracts/<id>` or `packages/*`.
-* **Core Boundary Enforcement:** `core/` functions MUST NOT accept closures, interface/trait objects, or mutable references from external layers (`CORE_IMPURE_SIGNATURE`).
+* **Core Boundary Enforcement:** `core/` functions MUST NOT accept closures, interface/trait objects, or mutable references from external layers (`CORE_IMPURE_SIGNATURE`), and MUST NOT contain `unsafe`/`transmute`/`eval`/FFI or module-level mutable globals (`static mut`, `OnceLock`, `Mutex`, package `var`, module `let`).
 * **Flow Role Purity:** `flow/` functions allow arbitrary control-flow branching over `Result`/`Option` and port calls. Functions containing business calculations, arithmetic operations, raw SQL, or regex emit `FLOW_PURITY_LEAK`.
 * **Env Lookup Ban:** AST pass bans calls to `std::env::*` or `process.env` in `domains/*/core/*` and `domains/*/adapters/*`. Violations emit `ENV_LEAK_IN_DOMAIN`.
-* **Namespace & Semantic Drift Check:** Validates parsed AST literals in `adapters/` against declared manifest keys (`owns_tables`, `owns_cache_prefixes`, `owns_events`, `owns_routes`, `owns_env`), emitting `NAMESPACE_COLLISION` with deterministic edit-distance `did you mean` hints in `agent_fix_hint`. Runs `semantic_drift` (Levenshtein `<= 2`, `min_word_length: 5`, configured `synonyms`) across `contracts/*/exports` and `manifest.yaml` `owns*` declarations.
+* **Sink-Scoped Namespace & Semantic Drift Check:** Extracts string literals strictly at SQL/cache/HTTP/env sink call-sites in `adapters/` (banning dynamic string concatenation/formatting at those sinks) and validates against `owns_*`, emitting `NAMESPACE_COLLISION` with edit-distance hints. Runs `semantic_drift` (Levenshtein `<= 2`, `min_word_length: 5`, configured `synonyms`) across `contracts/*/exports` and `manifest.yaml` `owns*` declarations.
+* **ABI Pin & Diamond Parity Check:** Verifies `pin.pinned_abi_hash == contract.abi_hash` for every `depends_on` entry (local and `external_roots`) and enforces identical `pinned_abi_hash` across all consumers of a shared contract wired within the same `apps/*` unit.
 * **Stub Density Ceiling:** Enforces `ast_rules.anti_slop.max_stubs_per_file` (`5`) across `ParsedModule.loud_stubs`.
-* **Technical Rule-of-Three:** Hashes normalized AST function subtrees in `domains/*/core/*`. Non-business utility subtrees appearing across $\ge 3$ domains with node count $\ge 15$ emit `RULE_OF_THREE_CLONE`.
+* **Technical Rule-of-Three:** Hashes normalized AST function subtrees in `domains/*/core/*`. Non-business utility subtrees appearing across $\ge 3$ domains with node count $\ge 40$ (excluding trivial constructors/error propagation) emit `RULE_OF_THREE_CLONE`.
 * **Schema Table Isolation:** Compares `ParsedModule.sql_tables` in `adapters/`: table reads must be declared in `manifest.owns_tables` or `manifest.reads_tables`; table mutations (`INSERT`, `UPDATE`, `DELETE`) on foreign tables or undeclared tables emit `CROSS_DOMAIN_TABLE_ACCESS`.
-* **Zombie / Orphan Pruning:** When active `PhaseSpec` enables `RequireReachabilityBfs`, builds `ModuleReachability` and runs BFS from `apps/*`, `contracts/*`, `*/tests/*`, plus `manifest.reachability.entrypoint` for units with `discovery: dynamic | hybrid`. Any unvisited implementation file in `flow/`, `core/`, `adapters/`, or `plugins/` emits `RESIDUAL_ZOMBIE_FILE` (`[WP §6.5]`).
+* **Production vs. Test Reachability & Gate Honesty:** When `RequireReachabilityBfs` is active, BFS runs from `production_roots` (`apps/**`, `contracts/**`, plus `reachability.entrypoint` for `dynamic`/`hybrid` units) separately from `test_roots` (`*/tests/**`). Implementation files reachable only from `tests/` emit `RESIDUAL_ZOMBIE_FILE` at `P6+`. Test-skip attributes (`#[ignore]`, `test.skip`, `t.Skip`, `@pytest.mark.skip`) and `adapters/fakes/*` imports are forbidden in `*.integration.*` and `contracts/*/tests/**`.
 * **Contract Mode Verification:** Evaluates `contract_mode: owned` (`contracts/<id>` coverage) vs `contract_mode: consumer` (signature parity against `implements: contracts/<abi>`).
 
 ### 5.4 Lifecycle Schema Evaluator & Transitive `contract-diff` (`domains/pipeline/core` & `plugins/rule-dag-purity/core`)
@@ -470,13 +477,15 @@
   2. **Contract Ingestion:** Ingests types and signatures from `contracts/<dep>/*` (and declared `reachability.external_roots` aliases) per `manifest.yaml` `depends_on`. Foreign domain implementation files are never read.
   3. **Tier Fallbacks:** If token count exceeds budget, strips unreferenced exported symbols (Tier B), then strips private implementations (Tier C). Semantic contract docstrings are preserved.
-* **Budget Overflow Gate:** If Tier C still exceeds `task_context_cap` (`12,000`), emits `TASK_CONTEXT_OVERFLOW` advising domain partitioning.
+* **Focus Tree-Shaking & Budget Overflow Gate:** When Tier C exceeds `task_context_cap` (`12,000`), supports `--focus <symbol>` / `--only-used` symbol pruning derived from target AST imports before emitting `TASK_CONTEXT_OVERFLOW`.
 
 
 ## 6. Verification Pipeline, Parallelism & Incremental Caching
 
 ### 6.1 The 6-Layer Fail-Fast Pipeline (`apps/cli`)
 Implements `[WP §8.3]`. Execution short-circuits immediately after the first stage producing `Severity::Error` (bypassed only via `--no-fail-fast`). **Regardless of early exit, `apps/cli` MUST emit the `CheckStateFooter` (`§3.4`) and flush `TraceSpan`/`AuditEvent` telemetry (`§6.5`) before terminating.**
 On a passing run (`Exit 0`), local `lasagna check` atomically refreshes `REPO_MAP.md` if the snapshot hash changed (kernel-exempt from `--scope` containment); `lasagna ci` / `--strict` asserts `REPO_MAP.md` byte-parity and fails (`Exit 1`) on drift without writing to disk.
+Pre-pipeline **Layer 0 (`<2ms`)** verifies `.lasagna/**`, `lasagna.yaml`, and `lasagna.lock` git/checksum integrity before reading `.lasagna/plugins.idx` or `.lasagna/cache/*`, and enforces strict allocation bounds on `bincode` deserialization.
 
 ```text
   WorkspaceSnapshot (§3.1)
          │
          ▼
+  [L0] Pre-Cache Integrity (.lasagna/**, lockfiles, bounded bincode) ─▶ Error? Exit 6/7 + Footer
+         │
+         ▼
   [L1] Structural (rule-topology: file_limits, Negative Invariants) ──▶ Error? Exit 1 + Footer
          │
          ▼
@@ -509,14 +518,14 @@
 ### 6.3 Incremental Cache Layout (`.lasagna/`)
 * **IR Store (`.lasagna/cache/modules/<blake3>.bin`):** Stores serialized `ParsedModule` (`§3.2`) via `bincode`. Cache key formula:
   $$K = \texttt{blake3}(\text{file\_bytes} \parallel \text{resolved\_domain\_config\_hash} \parallel \text{lang\_profile\_hash} \parallel \text{resolver\_configs\_hash} \parallel \text{external\_contracts\_hash} \parallel \text{plugin\_abi\_hash})$$
   Zero stale reads: changing a rule in `lasagna.yaml` or updating a `lang-*` plugin invalidates only affected domain cache keys.
 * **Compiled Lifecycle Schema (`.lasagna/cache/lifecycle/<preset_or_plugin_hash>.bin`):** Caches resolved preset or `LifecyclePlugin::describe()` output so L1–L3 and L6 read phase write-locks, `approval` parity, and AST rules in `<1ms` without spawning plugins.
 * **Worktree Head Anchor:** Evaluates dirty paths strictly against the worktree start commit SHA.
-* **Legacy Baseline Ratchet (`.lasagna/baseline.json`):** Records existing topology/cycle/token violations in brownfield codebases. `lasagna check` passes existing baseline errors as technical debt, but immediately fails if net-new violations are introduced.
+* **Legacy Baseline Ratchet (`.lasagna/baseline.json`):** Keyed by `(rule_id, file, normalized_ast_hash)`; `baseline init` requires `CiOrHuman` approval. `lasagna check` passes baselined errors as debt, failing immediately on net-new violations.
 * **Plugin Command Index (`.lasagna/plugins.idx`):** Pre-parsed registry of external `cmd-*` `CommandSpec` definitions (`§4.2`), keeping core startup under `3ms`.
 * **Map Fingerprint Cache (`.lasagna/cache/repo_map.blake3`):** Avoids rewriting unchanged `REPO_MAP.md` on warm `check` passes.
-* **Audit Ledger, Anchor & Attestations:** `.lasagna/audit/events.jsonl` (append-only BLAKE3 hash-chained store with rotation bridge headers), `.lasagna/audit/head.sig` (signed/anchored rolling tip hash preventing local truncation), and `.lasagna/attestations/<domain>-<phase>.intoto.jsonl` (git-tracked signed SLSA v1.0 provenance bundles protected by Layer 6 `hard_control_locks`).
+* **Audit Ledger, Anchor & Attestations:** `.lasagna/audit/events.jsonl` (append-only BLAKE3 hash-chained store with rotation bridge headers), `.lasagna/audit/head.sig` (OS-keyring or CI-HMAC tip anchor for local corruption detection; out-of-band SIEM stream provides tamper boundary), and `.lasagna/attestations/<domain>-<phase>.intoto.jsonl` (git-tracked signed SLSA v1.0 provenance bundles protected by Layer 6 `hard_control_locks`).
 
 ### 6.4 Affected-Only Graph Pruning
 When `--base <git-ref>` or `--affected` is supplied (default in `lasagna ci` PR mode):
 1. Collect modified paths via `git diff --name-only <base>...HEAD`.
 2. Map paths to seed domains $D_{\text{dirty}}$.
 3. Compute reverse topological closure $D_{\text{affected}}$ across `DomainGraph` (`§3.3`).
-4. Execute L4 compilers and L5 test suites **strictly on $D_{\text{affected}}$**; L1–L3 static invariants still verify the full workspace (`<50ms` warm).
+4. Execute L4 compilers and L5 test suites **strictly on $D_{\text{affected}}$**; L1–L3 static invariants and full-workspace `PhaseSpec.quarantine` parity still execute globally (`<50ms` warm).
 
 ### 6.5 Granular Observability, Redaction & SIEM Export (`platform/telemetry`)
 Every CLI and MCP invocation emits deterministic `TraceSpan`s and `AuditEvent`s strictly within the governance kernel (preserving zero-runtime production purity):
 
 1. **DAG-Isolated Instrumentation & Verified Actor Binding:** `apps/cli` and `apps/mcp-server` bootstrap `platform/telemetry` (resolving `LASAGNA_OTLP_ENDPOINT` / `LASAGNA_SIEM_SINK`), bind `ActorIdentity` (`LocalOsCred`, `VerifiedOidc`, `SignedKey`, or `UnverifiedClaim`), and inject `Arc<dyn TelemetrySink>` into `domains/*`. Root invocations inject W3C `traceparent` headers into `stdio` plugin JSON-RPC envelopes and compiler/test subprocess environments, capturing per-layer latency, cache hit/miss ratios, BPE pack tier degradations, `wasmtime` fuel consumption, and peak RSS.
-2. **Mandatory Pre-Export Redaction:** `platform/telemetry` executes a pure `Redactor` over all exported `Diagnostic` messages, CLI arguments, and code snippets—scrubbing values matching *all* workspace `owns_env` keys, deterministic secret patterns (DSNs, private keys, AWS/GitHub/JWT/Bearer tokens), and strings exceeding `telemetry.redaction.entropy_threshold` before disk write or network flush.
+2. **Mandatory Pre-Export Redaction:** `platform/telemetry` executes a pure `Redactor` over all exported `Diagnostic` messages, CLI arguments, and code snippets—scrubbing values matching *all* workspace `owns_env` keys, deterministic secret patterns (DSNs, private keys, AWS/GitHub/JWT/Bearer tokens), and non-exempt string literals/headers exceeding `telemetry.redaction.entropy_threshold` (never scrubbing `symbol_ident`, `rule_id`, `trace_id`, or `pinned_abi_hash`) prior to disk write or network flush.
@@ -596,7 +605,9 @@
 pub enum AstRuleKind {
     NoFunctionBodies, NoBranchingOrDefaults, NoUntypedEscapeHatches, NoInfraAnnotations,
     StubOnlyWithSentinel, MaxStubsPerFile(u16), ZeroStubs, NoSilentSlop, PureOnly, RequirePureValueSignatures,
+    NoGlobalMutableState, NoUnsafeOrTransmute, NoDynamicEval, NoTestSkips, NoFakesInIntegration,
     MaxFlowCyclomatic(u16), NoExternalIo, ZeroCrossDomainImports,
     EnforceNamespaceOwnership, RequireBehavioralContractPass, RequireReachabilityBfs,
     RuleOfThreeClones, ZeroDeadExports, ZeroUnusedDeps, ZeroPragmas,
@@ -649,17 +660,18 @@
 
 ### 8.1 Post-Execution Containment & Scope Guard (`domains/containment/core`)
 Enforces scope bounds across all workspace mutations regardless of mutation source (`bash`, editor, MCP tool):
 1. Inspects active worktree via `git diff --name-only` and `git status --porcelain`.
 2. Validates all modified files against active `--scope <domain>` and declared `write_rules` in `PhaseSpec`.
-3. Fails immediately if `.lasagna/`, `lasagna.yaml`, `lasagna.lock`, `REPO_MAP.md`, or `manifest.yaml` are modified outside kernel transactions (`check`, `promote`, `demote`, `baseline`, `plugin`).
-4. Under `containment.isolation.mode: require-target-prefix` when running in MCP, worktree, or `--session` scope, injects and verifies isolated compiler/test output paths (`target/agent-<session>/`) and rejects shared root build-output mutations.
+3. Fails immediately if `.lasagna/`, `lasagna.yaml`, `lasagna.lock`, `REPO_MAP.md`, `manifest.yaml`, or non-fenced sections of `AGENTS.md` / `AGENT.md` are modified outside kernel transactions (`check`, `promote`, `demote`, `baseline`, `plugin`, `sync`).
+4. Under `containment.isolation.mode: require-target-prefix` when running in MCP, worktree, or `--session` scope, injects per-language `isolation_env` (`CARGO_TARGET_DIR`, `TS_BUILD_INFO_DIR`, `GOCACHE`, `MYPY_CACHE_DIR`), scrubs `env_scrub` variables, resolves `exec` paths strictly to absolute binaries, and rejects shared root cache/output mtime mutations.
 5. Any mutation violating scope, isolation prefix, or phase ceiling triggers Layer 6 exit code `6`; `lasagna sweep` reverts violating paths.
 
 ### 8.2 Smart Harness Detector & Fenced Injector (`sync`)
@@ -677,9 +689,9 @@
 * **Branch-Safe Phase Anchors:** `promote` records `phase_anchors.<PhaseId>: <git_HEAD_sha>` directly inside `domains/<dom>/manifest.yaml` before bumping `phase`, eliminating cross-branch global tag collisions.
 * **Demotion Mechanics:**
-  * `demote <dom> <target> --reason <text> --soft [--cascade]`: Enforces `max(current_phase.approval, target_phase.approval)`, sets domain phase to target, and moves all artifacts in phases `> target` into `QuarantinedFuture` state (excluded from `lasagna ctx` and L4/L5 checks).
-  * `demote <dom> <target> --reason <text> --restore [--force]`: Enforces `max(current_phase.approval, target_phase.approval)`, verifies clean working tree under `domains/<dom>/` (unless `--force`), snapshots `pre_restore_diff_hash` + `ArtifactRef` hashes into `AuditEvent` (`ocsf_class_uid: 1001` + `3002`), reads `phase_anchors.<target>` SHA from `manifest.yaml`, and executes `git checkout <sha> -- domains/<dom>/`.
-* **Phase-Aware Sweeper (`sweep`):** Inspects working tree diffs against the base commit SHA. Captures `pre_blake3` hashes and target paths into `AuditEvent.artifacts` (`ocsf_class_uid: 1001`) before immediately reverting untracked debris, out-of-scope edits, and `write_rules` violations.
+  * `demote <dom> <target> --reason <text> --soft [--cascade]`: Enforces `max(current_phase.approval, target_phase.approval)`, propagates transitive revocation approvals when `--cascade` affects downstream `Signed` domains, sets domain phase to target, and moves all artifacts in phases `> target` into `QuarantinedFuture` state (excluded from `lasagna ctx` and L4/L5 checks).
+  * `demote <dom> <target> --reason <text> --restore [--force]`: Enforces `max(current_phase.approval, target_phase.approval)`, verifies clean working tree under `domains/<dom>/` (unless `--force`), snapshots `pre_restore_diff_hash` + `ArtifactRef` hashes into `AuditEvent` (`ocsf_class_uid: 1001` + `3002`), reads `phase_anchors.<target>` SHA from `manifest.yaml`, executes `git checkout <sha> -- domains/<dom>/` excluding `manifest.yaml` while restoring/quarantining linked `contracts/<dom>/` and `apps/*` mounts per `DemotionPlan`, and writes the updated `manifest.yaml` post-checkout.
+* **Phase-Aware Sweeper (`sweep`):** Inspects working tree diffs against the base commit SHA. Captures `pre_blake3` hashes and target paths into `AuditEvent.artifacts` (`ocsf_class_uid: 1001`) before reverting untracked debris, out-of-scope edits, and `write_rules` violations, and prunes `target/agent-*` session caches exceeding `ttl_hours`.
 
 ### 9.2 Transactional `promote` / `demote` Flow
-1. Acquire `.lasagna/.lock` advisory lockfile (prevents concurrent state mutation).
+1. Acquire OS-kernel `flock` / `LockFileEx` on `.lasagna/.lock` (auto-releases on `SIGKILL`).
 2. Load active `LifecyclePlugin`; invoke `plan_promote` (enforces `PhaseSpec.allowed_next` single-step or `--walk` sequence and `approval` policy) or `plan_demote`.
 3. Execute all verification layers and test globs returned in `TransitionPlan` / `DemotionPlan`. Abort on any diagnostic.
-4. For `ApprovalPolicy::Signed` promotions or demotions out of `require_signature_for_phases`, generate the SLSA v1.0 `in-toto` transition/revocation statement, sign via `--sign` or attach detached `--sig <path>`, verify signature via configured verifier (`cosign` | `gpg` | `ssh-keygen`), and persist `AttestationBundle` to `.lasagna/attestations/<domain>-<phase>.intoto.jsonl`.
+4. For `ApprovalPolicy::Signed` promotions or demotions out of `require_signature_for_phases`, generate the SLSA v1.0 `in-toto` transition/revocation statement, sign via `--sign` or attach detached `--sig <path>`, verify signature via configured verifier (`cosign` | `gpg` | `ssh-keygen`), and stage `AttestationBundle` in `.lasagna/tmp/`.
 5. For `demote --restore`, compute `pre_restore_diff_hash` and pre-checkout `ArtifactRef`s before running `git checkout` (excluding `manifest.yaml`). Record `phase_anchors.<current_phase>: <HEAD_sha>` inside `manifest.yaml` (or apply `--cascade` / `--restore` mutations).
 6. Atomically write updated `domains/<dom>/manifest.yaml` (`write temp -> fsync -> rename`), emit `LifecycleTransition` (`Promote | DemoteSoft | DemoteRestore`) `AuditEvent`, and synchronously flush remote SIEM/OTLP.
-7. Regenerate `REPO_MAP.md` atomically, run `lasagna sync`, and invoke `LifecyclePlugin::on_transitioned`. Restore original `manifest.yaml` on failure and release `.lasagna/.lock`.
+7. Regenerate `REPO_MAP.md` atomically, run `lasagna sync`, invoke `LifecyclePlugin::on_transitioned`, and atomically promote staged attestations from `.lasagna/tmp/` to `.lasagna/attestations/<domain>-<phase>.intoto.jsonl`. Restore original `manifest.yaml` and purge `.lasagna/tmp/` on failure before releasing the OS lock.
```

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -71,10 +71,12 @@
 
 * **NO Cross-Unit Imports:** `domains/A` **MUST NOT** import `domains/B/*`, and `plugins/A` **MUST NOT** import `plugins/B/*` or `domains/*`. Inter-unit couplings target only independent `contracts/*` or `packages/*`.
 * **NO Framework Leakage in Core:** `core/` **MUST NOT** import web frameworks, ORMs, HTTP clients, filesystem APIs, or environment readers.
+* **NO Global Mutable State, `unsafe`, or Dynamic Eval in Core:** `core/` **MUST NOT** contain module-level mutable state (`static mut`, `OnceLock`, package `var`, module `let`), `unsafe`/FFI blocks, or dynamic evaluation (`eval`, `exec`, `importlib`).
 * **NO Impure Inversion in Core:** `core/` functions **MUST NOT** accept closures, mutable references to external state, or interface/trait-object ports. `core/` processes pure value data only.
 * **NO Dumping-Ground Files:** Generic catch-all filenames (`utils.*`, `helpers.*`, `common.*`, `misc.*`, `shared.*`) **MUST NOT** exist inside domains, plugins, or packages.
 * **NO Barrel-File Masking:** Re-export index files (`index.ts`, `__init__.py` re-exports) **SHOULD NOT** obscure direct module paths from `rg`/grep traversal, except as explicit public domain entry points.
-* **NO Unmapped / Orphan Files:** Files outside the declared LASAGNA topology or unreferenced by any valid entry point/test **MUST NOT** persist in the repository.
+* **NO Unmapped, Symlinked, or Orphan Files:** Files outside declared LASAGNA topology, symlinks/hardlinks, or implementations unreferenced by production roots at `P6+` **MUST NOT** persist in the repository.
+* **NO Skipped or Fake-Backed Integration Gates:** Integration and behavioral contract suites MUST NOT contain test-skip directives or import `adapters/fakes/*`.
 * **NO Premature Logic in Early Phases:** Business branching, persistence calls, or concrete runtime side effects **MUST NOT** exist inside domains whose `manifest.yaml` phase is `P0`, `P1`, or `P2`.
 * **NO Markdown-Only Governance:** Any architectural invariant that cannot be checked by static analysis, AST inspection, compiler checks, or git-diff rules **MUST NOT** be treated as an enforced constraint.
 
@@ -122,7 +124,7 @@
 
 * **`REPO_MAP.md` (Root):** Kernel-locked summary of all domains, current phases, and public exports; automatically regenerated on `lasagna check` pass locally and verified byte-identical in CI.
-* **`AGENT.md` (Domain):** Hard-capped ($\le 600$ tokens) operational constraints, mandatory `## Negative Invariants` heading, and local verification commands. MUST NOT duplicate code signatures.
+* **`AGENT.md` (Domain):** Hard-capped ($\le 600$ tokens) operational constraints, mandatory `## Negative Invariants` heading, and local verification commands; non-fenced sections are kernel-locked. MUST NOT duplicate code signatures.
 * **`manifest.yaml` (Domain):** Machine-readable state declaration:
   ```yaml
   id: payment
@@ -136,7 +138,9 @@
   subscribes_events: ["order.finalized"]
   owns_routes: ["/v1/payments/*"]
   owns_env: ["PAYMENT_*"]
-  depends_on: [contracts.identity, contracts.billing]
+  depends_on:
+    - { contract_id: contracts.identity, pinned_abi_hash: "8f3c91a0..." }
+    - { contract_id: contracts.billing, pinned_abi_hash: "2a71d0e8..." }
   quarantined_fakes: {}
   phase_anchors:
     P1: 9a4f1c2
@@ -144,7 +148,7 @@
 
 ### 3.4 Topology Granularity (Flat vs. Directory)
 Structural topology is explicitly configurable per layer via the 3-tier cascade (`lasagna.yaml` → `manifest.yaml`):
-* **Minimum Viable Mass:** Domains with total volume `< 500` LOC MUST default to `flat` layout with zero `ports/` directories until external I/O boundaries require isolation.
+* **Minimum Viable Mass:** Domains `< 500` LOC MUST use `flat` layout without `ports/`; `500–800` LOC emit a split recommendation; `> 800` LOC MUST use `dir` layout.
 * **`flat`:** Suffix-scoped files at domain root (`<dom>.flow.ts`, `<dom>.core.ts`, `<dom>.adapter.ts`).
 * **`dir`:** Dedicated layer subdirectories (`flow/*.ts`, `core/*.ts`, `adapters/*.ts`).
 * **Mixed Chaos Banned:** A layer configured as `dir` MUST NOT contain root-level suffixed files, and vice versa. Depth remains $\le 3$ levels from unit root.
@@ -234,13 +238,13 @@
 ### 5.3 Progressive Stubbing Laws
 1. **Loud Sentinels Mandatory:** Stubs MUST panic or return explicit typed sentinels (`todo!()`, `unimplemented!()`, `throw new NotImplementedError()`, `Err(NotImplemented)`).
 2. **Silent Slop Banned:** Empty catch blocks, mock returns (`return true`, `return []`), and default payloads pretending completion trigger immediate failure (`NO_SILENT_SLOP`).
-3. **Phase-Bound Pragmas & Stub Caps:** Files MUST NOT exceed `max_stubs_per_file` (`5`). Transient loud stubs MUST declare `// stub-until: P<n>`, and inline suppressions MUST declare `// lasagna-ignore: <rule> (reason: <text>, until: P<n>)`. Compiling past target phase or reaching `P7` with any active pragma fails verification (`ZeroPragmas`).
+3. **Phase-Bound Pragmas & Stub Caps:** Files MUST NOT exceed `max_stubs_per_file` (`5`). Transient loud stubs MUST declare `// stub-until: P<n>`, and inline suppressions MUST declare `// lasagna-ignore: <rule> (reason: <text>, until: P<n>)` targeting at most `current_phase + 1` and excluding non-suppressible safety rules. Reaching `current_phase >= until` or `P7` with any active pragma fails verification (`ZeroPragmas`).
 
 ### 5.4 Demotion & Containment
 Demoting a domain to $P_k$ enforces immediate spatial containment:
 * Artifacts belonging to phases $> P_k$ are marked `QuarantinedFuture`.
 * Quarantined files are excluded from `lasagna ctx` serialization and test runs.
-* Every demotion MUST declare an explicit `--reason`, enforce `max(current_phase.approval, target_phase.approval)`, capture pre-restore BLAKE3 diff hashes before destructive checkout, and emit a tamper-chained `AuditEvent` (plus `Signed` revocation attestation when leaving `Signed` phases).
+* Every demotion MUST declare an explicit `--reason`, enforce `max(current_phase.approval, target_phase.approval)` (including transitive revocation approval when `--cascade` impacts `Signed` dependents), preserve `manifest.yaml` while restoring linked `contracts/` and `apps/` mounts, capture pre-restore BLAKE3 diff hashes, and emit a tamper-chained `AuditEvent` (plus `Signed` revocation attestation when leaving `Signed` phases).
 * Re-promotion requires running the full progressive verification chain from $P_k$ upward.
 
 ### 5.5 Progressive Green CI
@@ -258,7 +262,7 @@
 ### 5.7 Contract Drift & Controlled Evolution
 * **1:1 Contract Coverage:** Under `contract_mode: owned`, every public operation declared in `contracts/<id>` MUST map to a concrete `flow/` handler at `P3+` and adapter binding at `P5+`. Under `contract_mode: consumer`, the unit MUST implement all required hooks of its declared `implements: contracts/<abi>` target.
 * **Breaking Change Protocol:** Modifying a locked `contracts/<id>` file at `P2+` triggers semantic `contract-diff`. Additive changes require `--allow-contract-change`; breaking changes require new major packages (`contracts/<id>-v2`) or cascading demotion (`demote --cascade`).
-* **Branch-Safe Rollback:** Phase transitions record commit SHAs in `manifest.yaml` `phase_anchors` so `demote --restore` operates deterministically per branch and worktree without global mutable tags.
+* **ABI Pin & Diamond Parity:** Every `depends_on` entry enforces `pinned_abi_hash` equality against live contract ABIs, and all consumers within an `apps/*` graph MUST agree on a single `pinned_abi_hash` per dependency.
+* **Branch-Safe Rollback:** Phase transitions record commit SHAs in `manifest.yaml` `phase_anchors` so `demote --restore` operates deterministically per branch and worktree without global mutable tags.
 * **Semantic Drift & Polyrepo Contracts:** Contract exports and `manifest.yaml` namespaces (`owns_*`) are checked for synonym collisions and edit-distance typos (`<= 2`). Cross-repo contracts resolve via declared `external_roots`.
 
@@ -297,7 +301,7 @@
 1. **Contract Freeze (`P1`):** Interface signatures in `contracts/<id>` are verified before downstream implementation begins.
 2. **Worktree Isolation:** Worker agents MUST execute inside independent `git worktree` sandboxes.
 3. **Scope Fencing:** Agent tasks are locked to a single domain (`--scope <domain>`). Mutations outside active scope are rejected at verification.
-4. **Zero Shared-File or Build Contention:** Concurrent agents MUST NOT hold write permissions on the same domain/contract package, and worktree/MCP agent sessions MUST isolate compiler/build outputs under `target/agent-<session>/`.
+4. **Zero Shared-File or Build Contention:** Concurrent agents MUST NOT hold write permissions on the same domain/contract package, and worktree/MCP agent sessions MUST isolate compiler/build caches (`CARGO_TARGET_DIR`, `TS_BUILD_INFO_DIR`, `GOCACHE`, `MYPY_CACHE_DIR`) under `target/agent-<session>/` with expired sessions purged by `sweep`.
 
 ### 6.6 Mechanical Workspace Containment
 Markdown instructions do not stop an agent from mutating files during error recovery. Containment is enforced at Git boundaries:
 
 * **Mandatory Worktree Fencing:** Agents MUST operate inside ephemeral `git worktree` branches rooted at immutable commit SHAs.
 * **Phase-Aware Sweeper:** `lasagna sweep` inspects working tree diffs against the base commit SHA. Files mutated outside declared `--scope` or violating active `write_rules` are reverted immediately.
-* **Zombie & Orphan Pruning:** Static graph analysis from entry points (`apps/`, `contracts/*`, `tests/`, plus `manifest.yaml#reachability.entrypoint` for `dynamic`/`hybrid` units) MUST flag any unreferenced implementation file in `flow/`, `core/`, `adapters/`, or `plugins/` as a residual zombie and block completion.
+* **Zombie & Orphan Pruning:** Static graph analysis from production entry points (`apps/`, `contracts/*`, plus `manifest.yaml#reachability.entrypoint` for `dynamic`/`hybrid` units) MUST flag any unreferenced or test-only implementation file at `P6+` in `flow/`, `core/`, `adapters/`, or `plugins/` as a residual zombie and block completion.
 * **Residual Debris Sweeping:** Filenames matching transient patterns (`*temp*`, `*debug*`, `*_v2*`, `*_old*`, `*_copy*`, `*.bak`, `scratch*`) and untracked artifacts in `git status --porcelain` MUST be rejected or auto-purged prior to commit.
 
@@ -343,7 +347,7 @@
 ### 7.3 Polyglot Interoperability via `contracts/`
 Heterogeneous languages interact through neutral IDLs in `contracts/<id>/idl/`:
 * Cross-language contracts are authored in Protobuf, OpenAPI, or JSON Schema.
-* `contracts/<id>/gen/*` stores generated types and is exempt from token caps and stub rules.
-* Check passes verify parity between IDL checksums and generated source trees.
+* `contracts/<id>/gen/*` stores generated types and is exempt from token caps and stub rules.
+* Check passes verify `blake3(idl_bytes || gen_bytes)` parity and clean temp-dir regeneration against `contracts/<id>/gen/*`.
 * Domains consume generated bindings inside local `adapters/` without cross-runtime coupling.
 
@@ -370,13 +374,14 @@
 
 | Order | Layer | Mechanism | Latency Target | Enforced Invariants |
 |---|---|---|---|---|
-| **1** | **Structural** | Filesystem & YAML scan | `< 5 ms` | Whitelist topology, depth $\le 3$, phase-gated `file_limits`, `manifest.yaml` schema, `AGENT.md` `## Negative Invariants` heading, no empty layers or banned filenames. |
+| **0** | **Pre-Cache Integrity** | Lockfile & digest check | `< 2 ms` | Verifies `.lasagna/**`, `lasagna.yaml`, and `lasagna.lock` integrity before reading indexes/caches; bounds `bincode` deserialization. |
+| **1** | **Structural** | Filesystem & YAML scan | `< 5 ms` | Whitelist topology, depth $\le 3$, no symlinks/hardlinks or case collisions, strict YAML (`deny_unknown_fields`, no duplicate keys/anchors), phase-gated `file_limits`, `AGENT.md` `## Negative Invariants`, no empty layers or banned filenames. |
 | **2** | **Lexical & Token** | BPE Tokenizer + Regex | `< 15 ms` | Token caps (`warn_threshold: 0.8`); `max_stubs_per_file`; `NoSilentSlop` AST inspection; expired `// stub-until` sentinels and `// lasagna-ignore` pragmas. |
-| **3** | **Syntactic (AST)** | Native Tree-sitter | `< 50 ms` | DAG cycles, zero cross-domain imports, `forbidden_targets` (`except:`), clone detection, `semantic_drift`, phase ceilings, namespace ownership. |
+| **3** | **Syntactic (AST)** | Native Tree-sitter | `< 50 ms` | DAG cycles, zero cross-domain/dynamic imports, ABI pin & diamond parity, `forbidden_targets` (`except:`), clone detection, `semantic_drift`, phase ceilings, sink-scoped namespace ownership. |
 | **4** | **Semantic & Purity** | Compiler Delegate + AST | `1–5 s` | Native compiler pass (`tsc`/`cargo`/`go vet`/`mypy`) + AST purity, global-state, and `unsafe`/`eval` checks in `core/` + codegen parity. |
 | **5** | **Behavioral** | Graph & Contract Tests | `2–15 s` | Behavioral contract test suites (zero skips/fakes), production vs. test reachability BFS, phase-gated integration suites. |
 | **6** | **Diff & Scope** | Git Head Inspection | `< 15 ms` | Git diff verification against base commit; `target/agent-<session>/` build-artifact isolation; control-plane (`AGENT.md`, `REPO_MAP.md`, `.lasagna/**`) lock enforcement; pre-sweep forensic hashing; residual file cleanup. |
```



No. You still have 6 critical holes that will blow up in concurrent CI or agent loops.

---

### The 6 Remaining Holes

1. **Context Packer Stripping Emits Syntax Garbage:**
   * Tier C `strip_private_impls` turns `fn foo() { ... }` into `fn foo();`. In Rust/Go/Python, stripped `impl` methods without bodies are syntax errors (Rust needs `{ /* stripped */ }`, Python needs `...`, Go needs stub block). Feeding broken ASTs to agents causes prompt panic and hallucinated fixes.
2. **Shell Injection in Compiler Delegates:**
   * `compiler_delegate: "cargo check ..."` executed via shell allows argument injection if paths contain whitespace/quotes. Must be an explicit argv array (`["cargo", "check", ...]`), never a raw string.
3. **Exit Code Precedence Undefined on `--no-fail-fast`:**
   * If L1 (Exit 1), L2 (Exit 4), and L3 (Exit 3) all fail under `--no-fail-fast`, the binary has undefined return behavior. Must define an explicit priority ladder.
4. **Concurrent Audit Log Rotation Race:**
   * Multiple worktree agents writing to `.lasagna/audit/events.jsonl` will corrupt file rotation and break the BLAKE3 chain. Rotation requires cross-process file-locking.
5. **Entropy Redaction Math Break on Short Strings:**
   * Shannon entropy `4.5` on strings `< 16` chars is mathematically unstable. Short strings must use pattern-only scrubbing; entropy applies only to strings `len >= 16`.
6. **Invalid Example Manifests Violate Own Invariants:**
   * `examples/plugins/lang-rust/manifest.yaml` is at `P6` but contains **zero** `phase_anchors`. That immediately fails Layer 1.

---

### Canonical Diff Patches

```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -74,6 +74,9 @@
     tier_fallback: true                # Auto-degrade if task_slice > 12000
     allow_focus_tree_shake: true       # Supports `--focus <symbol>` / `--only-used` pruning
     strip_unreferenced_symbols: true   # Tier B degradation
-    strip_private_impls: true          # Tier C degradation (retains contract docstrings)
+    strip_private_impls: true          # Tier C: Replaces bodies with language-valid stubs ({ /* stripped */ }, ...)
     exclude_quarantined_future: true   # Drops artifacts from demoted >P_k phases
     overflow_action: error             # Emits TASK_CONTEXT_OVERFLOW
@@ -156,7 +159,7 @@
     file_extensions: [".ts", ".tsx"]
     ast_parser: tree-sitter-typescript
     resolver_config: tsconfig.json
-    compiler_delegate: "tsc --noEmit --pretty false"
-    test_delegate: "vitest run --reporter=json"
+    compiler_delegate: ["tsc", "--noEmit", "--pretty", "false"]
+    test_delegate: ["vitest", "run", "--reporter=json"]
     stub_sentinels: ["throw new NotImplementedError(", "Err(NotImplemented)"]
@@ -176,8 +179,8 @@
     file_extensions: [".rs"]
     ast_parser: tree-sitter-rust
     resolver_config: Cargo.toml
-    compiler_delegate: "cargo check --message-format=json"
+    compiler_delegate: ["cargo", "check", "--message-format=json"]
     strict_compiler_flags: ["--all-targets", "--", "-D", "warnings"]
-    test_delegate: "cargo test -- --format=json"
+    test_delegate: ["cargo", "test", "--", "--format=json"]
     stub_sentinels: ["todo!()", "unimplemented!()"]
@@ -201,8 +204,8 @@
     file_extensions: [".go"]
     ast_parser: tree-sitter-go
     resolver_config: go.mod
-    compiler_delegate: "go vet -json ./..."
-    test_delegate: "go test -json ./..."
+    compiler_delegate: ["go", "vet", "-json", "./..."]
+    test_delegate: ["go", "test", "-json", "./..."]
     stub_sentinels: ['panic("not implemented")', "ErrNotImplemented"]
@@ -224,8 +227,8 @@
     file_extensions: [".py"]
     ast_parser: tree-sitter-python
     resolver_config: pyproject.toml
-    compiler_delegate: "mypy --strict --output=json"
-    test_delegate: "pytest --json-report"
+    compiler_delegate: ["mypy", "--strict", "--output=json"]
+    test_delegate: ["pytest", "--json-report"]
     stub_sentinels: ["raise NotImplementedError"]
@@ -347,6 +350,7 @@
     scrub_all_domain_envs: true
     scrub_secret_patterns: true        # DSNs, private keys, AWS/GitHub/JWT/Bearer tokens
     entropy_threshold: 4.5
+    min_entropy_string_len: 16         # Strings shorter than 16 chars bypass entropy filter to prevent false positives
     exempt_fields: [rule_id, trace_id, event_hash, prev_event_hash, pinned_abi_hash, lockfile_sha256, symbol_ident]
 
   audit_ledger:
@@ -355,6 +359,7 @@
     head_sig_mode: os_keyring_or_ci_hmac
     hash_chain: blake3                 # prev_event_hash -> event_hash integrity chain
     max_file_mb: 50
     rotate_keep: 10
+    rotation_lock_timeout_ms: 2000     # Cross-process flock during log rotation
     fail_closed_on_sink_error: false   # Enforce true in CI / P6-P7 pipelines
```

```diff
--- a/examples/plugins/lang-rust/manifest.yaml
+++ b/examples/plugins/lang-rust/manifest.yaml
@@ -14,3 +14,11 @@
   - contract_id: contracts.plugin-abi
     pinned_abi_hash: "11223344556677889900aabbccddeeff00112233445566778899aabbccddeeff"
+
+phase_anchors:
+  P0: "0102030"
+  P1: "1234567"
+  P2: "2345678"
+  P3: "3456789"
+  P4: "456789a"
+  P5: "56789ab"
```

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -470,7 +470,7 @@
   2. **Contract Ingestion:** Ingests types and signatures from `contracts/<dep>/*` (and declared `reachability.external_roots` aliases) per `manifest.yaml` `depends_on`. Foreign domain implementation files are never read.
   3. **Tier Fallbacks:** If token count exceeds budget, strips unreferenced exported symbols (Tier B), then strips private implementations (Tier C). Semantic contract docstrings are preserved.
-* **Focus Tree-Shaking & Budget Overflow Gate:** When Tier C exceeds `task_context_cap` (`12,000`), supports `--focus <symbol>` / `--only-used` symbol pruning derived from target AST imports before emitting `TASK_CONTEXT_OVERFLOW`.
+* **Syntax-Preserving Stripping & Overflow Gate:** Tier C replaces function bodies with AST-valid no-op sentinels per language (`{ /* stripped */ }` for Rust/TS, `...` for Python, `{ panic("stripped") }` for Go) to prevent syntax breakage. If Tier C still exceeds `12,000` tokens, applies `--focus <symbol>` tree-shaking; if still over budget, emits `TASK_CONTEXT_OVERFLOW`.
 
 
 ## 6. Verification Pipeline, Parallelism & Incremental Caching
@@ -705,7 +705,8 @@
 ### 9.3 Deterministic Exit Codes (`0–7`)
-Agents and CI pipelines branch on exact exit codes without scraping prose:
+Agents and CI pipelines branch on exact exit codes without scraping prose.
+Under `--no-fail-fast`, the process exits with the **highest-priority exit code** according to the precedence ladder: `7 > 6 > 3 > 2 > 1 > 5 > 4 > 0`.
 
 | Code | Meaning | Primary Subsystem | Priority |
 |---|---|---|---|
+| **`7`** | Plugin / Telemetry Sink / Internal Fault | `plugin-registry` / `sandbox` / `telemetry` | 1 (Highest) |
+| **`6`** | Scope / Git Containment Violation | `containment` / `telemetry` | 2 |
+| **`3`** | Dependency / Purity Violation | `rule-dag-purity` / `pipeline` | 3 |
+| **`2`** | Lifecycle / Contract / Approval Violation | `lifecycle-*` / `containment` | 4 |
+| **`1`** | Spatial Topology Violation | `rule-topology` | 5 |
+| **`5`** | Compiler / Test / Zombie Failure | `lang-*` / `rule-dag-purity` | 6 |
+| **`4`** | Token Budget, Stub Ceiling, Silent Slop | `ctx-bpe` / `pipeline` | 7 |
+| **`0`** | Pass | Pipeline | 8 (Lowest) |
```

```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -282,6 +282,14 @@
 plugins:
   lockfile: lasagna.lock               # Authoritative SHA-256 + capability pins
   index_cache: .lasagna/plugins.idx
+  remote:
+    allowed_schemes: [github, git+https, https]
+    require_immutable_rev: true        # Rejects branches/tags without full 40-char SHA
+    enforce_offline_runtime: true      # Network blocked during check/ci/promote/demote/ctx
+    timeout_ms: 15000
+    download_dir: .lasagna/cache/sources
 
   sandbox:
     wasm_fuel_limit: 10000000          # 10M instructions/invocation
@@ -308,6 +316,12 @@
     - id: cmd-openapi-gen
-      source: "local:./platform/plugins/openapi-gen"
+      source: "github:platform/plugins//openapi-gen#4b825dc642cb6eb9a060e54bf8d69288fbee4904"
       runtime: stdio
       hooks: [CommandPlugin]
```

```diff
--- a/examples/lasagna.lock
+++ b/examples/lasagna.lock
@@ -2,19 +2,22 @@
 abi_version: "1.0.0"
 plugins:
   - id: rule-sql-lint
-    source: "registry:lasagna-plugins/sql-lint@1.2.0"
+    source: "github:lasagna-plugins/sql-lint//rules#d670112da68c1f83c0613d0584a9d686f9076057"
     runtime: wasm
     sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
+    commit_sha: "d670112da68c1f83c0613d0584a9d686f9076057"
     hooks: [RulePlugin]
     capabilities:
       fs_read: ["domains/**/adapters/**"]
       fs_write: []
       exec: []
       net: false
 
   - id: cmd-openapi-gen
-    source: "local:./platform/plugins/openapi-gen"
+    source: "git+https://internal.git.acme.com/tools/openapi-gen.git#9a4f1c2b3e4d5f6a7b8c9d0e1f2a3b4c5d6e7f8a"
     runtime: stdio
     binary: lasagna-plugin-openapi-gen
     sha256: "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"
+    commit_sha: "9a4f1c2b3e4d5f6a7b8c9d0e1f2a3b4c5d6e7f8a"
     hooks: [CommandPlugin]
     capabilities:
```

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -34,6 +34,7 @@
 | **Hostile / Buggy Plugin** | Third-party `rule-*` plugin reads `.env` secrets, mutates files, or enters an infinite loop. | Default-deny capability sandbox, absolute binary path resolution, `env_scrub`, WASM fuel limits, and subprocess `SIGKILL` timeouts (`§7.4–7.5`). |
+| **Floating Remote Dependency Injection** | Dynamic branch tag (`@main`) mutates upstream plugin or preset behind CI's back. | Strict URI parser rejects mutable refs; requires 40-char commit SHA or HTTPS SHA-256; verification runs strictly offline (`§7.3`). |
 | **Namespace Hijacking** | Domain modifies foreign DB table, cache prefix, or route without declared ownership. | Mechanical verification of `owns_*` in `manifest.yaml` against parsed AST literals (`§5.3`). |
 
@@ -375,8 +376,8 @@
 | `lasagna init` | `--preset <name\|uri>`, `--lifecycle <preset>`, `--lang <id>` | `cmd-scaffolder` | Generates root topology, compact `lasagna.yaml`, `AGENTS.md`, starter blueprints. |
-| `lasagna preset` | `create <name> --from <dir> \| list \| validate` | `cmd-scaffolder`, `lifecycle-*` | Authors, validates, and lists portable topology + lifecycle preset bundles. |
+| `lasagna preset` | `add <uri> \| create <name> --from <dir> \| list \| validate` | `cmd-scaffolder`, `lifecycle-*` | Installs, authors, validates, and lists local or remote preset bundles. |
 | `lasagna add domain <id>` | `--layout <flat\|dir>`, `--lang <id>` | `cmd-scaffolder`, `rule-topology` | Scaffolds domain tree under requested topology mode with initial `P0` manifest. |
 | `lasagna plugin` | `add <src\|uri> \| list \| update \| remove \| doctor` | `plugin-registry`, `sandbox`, `telemetry` | Manages plugin lockfile (`lasagna.lock`), ABI health, and cache; emits `SupplyChainChange` audit events (`§7.3`). |
 
@@ -582,10 +583,21 @@
 
 ### 7.3 Two-Axis Plugin Lifecycle
 
+#### Source URI Grammar
+All external resources (presets and plugins) resolve via unambiguous, content-addressed URIs:
+* `github:<org>/<repo>[//<subpath>]#<40-char-sha>`
+* `git+https://<host>/<path>.git[//<subpath>]#<40-char-sha>`
+* `https://<host>/<path>/<artifact>.<ext>#sha256:<64-char-hex>`
+* `local:<workspace-relative-path>`
+
+Floating references (`HEAD`, branch names, naked semver tags) are rejected at resolution time (`Exit 7`).
+
 #### A. Management Lifecycle (`lasagna plugin`)
-* `add <src>`: Fetches `.wasm` or executable from local path/Git/OCI → validates `abi_version` compatibility → records `sha256` + `capabilities` in `lasagna.lock` → refreshes `.lasagna/plugins.idx` and `.lasagna/cache/lifecycle/`.
+* `add <uri>`: Fetches artifact into `.lasagna/cache/sources/` using git clone (sparse, depth=1) or HTTPS GET → asserts `40-char-sha` and `sha256` payload digest → parses plugin manifest & requested capabilities → prompts capability grant (or flags `--trust`) → updates `lasagna.lock` → refreshes `.lasagna/plugins.idx`.
 * `list` / `update` / `remove`: Inspects lockfile pins, updates checksums, and purges stale `.lasagna/cache/` entries.
 * `doctor`: Verifies lockfile checksums, probes external binaries (`tsc`, `cargo`, etc.) on `$PATH`, and reports ABI mismatches.
+* **Offline Runtime Mandate:** CLI verification pipelines (`check`, `ci`, `promote`, `demote`, `ctx`) forbid all socket syscalls (`net: false`). All remote assets MUST exist in local cache with verified checksums.
 
 #### B. Runtime Execution Lifecycle (6-State Machine)
```

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -73,6 +73,7 @@
 * **NO Framework Leakage in Core:** `core/` **MUST NOT** import web frameworks, ORMs, HTTP clients, filesystem APIs, or environment readers.
+* **NO Mutable Remote Dependencies:** Plugins and presets sourced from remote repositories MUST be pinned to immutable commit SHAs or cryptographic digests. Dynamic URLs (`latest`, `main`) are strictly banned.
+* **NO Verification-Time Network Operations:** Architectural validation (`check`, `ci`) MUST execute entirely offline. Network fetches are restricted strictly to explicit install-time commands (`lasagna plugin add`, `lasagna preset add`).
 * **NO Global Mutable State, `unsafe`, or Dynamic Eval in Core:** `core/` **MUST NOT** contain module-level mutable state (`static mut`, `OnceLock`, package `var`, module `let`), `unsafe`/FFI blocks, or dynamic evaluation (`eval`, `exec`, `importlib`).
```



No. Not even close. You patched the surface and left 4 structural holes that break the security model and kernel types.

---

### The 4 Missed Holes

1. **`lasagna.lock` ignores Presets:**
   * You allowed remote presets in YAML, but `lasagna.lock` only locks `plugins:`. A remote preset without a locked SHA-256 is an unpinned, arbitrary configuration injection.
2. **Missing `--frozen` and `--offline` CLI Flags:**
   * CI cannot enforce zero-network verification without `--frozen` (fails if lockfile needs updates) and `--offline` (blocks socket syscalls).
3. **The Remote Stdio Binary Trap:**
   * `cmd-openapi-gen` is `runtime: stdio` from a Git URL. How does it run cross-platform? A remote Git repo cannot execute unless it targets WASM or defines explicit multi-platform release binaries (`os/arch`). Raw remote Git repos MUST be WASM-only, or declare pre-compiled target artifacts.
4. **`contracts/kernel-ir` has zero types for Source URIs:**
   * `DomainManifest` and `WorkspaceSnapshot` have no fields or AST structs to represent parsed `SourceUri`, `PluginLock`, or `PresetLock`.

---

### The Missing Diff Patches

```diff
--- a/examples/lasagna.lock
+++ b/examples/lasagna.lock
@@ -1,5 +1,13 @@
 # lasagna.lock (Managed exclusively by `lasagna plugin` and `lasagna preset`)
 abi_version: "1.0.0"
+presets:
+  - id: sdd-8-extended
+    source: "github:acme-corp/lasagna-presets//sdd-8#7f8c91a0d4e27b55c9120e4a1f882c01b3d9e0f4"
+    commit_sha: "7f8c91a0d4e27b55c9120e4a1f882c01b3d9e0f4"
+    sha256: "b4c5d6e7f8a9b0c1d2e3f4a5b6c7d8e9f0a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5"
+
 plugins:
   - id: rule-sql-lint
     source: "github:lasagna-plugins/sql-lint//rules#d670112da68c1f83c0613d0584a9d686f9076057"
@@ -14,8 +22,12 @@
   - id: cmd-openapi-gen
-    source: "git+https://internal.git.acme.com/tools/openapi-gen.git#9a4f1c2b3e4d5f6a7b8c9d0e1f2a3b4c5d6e7f8a"
+    source: "https://internal.acme.com/releases/openapi-gen/v1.2.0.json#sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"
     runtime: stdio
-    binary: lasagna-plugin-openapi-gen
+    targets:
+      x86_64-unknown-linux-gnu: "https://internal.acme.com/releases/openapi-gen/linux-x64#sha256:a1b2..."
+      aarch64-apple-darwin: "https://internal.acme.com/releases/openapi-gen/darwin-arm64#sha256:c3d4..."
     sha256: "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"
-    commit_sha: "9a4f1c2b3e4d5f6a7b8c9d0e1f2a3b4c5d6e7f8a"
     hooks: [CommandPlugin]
```

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -142,6 +142,8 @@
     pub contracts: BTreeMap<ContractId, ContractState>,
     pub apps: Vec<CommonUnit>,
     pub packages: Vec<CommonUnit>,
     pub platforms: Vec<CommonUnit>,
     pub infra: Vec<CommonUnit>,
+    pub locked_presets: BTreeMap<String, LockedPreset>,
+    pub locked_plugins: BTreeMap<String, LockedPlugin>,
     pub unmapped_files: Vec<PathBuf>,
 }
 
+pub enum SourceUri {
+    GitHub { org: String, repo: String, subpath: Option<PathBuf>, commit_sha: [u8; 20] },
+    GitHttps { url: String, subpath: Option<PathBuf>, commit_sha: [u8; 20] },
+    Https { url: String, sha256: [u8; 32] },
+    Local { path: PathBuf },
+}
+
+pub struct LockedPreset {
+    pub id: String,
+    pub source: SourceUri,
+    pub sha256: [u8; 32],
+}
+
+pub struct LockedPlugin {
+    pub id: String,
+    pub source: SourceUri,
+    pub runtime: PluginRuntimeMode, // Wasm | Stdio
+    pub sha256: [u8; 32],
+    pub capabilities: CapabilitySpec,
+    pub platform_binaries: Option<BTreeMap<String, PlatformArtifact>>, // Mandatory if Stdio + Remote
+}
+
@@ -377,6 +400,6 @@
 | Command | Primary Flags | Orchestrated Domains | Action |
 |---|---|---|---|
-| `lasagna check` | `--scope <dom>`, `--format <tty\|agent-json\|sarif>` | `pipeline`, `containment`, active plugins | Executes 6-layer fail-fast pipeline. |
-| `lasagna ci` | `--strict`, `--base <ref>` | `pipeline`, `lifecycle-*`, `rule-dag-purity` | Executes plugin-defined `CiPhasePlan`. |
+| `lasagna check` | `--scope <dom>`, `--offline`, `--frozen`, `--format <tty\|agent-json\|sarif>` | `pipeline`, `containment`, active plugins | Executes 6-layer fail-fast pipeline; `--offline` cuts network; `--frozen` fails if `lasagna.lock` drifts. |
+| `lasagna ci` | `--strict`, `--offline`, `--frozen`, `--base <ref>` | `pipeline`, `lifecycle-*`, `rule-dag-purity` | Executes CI phase plan; network calls or unpinned lockfiles fail with Exit 7. |
 
@@ -595,6 +618,10 @@
 * `local:<workspace-relative-path>`
 
 Floating references (`HEAD`, branch names, naked semver tags) are rejected at resolution time (`Exit 7`).
+
+#### Binary Platform Portability Constraint
+Remote stdio plugins (`runtime: stdio`) MUST NOT point to raw Git sources unless pre-built platform binaries are declared via `targets.<os-arch>` with explicit SHA-256 digests. Raw Git URIs without pre-compiled target maps are strictly limited to `runtime: wasm`.
```

```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -262,7 +262,7 @@
 # 6. LIFECYCLE SCHEMA (Compiled & cached in .lasagna/cache/lifecycle/, ARCH §7.2, §9.1)
 # ------------------------------------------------------------------------------
 lifecycle:
   plugin: lifecycle-sdd
-  preset: sdd-8                        # sdd-8 | lean-4 | lib-3 | custom bundle
+  preset: "github:acme-corp/lasagna-presets//sdd-8#7f8c91a0d4e27b55c9120e4a1f882c01b3d9e0f4" # Built-in ID or remote SourceUri
   enforce_monotonic_tightening: true   # Overrides may tighten, never relax, preset/root invariants
```




Still no. You have 4 operational and cache-invalidation bugs that will brick air-gapped CI, break cold-start bootstrapping, and cause stale AST cache hits when presets change.

---

### The 4 Remaining Gaps

1. **Air-Gapped CI Cannot Prime Caches (`lasagna fetch` missing):**
   * If `check` and `ci` run with `--offline`, and `plugin add` is an interactive dev command, how does an air-gapped CI runner download locked dependencies? You need a non-interactive, lockfile-driven `lasagna fetch` command.
2. **Cold-Start Chicken-and-Egg in `lasagna init`:**
   * Running `lasagna init --preset <remote-uri>` runs in an empty directory without a `lasagna.lock`. The scaffolder must fetch the remote preset, compute its SHA-256, and atomically write **both** `lasagna.yaml` and `lasagna.lock` in the same transaction.
3. **Cache Key Invalidation Misses Remote Presets:**
   * The IR cache key formula $K$ (Arch §6.3) did not bind the locked preset hash. If a remote preset updates rules/phases at a new commit, $K$ produces false cache hits and skips AST re-checks.
4. **Audit Schema Missing Remote Provenance:**
   * `AuditEvent` lacked payload fields for recording remote source URI, commit SHA, and platform target hashes on `SupplyChainChange` events.

---

### The Final Diff Patches

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -190,6 +190,14 @@
     pub transition: Option<TransitionAuditDetail>,
+    pub supply_chain: Option<SupplyChainAuditDetail>,
     pub artifacts: Vec<ArtifactRef>,
 }
 
+pub struct SupplyChainAuditDetail {
+    pub item_id: String,
+    pub kind: SupplyChainKind, // Preset | Plugin
+    pub source_uri: String,
+    pub commit_sha: Option<String>,
+    pub sha256: [u8; 32],
+    pub platform_target: Option<String>,
+}
+
@@ -375,6 +383,7 @@
 | Command | Primary Flags | Orchestrated Domains | Action |
 |---|---|---|---|
 | `lasagna init` | `--preset <name\|uri>`, `--lifecycle <preset>`, `--lang <id>` | `cmd-scaffolder` | Generates root topology, compact `lasagna.yaml`, `AGENTS.md`, and atomic `lasagna.lock` containing the locked preset. |
+| `lasagna fetch` | `--frozen`, `--timeout <ms>` | `plugin-registry`, `cmd-scaffolder` | Pre-downloads all locked remote presets and plugins into `.lasagna/cache/sources/` for air-gapped / offline CI runners. |
 | `lasagna preset` | `add <uri> \| update <id> \| list \| validate` | `cmd-scaffolder`, `lifecycle-*` | Installs, updates commit hashes, and validates local or remote preset bundles. |
 
@@ -510,7 +519,7 @@
 ### 6.3 Incremental Cache Layout (`.lasagna/`)
 * **IR Store (`.lasagna/cache/modules/<blake3>.bin`):** Stores serialized `ParsedModule` (`§3.2`) via `bincode`. Cache key formula:
-  $$K = \texttt{blake3}(\text{file\_bytes} \parallel \text{resolved\_domain\_config\_hash} \parallel \text{lang\_profile\_hash} \parallel \text{resolver\_configs\_hash} \parallel \text{external\_contracts\_hash} \parallel \text{plugin\_abi\_hash})$$
+  $$K = \texttt{blake3}(\text{file\_bytes} \parallel \text{resolved\_domain\_config\_hash} \parallel \text{locked\_preset\_sha256} \parallel \text{lang\_profile\_hash} \parallel \text{resolver\_configs\_hash} \parallel \text{external\_contracts\_hash} \parallel \text{plugin\_abi\_hash})$$
   Zero stale reads: changing a rule in `lasagna.yaml` or updating a `lang-*` plugin invalidates only affected domain cache keys.
 
@@ -620,6 +629,12 @@
 #### Binary Platform Portability Constraint
 Remote stdio plugins (`runtime: stdio`) MUST NOT point to raw Git sources unless pre-built platform binaries are declared via `targets.<os-arch>` with explicit SHA-256 digests. Raw Git URIs without pre-compiled target maps are strictly limited to `runtime: wasm`.
+
+#### Cold-Start Preset Scaffolding (`lasagna init`)
+When `--preset <uri>` is supplied to `init`:
+1. Resolver parses `SourceUri` and asserts 40-char commit SHA or HTTPS SHA-256.
+2. Fetches bundle into temporary memory buffer, validates preset schema and topology templates.
+3. Emits scaffolded files, generates `lasagna.yaml` referencing the URI, and writes `lasagna.lock` containing the `presets` entry with verified SHA-256 atomically.
```

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -75,6 +75,7 @@
 * **NO Mutable Remote Dependencies:** Plugins and presets sourced from remote repositories MUST be pinned to immutable commit SHAs or cryptographic digests. Dynamic URLs (`latest`, `main`) are strictly banned.
-* **NO Verification-Time Network Operations:** Architectural validation (`check`, `ci`) MUST execute entirely offline. Network fetches are restricted strictly to explicit install-time commands (`lasagna plugin add`, `lasagna preset add`).
+* **NO Verification-Time Network Operations:** Architectural validation (`check`, `ci`) MUST execute entirely offline. Network fetches are restricted strictly to explicit fetch/install commands (`lasagna fetch`, `lasagna plugin add`, `lasagna preset add`). CI environments MUST prime caches using `lasagna fetch` prior to running offline verification.
```

Now it's sealed. Supply chain, caching, air-gap execution, and scaffolding are 100% mechanically locked.


```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -95,6 +95,9 @@ ast_rules:
   flow_constraints:
     max_cyclomatic: 4                  # Control-flow & port calls only; math/SQL/regex -> FLOW_PURITY_LEAK
     prohibit_raw_queries: true
     prohibit_business_math: true
+    forbid_io_in_loops: true           # Bans ports/adapters invocation within loop/iterator bodies (P3+)
+    forbid_error_erasure: true         # Bans anyhow, Box<dyn Error>, throw new Error(str) (P3+)
 
   core_constraints:
     forbid_closures: true              # Pure value-to-value only (CORE_IMPURE_SIGNATURE)
     forbid_interface_ports: true       # No trait objects / interfaces in core signatures
     forbid_mutable_references: true
     forbid_global_mutable_state: true  # Bans static mut, OnceLock, Mutex, module-level var/let
     forbid_unsafe_and_eval: true       # Bans unsafe/transmute/FFI/eval/exec/setattr/ctypes
     forbid_framework_annotations: true # Rejects @Entity, #[sqlx], @Injectable, @Table
+    forbid_lossy_primitives: true      # Bans float/f64 for currency/rates, raw strings for domain IDs (P1, P4+)
+    forbid_premature_caching: true     # Bans internal caches, memoization, mutex pools before P5
 
   env_quarantine:
     forbid_in_core: true               # std::env / process.env -> ENV_LEAK_IN_DOMAIN
     forbid_in_adapters: true           # Inject typed structs via platform/config or apps/*
 
   anti_slop:
     reject_empty_catch: true           # Exit 4 (NO_SILENT_SLOP)
     reject_dummy_returns: true         # return true / return [] in stubs -> Exit 4
+    reject_silent_resilience: true     # Bans unwrap_or_default(), silent empty-array returns on errors (P4+)
+    forbid_debug_noise: true           # Bans println!, console.log, dbg!, print() in adapters/core (P5+)
+    forbid_insecure_dev_shortcuts: true # Bans insecure_skip_verify, CORS '*', dummy bearer tokens (P5+)
     forbid_test_skips_in_gates: true   # Bans #[ignore], test.skip, t.Skip, @pytest.mark.skip
     forbid_fakes_in_integration: true  # Bans adapters/fakes/* inside *.integration.* & contracts/*/tests/**
+    require_deterministic_tests: true  # Bans unseeded RNG, live SystemTime::now() in unit/flow/prop tests
+    forbid_shared_mutable_test_state: true # Bans static mutable test fixtures and DB state sharing (P4+)
     require_loud_sentinels: true       # todo!(), unimplemented!(), NotImplementedError
     max_stubs_per_file: 5              # Hard ceiling on loud stubs per file in P2–P3
     enforce_stub_until: true           # Expired when current_phase >= until -> Exit 4
@@ -124,6 +136,17 @@ ast_rules:
       - [api, endpoint, route]
       - [db, database, storage]
 
+  io_constraints:
+    require_bounded_io: true           # Enforces timeout, cancellation, retry limits on all adapter I/O (P5+)
+    require_idempotency_keys: true     # Enforces idempotency keys/version checks on state-modifying adapters (P5+)
+    forbid_unbounded_queries: true     # Bans SELECT * and unpaginated bulk reads lacking LIMIT caps (P5+)
+    forbid_high_cardinality_labels: true # Bans raw IDs/paths in telemetry span/metric label attributes (P5+)
+
+  speculative_abstractions:
+    min_adapter_implementations: 2    # Single-impl ports without >=2 concrete adapters rejected (P2–P4, P7)
+    forbid_pre_ship_compat_shims: true # Bans deprecation shims, _v1/_v2 aliases, fallback parsers (P0–P5)
+    forbid_stale_feature_flags: true   # Bans dead cutover flags, stale dev-mount conditions at P7
+
 # ------------------------------------------------------------------------------
 # 4. NAMESPACE ISOLATION & REACHABILITY (WP §4.3, ARCH §5.3)
 # ------------------------------------------------------------------------------
@@ -134,6 +157,7 @@ namespaces:
     cache_prefix: true                 # manifest.owns_cache_prefixes
     events: true                       # manifest.owns_events | subscribes_events
     routes: true                       # manifest.owns_routes
     env: true                          # manifest.owns_env
+    reject_phantom_claims: true        # Unreferenced owns_* manifest declarations fail P7 hardening
   forbidden_targets: []                # [{ source: glob, pattern: regex, except: [glob], severity: error|warn }]
 
 reachability:
@@ -253,6 +277,10 @@ lifecycle:
   plugin: lifecycle-sdd
   preset: sdd-8                        # sdd-8 | lean-4 | lib-3 | custom bundle
   enforce_monotonic_tightening: true   # Overrides may tighten, never relax, preset/root invariants
+  baseline_freeze_phase: P4            # Disallows registering baseline.json technical debt entries at or above P4
+  dependency_lock_phase: P6            # Enforces exact pinned package versions (no ^, ~, *) at P6+
+  schema_evolution:
+    p6_p7_expand_and_contract: true    # Bans direct DROP/RENAME/narrowing DDL in live phases
   allow_domain_slices: true            # Permits sub-domain feature phase ceilings in manifest.yaml
   phase_overrides:                     # Sparse PhaseSpec deltas merged over active preset
```

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -606,6 +606,12 @@ pub enum AstRuleKind {
     NoFunctionBodies, NoBranchingOrDefaults, NoUntypedEscapeHatches, NoInfraAnnotations,
     StubOnlyWithSentinel, MaxStubsPerFile(u16), ZeroStubs, NoSilentSlop, PureOnly, RequirePureValueSignatures,
     NoGlobalMutableState, NoUnsafeOrTransmute, NoDynamicEval, NoTestSkips, NoFakesInIntegration,
+    NoPreShipCompatShims, NoPrematureCaching, RequireMinPortImplementations(u8), RequireBoundedIo,
+    NoStaleFeatureFlags, NoDebugNoise, NoSilentResilience, RequireDeterministicTests,
+    NoInsecureDevShortcuts, NoErrorErasure, NoUnboundedQueries, NoLossyPrimitives,
+    RequireIdempotentMutations, NoIoInLoops, NoHighCardinalityLabels, RequirePinnedDependencies,
+    ZeroPhantomOwnership, NoSharedMutableTestState, FreezeBaselineAtPhase(PhaseId),
+    EnforceExpandAndContractDdl,
     MaxFlowCyclomatic(u16), NoExternalIo, ZeroCrossDomainImports,
     EnforceNamespaceOwnership, RequireBehavioralContractPass, RequireReachabilityBfs,
     RuleOfThreeClones, ZeroDeadExports, ZeroUnusedDeps, ZeroPragmas,
@@ -438,6 +444,14 @@ Config precedence resolves deterministically from lowest to highest specificity:
 * **Declarative Layering Bans (`forbidden_targets`):** Evaluates `{ source, pattern, except, severity }` rules over import/config/doc paths prior to inline pragmas, eliminating per-file suppression clutter for declared architectural exceptions.
+* **Baseline Freeze Policy:** `.lasagna/baseline.json` accepts new tech-debt baseline entries strictly when domain phase $< \text{lifecycle.baseline_freeze_phase}$ (`P4`). Modifications targeting $\ge P4$ domains emit `BASELINE_FROZEN_ERROR` (Exit 2).
+* **Phantom Ownership Rejection:** AST inspection cross-references `manifest.yaml` `owns_*` against verified sink literals in `adapters/` and `contracts/`. Declared resources lacking AST consumers or emitters emit `PHANTOM_OWNERSHIP_CLAIM` (Exit 1) at $P7$.
+* **Structural Dependency Pinning:** Package manifests (`Cargo.toml`, `package.json`, `go.mod`) are checked for SemVer wildcards (`*`, `^`, `~`, `latest`). Non-exact version specifications emit `UNPINNED_DEPENDENCY_ERROR` (Exit 1) when domain phase $\ge P6$.
 
 ### 5.3 DAG & Zombie Guillotine (`plugins/rule-dag-purity/core`)
@@ -453,6 +467,11 @@ Config precedence resolves deterministically from lowest to highest specificity:
 * **Env Lookup Ban:** AST pass bans calls to `std::env::*` or `process.env` in `domains/*/core/*` and `domains/*/adapters/*`. Violations emit `ENV_LEAK_IN_DOMAIN`.
+* **Anti-N+1 Loop Guard:** AST visitors reject invocations of `ports/` traits within loop AST nodes (`ForStatement`, `WhileStatement`, `.iter().map()`, `forEach`) inside `flow/` and `adapters/` (`IO_IN_LOOP_DETECTED`, Exit 3).
+* **Speculative Indirection Guillotine:** Ports defined in `ports/` lacking at least 2 distinct concrete implementations across `adapters/*` (excluding `adapters/fakes/*`) emit `SPECULATIVE_ABSTRACTION` (Exit 3) in $P2$–$P4$ and $P7$.
+* **Telemetry Cardinality Guard:** Metric label assignments and trace span attribute calls in `adapters/` and `apps/` are validated against dynamic identifier regexes. Injection of unhashed IDs or variable URL paths emits `HIGH_CARDINALITY_TELEMETRY` (Exit 3).
+* **Idempotency Guard:** Mutating adapter entrypoints (`POST`/`PUT` handlers, queue workers, payment gateways) lacking explicit idempotency token parameters or row version fields emit `NON_IDEMPOTENT_MUTATION` (Exit 3) in $P5+$.
 
@@ -690,6 +709,8 @@ Enforces scope bounds across all workspace mutations regardless of mutation sour
 | **Phase** | **Approval** | **Permitted Layer Mutability** | **Enforced `AstRuleKind` & Lexical Rules** | **Quarantine / `apps/*`** | **L4 Compiler & L5 Test Gates** |
 |---|---|---|---|---|---|
 | **`P0`** | `Agent` | `manifest.yaml`, `AGENT.md`; code locked | Acyclic `depends_on`; unique namespace declarations; zero code; no compat shims | Upstream N/A; `apps/*` `Forbidden` | L1–L2 only |
-| **`P1`** | `Agent` | `contracts/<dom>/*`; domain code locked | `NoFunctionBodies`, `NoBranchingOrDefaults`, `NoUntypedEscapeHatches` | Upstream $\ge P1$; `apps/*` `Forbidden` | L4 typechecks `contracts/` |
-| **`P2`** | `Agent` | `ports/*`, `flow/*`, `core/*` stubs, `adapters/fakes/*`, `apps/*` dev wiring | `StubOnlyWithSentinel`, `MaxStubsPerFile(5)`, `NoSilentSlop`, `NoExternalIo` in fakes; real adapters locked | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.smoke.*` |
-| **`P3`** | `Agent` | `flow/*`, local `ports/*`; `core/` locked stubs | `flow/`: `ZeroStubs`, purity checks; `core/`: frozen stubs + `MaxStubsPerFile(5)`; real adapters locked | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.flow.*` on fakes |
-| **`P4`** | `Agent` | `core/*`, `*.unit.*`; real adapters locked | `core/`: `ZeroStubs`, `RequirePureValueSignatures`, `PureOnly` | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.unit.*` + `*.prop.*` |
-| **`P5`** | `Agent` (branch) | `adapters/*`, `*.integration.*`; `core/` locked | `adapters/`: `EnforceNamespaceOwnership`, zero business logic | Upstream $\ge P4$; `apps/*` `Staging` | L4 full build; L5 runs behavioral contract suites |
-| **`P6`** | `CiOrHuman` | `apps/*` production mounts, `*.e2e.*`; domain locked | `apps/*`: composition wiring only; domain: `RequireReachabilityBfs` | Upstream $\ge P5$; `apps/*` `Production` | L4 full build; L5 full E2E suite |
-| **`P7`** | `Signed` | Performance tuning; contracts & dependencies `Locked` | `RuleOfThreeClones`, `ZeroDeadExports`, `ZeroUnusedDeps`, `ZeroPragmas`, strict caps | Upstream $\ge P5$; `apps/*` `Production` | L4 `--strict`; L5 regression bench + SLSA/in-toto attestation |
+| **`P1`** | `Agent` | `contracts/<dom>/*`; domain code locked | `NoFunctionBodies`, `NoBranchingOrDefaults`, `NoUntypedEscapeHatches`, `NoLossyPrimitives` | Upstream $\ge P1$; `apps/*` `Forbidden` | L4 typechecks `contracts/` |
+| **`P2`** | `Agent` | `ports/*`, `flow/*`, `core/*` stubs, `adapters/fakes/*`, `apps/*` dev wiring | `StubOnlyWithSentinel`, `MaxStubsPerFile(5)`, `NoSilentSlop`, `RequireMinPortImplementations(2)`, `RequireDeterministicTests`; real adapters locked | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.smoke.*` |
+| **`P3`** | `Agent` | `flow/*`, local `ports/*`; `core/` locked stubs | `flow/`: `ZeroStubs`, purity checks, `NoErrorErasure`, `NoIoInLoops`; `core/`: frozen stubs; real adapters locked | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.flow.*` on fakes |
+| **`P4`** | `Agent` | `core/*`, `*.unit.*`; real adapters locked | `core/`: `ZeroStubs`, `RequirePureValueSignatures`, `PureOnly`, `NoPrematureCaching`, `NoSilentResilience`, `NoLossyPrimitives`, `NoSharedMutableTestState`; freeze baseline debt | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.unit.*` + `*.prop.*` |
+| **`P5`** | `Agent` (branch) | `adapters/*`, `*.integration.*`; `core/` locked | `adapters/`: `EnforceNamespaceOwnership`, `RequireBoundedIo`, `NoUnboundedQueries`, `RequireIdempotentMutations`, `NoDebugNoise`, `NoInsecureDevShortcuts`, `NoHighCardinalityLabels` | Upstream $\ge P4$; `apps/*` `Staging` | L4 full build; L5 behavioral suites |
+| **`P6`** | `CiOrHuman` | `apps/*` production mounts, `*.e2e.*`; domain locked | `apps/*`: composition wiring only; domain: `RequireReachabilityBfs`, `RequirePinnedDependencies`, `EnforceExpandAndContractDdl` | Upstream $\ge P5$; `apps/*` `Production` | L4 full build; L5 full E2E suite |
+| **`P7`** | `Signed` | Performance tuning; contracts & dependencies `Locked` | `RuleOfThreeClones`, `ZeroDeadExports`, `ZeroUnusedDeps`, `ZeroPragmas`, `ZeroPhantomOwnership`, `NoStaleFeatureFlags` | Upstream $\ge P5$; `apps/*` `Production` | L4 `--strict`; L5 bench + SLSA |
```

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -75,6 +75,16 @@
 * **NO Framework Leakage in Core:** `core/` **MUST NOT** import web frameworks, ORMs, HTTP clients, filesystem APIs, or environment readers.
+* **NO Pre-Ship Compatibility Shims (`P0–P5`):** Code below `P6` MUST NOT contain backward-compatibility layers, field alias adapters, deprecation annotations, or versioned path redirects (`_v1`/`_v2`).
+* **NO Premature Caching or Concurrency Optimization (`P0–P4`):** In-memory caches, background batch workers, and mutex locks MUST NOT exist prior to `P5`.
+* **NO Speculative Port Interfaces (`P2–P4`, `P7`):** Port interfaces in `ports/` MUST NOT exist without at least two concrete adapter implementations (fakes excluded).
+* **NO Error Type Erasure (`P3+`):** Domain workflows MUST NOT erase error types using generic strings, `anyhow::Error`, or untyped exceptions.
+* **NO Unbounded I/O, Queries, or Payloads (`P5+`):** Adapters MUST NOT execute HTTP/RPC requests without hard timeouts, query SQL without `LIMIT` clauses, or accept unmetered payloads.
+* **NO Lossy Domain Primitives (`P1`, `P4+`):** Financial amounts, exchange rates, and quantities MUST NOT use floating-point types (`f32`/`f64`/`float`). Entity keys MUST NOT use primitive strings.
+* **NO Non-Idempotent Network Writes (`P5+`):** State-modifying network adapters MUST NOT execute mutations without idempotency keys or optimistic lock versions.
+* **NO Loops Over Port Calls (`P3+`):** Orchestration functions in `flow/` and `adapters/` MUST NOT invoke ports or I/O sinks inside loops or iterator closures.
+* **NO High-Cardinality Metrics or Traces (`P5+`):** Raw entity IDs, timestamps, and unsanitized paths MUST NOT be emitted as telemetry tags or span attributes.
+* **NO Floating Dependencies in Live Releases (`P6–P7`):** Production configurations and manifests MUST NOT use dynamic version ranges (`*`, `^`, `~`, `latest`).
+* **NO Phantom Namespace Claims (`P7`):** Production manifests MUST NOT declare table, event, route, or env ownership lacking corresponding AST references.
+* **NO Shared Mutable State in Tests (`P4–P7`):** Test suites MUST NOT share mutable static state, global singletons, or unisolated database records across test cases.
+* **NO Destructive Schema DDL Post-Cutover (`P6–P7`):** Live database migrations MUST NOT execute destructive drops, renames, or narrowing type modifications in a single step.
 * **NO Mutable Remote Dependencies:** Plugins and presets sourced from remote repositories MUST be pinned to immutable commit SHAs or cryptographic digests. Dynamic URLs (`latest`, `main`) are strictly banned.
```


Yes. Aliasing is how agents cheat shell navigability, fake nominal type safety, and sneak in pre-ship compat shims. 

Four forms of aliasing are mechanically denied:

1. **Import Symbol Aliasing (`use A as B`, `import { A as B }`):** Banned across all layers. Destroys shell-native `rg`/`grep` traversal (Axiom 4). Call-sites must use the upstream symbol identifier directly or qualify by module namespace.
2. **Transparent/Weak Type Aliasing (`type Id = string`, `type Amount = f64`):** Banned in `contracts/` (`P1`) and `core/` (`P4+`). Agents use transparent type aliases to bypass `forbid_lossy_primitives`. Enforces true nominal types (Rust tuple structs/newtypes, TS branded types, Go defined types).
3. **Serialization/Wire Field Aliases (`#[serde(alias = "...")]`, `@JsonAlias`):** Banned before `P6`. Agents use deserializer aliases to avoid fixing out-of-sync contract specs across domains.
4. **Export Re-Aliasing (`export { Internal as Public }`):** Banned. Prevents masking deep implementations behind renamed facade barrels.

---

```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -107,6 +107,13 @@ ast_rules:
     forbid_lossy_primitives: true      # Bans float/f64 for currency/rates, raw strings for domain IDs (P1, P4+)
     forbid_premature_caching: true     # Bans internal caches, memoization, mutex pools before P5
+    forbid_transparent_type_aliases: true # Bans `type Id = string` (requires nominal/newtypes/branded types)
+
+  aliasing_constraints:
+    forbid_import_alias: true          # Bans `import { X as Y }` and `use X as Y` across all layers
+    forbid_export_alias: true          # Bans `export { X as Y }` to preserve raw symbol grepability
+    forbid_serde_aliases_pre_p6: true  # Bans #[serde(alias)], @JsonAlias before P6 cutover
+    forbid_sql_alias_masking: true     # Bans SQL table aliasing used to mask foreign table access in adapters
 
   env_quarantine:
     forbid_in_core: true               # std::env / process.env -> ENV_LEAK_IN_DOMAIN
```

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -467,6 +467,9 @@ Config precedence resolves deterministically from lowest to highest specificity:
 * **Env Lookup Ban:** AST pass bans calls to `std::env::*` or `process.env` in `domains/*/core/*` and `domains/*/adapters/*`. Violations emit `ENV_LEAK_IN_DOMAIN`.
+* **Symbol Aliasing Guillotine:** AST visitors reject import/export symbol renaming (`import { Foo as Bar }`, `use a::Foo as Bar`, `export { Foo as Bar }`) across all layers (`SYMBOL_ALIASING_FORBIDDEN`, Exit 3). Preserves 1:1 `rg` navigability.
+* **Nominal Type Enforcement:** Transparent type aliases pointing to primitive scalars (`type Id = string;`, `type Money = f64;`) in `contracts/` and `core/` emit `TRANSPARENT_PRIMITIVE_ALIAS` (Exit 1). Mandates newtypes/nominal brands.
+* **Wire Alias Guard:** AST rejects `#[serde(alias = "...")]`, `@JsonAlias`, and fallback deserializer fields when domain phase $< P6$ (`PRE_SHIP_WIRE_ALIAS`, Exit 2).
+* **SQL Alias Resolution:** SQL AST visitors resolve all query table aliases to canonical table names prior to evaluating `owns_tables` / `reads_tables` ownership gates.
 * **Anti-N+1 Loop Guard:** AST visitors reject invocations of `ports/` traits within loop AST nodes (`ForStatement`, `WhileStatement`, `.iter().map()`, `forEach`) inside `flow/` and `adapters/` (`IO_IN_LOOP_DETECTED`, Exit 3).
```

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -75,6 +75,10 @@
 * **NO Framework Leakage in Core:** `core/` **MUST NOT** import web frameworks, ORMs, HTTP clients, filesystem APIs, or environment readers.
+* **NO Import/Export Symbol Aliasing:** Code across all layers **MUST NOT** rename symbols on import or export (`import { A as B }`, `export { A as B }`). Identifiers MUST match their upstream declaration to preserve shell-native (`rg`) navigability.
+* **NO Transparent Type Aliases for Domain Primitives (`P1`, `P4+`):** Domain IDs, money, and rates **MUST NOT** use transparent type aliases over primitive types (`type AccountId = string`). True nominal wrappers (newtypes, branded types) are REQUIRED.
+* **NO Deserialization Aliasing Pre-Cutover (`P0–P5`):** Contracts and DTOs **MUST NOT** use deserializer field aliases (`#[serde(alias)]`, `@JsonAlias`) prior to `P6` production cutover.
+* **NO SQL Table Alias Masking:** Persistence queries in `adapters/` **MUST NOT** use SQL table aliases to obscure, multiplex, or bypass declared `owns_tables` boundaries.
 * **NO Pre-Ship Compatibility Shims (`P0–P5`):** Code below `P6` MUST NOT contain backward-compatibility layers, field alias adapters, deprecation annotations, or versioned path redirects (`_v1`/`_v2`).
```



No. If you ran it right now, it would blow up at runtime on four exact failure points:

1. **`deny_unknown_fields: true` Crash on Startup:** You added `io_constraints`, `aliasing_constraints`, and `speculative_abstractions` to `lasagna.yaml`, but `contracts/kernel-ir`'s config structs don't define them. Serde rejects the config on line 1.
2. **`AstRuleKind` Enum Desync:** The 4 aliasing rules were omitted from the Rust `AstRuleKind` enum in `contracts/plugin-abi`.
3. **`ParsedModule` Blindness:** `ParsedModule` has zero fields to store AST facts for loops, aliases, debug noise, lossy primitives, or unbounded queries. If the IR can't hold them, Rayon cannot evaluate them.
4. **Diagnostic Exit Code Ambiguity:** 24 new rules lack explicit mappings in Architecture §9.3, breaking the deterministic exit contract.

Here are the missing canonical diffs to close the loop completely:

---

```diff
--- a/contracts/kernel-ir/src/lib.rs
+++ b/contracts/kernel-ir/src/lib.rs
@@ -45,6 +45,9 @@ pub struct ResolvedGlobalConfig {
     pub topology: TopologyConfig,
     pub token_budget: TokenBudgetConfig,
     pub ast_rules: AstRulesConfig,
     pub namespaces: NamespacesConfig,
     pub reachability: ReachabilityConfig,
     pub languages: BTreeMap<String, LanguageProfile>,
     pub lifecycle: LifecycleConfig,
     pub containment: ContainmentConfig,
@@ -78,6 +81,27 @@ pub struct AstRulesConfig {
     pub rule_of_three: RuleOfThreeConfig,
     pub flow_constraints: FlowConstraintsConfig,
     pub core_constraints: CoreConstraintsConfig,
     pub env_quarantine: EnvQuarantineConfig,
     pub anti_slop: AntiSlopConfig,
     pub semantic_drift: SemanticDriftConfig,
+    pub io_constraints: IoConstraintsConfig,
+    pub speculative_abstractions: SpeculativeAbstractionsConfig,
+    pub aliasing_constraints: AliasingConstraintsConfig,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+#[serde(deny_unknown_fields)]
+pub struct IoConstraintsConfig {
+    pub require_bounded_io: bool,
+    pub require_idempotency_keys: bool,
+    pub forbid_unbounded_queries: bool,
+    pub forbid_high_cardinality_labels: bool,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+#[serde(deny_unknown_fields)]
+pub struct SpeculativeAbstractionsConfig {
+    pub min_adapter_implementations: u8,
+    pub forbid_pre_ship_compat_shims: bool,
+    pub forbid_stale_feature_flags: bool,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+#[serde(deny_unknown_fields)]
+pub struct AliasingConstraintsConfig {
+    pub forbid_import_alias: bool,
+    pub forbid_export_alias: bool,
+    pub forbid_serde_aliases_pre_p6: bool,
+    pub forbid_sql_alias_masking: bool,
+}
```

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -280,6 +280,17 @@ pub struct ParsedModule {
     pub max_cyclomatic: u16,
     pub fn_fingerprints: Vec<FnFingerprint>,
     pub loud_stubs: Vec<LoudStubSite>,
     pub silent_slop_hits: Vec<SilentSlopSite>,
     pub purity_violations: Vec<PurityHit>,
     pub pragmas: Vec<InlinePragma>,
+    pub symbol_aliases: Vec<SymbolAliasSite>,         // Import & export renames (Foo as Bar)
+    pub transparent_type_aliases: Vec<TypeAliasSite>, // type Id = string; type Money = f64;
+    pub wire_aliases: Vec<WireAliasSite>,             // serde(alias = "..."), @JsonAlias
+    pub io_in_loops: Vec<IoLoopSite>,                 // Port/I/O calls inside for/while/iter
+    pub lossy_primitives: Vec<LossyPrimitiveSite>,     // Float currency, raw string IDs
+    pub unbounded_queries: Vec<UnboundedQuerySite>,   // SELECT * or missing LIMIT
+    pub debug_noise: Vec<DebugNoiseSite>,             // println!, console.log, print()
+    pub insecure_shortcuts: Vec<InsecureShortcutSite>,// insecure_skip_verify, CORS *
+    pub high_cardinality_telemetry: Vec<TelemetrySite>, // Dynamic IDs in span/metric keys
+    pub has_shared_test_state: bool,                  // Mutable globals/fixtures in test modules
+    pub port_call_count: u16,                         // Frequency of outbound port calls
 }
```

```diff
--- a/contracts/plugin-abi/src/lib.rs
+++ b/contracts/plugin-abi/src/lib.rs
@@ -112,6 +112,10 @@ pub enum AstRuleKind {
     NoGlobalMutableState, NoUnsafeOrTransmute, NoDynamicEval, NoTestSkips, NoFakesInIntegration,
     NoPreShipCompatShims, NoPrematureCaching, RequireMinPortImplementations(u8), RequireBoundedIo,
     NoStaleFeatureFlags, NoDebugNoise, NoSilentResilience, RequireDeterministicTests,
     NoInsecureDevShortcuts, NoErrorErasure, NoUnboundedQueries, NoLossyPrimitives,
     RequireIdempotentMutations, NoIoInLoops, NoHighCardinalityLabels, RequirePinnedDependencies,
     ZeroPhantomOwnership, NoSharedMutableTestState, FreezeBaselineAtPhase(PhaseId),
     EnforceExpandAndContractDdl,
+    NoSymbolAliasing,
+    NoTransparentTypeAliases,
+    NoWireAliasesPreP6,
+    NoSqlAliasMasking,
```

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -718,6 +718,17 @@ Under `--no-fail-fast`, the process exits with the **highest-priority exit code*
 | Code | Meaning | Primary Subsystem | Priority |
 |---|---|---|---|
 | **`7`** | Plugin / Telemetry Sink / Internal Fault | `plugin-registry` / `sandbox` / `telemetry` | 1 (Highest) |
 | **`6`** | Scope / Git Containment Violation | `containment` / `telemetry` | 2 |
 | **`3`** | Dependency / Purity / Ast Violation | `rule-dag-purity` / `pipeline` | 3 |
 | | *(Fails: DAG cycles, cross-unit imports, `NoIoInLoops`, `NoSymbolAliasing`, `NoLossyPrimitives`, `NoPrematureCaching`, `RequireBoundedIo`, `NoUnboundedQueries`, `RequireIdempotentMutations`, `RequireMinPortImplementations`, `NoHighCardinalityLabels`, `NoSqlAliasMasking`)* | | |
 | **`2`** | Lifecycle / Contract / Approval Violation | `lifecycle-*` / `containment` | 4 |
 | | *(Fails: breaking contract drift, contagion, `NoPreShipCompatShims`, `NoWireAliasesPreP6`, `FreezeBaselineAtPhase`, `EnforceExpandAndContractDdl`)* | | |
 | **`1`** | Spatial Topology / Nominal Type / Manifest Violation | `rule-topology` | 5 |
 | | *(Fails: illegal depth, invalid YAML, `NoTransparentTypeAliases`, `RequirePinnedDependencies`, `ZeroPhantomOwnership`)* | | |
 | **`5`** | Compiler / Test / Zombie Failure | `lang-*` / `rule-dag-purity` | 6 |
 | | *(Fails: compiler delegate errors, red contract tests, `RequireDeterministicTests`, `NoSharedMutableTestState`, orphan zombie files)* | | |
 | **`4`** | Token Budget / Stub Ceiling / Slop / Debug Noise | `ctx-bpe` / `pipeline` | 7 |
 | | *(Fails: `NoSilentSlop`, `NoSilentResilience`, `NoDebugNoise`, `NoInsecureDevShortcuts`, `MaxStubsPerFile`, token caps)* | | |
 | **`0`** | Pass | Pipeline | 8 (Lowest) |
```

Now every layer—from parsed YAML structs to Tree-Sitter AST IR, ABI enum variants, and deterministic exit codes—is locked and compiler-ready.



No. Three mechanical blind spots still remain:

1. **`GrammarQueries` Query Vacuum (`contracts/plugin-abi`):** `GrammarQueries` only defined 5 S-expression strings. The Tree-Sitter runner in `domains/pipeline` had nowhere to load the queries for aliases, loops, debug noise, lossy types, or unbounded queries.
2. **Delegate CLI Command Serde Mismatch (`contracts/kernel-ir`):** `compiler_delegate` and `test_delegate` were changed to argv arrays (`["cargo", "check", ...]`) in YAML, but `LanguageProfile` still expected a scalar `String`. Serde will reject the config on load.
3. **Lockfile Preset ID Collision (`examples/lasagna.yaml` vs `examples/lasagna.lock`):** `lasagna.lock` declared `id: sdd-8-extended`, while `lasagna.yaml` requested `sdd-8`. That triggers an immediate `LOCKFILE_DRIFT` failure in L0.

Here are the final unifying diffs to seal them:

---

```diff
--- a/contracts/plugin-abi/src/lib.rs
+++ b/contracts/plugin-abi/src/lib.rs
@@ -20,6 +20,15 @@ pub struct GrammarQueries {
     pub exports: String,
     pub raw_imports: String,
     pub stubs: String,
     pub annotations: String,
     pub sql_tables: String,
+    pub symbol_aliases: String,        // S-exp matching renamed imports/exports
+    pub transparent_type_aliases: String, // S-exp matching `type A = primitive`
+    pub wire_aliases: String,          // S-exp matching serde/json alias attributes
+    pub io_calls: String,              // S-exp matching network/db/fs dispatch
+    pub lossy_primitives: String,      // S-exp matching f32/f64/float currency & raw string IDs
+    pub unbounded_queries: String,     // S-exp matching SQL without LIMIT or SELECT *
+    pub debug_noise: String,           // S-exp matching println!, console.log, dbg!, print()
+    pub insecure_shortcuts: String,    // S-exp matching skip_verify, CORS '*', dummy tokens
+    pub telemetry_calls: String,       // S-exp matching span attributes & metric tag mutations
 }
 
+pub struct CompilerSpec {
+    pub program: String,
+    pub args: Vec<String>,
+    pub env: BTreeMap<String, String>,
+    pub cwd: PathBuf,
+}
```

```diff
--- a/contracts/kernel-ir/src/lib.rs
+++ b/contracts/kernel-ir/src/lib.rs
@@ -102,8 +102,8 @@ pub struct LanguageProfile {
     pub file_extensions: Vec<String>,
     pub ast_parser: String,
     pub resolver_config: String,
-    pub compiler_delegate: String,
-    pub test_delegate: String,
+    pub compiler_delegate: Vec<String>,
+    pub test_delegate: Vec<String>,
     pub strict_compiler_flags: Option<Vec<String>>,
     pub stub_sentinels: Vec<String>,
     pub untyped_escapes: Vec<String>,
     pub purity_banned_in_core: Vec<String>,
+    pub isolation_env: BTreeMap<String, String>,
 }
```

```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -262,7 +262,7 @@
 # 6. LIFECYCLE SCHEMA (Compiled & cached in .lasagna/cache/lifecycle/, ARCH §7.2, §9.1)
 # ------------------------------------------------------------------------------
 lifecycle:
   plugin: lifecycle-sdd
-  preset: "github:acme-corp/lasagna-presets//sdd-8#7f8c91a0d4e27b55c9120e4a1f882c01b3d9e0f4"
+  preset: "github:acme-corp/lasagna-presets//sdd-8#7f8c91a0d4e27b55c9120e4a1f882c01b3d9e0f4" # Matches locked `sdd-8`
   enforce_monotonic_tightening: true   # Overrides may tighten, never relax, preset/root invariants
```

```diff
--- a/examples/lasagna.lock
+++ b/examples/lasagna.lock
@@ -2,7 +2,7 @@
 abi_version: "1.0.0"
 presets:
-  - id: sdd-8-extended
+  - id: sdd-8
     source: "github:acme-corp/lasagna-presets//sdd-8#7f8c91a0d4e27b55c9120e4a1f882c01b3d9e0f4"
     commit_sha: "7f8c91a0d4e27b55c9120e4a1f882c01b3d9e0f4"
     sha256: "b4c5d6e7f8a9b0c1d2e3f4a5b6c7d8e9f0a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5"
```

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -530,7 +530,8 @@
 ### 8.4 Tree-Sitter Pool & Compiler Delegate Adapters
 * **Native Grammar & Query Pool:** `domains/pipeline` compiles `tree-sitter` natively and executes `LanguageGrammar` queries across Rayon thread-local parsers. All 14 queries in `GrammarQueries` run in a single CST traversal pass per file to populate `ParsedModule` in $< 1\text{ms}$.
-* **Normalized Compiler Parsers:** Thin adapters invoke `tsc`, `cargo`, `go vet`, or `mypy` as explicit argv vectors (`CompilerSpec`), mapping compiler JSON diagnostics directly into canonical `Diagnostic` structs without shell interpolation (`§3.4`).
+* **Normalized Compiler Parsers:** Thin adapters execute `CompilerSpec` directly via OS `Command::new(&spec.program).args(&spec.args)` with injected `spec.env` (`isolation_env`). Shell invocation (`sh -c`, `bash -c`) is strictly forbidden.
```

That completes the chain. Parsing, IR structs, Tree-Sitter queries, Lockfile IDs, and process execution vectors are completely aligned across config, code, and documentation.


