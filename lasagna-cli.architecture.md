
# `lasagna-cli.architecture.md` — System & Implementation Specification
**Version:** 1.0-draft  
**Implements:** `lasagna.whitepaper.md` (referenced inline as `[WP §X.Y]`)  
**Target Artifact:** `lasagna` (single static binary + native MCP server)

---

## 0. System Mandate, SLAs & Adversarial Threat Model

### 0.1 Mandate & Zero-Runtime Contract
`lasagna` is the mechanical enforcement kernel specified in `[WP §8.4]`. It operates strictly at dev-time and CI-time (`[WP §0.3]`, `[WP §8.1]`), executing:
1. Fast-path containment and cleanup (`sweep`).
2. Fail-fast 7-stage (L0–L6) verification pipeline with AST clone detection and slop rejection (`[WP §8.3]`).
3. Lifecycle state transitions (`promote`, `demote`, `contract-diff`) (`[WP §5]`).
4. Strict namespace isolation (`tables`, `cache`, `events`, `routes`, `env`).
5. Token-budgeted context packing (`ctx`, `bloat`) (`[WP §6.2]`).
6. Plugin-first dynamic command and rule dispatch (`[WP §8.4]`).
7. Granular kernel observability, BLAKE3-chained audit logging, and SLSA/in-toto phase attestation (`audit`).

### 0.2 Latency & Resource SLAs
Agentic harnesses invoke `check` synchronously inside tight tool-call loops. Latency budgets are hard architectural constraints:

| Operation | Workload Baseline | Hard Latency SLA | Peak RSS |
|---|---|---|---|
| Fail-Fast Layers L0–L2 (`check`) | 50k LOC repo | `< 20 ms` | `< 30 MB` |
| Layer 3 AST pass (warm cache) | 50k LOC repo, 5 dirty files | `< 50 ms` | `< 40 MB` |
| Layer 3 AST pass (cold cache) | 50k LOC repo | `< 250 ms` | `< 60 MB` |
| `ctx <domain>` serialization | 12k token slice | `< 35 ms` | `< 20 MB` |

### 0.3 Agentic Threat Model
Autonomous agents routinely attempt accidental or heuristic bypasses during error-recovery loops (`[WP §1.5]`, `[WP §6.5]`). The CLI treats all agent inputs and workspace writes as **untrusted**:

| Threat Vector | Failure Mode | Mechanical Mitigation |
|---|---|---|
| **Path Traversal, Symlinks & Case Collisions** | Agent creates symlinks/hardlinks outside scope or case-colliding filenames (`Utils.ts`). | Layer 1 rejects all symlinks/hardlinks and case collisions; Layer 6 validates canonical dirty paths against repo root and `--scope`. |
| **Host Sandbox & Process Escapes** | Agent invokes `bash` to access `/etc`, execute raw sockets, or alter host environment. | Out of scope for `lasagna`. Kernel delegates host containment, file isolation outside the repo tree, and network blocks to external hypervisors/containers (Docker, Seatbelt, Landlock). `lasagna` strictly isolates repo tree and internal plugin executions. |
| **Control-Plane, Cache & Baseline Tampering** | Agent edits `lasagna.yaml`, `AGENT.md`, `.lasagna/plugins.idx`, `.lasagna/cache/*`, `.lasagna/baseline.json`, or runs `baseline init` to mask new errors. | Layer 0 (`<2ms`) rejects `.lasagna/**` and `lasagna.*` tampering before deserializing caches/indexes; `baseline init` requires `Signed`; Layer 6 enforces `hard_control_locks` including non-fenced `AGENT.md`/`AGENTS.md`. |
| **Control-Plane, Cache & Baseline Tampering** | Agent edits `lasagna.yaml`, `manifest.yaml`, build manifests (`Cargo.toml`), `AGENT.md`, `.lasagna/*`, or `.lasagna/baseline.json` to cheat checks. | Layer 0 (`<2ms`) checks active worktree against immutable branch head anchor; immediately rejects any `hard_control_locks` tamper with Exit 6 before running L1–L5. |
| **Self-Certification Bypass** | Unauthenticated process invokes `lasagna promote` on cutover gates. | `approval: Signed` requires cryptographic proof matching `.lasagna/allowed_signers` (FIDO2/Touch ID key or CI OIDC). |
| **Unchecked Demotion / Wipe** | Local caller demotes domain or runs `demote --restore` to wipe code without trace. | `demote` enforces `max(current.approval, target.approval)`, requires `--reason`, snapshots `pre_restore_diff_hash`, and requires `--sign` if target phase requires `Signed`. |
| **Locked Contract Bypass** | Agent modifies `contracts/B/*` while assigned to `payment`, or alters contract under `AdditiveContractOnly` or `Locked` write rules. | `--scope` diff lock + `contract-diff` AST comparator rejects unauthorized contract edits without `--allow-contract-change`. |
| **Shell Redirection Escape** | Process writes rogue files using raw `bash` (`cat <<EOF`, `sed`, `tee`). | Post-task `lasagna check --scope <domain>` inspects `git status --porcelain`; `sweep` auto-reverts out-of-scope and boundary mutations (`[WP §6.5]`). |
| **Hostile / Buggy Plugin** | Third-party `rule-*` plugin reads `.env` secrets, mutates files, or enters an infinite loop. | Default-deny capability sandbox, absolute binary path resolution, `env_scrub`, WASM fuel limits, and subprocess `SIGKILL` timeouts (`§7.4–7.5`). |
| **Floating Remote Dependency Injection** | Dynamic branch tag (`@main`) mutates upstream plugin or preset behind CI's back. | Strict URI parser rejects mutable refs; requires 40-char commit SHA or HTTPS SHA-256; verification runs strictly offline (`§7.3`). |
| **Legacy Strangler Bypass** | Agent creates new files inside `legacy_paths` (`legacy/**`) to bypass AST purity, token caps, or contract locks. | Layer 1 diff inspection compares git untracked/added files against `legacy_paths`; emits `LEGACY_EXPANSION_FORBIDDEN` (Exit 1); `sweep` auto-quarantines additions. |
| **Namespace Hijacking** | Domain modifies foreign DB table, cache prefix, or route without declared ownership. | Mechanical verification of `owns_*` in `manifest.yaml` against parsed AST literals (`§5.3`). |
| **Silent Slop Insertion** | Agent inserts empty catch blocks or dummy returns (`return true`) to pass stub checks. | `AstRuleKind::NoSilentSlop` AST inspection immediately exits with code `4` (`§5.4`). |
| **Audit Log Tampering** | Process deletes/truncates gitignored `.lasagna/audit/events.jsonl`. | BLAKE3 chain anchored by OS-keyring/CI-HMAC `.lasagna/audit/head.sig` + rotation bridge hashes + synchronous out-of-band SIEM flush (`§3.4`, `§6.5`). |
| **Forged Phase Approval** | Unsigned process fabricates promotion to cutover gates (`P1`, `P6`, `P7`). | `ApprovalPolicy::Signed` strictly requires hardware-touched SSH signature or CI OIDC signature over `in-toto` provenance (`§9.2`). |
| **Telemetry Secret Leak** | AST diagnostic snippets or CLI args export credentials to external SIEM/OTLP sinks. | Pure `Redactor` scrubs workspace `owns_env` keys, credential regexes, and non-exempt high-entropy literals prior to disk write or sink serialization (`§6.5`). |

---

## 1. Reference Tech Stack & Crate Selection

### 1.1 Runtime Rationale
`lasagna` is implemented in **Rust** compiled to a single static binary:
* **Sub-10ms Cold Start:** Eliminates Node/Python VM boot latency (~80–150ms) for ultra-fast L1–L2 CLI checks and State Footer rendering.
* **Zero-Copy C-FFI & Concurrency:** Native `tree-sitter` C bindings paired with `rayon` work-stealing across CPU cores without GIL/GC pauses.
* **Embedded Sandbox:** `wasmtime` executes untrusted `.wasm` plugins in-process with deterministic memory/CPU bounds.

### 1.2 Core Dependency Matrix

| Crate | Subsystem | Selection Rationale |
|---|---|---|
| `clap` (v4, derive) | `apps/cli` | Supports `allow_external_subcommands` for dynamic `cmd-*` plugin dispatch (`§4.2`). |
| `ignore` | `domains/pipeline` | `.gitignore`-aware parallel directory traversal matching `rg` semantics (`[WP §6.4]`). |
| `rayon` | `domains/pipeline` | Deterministic data-parallel parsing across modules in Layer 3. |
| `tree-sitter` | `domains/pipeline` | Native CST parsing executing `LanguagePlugin` grammars across worker threads. |
| `petgraph` | `plugins/rule-dag-purity` | Native Tarjan SCC cycle detection and BFS reachability for zombie-file pruning. |
| `tiktoken-rs` | `plugins/ctx-bpe` | Exact `cl100k_base`/`o200k_base` BPE counting (`[WP §6.3]`). |
| `wasmtime` | `domains/sandbox` | WASI-compliant WASM runtime with fuel metering for fast-path plugins (`§7.5`). |
| `blake3` + `bincode` | `platform/cache` | High-throughput content hashing and zero-alloc binary IR deserialization. |
| `serde_yml` + `serde_json` | `contracts/kernel-ir` | Control-plane YAML parsing (`lasagna.yaml`, `manifest.yaml`) and `agent-json` / JSON-RPC wire protocols. |
| `minijinja` | `plugins/cmd-scaffolder` | Lightweight Jinja2-compatible embedded templates for `init` presets and `add domain`. |
| `opentelemetry` + `opentelemetry-otlp` | `platform/telemetry` | W3C `traceparent` propagation and `OTLP` gRPC/HTTP export across CLI, MCP, plugins, and compiler delegates. |
| `uuid` (v7) | `platform/telemetry` | Time-ordered monotonic `event_id` generation for audit ledger sequencing. |

*Note on Git Operations:* Read-only status/diff inspection and phase tagging/worktrees delegate directly to system `git` subprocesses to guarantee 100% parity with user `.gitconfig`, worktrees, and signed commits.

---

## 2. `lasagna-cli` Project Structure (Self-Hosted LASAGNA Topology)

`lasagna-cli` conforms to `[WP §3]` and compiles as a multi-crate **Cargo Workspace**. Each domain crate declares `[lib] path = "lib.rs"` in its `Cargo.toml`, eliminating Cargo's default `src/` nesting tier.

### 2.1 Full Repository Tree

```text
lasagna-cli/
├── Cargo.toml                   # Workspace root & shared dependency versions
├── lasagna.yaml                 # Budgets, topology.units.extensions: plugins, hybrid/consumer rules
├── infra/                       # Workspace container & deployment specs
├── REPO_MAP.md                  # Auto-generated workspace index
├── AGENTS.md                    # Root agent instructions
│
├── contracts/                   # Single canonical ABI & IR crates (zero domain logic)
│   ├── kernel-ir/               # Pure data: WorkspaceSnapshot, ParsedModule, LifecycleSchema, CapabilitySpec, IR
│   └── plugin-abi/              # Traits & RPC: 6 hook traits (LanguagePlugin, RulePlugin...), JSON-RPC wire types
│
├── apps/
│   ├── cli/
│   │   ├── Cargo.toml
│   │   ├── main.rs              # Thin CLI entry & clap external subcommand router
│   │   └── bootstrap.rs         # Registers static built-in plugins + initializes kernel
│   └── mcp-server/
│       ├── Cargo.toml
│       └── main.rs
│
├── domains/                     # Lean microkernel units (kind: kernel)
│   ├── pipeline/                # L1–L6 fail-fast orchestrator, rayon pool, native tree-sitter host
│   ├── plugin-registry/         # Discovery, .lasagna/plugins.idx, SHA-256/ABI verification, dispatch
│   ├── sandbox/                 # Default-deny capability guard, wasmtime fuel, batch JSON-RPC stdio
│   └── containment/             # Git scope diff guard, worktree sweep, atomic promote/demote anchors
│
├── plugins/                     # First-class built-in plugins (kind: plugin, contract_mode: consumer)
│   ├── lang-typescript/         # Grammar + .scm queries + tsconfig resolver + tsc delegate
│   ├── lang-rust/               # Grammar + .scm queries + Cargo resolver + cargo delegate
│   ├── lang-go/                 # Grammar + .scm queries + go.mod resolver + go vet delegate
│   ├── lang-python/             # Grammar + .scm queries + package resolver + mypy delegate
│   ├── lifecycle-sdd/           # Default P0–P7 LifecycleSchema + transition planner
│   ├── rule-topology/           # Whitelist FS, depth<=3, banned stems, 3-tier config cascade
│   ├── rule-dag-purity/         # Tarjan SCC, cross-domain check, Rule-of-3 clones, BFS zombies, contract-diff
│   ├── ctx-bpe/                 # tiktoken BPE counter, signature stripper, bloat profiler
│   ├── sync-harnesses/          # AGENTS.md fenced block injector
│   └── cmd-scaffolder/          # init, preset, add domain/contract, codegen, REPO_MAP.md generator
│
└── platform/
    ├── cache/                   # blake3 + bincode incremental IR store (.lasagna/cache/)
    └── telemetry/               # OTLP tracer, OCSF/CEF/Syslog SIEM sinks, SARIF 2.1.0 taxonomies, SLSA/in-toto attestor, BLAKE3 audit ledger, redactor
```

### 2.2 Internal Dependency DAG
Compile-time Cargo workspace dependencies enforce `[WP §4.1]`. **Kernel domains (`domains/*`) and plugins (`plugins/*`) have zero direct dependencies on each other**; all data and hook invocations flow exclusively through `contracts/*` orchestrated by `apps/*` and `domains/pipeline`:

```text
  apps/* (bootstrap + transport)
    ├──▶ domains/* (kernel orchestration)
    └──▶ plugins/* (static built-in registration)
            │
            ▼ (zero domain-to-domain or plugin-to-plugin edges)
      domains/*, plugins/* ──▶ contracts/plugin-abi ──▶ contracts/kernel-ir
```

* **Compile-Time Boundary Guarantee:** Because `domains/containment/Cargo.toml` does not import `domains/pipeline`, and `plugins/lang-rust` cannot import `plugins/rule-dag-purity`, cross-unit leakage is physically rejected by `rustc` before `lasagna check` runs.

### 2.3 Intra-Domain Layer Mapping
Kernel domains under `domains/<name>/` use `[WP §3.2]`, while built-in extensions under `plugins/<name>/` use the lean `allowed_layers: [core, assets, tests]` preset:

```text
domains/containment/
├── Cargo.toml          # Depends strictly on `contracts/kernel-ir` and `contracts/plugin-abi`
├── manifest.yaml       # id: containment | kind: kernel | phase: P5
├── AGENT.md            # <= 600 tokens operational spec
├── lib.rs              # Exports `pub mod flow;` and `pub mod adapters;` (core, ports remain crate-private)
├── ports/              # containment.ports.rs (AnchorStorePort, WorktreePort)
├── flow/               # promote.rs, demote.rs, sweep.rs
├── core/               # scope_guard.rs, quarantine.rs (pure)
├── adapters/           # git_anchor.rs, git_worktree.rs
└── tests/              # scope.test.rs, promote.test.rs

plugins/lang-rust/
├── Cargo.toml          # Depends strictly on `contracts/plugin-abi` and `contracts/kernel-ir`
├── manifest.yaml       # id: lang-rust | kind: plugin | contract_mode: consumer | implements: contracts/plugin-abi
├── lib.rs              # Exports `LangRustPlugin` implementing `LanguagePlugin`
├── core/               # Cargo.toml workspace resolver & compiler JSON diagnostic mapper
├── assets/             # rust.scm (exports, raw_imports, stubs, sql_tables)
└── tests/              # resolver.test.rs
```

* **Visibility Enforcement:** `domains/*/lib.rs` exports `pub mod flow;` and `pub mod adapters;` (`core` and `ports` remain crate-private). `plugins/*/lib.rs` exports only its `Plugin` trait implementation struct.

## 3. Canonical Domain Model & Intermediate Representation (IR)

All data structures in `contracts/kernel-ir` are pure, serializable (`serde`, `bincode`), and shared across kernel domains and plugins (`§2.2`).

### 3.1 `WorkspaceSnapshot`
Constructed by `domains/pipeline` prior to L1 execution:

```rust
pub struct WorkspaceSnapshot {
    pub version: String,
    pub schema_version: u32,
    pub repo_root: PathBuf,
    pub config: ResolvedGlobalConfig,
    pub auxiliary_paths: Vec<PathBuf>,
    pub legacy_paths: Vec<PathBuf>,
    pub lifecycle_schema: LifecycleSchema,
    pub resolver_configs_hash: [u8; 32], // Hash of tsconfig.json, Cargo.toml, go.mod, pyproject.toml
    pub external_contracts_hash: [u8; 32], // Aggregate blake3 digest of all files in external_roots
    pub external_roots: BTreeMap<String, PathBuf>, // Resolved canonical sibling contract roots
    pub units: BTreeMap<UnitId, UnitState>,
    pub contracts: BTreeMap<ContractId, ContractState>,
    pub locked_presets: BTreeMap<String, LockedPreset>,
    pub locked_plugins: BTreeMap<String, LockedPlugin>,
    pub unmapped_files: Vec<PathBuf>, // Immediate Layer 1 failure if non-empty
}

pub enum SourceUri {
    GitHub { org: String, repo: String, subpath: Option<PathBuf>, commit_sha: [u8; 20] },
    GitHttps { url: String, subpath: Option<PathBuf>, commit_sha: [u8; 20] },
    Https { url: String, sha256: [u8; 32] },
    Local { path: PathBuf },
}

pub struct LockedPreset {
    pub id: String,
    pub source: SourceUri,
    pub sha256: [u8; 32],
}

pub struct LockedPlugin {
    pub id: String,
    pub source: SourceUri,
    pub runtime: PluginRuntimeMode, // Wasm | Stdio
    pub sha256: [u8; 32],
    pub commit_sha: Option<String>,
    pub hooks: Vec<PluginHookKind>,
    pub capabilities: CapabilitySpec,
    pub platform_binaries: Option<BTreeMap<String, PlatformArtifact>>, // Mandatory if Stdio + Remote
}

pub struct ControlFiles {
    pub agent_md_path: PathBuf,
    pub agent_md_bytes: u64,
    pub has_negative_invariants: bool, // Verifies `## Negative Invariants` heading presence
}

pub struct UnitId(pub String);

pub struct UnitState {
    pub id: UnitId,
    pub kind: UnitKind,
    pub phase: PhaseId,
    pub manifest: Option<DomainManifest>,
    pub root_dir: PathBuf,
    pub layers: BTreeMap<LayerKind, Vec<PathBuf>>,
    pub root_files: Vec<PathBuf>,
    pub control_files: Option<ControlFiles>,
    pub topology_mode: TopologyLayout,
}

pub enum UnitKind { Domain, Kernel, Plugin, Contract, App, Platform, Package, Infra }
pub enum LayerKind {
    Flow, Core, Ports, Adapters, Assets, Tests,
    Idl, Gen, Routes, Workers, Wiring, Manifests, Charts,
}
/// Canonicalized at parse time (`contracts/foo` -> `contracts.foo`) so `implements` and `depends_on` share keys.
pub struct ContractId(pub String);
pub enum ContractMode { Owned, Consumer }
pub enum ContractTopologyMode { ConsumerDriven, HubAndSpoke, DomainFederated }
pub enum DiscoveryMode { Static, Dynamic, Hybrid }
pub struct ReachabilitySpec {
    pub discovery: DiscoveryMode,
    pub entrypoint: Option<PathBuf>,
}

pub struct ContractState {
    pub id: ContractId,
    pub owner_domain: DomainId,
    pub topology_mode: ContractTopologyMode,
    pub max_dependents: Option<u32>,
    pub external_root: Option<String>, // Present when resolved from `reachability.external_roots`
    pub version: String,             // e.g. "v1", "v2"
    pub content_hash: [u8; 32],      // blake3 hash of exported types/constants
    pub abi_hash: [u8; 32],          // Structural hash of breaking public signatures only
    pub exported_types: Vec<ExportedSymbol>,
    pub constants: Vec<ExportedConstant>,
    pub phase: PhaseId,              // P1 Author | P2 Additive | P3-P5 Locked | P6-P7 Immutable
}

pub enum TopologyLayout {
    Flat,
    Dir,
    Hybrid(BTreeMap<LayerKind, LayoutStyle>),
}

pub enum LayoutStyle { Flat, Dir }
pub enum LayoutOverride { Uniform(LayoutStyle), PerLayer(BTreeMap<LayerKind, LayoutStyle>) }

pub struct ContractEpochPin {
    pub contract_id: ContractId,
    pub external_root: Option<String>, // Matches `reachability.external_roots` alias when external
    pub pinned_abi_hash: [u8; 32],   // Evaluated over breaking exported signatures only
    pub min_phase: Option<PhaseId>,  // Overrides PhaseSpec.quarantine.min_upstream_rank per edge
}

pub struct SlicePhaseSpec {
    pub phase: PhaseId,
    pub paths: Vec<PathBuf>,
    pub phase_anchors: BTreeMap<PhaseId, String>,
}

pub struct TokenBudgetOverride {
    pub per_file: Option<u32>,
    pub agent_spec: Option<u32>,
}

pub struct LayerCapSpec {
    pub max_loc_per_unit: Option<u32>,
    pub max_files_per_layer: Option<u16>,
}

pub struct DomainManifest {
    pub id: DomainId,
    pub language: String,
    pub kind: UnitKind,
    pub phase_parity: Option<PhaseParityMode>, // Overrides global config (monotonic tighten only)
    pub contract_mode: ContractMode,
    pub implements: Option<ContractId>,
    pub reachability: ReachabilitySpec,
    pub allowed_layers: Option<Vec<LayerKind>>,
    pub layout: Option<LayoutOverride>,
    pub phase: PhaseId,
    // Serde: All collections below default to empty when omitted (e.g. plugins / kernels)
    pub slices: BTreeMap<String, SlicePhaseSpec>,            // #[serde(default)]
    pub token_budget: Option<TokenBudgetOverride>,
    pub layer_caps: Option<LayerCapSpec>,
    pub owns: Vec<String>,                                  // #[serde(default)]
    pub owns_tables: Vec<String>,                           // #[serde(default)]
    pub reads_tables: Vec<String>,                          // #[serde(default)]
    pub owns_cache_prefixes: Vec<String>,                   // #[serde(default)]
    pub owns_events: Vec<String>,                           // #[serde(default)]
    pub subscribes_events: Vec<String>,                     // #[serde(default)]
    pub owns_routes: Vec<String>,                           // #[serde(default)]
    pub owns_env: Vec<String>,                              // #[serde(default)]
    pub depends_on: Vec<ContractEpochPin>,                  // #[serde(default)]
    pub quarantined_fakes: BTreeMap<ContractId, PathBuf>,   // #[serde(default)]
    pub phase_anchors: BTreeMap<PhaseId, String>,           // #[serde(default)]
}

pub struct RawImport {
    pub specifier: String,            // Unresolved module path/alias extracted from CST
    pub imported_symbols: Vec<String>,
    pub span: LineColSpan,
}

pub struct ImportEdge {
    pub src_file: PathBuf,
    pub dst_file: PathBuf,
    pub dst_domain: Option<DomainId>,
    pub dst_layer: Option<LayerKind>,
}

pub struct ResolvedGlobalConfig {
    pub topology: TopologyConfig,
    pub token_budget: TokenBudgetConfig,
    pub ast_rules: AstRulesConfig,
    pub namespaces: NamespacesConfig,
    pub reachability: ReachabilityConfig,
    pub languages: BTreeMap<String, LanguageProfile>,
    pub lifecycle: LifecycleConfig,
    pub containment: ContainmentConfig,
    pub plugins: PluginsConfig,
    pub pipeline: PipelineConfig,
    pub platform: PlatformConfig,
    pub telemetry: TelemetryConfig,
    pub reporting: ReportingConfig,
}

pub struct UnitRootRule {
    pub kind: Option<UnitKind>,
    pub from_manifest: bool,
}

pub struct TopologyConfig {
    pub max_depth: u32,
    pub enforce_strict_whitelist: bool,
    pub reject_zero_loc_files: bool, // 0 LOC files fail L1 with ZERO_LOC_FILE_FORBIDDEN
    pub banned_filenames: Vec<String>, // Explicitly bans [".gitkeep"]
    pub reject_symlinks_and_hardlinks: SymlinkConfig,
    pub root_allowlist: Vec<String>,
    pub auxiliary_paths: Vec<String>,
    pub legacy_paths: Vec<String>,
    pub flat_max_loc: u32,
    pub dir_required_loc: u32,
    pub max_loc_per_unit: u32,
    pub max_files_per_layer: u32,
    pub reject_empty_layers: bool,
    pub file_limits: FileLimitsConfig,
    pub naming: NamingConfig,
    pub defaults: BTreeMap<String, UnitDefaultConfig>,
    pub banned_stems: Vec<String>,
    pub unit_roots: BTreeMap<String, UnitRootRule>,
}

pub struct ReachabilityConfig {
    pub production_unit_kinds: Vec<UnitKind>, // Defaults to [App, Contract]
    pub extra_production_roots: Vec<String>,  // e.g. ["legacy/**"]
    pub test_roots: Vec<String>,
    pub honor_dynamic_entrypoints: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportingConfig {
    pub output: Option<String>,          // None => stdout; Some("-") == stdout explicit
    pub output_dir: PathBuf,             // default .lasagna/reports
    pub filename_template: String,       // {command} {scope} {trace_id} {phase} {timestamp} {ext}
    pub atomic_write: bool,
    pub create_parent_dirs: bool,
    pub max_bytes: u64,
    pub allow_out_of_scope: bool,
    pub pagination: PaginationConfig,
    pub state_footer: StateFooterSink,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PhaseParityMode {
    Sliceable = 0,
    Hybrid = 1,
    FullDomain = 2,
}

pub struct LifecycleConfig {
    pub plugin: String,
    pub preset: String,
    pub enforce_monotonic_tightening: bool,
    pub phase_parity: PhaseParityMode,
    pub hybrid_locked_layers: Vec<LayerKind>,
    pub promote_requires_full_completion: bool,
    pub inherit_lower_phase_rules: bool,
    pub phase_overrides: BTreeMap<PhaseId, PhaseSpecDelta>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaginationConfig {
    pub default_page_size: u32,
    pub max_page_size: u32,
    pub bypass_on_file_output: bool,
    pub bypass_for_sarif: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReportFormat { Tty, AgentJson, Sarif }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StateFooterSink { Auto, Stdout, Stderr }
// None is unrepresentable — §6.1 footer invariant is enforced at the type boundary.

pub struct AstRulesConfig {
    pub rule_of_three: RuleOfThreeConfig,
    pub flow_constraints: FlowConstraintsConfig,
    pub core_constraints: CoreConstraintsConfig,
    pub env_quarantine: EnvQuarantineConfig,
    pub anti_slop: AntiSlopConfig,
    pub semantic_drift: SemanticDriftConfig,
    pub io_constraints: IoConstraintsConfig,
    pub speculative_abstractions: SpeculativeAbstractionsConfig,
    pub aliasing_constraints: AliasingConstraintsConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleOfThreeConfig {
    pub enabled: bool,
    pub scope_layer: LayerKind,
    pub min_domains: u32,
    pub min_ast_nodes: u32,
    pub non_error_default_action: RuleAction, // Warn | Error
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IoConstraintsConfig {
    pub require_bounded_io: bool,
    pub require_idempotency_keys: bool,
    pub forbid_unbounded_queries: bool,
    pub forbid_high_cardinality_labels: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpeculativeAbstractionsConfig {
    pub min_adapter_implementations: u8,
    pub forbid_pre_ship_compat_shims: bool,
    pub forbid_stale_feature_flags: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AliasingConstraintsConfig {
    pub forbid_import_alias: bool,
    pub forbid_export_alias: bool,
    pub forbid_wire_aliases: bool,
    pub forbid_sql_alias_masking: bool,
}

// Canonical Pure Lifecycle & Capability IR (Moved to kernel-ir to prevent crate dependency cycle)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LifecycleSchema {
    pub plugin_id: String,
    pub initial_phase: PhaseId,
    pub phases: Vec<PhaseSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhaseSpec {
    pub id: PhaseId,
    pub rank: u32,
    pub allowed_next: Vec<PhaseId>,
    pub approval: ApprovalPolicy, // Auto | Signed
    pub escalate_signed_if: Vec<ApprovalEscalationTrigger>,
    pub write_rules: Vec<WriteRule>,
    pub ast_rules: Vec<(LayerGlob, AstRuleKind)>,
    pub lexical_bans: Vec<(LayerGlob, Vec<String>)>,
    pub quarantine: QuarantineSpec,
    pub ci_plan: CiPhasePlan,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApprovalPolicy {
    Auto,
    Signed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WriteRule {
    pub target: String,
    pub access: WriteAccess,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilitySpec {
    pub fs_read: Vec<String>,
    pub fs_write: Vec<String>,
    pub exec: Vec<String>,
    pub net: bool,
}

pub struct LanguageProfile {
    pub token_multiplier: f32,
    pub file_extensions: Vec<String>,
    pub ast_parser: String,
    pub resolver_config: String,
    pub compiler_delegate: Vec<String>,
    pub test_delegate: Vec<String>,
    pub strict_compiler_flags: Option<Vec<String>>,
    pub stub_sentinels: Vec<String>,
    pub untyped_escapes: Vec<String>,
    pub purity_banned_in_core: Vec<String>,
    pub isolation_env: BTreeMap<String, String>,
}
```

### 3.2 `ParsedModule` IR
Emitted once per source file by `domains/pipeline` via `LanguagePlugin` queries and cached by `platform/cache`:

```rust
pub struct ParsedModule {
    pub path: PathBuf,
    pub domain: Option<DomainId>,
    pub layer: Option<LayerKind>,
    pub is_fake_adapter: bool,        // True for adapters/fakes/* or *.fakes.*
    pub blake3_hash: [u8; 32],
    pub bpe_tokens: u32,
    pub exports: Vec<ExportedSymbol>,
    pub raw_imports: Vec<RawImport>,  // Unresolved specifiers; resolved post-cache via ImportResolver
    pub has_impl_bodies: bool,        // True if executable branching/bodies exist (forbidden in P1)
    pub has_stubs_only: bool,         // True if all bodies match todo!()/NotImplemented
    pub has_untyped_escape: bool,     // True if any/unknown/dyn Any/interface{} in public sigs
    pub infra_annotations: Vec<String>, // ORM/SQL/HTTP framework tags (@Entity, #[sqlx], etc.)
    pub sql_tables: Vec<String>,      // Extracted table/collection literals for schema isolation
    pub max_cognitive: u16,
    pub fn_fingerprints: Vec<FnFingerprint>, // AST subtree hash for Rule-of-Three clone detection
    pub loud_stubs: Vec<LoudStubSite>,      // Verified todo!()/unimplemented!() with phase targets
    pub silent_slop_hits: Vec<SilentSlopSite>, // Illegal empty catch or mock returns
    pub proxy_hop_slop: Vec<ProxyHopSite>,  // Trivial single-hop wrappers evading limits
    pub type_coercion_evasion: Vec<CoercionSite>, // Cast hacks bypassing sentinels
    pub purity_violations: Vec<PurityHit>,
    pub pragmas: Vec<InlinePragma>,   // e.g., `// lasagna-ignore: purity (reason: ...)`
    pub symbol_aliases: Vec<SymbolAliasSite>,         // Import & export renames (Foo as Bar)
    pub transparent_type_aliases: Vec<TypeAliasSite>, // type Id = string; type Money = f64;
    pub wire_aliases: Vec<WireAliasSite>,             // serde(alias = "..."), @JsonAlias
    pub io_in_loops: Vec<IoLoopSite>,                 // Port/I/O calls inside for/while/iter
    pub lossy_primitives: Vec<LossyPrimitiveSite>,     // Float currency, raw string IDs
    pub unbounded_queries: Vec<UnboundedQuerySite>,   // SELECT * or missing LIMIT
    pub debug_noise: Vec<DebugNoiseSite>,             // println!, console.log, print()
    pub insecure_shortcuts: Vec<InsecureShortcutSite>,// insecure_skip_verify, CORS *
    pub high_cardinality_telemetry: Vec<TelemetrySite>, // Dynamic IDs in span/metric keys
    pub has_shared_test_state: bool,                  // Mutable globals/fixtures in test modules
    pub port_call_count: u16,                         // Frequency of outbound port calls
}

pub struct ExportedSymbol {
    pub name: String,
    pub kind: SymbolKind,             // Type | Interface | Function | Event | ErrorUnion
    pub signature_span: ByteSpan,     // Retained by `ctx` dependency stripper
    pub body_span: Option<ByteSpan>,  // Stripped by `ctx`; inspected by `contract-diff`
    pub normalized_sig_hash: u64,     // Local structural AST hash
    pub transitive_type_hash: u64,    // Closure hash including referenced upstream contract types
}
```

### 3.3 `DomainGraph` & `ReachabilityMap`
Constructed in `plugins/rule-dag-purity` via `petgraph`:
* **`DomainGraph`:** `DiGraph<DomainId, Vec<PathBuf>>` — nodes are domains; edges represent contract bindings.
* **`ModuleReachability`:** `DiGraph<PathBuf, ()>` — import graph seeded from `apps/*`, `contracts/*`, and `domains/*/tests/*` to detect zombie files.

### 3.4 `Diagnostic`, `AuditEvent`, `AttestationBundle` & State Footer Schema
Every violation emits a machine-actionable `Diagnostic`. `lasagna check` (in both TTY and `--format agent-json`) appends a **State Footer (`< 250` tokens)** replacing standalone handoff commands:

```rust
pub struct Diagnostic {
    pub rule_id: &'static str,        // e.g. "DAG001", "PHASE_P1_BODY", "TOKEN_CAP"
    pub severity: Severity,           // Error | Warning
    pub domain: Option<DomainId>,
    pub file: PathBuf,
    pub span: Option<LineColSpan>,
    pub message: String,
    pub agent_fix_hint: String,       // Imperative 1-line remediation instruction
}

pub struct CheckStateFooter {
    pub exit_code: u8,
    pub status: FooterStatus, // Pass | PhaseIncomplete | GateBlocked | ScopeViolation | ContainmentFault | InternalFault
    pub token_count: u32,
    pub next_actions: Vec<AgentAction>,
}

pub enum FooterStatus { Pass, PhaseIncomplete, GateBlocked, ScopeViolation, ContainmentFault, InternalFault, TokenCapBreached, CompilerFault, BreakingContractDrift }

pub struct CheckReport {
    pub trace_id: [u8; 16],
    pub scope: ExecutionScope,        // Global | Domain(DomainId) | App(String) | Wave(PhaseId)
    pub layer_health: [LayerStatus; 7], // L0..L6 (Pass | Warn | Fail | Skip)
    pub phase_posture: BTreeMap<PhaseId, u32>,
    pub units: Vec<UnitPhaseStatus>,
    pub cross_phase_edges: Vec<CrossPhaseCoupling>,
    pub diagnostics_page: DiagnosticPage,
    pub hygiene: HygieneReport,
    pub footer: CheckStateFooter,
    pub exit_code: u8,
}

pub struct DiagnosticPage {
    pub page: u32,
    pub total_pages: u32,
    pub total_diagnostics: u32,
    pub items: Vec<Diagnostic>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ExecutionScope {
    Global,
    Wave(PhaseId),
    Domain(DomainId),
    App(String),
    Slice { domain: DomainId, slice: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayerStatus { Pass, Warn, Fail, Skip }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitPhaseStatus {
    pub unit: UnitId,
    pub kind: UnitKind,
    pub phase_parity: PhaseParityMode,
    pub current_phase: PhaseId,
    pub slice: Option<String>,
    pub phase_status: PhaseStatus,
    pub layer_health: BTreeMap<LayerKind, LayerHealth>,
    pub boundary_locks: Vec<String>,
    pub stubs: (u32, u32), // (allowed_stubs, illegal_stubs)
    pub max_tokens: (u32, u32), // (current_file_peak, cap)
    pub dirty_files: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PhaseStatus { Complete, Incomplete { errors: u32, warnings: u32 }, DriftWarn(u32) }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayerHealth {
    Complete,
    Stubbed { count: u32 },
    Blocked { errors: u32 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PragmaStatus {
    pub file: PathBuf,
    pub line: u32,
    pub until: PhaseId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrossPhaseCoupling {
    pub consumer: UnitId,
    pub consumer_phase: PhaseId,
    pub dependency: ContractId,
    pub dependency_phase: PhaseId,
    pub pin_status: PinStatus, // Nominal | Mismatch { pinned: String, live: String }
    pub fake_adapter: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HygieneReport {
    pub token_warn_files: Vec<(PathBuf, u32, u32)>,
    pub active_pragmas: Vec<PragmaStatus>,
    pub baseline_debt_count: u32,
    pub is_baseline_frozen: bool,
    pub dirty_files: Vec<PathBuf>,
    pub hard_lock_violations: u32,
    pub zero_loc_violations: u32,
    pub scope_violations: u32,
}

pub struct ActorIdentity {
    pub key_fingerprint: Option<String>,
    pub oidc_subject: Option<String>,
}

pub struct AuditEvent {
    pub event_id: [u8; 16],           // UUIDv7
    pub timestamp_utc_ns: u64,
    pub trace_id: [u8; 16],           // W3C TraceContext
    pub span_id: [u8; 8],
    pub actor: ActorIdentity,
    pub repo_state: RepoContext,      // { repo_id, branch, head_sha, worktree, lock_hash }
    pub category: AuditCategory,      // PipelineCheck | ContainmentViolation | LifecycleTransition(TransitionKind) | SupplyChainChange | ContractOverride | ToolingMutation | PluginSandbox | PragmaOverride
    pub ocsf_class_uid: u32,          // 2004 (Detection Finding) | 1001 (File Activity) | 3002 (Authentication/Approval)
    pub outcome: AuditOutcome,        // Allow | Deny | Revert | Fault
    pub exit_code: u8,
    pub forced: bool,                 // True when --force bypasses a safety precondition
    pub reason: Option<String>,       // Mandatory on demote, --force, and pragma overrides
    pub target_domain: Option<DomainId>,
    pub transition: Option<TransitionAuditDetail>, // { from_phase, to_phase, cascaded_domains, quarantined_paths, restored_from_sha, pre_restore_diff_hash }
    pub supply_chain: Option<SupplyChainAuditDetail>,
    pub artifacts: Vec<ArtifactRef>,  // { path, pre_blake3, post_blake3 }
    pub control_mappings: Vec<String>,// e.g. ["SOC2:CC8.1", "ISO27001:A.8.9", "CWE-798"]
    pub prev_event_hash: [u8; 32],    // BLAKE3 chain link
    pub event_hash: [u8; 32],         // blake3(canonical_json(self without event_hash))
}

pub struct TransitionAuditDetail {
    pub slice: Option<String>,
    pub from_phase: PhaseId,
    pub to_phase: PhaseId,
    pub cascaded_domains: Vec<DomainId>,
    pub quarantined_paths: Vec<PathBuf>,
    pub restored_from_sha: Option<String>,
    pub pre_restore_diff_hash: Option<[u8; 32]>,
}

pub enum TransitionKind { Promote, DemoteSoft, DemoteRestore }

pub struct SupplyChainAuditDetail {
    pub item_id: String,
    pub kind: SupplyChainKind, // Preset | Plugin
    pub source_uri: String,
    pub commit_sha: Option<String>,
    pub sha256: [u8; 32],
    pub platform_target: Option<String>,
}

pub struct TraceSpan {
    pub trace_id: [u8; 16],
    pub span_id: [u8; 8],
    pub parent_span_id: Option<[u8; 8]>,
    pub operation: &'static str,      // e.g. "pipeline.layer.3", "sandbox.plugin_exec", "ctx.pack"
    pub start_ns: u64,
    pub duration_ns: u64,
    pub attributes: BTreeMap<String, TelemetryValue>,
}

pub struct AttestationBundle {
    pub schema_version: &'static str, // "https://in-toto.io/Statement/v1"
    pub predicate_type: &'static str, // "https://slsa.dev/provenance/v1"
    pub domain: DomainId,
    pub slice: Option<String>,
    pub from_phase: PhaseId,
    pub to_phase: PhaseId,
    pub git_head_sha: String,
    pub lockfile_sha256: [u8; 32],
    pub checks_passed: Vec<u8>,       // Executed layers [1..6]
    pub signer_identity: String,
    pub signature_b64: String,
}

/// Implemented by `platform/telemetry`; injected into `domains/*` by `apps/*` to preserve `§2.2` DAG isolation.
pub trait TelemetrySink: Send + Sync {
    fn record_span(&self, span: TraceSpan);
    fn record_audit(&self, event: AuditEvent);
}
```

**Phase-Gated Report HUD Layout:**
Emits deterministic current-phase completion matrix, active write permissions per unit, locked/quarantined layers,
cross-phase fake status, paginated diagnostics sorted by exit precedence, and actionable drill-down commands.

---

## 4.0 Scope Resolution & Pagination Invariants

### 4.0.1 Global Scope Default
Validation and containment commands (`check`, `ci`, `bloat`, `sweep`) that omit `--scope` **MUST** execute against the global workspace.
Commands mutating lifecycle phase (`promote`, `demote`) or reading surgical implementation context (`ctx`) require an explicit target (`<unit>` or `--wave <phase>`). Omitting target arguments exits `1` immediately at parse time.

`sweep` without `--scope` checks the entire active worktree against the base commit: untracked debris matching `auto_purge_patterns`, additions to `legacy_paths`, mutations to `hard_control_locks`, and files violating `PhaseSpec.write_rules` are quarantined to `.lasagna/quarantine/`. Under `--scope <unit>`, `sweep` additionally quarantines edits outside `{unit_root}/**`.

Accepted `--scope` values: `global` | `<domain-id>` | `app:<id>` | `wave:<phase>` | `slice:<domain>.<slice-id>`.

### 4.0.2 Pagination Semantics
`--page` (1-indexed, `≥1`) and `--limit` (`1..=reporting.pagination.max_page_size`) apply to **list/diagnostic-producing** commands only. `--limit 0` and `--page 0` are rejected at parse time (Exit 1).

| `--format` | Behavior |
|---|---|
| `tty` | Paged. ANSI stripped on file sinks. `--limit` defaults to `reporting.pagination.default_page_size` (`50`). |
| `agent-json` | Paged. Emits `DiagnosticPage { page, total_pages, next_cursor }`. |
| `sarif` | **Bypassed** (`bypass_for_sarif: true`). Single flat `results[]` doc per SARIF 2.1.0. Explicit `--page`/`--limit` emits one stderr `WARN`; full report emitted. |

**File-sink bypass:** when `--output` resolves to a file and `bypass_on_file_output: true`, pagination is skipped and the full non-paginated report is written (`DiagnosticPage { page: 1, total_pages: 1 }`). One stderr `WARN`: `--output targets a file; --page/--limit ignored (writing full report)`. Artifacts MUST be complete and diffable.

**Out-of-range pages:** `--page > total_pages` emits an empty `items[]` with correct `total_pages` echoed and a stderr `WARN`. Cursor loops terminate cleanly.

`--limit` exceeding `max_page_size` clamps to the ceiling and emits one stderr `WARN`.

### 4.0.3 Report Sink Precedence
```
CLI flag  >  reporting.{output,format}  >  stdout ("-") / telemetry.default_format
```
`--output` targeting an existing dir (or path ending `/`) synthesizes the filename from `reporting.filename_template`. Absolute paths bypass `output_dir` prefixing but still require `allow_out_of_scope` (config) or `--allow-out-of-scope-write` (CLI) when landing outside `output_dir`/`.lasagna/**` — else Exit 6.

`state_footer` sinks the `CheckStateFooter` (`§3.4`) to **stderr** when `--output` is a file, keeping file artifacts pure and agent-visible footers intact. `state_footer: none` is a parse-time config error at L1 (`CONFIG_RELAXATION_DENIED`).

---

## 4. Command Surface, Dynamic Dispatch & MCP Harness

### 4.1 Core Reserved Commands
Reserved kernel verbs cannot be overridden by plugins:

| Command | Primary Flags | Orchestrated Domains | Action |
|---|---|---|---|
| `lasagna init` | `[--preset <uri>]`, `[--lang <id>]`, `[--unit-root <glob>]`, `[--aux <globs>]`, `[--legacy <globs>]`, `[--adopt <map>]`, `[--add-domain <ids>]`, `[--baseline]`, `[--sync]`, `[--yes]`, `--output <path>` | `cmd-scaffolder`, `telemetry` | Brownfield-by-default setup. Launches split-pane TTY wizard if terminal attached; non-interactive auto-sniffs roots, baselines pre-existing debt to `.lasagna/baseline.json`, whitelists `auxiliary_paths`, freezes `legacy_paths`, writes compact `lasagna.yaml`, and outputs Day-1 green HUD. `--output` captures summary log (files written, lockfile hash); **does not** redirect generated source. |
| `lasagna fetch` | `--frozen`, `--timeout <ms>`, `--output <path>` | `plugin-registry`, `cmd-scaffolder` | Pre-downloads all locked remote assets. `--output` writes the download/verify manifest (id, URI, SHA-256) — CI provenance artifact. |
| `lasagna preset` | `add <uri> \| update <id> \| list \| validate`; `--output <path>`, `--page <N>`, `--limit <K>` on `list`/`validate` | `cmd-scaffolder`, `lifecycle-*` | Installs, updates, and validates preset bundles. `list`/`validate` emit paged diagnostics. `add`/`update` emit summary logs. |
| `lasagna add domain <ids>...` | `--layout <flat\|dir>`, `--lang <id>`, `--output <path>` | `cmd-scaffolder`, `rule-topology` | Batch-scaffolds 1..N domains atomically (`P0` stubs). Aborts with Exit 1 and zero disk writes if any ID collides or hits banned stem. Updates `REPO_MAP.md` once. `--output` captures summary log only. |
| `lasagna add contract <ids>...` | `--idl <proto\|openapi\|native>`, `--output <path>` | `cmd-scaffolder` | Batch-scaffolds 1..N contract crates atomically. `--output` captures summary log only. |
| `lasagna contract extract` | `--from <domain>`, `--out <id>` | `cmd-scaffolder`, `rule-dag-purity` | Extracts public types and ports from a `P-Spike` prototype into a draft `P1` contract package. |
| `lasagna codegen <id>` | `--strict`, `--output <path>`, `--page <N>`, `--limit <K>` | `plugin-registry`, `sandbox`, `codegen-*` | Compiles IDL → `contracts/<id>/gen/`. Diagnostics paginated; `--output` writes the delegate report. |
| `lasagna sync` | `--dry-run`, `--output <path>` | `containment`, `sync-harnesses` | Detects harness files and updates fenced blocks. `--output` writes the rewrite list (`path`, `pre_blake3`, `post_blake3`) for PR review. |
| `lasagna check` | `[--scope <target>]`, `--format <tty\|agent-json\|sarif>`, `--output <path>`, `--page <N>`, `--limit <K>`, `--allow-out-of-scope-write`, `--offline`, `--frozen` | `pipeline`, `containment`, active plugins | Executes 7-stage pipeline validating current-phase completion per unit. Scope defaults to global (§4.0.1). Report sink + pagination per §4.0.2–4.0.3. Footer→stderr on file sink. |
| `lasagna ci` | `--strict`, `--offline`, `--frozen`, `--base <ref>`, `[--scope <target>]`, `--format`, `--output <path>`, `--page <N>`, `--limit <K>`, `--allow-out-of-scope-write` | `pipeline`, `lifecycle-*`, `rule-dag-purity` | Executes CI phase plan. `--base` narrows L4–L5 only (§6.4); scope defaults to global. Report sink identical to `check`. |
| `lasagna promote <dom> <phase> \| --wave <phase>` | `--slice <id>`, `--dry-run`, `--walk`, `--approve`, `--sign`, `--sig <path>`, `--output <path>`, `--page <N>`, `--limit <K>` | `containment`, `lifecycle-*`, `telemetry` | Evaluates target-phase entry gates and advances phase. Omitting target exits 1. Target requires current phase COMPLETE. |
| `lasagna demote <dom> <phase>` | `--slice <id>`, `--reason <text>`, `--soft [--cascade]` \| `--restore [--force]`, `--sign`, `--sig <path>`, `--output <path>`, `--page <N>`, `--limit <K>` | `containment`, `lifecycle-*`, `telemetry` | Enforces `max(current, target)` approval. `--output` writes `DemotionPlan` + `ArtifactRef` hashes. |
| `lasagna pin <contract_id>` | `--scope <dom>`, `--all`, `--reason <text>`, `--output <path>`, `--page <N>`, `--limit <K>` | `containment`, `rule-dag-purity`, `telemetry` | Updates `pinned_abi_hash`. `--output` writes per-consumer diamond-parity diagnostics. |
| `lasagna contract-diff` | `--base <git-ref>`, `--output <path>`, `--page <N>`, `--limit <K>` | `pipeline`, `rule-dag-purity`, `lifecycle-*` | Semantic AST diff. `--output` writes the breaking-change report. |
| `lasagna ctx <dom> \| --contracts-all` | `--app <id>`, `--slice <id>`, `--layer <L>`, `--tier <auto\|full\|sigs\|used>`, `--cursor <token>`, `--output <path>`, `--allow-out-of-scope-write` | `ctx-bpe`, `ctx-*` | Packs targeted context slice. Unit or --contracts-all is mandatory; omitting exits 1. `--cursor` is the pagination primitive. |
| `lasagna bloat` | `--top <N>`, `[--scope <target>]`, `--format`, `--output <path>`, `--page <N>`, `--limit <K>`, `--allow-out-of-scope-write` | `ctx-bpe` | Ranks domains/files by BPE cost. Scope defaults to global. `--top` caps the ranked list; pagination windows it. |
| `lasagna sweep` | `[--restore <quarantine-id>]`, `--force --reason <text>`, `[--scope <dom>]`, `--output <path>` | `containment` | Non-destructive quarantine moves out-of-scope diffs, boundary violations, and untracked debris to `.lasagna/quarantine/` (§8.3). `--output` writes reverted paths + `ArtifactRef` hashes. |
| `lasagna baseline` | `init \| prune --reason <text>`; `--output <path>`, `--page <N>`, `--limit <K>` | `pipeline`, `telemetry` | Initializes/trims `.lasagna/baseline.json`. `--output` writes the entries touched. |
| `lasagna audit` | `verify [--attestations] \| export --format <ocsf\|sarif\|slsa> --since <ref>`; `--output <path>`, `--page <N>`, `--limit <K>` | `platform/telemetry` | Verifies BLAKE3 chain + head sig + rotation bridges, or exports redacted bundles. `audit export` is the canonical paged event stream. |
| `lasagna plugin` | `add \| list \| update \| remove \| doctor`; `--output <path>`, `--page <N>`, `--limit <K>` on `list`/`doctor` | `plugin-registry`, `sandbox`, `telemetry` | Manages lockfile, ABI health, cache. `list`/`doctor` paged; mutating verbs emit summary logs. |
| `lasagna mcp` | `--stdio` \| `--sse <addr>` | `apps/mcp-server` | Launches native MCP server harness. JSON-RPC is the sink; report flags are **rejected** (Exit 1). |

### 4.2 Dynamic Plugin Command Routing (`cmd-*`)
`apps/cli` parses `clap` with `allow_external_subcommands(true)`. To avoid spawning plugins on `--help` or unrelated core commands:

#### Shared Report & Scope Args (`clap` derive)
Report and scope flags are factored into reusable `Args` structs to prevent drift across ~18 subcommands. `global = true` permits `lasagna --output r.json check …` for wrapper scripts.

```rust
#[derive(clap::Args, Debug, Clone)]
pub struct ReportArgs {
    /// Write serialized report to PATH (`-` = stdout)
    #[arg(long, value_name = "PATH", global = true)]
    pub output: Option<String>,

    /// Page number (1-indexed); ignored on file sinks and `--format sarif`
    #[arg(long, default_value_t = 1, global = true)]
    pub page: u32,

    /// Items per page (1..=reporting.pagination.max_page_size)
    #[arg(long, value_name = "N", global = true)]
    pub limit: Option<u32>,

    /// Permit writes outside reporting.output_dir / .lasagna/** (Exit 6 otherwise)
    #[arg(long, global = true)]
    pub allow_out_of_scope_write: bool,
}

#[derive(clap::Args, Debug, Clone)]
pub struct ScopeArgs {
    /// Scope: global | <domain> | app:<id> | wave:<phase> | slice:<dom>.<id>
    /// Defaults to `global` when omitted (Invariant §4.0.1).
    #[arg(long, value_name = "TARGET")]
    pub scope: Option<Scope>,
}
```

**Application:** diagnostic/list commands flatten both `ScopeArgs` + `ReportArgs`; mutation/summary commands flatten `ReportArgs` only; `ctx` flattens `ReportArgs` minus `--page`/`--limit` (rejected at parse via `conflicts_with`); `mcp` flattens neither.

**Parse-time rejections (Exit 1):** `--limit 0`, `--page 0`, `ctx --page/--limit`, `mcp --output/--page/--limit`, unknown `filename_template` variables at config load (L1).

**Runtime clamps (WARN, exit unchanged):** `--limit > max_page_size`; `--page > total_pages`; `--page/--limit` under `--format sarif`.

1. `domains/plugin-registry` maintains a pre-indexed manifest cache at `.lasagna/plugins.idx` storing registered `CommandSpec { name, about, plugin_id }`.
2. Unrecognized top-level verbs (e.g., `lasagna openapi diff`) resolve against `.lasagna/plugins.idx` in `<1ms` and dispatch via `cmd-*` hook (`§7.2`).
3. If a plugin command collides with a core reserved verb (`§4.1`), top-level registration fails at `plugin add`; users invoke it via explicit namespace `lasagna x <plugin_id> <args>`.

**Plugin `CommandSpec` extension:** external `cmd-*` plugins MAY opt into report/scope flags by declaring `supports_report: bool` and `supports_scope: bool` in their `CommandSpec`. When `supports_report: true`, `apps/cli` injects `ReportArgs`; the plugin's `run()` receives a `ReportSink` handle and MUST honor atomic write, `max_bytes`, and out-of-scope containment rules identically to core commands. When `false` (default), the flags are rejected at parse (Exit 1) — no silent no-ops.

### 4.3 Native MCP Server (`apps/mcp-server`)
Exposes all registered CLI commands dynamically through JSON-RPC tool definitions:
* `lasagna_ctx`: Accepts `domain`, optional `slice`, `layer`, `tier`; returns packed context with write locks and token budget counts.
* `lasagna_check`: Returns structured diagnostics and State Footer.
* `lasagna_promote`: Executes gate check and updates manifest.
* `lasagna_sweep`: Cleans out-of-scope debris within the active worktree.

---

## 5. Core Engine Internals (`core/` Pure Logic)

All functions inside `domains/*/core/` and `plugins/*/core/` accept immutable `contracts/kernel-ir` structs and return `Result<T, E>` or `Vec<Diagnostic>` with **zero filesystem or subprocess side effects** (`[WP §4.2]`).

### 5.1 Topology & Whitelist Engine (`plugins/rule-topology/core`)
* **Auxiliary & Legacy Whitelisting:** Paths matching `topology.auxiliary_paths` (`docs/**`, `.github/**`, `scripts/**`) bypass `unmapped_files` checks entirely. Paths matching `topology.legacy_paths` permit edits to existing files but unconditionally reject new untracked file additions (`LEGACY_EXPANSION_FORBIDDEN`, Exit 1).
* **Workspace Unit Discovery (`unit_roots`):** Globs mapped in `topology.unit_roots` (e.g. `crates/*`, `packages/*`) register units either via static `kind` or dynamically via co-located `manifest.yaml#kind`, preserving macro-unit boundary constraints regardless of physical folder root.
* **Granular Layout Resolver:** Evaluates configured `layout` per layer (`flat` vs `dir`). Rejects mixed conventions within the same layer directory.
* **Macro-Unit & Naming Resolver:** Enforces configured `topology.defaults` across all macro units (`domain`, `kernel`, `plugin`, `contract`, `app`, `platform`, `package`, `infra`), `naming.flat_pattern` (skipped when `enforce_flat_pattern: false`), `naming.fakes_dir` (populating `ParsedModule.is_fake_adapter`), `naming.test_tiers`, and `barrel_policy`.
* **Zero-LOC & Empty Shell Guillotine:** Scans tracked/staged files. Any source file with 0 LOC, any file matching `topology.banned_filenames` (`.gitkeep`), or any empty layer directory emits `ZERO_LOC_FILE_FORBIDDEN` or `TOPOLOGY_EMPTY_LAYER` (Exit 1). Directory creation occurs strictly at `P2` populated with compilable loud stubs.
* **Unit-Root Whitelist & Root Allowlist:** Unit roots whitelist control metadata, entrypoints, and package manifests. The repository root matches against `topology.root_allowlist` (`.github/**`, `README*`, `LICENSE*`, `docs/**`, `.*ignore*`, `.tool-versions*`), eliminating unmapped file failures for standard dev infra.
* **Auto-Mass Resolution:** When `manifest.layout` is omitted and unit LOC $< \texttt{min\_viable\_mass\_loc}$, resolves to `flat` without `ports/` prior to falling back to `topology.defaults`.
* **Granular Parity & Slice Layout Constraint:**
  * `FullDomain`: `manifest.slices` MUST be empty (`SLICE_FORBIDDEN_IN_FULL_DOMAIN`, Exit `1`).
  * `Hybrid`: Slices MUST NOT target `lifecycle.hybrid_locked_layers` (`SLICE_IN_LOCKED_LAYER`, Exit `1`).
  * `Sliceable` / `Hybrid`: Any layer targeted by `manifest.slices.<id>.paths` MUST use `dir` layout (`SLICE_REQUIRES_DIR_LAYOUT`, Exit `1`); `flat` layers always inherit `manifest.phase`.
* **Extension & Layer Whitelist Resolver:** Enforces configured `topology.units` (enabling `plugins/*` only when declared) and per-unit `allowed_layers` (`[flow, core, ports, adapters, tests]` default; custom subsets such as `[core, assets, tests]` when configured).
* **Unit Mass & Ceiling Guard:** Enforces `min_viable_mass_loc` (flat floor), `max_loc_per_unit`, and `max_files_per_layer`.
* **Banned Stem Matcher:** Rejects file stems matching `utils`, `helpers`, `common`, `misc`, `shared`, `temp`, `scratch`, `debug`, or regex `.*(_v\d+|_old|_copy|\.bak)$`.
* **Structural File Limits:** Evaluates `topology.file_limits` on populated layers: `0` files in `dir` mode emits `TOPOLOGY_EMPTY_LAYER`; `1` file in non-exempt `dir` layers (`min_exempt_layers: [ports, assets, tests]`) emits `TOPOLOGY_SINGLE_FILE_DIR` (warn until escalated to error via `AstRuleKind::StrictSingleFileDir` or `--strict`, recommending `flat`); exceeding `dir_layer.max` (`8`), `unit_impl_max` (`16`), `contract_max` (`6`), or `tests_max` (`20`) fails L1.
* **Layout Hysteresis & Filesystem Hygiene:** Domains `< 500` LOC enforce `flat`; `500–800` LOC warn (`RECOMMEND_DIR_LAYOUT`); `> 800` LOC require `dir`. Maximum depth is enforced at $\le 3$ from unit root (allowing unit-level config overrides like `apps: max_depth: 5`). Rejects git-tracked symlinks, hardlinks, and case-colliding filenames. Untracked symlinks within gitignored directories (`node_modules`) are exempt.
* **Strict Control-Plane Parsing:** Rejects unknown YAML fields (`deny_unknown_fields`), duplicate keys, YAML anchors/aliases (`&`/`*`), and non-canonical `depends_on` shapes in L1.
* **Negative Invariants Guard & External Roots:** Verifies root `AGENTS.md` and every `AGENT.md` (mandatory on `kind: domain | kernel`, checked if present on `kind: plugin`) contain `containment.negative_invariants.anchor` (`## Negative Invariants`), and resolves `reachability.external_roots` sibling contract paths with canonical traversal guards.
* **Codegen Exemption & Tamper Parity:** Paths matching `topology.exemptions.codegen.paths` are exempt from AST cyclomatic, token caps, and (when `bypass_depth: true`) `max_depth`; verified by `blake3(idl_bytes || gen_bytes)` parity and clean temp-dir `codegen` diff in L4/CI.

### 5.2 3-Tier Config & Pragma Resolver (`plugins/rule-topology/core`)
Config precedence resolves deterministically from lowest to highest specificity:
$$\text{Preset Defaults} \prec \text{Root } \texttt{lasagna.yaml} \prec \text{Domain } \texttt{manifest.yaml} \prec \text{Inline Pragma}$$
* **Check vs. Parameter Reconciliation:** Parameter/output blocks (`token_budget`, `telemetry`, `containment.isolation`) deep-merge partial overrides over defaults and never silently disable check engines. `manifest.token_budget.per_file` acts as a monotonic ceiling clamped `<= global_per_file * token_multiplier`. Explicit `severity: off` overrides are rejected under `Strict` phase specs and `--strict`.
* **Declarative Layering Bans (`forbidden_targets`):** Evaluates `{ source, pattern, except, severity }` rules over import/config/doc paths prior to inline pragmas, eliminating per-file suppression clutter for declared architectural exceptions.
* **Legacy Import Containment:** AST visitors unconditionally reject imports from `legacy_paths` inside any governed `flow/` or `core/` layer (`LEGACY_IMPORT_CONTAGION`, Exit 3). New domains may only bind to legacy code through declared `ports/` implemented inside `adapters/`.
* **Baseline Freeze Policy:** `.lasagna/baseline.json` accepts new tech-debt baseline entries strictly before domain phase activates `AstRuleKind::FreezeBaseline`. Modifications targeting frozen domains emit `BASELINE_FROZEN_ERROR` (Exit 2).
* **Phantom Ownership Rejection:** AST inspection cross-references `manifest.yaml` `owns_*` against verified sink literals in `adapters/` and `contracts/`. Declared resources lacking AST consumers or emitters emit `PHANTOM_OWNERSHIP_CLAIM` (Exit 1) when active `PhaseSpec` schedules `AstRuleKind::ZeroPhantomOwnership`.
* **Structural Dependency Pinning:** Package manifests (`Cargo.toml`, `package.json`, `go.mod`) are checked for SemVer wildcards (`*`, `^`, `~`, `latest`). Non-exact version specifications emit `UNPINNED_DEPENDENCY_ERROR` (Exit 1) when active `PhaseSpec` schedules `AstRuleKind::RequirePinnedDependencies`.
* **`phase_overrides` Merge Semantics:** Merges by `PhaseId`: `approval` and `quarantine.min_upstream_phase` take `max`; `write_rules` takes stricter `WriteAccess`; `ast_rules`, `lexical_bans`, and `escalate_signed_if` take set union.
* **Monotonic Tightening Law:** When `lifecycle.enforce_monotonic_tightening: true`, `lasagna.yaml#lifecycle.phase_overrides` and `manifest.yaml` overrides may only add restrictions, raise `min_phase`/`approval`, set `slice.phase <= manifest.phase` (with disjoint `paths`), or lower effective post-multiplier budgets (`manifest.token_budget.per_file <= base_cap * profile.token_multiplier`); relaxing invariants emits `CONFIG_RELAXATION_DENIED` (Exit `1`).
* **Parity Tightening:** Under `enforce_monotonic_tightening`, `manifest.phase_parity` may only tighten (`Sliceable -> Hybrid -> FullDomain`), never relax; relaxing emits `CONFIG_RELAXATION_DENIED` (Exit `1`).
* **Mandatory Pragma Reason, Horizon & Expiry:** Inline suppressions (`// lasagna-ignore: <rule_id> (reason: <text>, until: P<n>)`) missing a non-empty `reason:`, targeting `non_suppressible_rules`, exceeding `max_pragma_horizon_phases` (`current + 1`), or with `current_phase >= until` (exclusive bound) are rejected as `INVALID_PRAGMA` and do not suppress diagnostics. `check` evaluates expiry against `current_phase`; `promote` evaluates `target_phase >= until`.

### 5.3 DAG & Zombie Guillotine (`plugins/rule-dag-purity/core`)
* **Two-Phase Import & Package-Edge Resolution:** `domains/pipeline` emits `RawImport` specifiers; `LanguagePlugin::resolve_imports` resolves aliases and package-manifest edges (`Cargo.toml` path deps, `package.json`, `go.mod` `replace`) to canonical `ImportEdge`s. Dynamic imports (`import()`, `require(expr)`, `importlib`, `#[path]`, `include!`) and `pub use` re-exports bypassing crate-private `core/` in `lib.rs` are rejected.
* **Cycle Detection:** Runs `petgraph::algo::tarjan_scc` on both `DomainGraph` and intra-domain layer graphs. Any strongly connected component with `len() > 1` or self-loop triggers `DAG_CYCLE_DETECTED`.
* **Cross-Unit Import Guillotine:** Any direct import between distinct `domains/*` or `plugins/*` (`src.unit != dst.unit`) is immediately rejected. Inter-unit edges MUST target `contracts/<id>` or `packages/*`.
* **Core Boundary Enforcement:** `core/` functions MUST NOT accept state-capturing closures, interface/trait objects, or mutable references from external layers (`CORE_IMPURE_SIGNATURE`), and MUST NOT contain `unsafe`/`transmute`/`eval`/FFI or module-level mutable globals (`static mut`, `OnceLock`, `Mutex`, package `var`, module `let`). Pure non-capturing iterator transforms are permitted.
* **Flow Role Purity:** `flow/` functions allow arbitrary control-flow branching over `Result`/`Option` and port calls. Functions containing business calculations, arithmetic operations, raw SQL, or regex emit `FLOW_PURITY_LEAK`.
* **Env Lookup Ban:** AST pass bans calls to `std::env::*` or `process.env` in `domains/*/core/*` and `domains/*/adapters/*`. Violations emit `ENV_LEAK_IN_DOMAIN`.
* **Export Aliasing Guillotine:** AST visitors reject export symbol renaming (`export { Foo as Bar }`) across all layers (`EXPORT_ALIASING_FORBIDDEN`, Exit 3) to preserve 1:1 `rg` navigability. Import symbol aliasing is permitted strictly to resolve local identifier conflicts.
* **Nominal Type Enforcement:** Transparent type aliases pointing to primitive scalars (`type Id = string;`, `type Money = f64;`) in `contracts/` and `core/` emit `TRANSPARENT_PRIMITIVE_ALIAS` (Exit 1). Mandates newtypes/nominal brands.
* **Wire Alias Guard:** AST rejects `#[serde(alias = "...")]`, `@JsonAlias`, and fallback deserializers whenever `AstRuleKind::NoWireAliases` is scheduled by the active `PhaseSpec` (`PRE_SHIP_WIRE_ALIAS`, Exit 2).
* **SQL Alias Resolution:** SQL AST visitors resolve all query table aliases to canonical table names prior to evaluating `owns_tables` / `reads_tables` ownership gates.
* **Anti-N+1 Loop Guard:** AST visitors reject unbounded invocations of `ports/` traits within loop AST nodes (`ForStatement`, `WhileStatement`, `.iter().map()`, `forEach`) inside `flow/` and `adapters/` (`IO_IN_LOOP_DETECTED`, Exit 3). Controlled batching, cursor pagination, and retries are permitted via explicit bounded iteration or pragma annotations.
* **Contract Blast-Radius & Topology Check:** Evaluates global `depends_on` counts against `contract.max_dependents`. If dependents exceed limit and `topology_mode` != `HubAndSpoke`, emits `CONTRACT_BLAST_RADIUS_EXCEEDED` (Exit 2).
* **Speculative Indirection Guillotine:** Ports defined in `ports/` lacking at least 2 distinct concrete implementations across `adapters/*` (excluding `adapters/fakes/*`) emit `SPECULATIVE_ABSTRACTION` (Exit 3) when active `PhaseSpec` schedules `AstRuleKind::RequireMinPortImplementations` (active at P5+).
* **Telemetry Cardinality Guard:** Metric label assignments and trace span attribute calls in `adapters/` and `apps/` are validated against dynamic identifier regexes. Injection of unhashed IDs or variable URL paths emits `HIGH_CARDINALITY_TELEMETRY` (Exit 3) when active `PhaseSpec` schedules `AstRuleKind::NoHighCardinalityLabels`.
* **Idempotency Guard:** Mutating adapter entrypoints (`POST`/`PUT` handlers, queue workers, payment gateways) lacking explicit idempotency token parameters or row version fields emit `NON_IDEMPOTENT_MUTATION` (Exit 3) when active `PhaseSpec` schedules `AstRuleKind::RequireIdempotentMutations`.
* **Sink-Scoped Namespace & Semantic Drift Check:** Extracts string literals strictly at SQL/cache/HTTP/env sink call-sites in `adapters/` (banning dynamic string concatenation/formatting at those sinks) and validates against `owns_*`, emitting `NAMESPACE_COLLISION` with edit-distance hints. Runs `semantic_drift` (Levenshtein `<= 2`, `min_word_length: 5`, configured `synonyms`) across `contracts/*/exports` and `manifest.yaml` `owns*` declarations.
* **ABI Pin & Diamond Parity Check:** Verifies `pin.pinned_abi_hash == contract.abi_hash` for every `depends_on` entry (local and `external_roots`) and enforces identical `pinned_abi_hash` across all consumers of a shared contract wired within the same `apps/*` unit.
* **Stub Density Ceiling:** Enforces `ast_rules.anti_slop.max_stubs_per_file` (`5`) across `ParsedModule.loud_stubs`.
* **Technical Rule-of-Three:** Hashes normalized AST function subtrees in `domains/*/core/*`. Non-business utility subtrees appearing across $\ge 3$ domains with node count $\ge 40$ (excluding trivial constructors/error propagation) emit `RULE_OF_THREE_CLONE`.
* **Schema Table Isolation:** Compares `ParsedModule.sql_tables` in `adapters/`: table reads must be declared in `manifest.owns_tables` or `manifest.reads_tables`; table mutations (`INSERT`, `UPDATE`, `DELETE`) on foreign tables or undeclared tables emit `CROSS_DOMAIN_TABLE_ACCESS`.
* **Production vs. Test Reachability & Gate Honesty:** When `RequireReachabilityBfs` is active, BFS seeds its queue from: (1) the entrypoints/roots of all resolved units where `unit.kind` matches `reachability.production_unit_kinds` (e.g. `crates/api-gateway`, `packages/contracts-billing`); (2) physical file matches from `reachability.extra_production_roots` (`legacy/**`); (3) explicit `manifest.reachability.entrypoint` on dynamic/hybrid units — separately from `test_roots` (`*/tests/**`). Implementation files reachable only from `tests/` emit `RESIDUAL_ZOMBIE_FILE`. Test-skip attributes (`#[ignore]`, `test.skip`, `t.Skip`, `@pytest.mark.skip`) and `adapters/fakes/*` imports are forbidden in `*.integration.*` and `contracts/*/tests/**`.
* **Contract Mode Verification:** Evaluates `contract_mode: owned` (`contracts/<id>` coverage) vs `contract_mode: consumer` (signature parity against `implements: contracts/<abi>`).

### 5.4 Lifecycle Schema Evaluator & Transitive `contract-diff` (`domains/pipeline/core` & `plugins/rule-dag-purity/core`)
* **Schema-Driven Phase & Parity Evaluation:** Resolves effective `PhaseId` per file via `phase_parity`: `FullDomain` binds all files to `manifest.phase`; `Sliceable`/`Hybrid` resolve `manifest.slices` (falling back to `manifest.phase`). Looks up merged `LifecycleSchema` (including inherited lower-phase rules when `inherit_lower_phase_rules: true`), and evaluates strictly against that active `PhaseSpec`—zero next-phase lookahead in `check`. Target-phase gates run strictly in `promote`. Rejects overlapping slice paths (`SLICE_PATH_CONFLICT`, Exit `1`).
* **Cumulative Rule Inheritance:** When `inherit_lower_phase_rules: true`, the AST checker for phase $P_k$ computes $\bigcup_{i=0}^{k} \text{ast\_rules}(P_i)$. A rule activated in $P_3$ (`ZeroStubs` on `flow/**`) remains active and enforced across $P_4, P_5, P_6, P_7$.
* **Sequential Promotion Invariant:** `plan_promote` strictly verifies three gates in order:
  1. **Current Phase Complete:** Target unit/slice must have 0 errors and 0 unsuppressed warnings under its current phase (`PROMOTE_REQUIRES_CURRENT_COMPLETE`, Exit `2`).
  2. **Domain Slice Convergence:** For domain promotions under `Sliceable` or `Hybrid`, all declared `manifest.slices` must have `phase == manifest.phase` and be `Complete` (`PROMOTE_BLOCKED_BY_TRAILING_SLICE`, Exit `2`). Trailing slices must be promoted first or pruned.
  3. **Target Phase Gate:** Evaluates target phase entry rules (AST rules of $P_{k+1}$, test globs, upstream quarantine floors, and pragmas with `until <= target_phase`).
* **Transitive `contract-diff`:** Given `base_exports` and `head_exports` from `contracts/<id>`:
  * Removed `ExportedSymbol` → **Breaking**.
  * Changed `normalized_sig_hash` or `transitive_type_hash` (upstream type mutation affecting signature ABI) when active `PhaseSpec` enforces `Locked` or `AdditiveContractOnly` → **Breaking** (`CONTRACT_DRIFT_DETECTED`).
  * Newly added export → **Non-Breaking** (permitted under `AdditiveContractOnly` with `--allow-contract-change`).
  * **P3+ Contract Mutation Protocol:** Direct edits to `contracts/*` at P3+ fail Layer 6 (`BOUNDARY_LOCK_VIOLATION`, Exit 6). To evolve contracts post-P2, agents MUST either:
    1. Publish a new major version package: `lasagna add contract <id>-v2 --idl <type>`.
    2. Execute cascading demotion: `lasagna demote <domain> P1 --soft --cascade --reason <text> --sign`.

### 5.5 Context & Token Engine (`plugins/ctx-bpe/core`)
* **Normalized Token Cap & Early Warning:** Computes `effective_cap = base_cap * profile.token_multiplier` (`[WP §7.1]`). Emits a Layer 2 warning at `token_budget.warn_threshold` (`0.8`) and fails at `1.0` (`per_file` or `AGENT.md > 600` BPE tokens).
* **Target & Dependency Assembly (`ctx`):**
  1. **Target Domain / Wave Scope:** Reads target layer files (or `--slice <id>` / `--layer <L>` scope). Global mode (`--contracts-all`) collects all `contracts/*` signatures and unit `manifest.yaml` definitions.
  2. **Contract Ingestion:** Ingests types and signatures from `contracts/<dep>/*` (and declared `reachability.external_roots` aliases) per `manifest.yaml` `depends_on`. Foreign domain implementation files are never read.
  3. **Tier Fallbacks & Pagination:** Strips unreferenced exported symbols (Tier B), then strips private implementations (Tier C). When output exceeds `12,000` tokens, emits deterministic pagination cursor.
* **Syntax-Preserving Stripping & Context Self-Validation:** Tier C replaces function bodies with AST-valid no-op sentinels per language. Before returning context to the agent, the packer compiles the stripped slice in-memory. If stripping unreferenced symbols induces syntax or type errors in the target slice, it automatically rolls back to Tier B to guarantee semantic integrity.


## 6. Verification Pipeline, Parallelism & Incremental Caching

### 6.1 The 7-Stage Fail-Fast Pipeline (`apps/cli`)
Implements `[WP §8.3]`. Execution short-circuits immediately after the first stage producing `Severity::Error` (bypassed only via `--no-fail-fast`). **Regardless of early exit, `apps/cli` MUST emit the `CheckStateFooter` (`§3.4`) and flush `TraceSpan`/`AuditEvent` telemetry (`§6.5`) before terminating.**
When `--scope` is omitted, validation runs globally across all workspace units, verifying each file strictly against its unit's declared current phase and formatting output as a paginated Phase HUD.
On a passing run (`Exit 0`), local `lasagna check` atomically refreshes `REPO_MAP.md` if the snapshot hash changed (kernel-exempt from `--scope` containment); `lasagna ci` / `--strict` asserts `REPO_MAP.md` byte-parity and fails (`Exit 1`) on drift without writing to disk.
Pre-pipeline **Layer 0 (`<2ms`)** verifies `.lasagna/**`, `lasagna.yaml`, and `lasagna.lock` git/checksum integrity before reading `.lasagna/plugins.idx` or `.lasagna/cache/*`, and enforces strict allocation bounds on `bincode` deserialization.
Pre-pipeline **Layer 0 (`<2ms`)** asserts zero uncommitted or unauthorized modifications exist across containment.hard_control_locks (including .lasagna/**, lasagna.yaml, lasagna.lock, REPO_MAP.md, AGENTS.md, **/AGENT.md, and all **/manifest.yaml files) against the immutable branch head anchor. Any violation immediately aborts with Exit 6 (HARD_LOCK_TAMPER).

**Report sink write** occurs after the highest-priority exit code is finalized (`§9.3`) and before process termination. Serialization follows `--format`; destination follows `--output`; both are orthogonal. Writes are atomic (`tmp → fsync → rename`) unless `reporting.atomic_write: false`. Pagination is bypassed for file sinks and `sarif` per `§4.0.2`. The `CheckStateFooter` is emitted on **every** exit path (`§6.1` invariant) — to stderr when a file sink is active.

When `--scope` is omitted, validation runs globally across all workspace units (`§4.0.1`); `--base`/`--affected` pruning narrows L4–L5 only (§6.4) and does not affect L1–L3 static invariants or `PhaseSpec.quarantine` parity.

```text
  WorkspaceSnapshot (§3.1)
         │
         ▼
  [L0] Pre-Cache Integrity (hard_control_locks, .lasagna/**, lockfiles) ─▶ Error? Exit 6/7 + Footer
         │
         ▼
  [L1] Structural (rule-topology: file_limits, Negative Invariants) ──▶ Error? Exit 1 + Footer
         │
         ▼
  [L2] Lexical Bans, Silent Slop, Stub Caps & Token Budgets (warn@80%) ─▶ Error? Exit 4 + Footer
         │
         ▼ (rayon parallel + .lasagna/cache/)
  [L3] AST + DAG + forbidden_targets + semantic_drift + Namespace Locks ──▶ Error? Exit 2 or 3 + Footer
         │
         ▼ (affected-only pruned)
  [L4] Native Compilers (lang-*) + Pure Value Verification ──▶ Error? Exit 5 + Footer
         │
         ▼
  [L5] Behavioral Contract Tests (lifecycle-*), Zombies & Integration ──▶ Error? Exit 2 or 5 + Footer
         │
         ▼
  [L6] Git --scope Scope Guard & Residual Check ──▶ Error? Exit 6 + Footer
         │
         ▼
     Exit 0 + Footer
```

### 6.2 Concurrency Model
* **Static Phase (L1–L3):** `rayon::par_iter` distributes file reads, BPE tokenization, and `tree-sitter` CST parsing across worker threads using thread-local `Parser` instances (`§8.4`).
* **External Delegates (L4–L5):** Compilers (`tsc`, `cargo`, `go vet`, `mypy`) and `lifecycle-*` plugins execute in a bounded worker pool capped at `num_cpus / 2` to prevent memory thrashing during polyglot monorepo runs.

### 6.3 Incremental Cache Layout (`.lasagna/`)
* **IR Store (`.lasagna/cache/modules/<blake3>.bin`):** Stores serialized `ParsedModule` (`§3.2`) via `bincode`. Cache key formula:
  $$K = \texttt{blake3}(\text{file\_bytes} \parallel \text{resolved\_domain\_config\_hash} \parallel \text{locked\_preset\_sha256} \parallel \text{lang\_profile\_hash} \parallel \text{resolver\_configs\_hash} \parallel \text{external\_contracts\_hash} \parallel \text{plugin\_abi\_hash})$$
  Zero stale reads: changing a rule in `lasagna.yaml` or updating a `lang-*` plugin invalidates only affected domain cache keys.
* **Incremental Cache Key Invalidation:** The cache key formula incorporates `blake3(.lasagna/baseline.json)`. Modifying, ratcheting, or clearing baselined debt immediately invalidates cached verification states for affected units.
* **Compiled Lifecycle Schema (`.lasagna/cache/lifecycle/<blake3(preset_or_plugin_hash || phase_overrides)>.bin`):** Caches merged `LifecycleSchema` (`preset` + `phase_overrides`) so L1–L3 and L6 read boundary locks, `approval` parity, and AST rules in `<1ms` without spawning plugins.
* **Worktree Head Anchor:** Evaluates dirty paths strictly against the worktree start commit SHA.
* **Legacy Baseline Ratchet (`.lasagna/baseline.json`):** Keyed by `(rule_id, file, normalized_ast_hash)`; `baseline init` requires `Signed` approval. `lasagna check` passes baselined errors as debt, failing immediately on net-new violations.
* **Plugin Command Index (`.lasagna/plugins.idx`):** Pre-parsed registry of external `cmd-*` `CommandSpec` definitions (`§4.2`), keeping core startup under `3ms`.
* **Map Fingerprint Cache (`.lasagna/cache/repo_map.blake3`):** Avoids rewriting unchanged `REPO_MAP.md` on warm `check` passes.
* **Audit Ledger, Anchor & Attestations:** `.lasagna/audit/events.jsonl` (append-only BLAKE3 hash-chained store with rotation bridge headers), `.lasagna/audit/head.sig` (OS-keyring or CI-HMAC tip anchor for local corruption detection; out-of-band SIEM stream provides tamper boundary), and `.lasagna/attestations/<domain>[.<slice>]-<phase>.intoto.jsonl` (git-tracked signed SLSA v1.0 provenance bundles protected by Layer 6 `hard_control_locks`).

### 6.4 Affected-Only Graph Pruning
When `--base <git-ref>` or `--affected` is supplied (default in `lasagna ci` PR mode):
1. Collect modified paths via `git diff --name-only <base>...HEAD`.
2. Map paths to seed domains $D_{\text{dirty}}$.
3. Compute reverse topological closure $D_{\text{affected}}$ across `DomainGraph` (`§3.3`).
4. Execute L4 compilers and L5 test suites **strictly on $D_{\text{affected}}$**; L1–L3 static invariants and full-workspace `PhaseSpec.quarantine` parity still execute globally (`<50ms` warm).

### 6.5 Granular Observability, Redaction & SIEM Export (`platform/telemetry`)
Every CLI and MCP invocation emits deterministic `TraceSpan`s and `AuditEvent`s strictly within the governance kernel (preserving zero-runtime production purity):

1. **DAG-Isolated Instrumentation & Verified Actor Binding:** `apps/cli` and `apps/mcp-server` bootstrap `platform/telemetry` (resolving `LASAGNA_OTLP_ENDPOINT` / `LASAGNA_SIEM_SINK`), bind `ActorIdentity` (`key_fingerprint` or `oidc_subject` provenance), and inject `Arc<dyn TelemetrySink>` into `domains/*`. Root invocations inject W3C `traceparent` headers into `stdio` plugin JSON-RPC envelopes and compiler/test subprocess environments, capturing per-layer latency, cache hit/miss ratios, BPE pack tier degradations, `wasmtime` fuel consumption, and peak RSS.
2. **Mandatory Pre-Export Redaction:** `platform/telemetry` executes a pure `Redactor` over all exported `Diagnostic` messages, CLI arguments, and code snippets—scrubbing values matching *all* workspace `owns_env` keys, deterministic secret patterns (DSNs, private keys, AWS/GitHub/JWT/Bearer tokens), and non-exempt string literals/headers exceeding `telemetry.redaction.entropy_threshold` (never scrubbing `symbol_ident`, `rule_id`, `trace_id`, or `pinned_abi_hash`) prior to disk write or network flush.
3. **Enterprise Standard Mapping:**
   * **OCSF (`ocsf-jsonl`) / CEF / RFC 5424 Syslog:** Maps findings to OCSF `2004`, containment sweeps to `1001`, and phase promotions to `3002`. Active inline pragmas (`// lasagna-ignore`) emit explicit `PragmaOverride` risk-acceptance events.
   * **SARIF 2.1.0:** Populates `tool.driver.taxa` with `CWE`, `SOC2`, and `ISO27001` rule mappings for compliance dashboards.
4. **Phase-Bound Fail-Closed Audit Escalation:** Standard runs buffer audit events locally (`fail_closed: false`) during local development phases (`P0–P4`). From phase `P5` through `P7`, audit delivery to configured sinks becomes strictly fail-closed (`fail_closed: true`), unless `--offline` is passed, terminating the CLI immediately with Exit 7 if SIEM/OTLP delivery fails while online.

---

## 7. Plugin-First Architecture, Lifecycle & Dual ABI

### 7.1 Microkernel Rule
The kernel (`domains/pipeline`, `domains/plugin-registry`, `domains/sandbox`, `domains/containment`) contains **zero hardcoded language syntax, lifecycle phase names, or domain rules**. Built-in stacks (`plugins/lang-*`, `plugins/lifecycle-sdd`, `plugins/rule-*`, `plugins/ctx-bpe`, `plugins/sync-harnesses`, `plugins/cmd-scaffolder`) compile statically into `apps/cli` using the **exact same `contracts/plugin-abi` traits** exposed to external WASM and stdio plugins.

### 7.2 The Six Extension Hooks (`contracts/plugin-abi`)

```rust
pub struct PhaseId(pub String);

pub struct LanguageGrammar {
    pub language_id: String,
    pub grammar_source: GrammarSource,
    pub queries_scm: GrammarQueries, // S-expressions for exports, raw_imports, stubs, annotations, sql_tables
}

pub enum GrammarSource {
    BuiltIn,                           // Statically linked into lasagna binary
    DynamicLibrary(PathBuf),           // Path to native compiled tree-sitter .so / .dylib
    WasmBytes(Vec<u8>),                // Compiled tree-sitter .wasm grammar for sandbox runtime
}

pub trait LanguagePlugin {
    fn grammar(&self) -> LanguageGrammar;
    fn resolve_imports(&self, root: &Path, modules: &[ParsedModule]) -> Vec<ImportEdge>;
    fn compiler_cmd(&self, domain: &DomainState) -> Option<CompilerSpec>;
    fn behavioral_test_cmd(&self, contract: &ContractState) -> Option<CompilerSpec>;
}
pub trait RulePlugin {
    fn evaluate(&self, batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic>;
}
pub trait LifecyclePlugin {
    /// Compiled & cached into `.lasagna/cache/lifecycle/` for <1ms hot-path enforcement
    fn describe(&self, cfg: &Value) -> Result<LifecycleSchema, PluginErr>;
    /// Custom semantic checks beyond declarative AstRuleKind rules (runs in L3/L5)
    fn evaluate_domain(&self, input: &LifecycleEvalInput) -> Vec<Diagnostic>;
    fn plan_promote(
        &self, dom: &DomainState, target: &PhaseId, opts: &PromoteOpts, graph: &DomainGraph, snap: &WorkspaceSnapshot,
    ) -> Result<TransitionPlan, Vec<Diagnostic>>;
    fn plan_demote(
        &self, dom: &DomainState, target: &PhaseId, opts: &DemoteOpts, graph: &DomainGraph, snap: &WorkspaceSnapshot,
    ) -> Result<DemotionPlan, Vec<Diagnostic>>;
    fn on_transitioned(&self, event: TransitionEvent) -> Result<(), PluginErr>;
}
pub struct PromoteOpts { pub slice: Option<String>, pub walk: bool, pub approve: bool, pub wave: Option<PhaseId> }
pub struct DemoteOpts { pub slice: Option<String>, pub mode: DemoteMode, pub reason: String, pub forced: bool }
pub trait ContextPlugin {
    fn serialize(&self, slice: &ContextSlice) -> Result<String, PluginErr>;
}
pub trait SyncPlugin {
    fn target_files(&self, root: &Path) -> Vec<PathBuf>;
    fn render_fence(&self, map: &RepoMapSummary) -> String;
}
pub trait CodegenPlugin {
    fn compile_idl(&self, idl_path: &Path, out_dir: &Path) -> Result<(), PluginErr>;
    fn supported_idls(&self) -> Vec<String>; // "proto", "openapi", "smithy"
}
pub trait CommandPlugin {
    fn spec(&self) -> CommandSpec;
    fn run(&self, args: &[String], snapshot: &WorkspaceSnapshot) -> ExitCode;
}

pub struct GrammarQueries {
    pub exports: String,
    pub raw_imports: String,
    pub stubs: String,
    pub annotations: String,
    pub sql_tables: String,
    pub symbol_aliases: String,        // S-exp matching renamed imports/exports
    pub transparent_type_aliases: String, // S-exp matching `type A = primitive`
    pub wire_aliases: String,          // S-exp matching serde/json alias attributes
    pub io_calls: String,              // S-exp matching network/db/fs dispatch
    pub lossy_primitives: String,      // S-exp matching f32/f64/float currency & raw string IDs
    pub unbounded_queries: String,     // S-exp matching SQL without LIMIT or SELECT *
    pub debug_noise: String,           // S-exp matching println!, console.log, dbg!, print()
    pub insecure_shortcuts: String,    // S-exp matching skip_verify, CORS '*', dummy tokens
    pub telemetry_calls: String,       // S-exp matching span attributes & metric tag mutations
}

pub struct CompilerSpec {
    pub program: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub cwd: PathBuf,
}
```

**Declarative `LifecycleSchema` IR (`contracts/plugin-abi`):**
```rust
pub struct LifecycleSchema {
    pub plugin_id: String,
    pub initial_phase: PhaseId,
    pub phases: Vec<PhaseSpec>,
}
pub enum ApprovalEscalationTrigger { ContractsChanged, SchemaChanged, PublicApiChanged }
pub struct QuarantineSpec {
    pub min_upstream_phase: Option<PhaseId>,
    pub allow_fake_fallback: bool,
}
pub enum MountPolicy { Forbidden, DevFlagged, Staging, Production }
pub struct CiPhasePlan {
    pub l1_l6_scope: Vec<u8>,
    pub test_globs: Vec<String>,
    pub app_mount_policy: MountPolicy,
    pub strict: bool,
}
pub struct PhaseSpec {
    pub id: PhaseId,
    pub rank: u32,
    pub allowed_next: Vec<PhaseId>,
    pub approval: ApprovalPolicy,                    // Auto | Signed
    pub escalate_signed_if: Vec<ApprovalEscalationTrigger>, // ContractsChanged | SchemaChanged | PublicApiChanged
    pub write_rules: Vec<(LayerGlob, WriteAccess)>,  // Writable | AdditiveContractOnly | Locked | Forbidden
    pub ast_rules: Vec<(LayerGlob, AstRuleKind)>,    // Evaluated natively in Rayon L3 pass
    pub lexical_bans: Vec<(LayerGlob, Vec<String>)>,
    pub quarantine: QuarantineSpec,
    pub ci_plan: CiPhasePlan,                        // L1–L6 scope, test_globs, app_mount_policy, strict
}
pub enum AstRuleKind {
    NoFunctionBodies, NoBranchingOrDefaults, NoUntypedEscapeHatches, NoInfraAnnotations,
    StubOnlyWithSentinel, MaxStubsPerFile(u16), ZeroStubs, NoSilentSlop, PureOnly, RequirePureValueSignatures,
    NoProxyHopSlop, NoTypeCoercionEvasion,
    NoGlobalMutableState, NoCapturingClosures, NoUnsafeOrTransmute, NoDynamicEval, NoTestSkips, NoFakesInIntegration,
    NoPreShipCompatShims, NoPrematureCaching, RequireMinPortImplementations(u8), RequireBoundedIo,
    NoStaleFeatureFlags, NoDebugNoise, NoSilentResilience, RequireDeterministicTests,
    NoInsecureDevShortcuts, NoErrorErasure, NoUnboundedQueries, NoLossyPrimitives,
    RequireIdempotentMutations, NoIoInLoops, NoHighCardinalityLabels, RequirePinnedDependencies,
    ZeroPhantomOwnership, NoSharedMutableTestState, FreezeBaseline,
    EnforceExpandAndContractDdl,
    NoExportAliasing,
    NoTransparentTypeAliases,
    NoWireAliases,
    StrictSingleFileDir,
    NoSqlAliasMasking,
    MaxCognitiveComplexity(u16), NoExternalIo, ZeroCrossDomainImports,
    EnforceNamespaceOwnership, RequireBehavioralContractPass, RequireReachabilityBfs,
    RuleOfThreeClones, ZeroDeadExports, ZeroUnusedDeps, ZeroPragmas,
}
```

### 7.3 Two-Axis Plugin Lifecycle

#### Source URI Grammar
All external resources (presets and plugins) resolve via unambiguous, content-addressed URIs:
* `github:<org>/<repo>[//<subpath>]#<40-char-sha>`
* `git+https://<host>/<path>.git[//<subpath>]#<40-char-sha>`
* `https://<host>/<path>/<artifact>.<ext>#sha256:<64-char-hex>`
* `local:<workspace-relative-path>`

Floating references (`HEAD`, branch names, naked semver tags) are rejected at resolution time (`Exit 7`).

#### Binary Platform Portability Constraint
Remote stdio plugins (`runtime: stdio`) MUST NOT point to raw Git sources unless pre-built platform binaries are declared via `targets.<os-arch>` with explicit SHA-256 digests. Raw Git URIs without pre-compiled target maps are strictly limited to `runtime: wasm`.

#### Cold-Start Preset Scaffolding (`lasagna init`)
When `--preset <uri>` is supplied to `init`:
1. Resolver parses `SourceUri` and asserts 40-char commit SHA or HTTPS SHA-256.
2. Fetches bundle into temporary memory buffer, validates preset schema and topology templates.
3. Emits scaffolded files, generates `lasagna.yaml` referencing the URI, and writes `lasagna.lock` containing the `presets` entry with verified SHA-256 atomically.

#### A. Management Lifecycle (`lasagna plugin`)
* `add <uri>`: Fetches artifact into `.lasagna/cache/sources/` using git clone (sparse, depth=1) or HTTPS GET → asserts `40-char-sha` and `sha256` payload digest → parses plugin manifest & requested capabilities → prompts capability grant (or flags `--trust`) → updates `lasagna.lock` → refreshes `.lasagna/plugins.idx`.
* `list` / `update` / `remove`: Inspects lockfile pins, updates checksums, and purges stale `.lasagna/cache/` entries.
* `doctor`: Verifies lockfile checksums, probes external binaries (`tsc`, `cargo`, etc.) on `$PATH`, and reports ABI mismatches.
* **Offline Runtime Mandate:** CLI verification pipelines (`check`, `ci`, `promote`, `demote`, `ctx`) forbid all socket syscalls (`net: false`). All remote assets MUST exist in local cache with verified checksums.

#### B. Runtime Execution Lifecycle (6-State Machine)
Every active plugin traverses six deterministic states per invocation:
1. **`DISCOVER`:** Resolve enabled plugins from `lasagna.yaml` + `.lasagna/plugins.idx`.
2. **`VERIFY`:** Assert binary/WASM SHA-256 against `lasagna.lock` and check `abi_version` SemVer major equality. Mismatch aborts immediately (Exit `7`).
3. **`HANDSHAKE`:** Send `InitRequest { repo_root, resolved_config, active_domains }` → receive `PluginManifest { hooks, commands, requested_caps }`.
4. **`CAPABILITY_SANDBOX`:** Enforce `§7.4` permissions; terminate plugins requesting undeclared or forbidden capabilities.
5. **`EXECUTE`:** Dispatch batch IR payload (`rule-*`, `lifecycle-*`, `lang-*`) or hand over stdio (`cmd-*`) with W3C `traceparent` under strict execution bounds.
6. **`TEARDOWN`:** Issue `shutdown` signal / drop `wasmtime::Store`, emit `sandbox.plugin_exec` telemetry (`wasm_fuel_used`, `mem_mb`, `cap_denied`), and `SIGKILL` lingering child processes after `10s` default timeout.

### 7.4 Default-Deny Capability Model
Plugins carry zero implicit OS privileges. Permissions are granted strictly per hook class in `lasagna.lock`:

| Hook Class | `fs_read` | `fs_write` | `exec` (Subprocess) | `net` |
|---|---|---|---|---|
| `rule-*`, `ctx-*` | Workspace only | **Denied** | **Denied** | **Denied** |
| `lang-*` | Workspace only | **Denied** | Compiler delegate only | **Denied** |
| `codegen-*` | `contracts/*/idl/**` | `contracts/*/gen/**` only | IDL compiler only | **Denied** |
| `lifecycle-*` | Workspace + Git RO | **Denied** | Test/bench tools (declared) | **Denied** |
| `sync-*`, `cmd-*` | Workspace only | Declared target paths only | Declared only | Explicit opt-in |

### 7.5 Dual Execution Protocol
* **Fast Path — WASM / WASI (`wasmtime`):** Used by `rule-*`, `ctx-*`, `lifecycle-*` (`describe` / `evaluate_domain`), and custom AST queries. Plugins receive linear-memory `bincode`/JSON `ParsedModule[]` batches under a deterministic fuel limit (default `10_000_000` instructions) to prevent infinite loops.
* **Heavy Path — Batch JSON-RPC over Stdio:** External executables (`lasagna-plugin-<name>`) for `lang-*`, `lifecycle-*` (external test/bench gates), `sync-*`, and `cmd-*` communicate via newline-delimited JSON-RPC 2.0 on `stdin`/`stdout`. **Single-spawn batching:** CLI sends all target modules in **one batch request** per invocation—spawning one process per file is forbidden.

---

## 8. Imperative Adapters & Containment Mechanics (`adapters/`)

### 8.1 Post-Execution Containment & Scope Guard (`domains/containment/core`)
Enforces scope bounds across all workspace mutations regardless of mutation source (`bash`, editor, MCP tool):
1. **Write Target Glob Expansion:**
   - `{unit_root}` expands to the unit's resolved directory prefix (e.g. `domains/<id>`, `crates/<id>`, `packages/<id>`, `apps/<id>`, or `plugins/<id>`) per `topology.unit_roots`.
   - `{unit}` expands to active domain/app id under `--scope <id>`. In global/wave mode, `{unit}` acts as `*` matching any single unit segment.
   - Globs without leading `/` or `{unit_root}` are evaluated relative to repo root if they start with a macro-unit (`contracts/**`, `apps/**`), or relative to `{unit_root}` otherwise.
2. Inspects active worktree via `git diff --name-only` and `git status --porcelain`.
3. Asserts zero untracked or newly added files exist under any glob registered in `topology.legacy_paths`. Any additions trigger `LEGACY_EXPANSION_FORBIDDEN` (Exit 1).
4. Validates every dirty file against the active `PhaseSpec.write_rules` for that file's owning unit.
   - **Kernel Stamp Exemption:** `REPO_MAP.md` is exempt from `--scope` rejection if its working-tree BLAKE3 digest matches `.lasagna/cache/repo_map.blake3` produced during the active execution.
5. Fails immediately if any file in `containment.hard_control_locks` (`lasagna.yaml`, `lasagna.lock`, `**/manifest.yaml`, build manifests, non-fenced `AGENTS.md`/`AGENT.md`) is modified outside kernel transactions (`promote`, `demote`, `pin`, `plugin`, `sync`). Checked at Layer 0.
6. Scrubs `env_scrub` variables and resolves `exec` paths strictly to absolute binaries.
7. Any mutation violating scope or boundary locks triggers Layer 6 exit code `6`; `lasagna sweep` reverts violating paths.

### 8.2 Smart Harness Detector & Fenced Injector (`sync`)
Implements harness-agnostic sync via `plugins/sync-harnesses` (`[WP §6.5]`):
1. Scans repo root for known harness files: `AGENTS.md`, plus `sync-*` plugin targets (`§7.2`).
2. Renders a compact `<400`-token summary of `REPO_MAP.md`, active phase matrix, and mandatory `lasagna check` protocol.
3. Replaces text **strictly inside** `<!-- lasagna:begin -->` ... `<!-- lasagna:end -->` markers. If a detected file lacks markers, appends the fenced block at EOF. **Never overwrites user-authored instructions outside the fence.**

### 8.3 Worktree Anchors, Demotion & Non-Destructive Sweeper
* **Branch-Safe Phase Anchors:** `promote` records `phase_anchors.<PhaseId>: <git_HEAD_sha>` directly inside `domains/<dom>/manifest.yaml` before bumping `phase`, eliminating cross-branch global tag collisions.
* **Demotion Mechanics:**
  * `demote <dom> <target> --reason <text> --soft [--cascade]`: Enforces `max(current_phase.approval, target_phase.approval)`, propagates transitive revocation approvals when `--cascade` affects downstream `Signed` domains, sets domain phase to target, revokes downstream cutover readiness and `apps/*` production mount eligibility, leaving intra-domain implementations intact for continuous iteration.
  * `demote <dom> <target> --reason <text> --restore [--force]`: Enforces `max(current_phase.approval, target_phase.approval)`, verifies clean working tree under `domains/<dom>/` (unless `--force`), snapshots `pre_restore_diff_hash` + `ArtifactRef` hashes into `AuditEvent` (`ocsf_class_uid: 1001` + `3002`), reads `phase_anchors.<target>` SHA from `manifest.yaml`, executes `git checkout <sha> -- domains/<dom>/` excluding `manifest.yaml` while restoring/quarantining linked `contracts/<dom>/` and `apps/*` mounts per `DemotionPlan`, and writes the updated `manifest.yaml` post-checkout.
* **Non-Destructive Quarantine Sweeper (`sweep`):** Inspects working tree diffs against the base commit SHA. Captures `pre_blake3` hashes and moves violating, untracked, or out-of-scope files atomically into `.lasagna/quarantine/<timestamp>/` rather than deleting or hard-reverting them. Emits an audit event containing the quarantine manifest; files can be inspected or restored via `lasagna sweep --restore <quarantine-id>`.
* **Legacy Freeze Enforcement:** `sweep` unconditionally purges from the working tree (quarantining per the non-destructive policy above) any untracked or newly staged files located inside `topology.legacy_paths`.

### 8.4 Tree-Sitter Pool & Compiler Delegate Adapters
* **Native Grammar & Query Pool:** `domains/pipeline` compiles `tree-sitter` natively and executes `LanguageGrammar` (`.wasm` grammars + `.scm` S-expression queries) across Rayon thread-local parsers; `LanguagePlugin::resolve_imports` maps `RawImport`s post-cache.
* **Normalized Compiler Parsers:** Thin adapters execute `CompilerSpec` directly via OS `Command::new(&spec.program).args(&spec.args)` with injected `spec.env` (`isolation_env`). Shell invocation (`sh -c`, `bash -c`) is strictly forbidden.

### 8.5 Scaffolder Template Engine (`plugins/cmd-scaffolder`)
Embeds `minijinja` blueprints via `include_dir!` (`ts-api`, `rust-workspace`, `go-service`, `python-worker`) plus built-in lifecycle presets (`sdd-8`, `lean-4`, `lib-3`) and supports `lasagna preset create|list|validate` for custom org topology/lifecycle packs. Scaffolded `AGENTS.md` and `AGENT.md` templates emit the mandatory `## Negative Invariants` heading. Generated output contains **zero references or dependencies** on `lasagna` (`[WP §8.1]`).

### 8.6 Brownfield Onboarding & TTY Protocol (`apps/cli` & `plugins/cmd-scaffolder`)
* **Interactive Terminal Split-Pane (`apps/cli`):** On bare `lasagna init` with TTY, launches `crossterm`/`ratatui` UI displaying live repo tree preview, detected workspace crates, and preset selection. Non-TTY or `--yes` executes headless.
* **LOC Disqualification Gate:** If sniffed repo mass is $< 5,000$ LOC, emits mandatory low-mass ROI warning prior to blueprint generation.

### 8.7 `lasagna init` Transactional Backend Sequence
The `init` backend operates as an atomic two-phase commit (2PC) pipeline inside `plugins/cmd-scaffolder`:

1. **Workspace Inspection & Auto-Sniff (<15 ms):**
   - Traverses workspace roots using parallel `ignore::WalkBuilder`.
   - Inspects existing manifests (`Cargo.toml#workspace.members`, `pnpm-workspace.yaml`, `package.json#workspaces`, `go.work`).
   - Classifies existing directories into `auxiliary_paths` (`docs/`, `.github/`, `scripts/`, `examples/`), `legacy_paths` (`src/`, `legacy/`), and `unit_roots` (`crates/*`, `packages/*`, `domains/*`).
   - Sniffs existing AI harnesses (`AGENTS.md`).

2. **Preset Fetch & Lock Pinning:**
   - Resolves target `preset` (builtin or remote `SourceUri`). Asserts immutable commit SHA.
   - Calculates `preset_sha256 = blake3(preset_bundle_bytes)`.
   - Staged write: Prepares `lasagna.lock` pinning resolved preset digest and builtin plugin capabilities.

3. **Manifest & Topology Synthesis:**
   - Synthesizes `lasagna.yaml` containing resolved `unit_roots`, `auxiliary_paths`, `legacy_paths`, and `production_unit_kinds: [app, contract]`.
   - **Adopted Units:** Synthesizes `manifest.yaml` inside existing unit folders, stamped at `phase: P6` (if wired in app/entrypoint) or `P5` (if standalone domain), populating `phase_anchors.<phase>: <git_HEAD_sha>`.
   - **New Batch Units:** If `--add-domain <ids>...` is passed, scaffolds initial `P0` skeletons (`manifest.yaml`, `AGENT.md` with `## Negative Invariants`) atomically.

4. **Day-1 Baseline Ratchet Generation:**
   - Invokes Layer 1–Layer 3 AST static passes in-memory across all adopted units.
   - Collects all pre-existing architectural debt (token cap breaches, banned stems, impure core patterns, cross-domain imports).
   - Normalizes violations into debt keys: `(rule_id, canonical_file_path, normalized_ast_hash)`.
   - Staged write: Serializes sorted debt entries to `.lasagna/baseline.json`.

5. **Harness Fence Sync:**
   - Renders the `<400`-token system prompt containing active phase matrix, `REPO_MAP.md` summary, and `check` rules.
   - Atomically injects text between `<!-- lasagna:begin -->` and `<!-- lasagna:end -->` in all detected harness files.

6. **Atomic Commit & Rollback Guard:**
   - Acquires OS lock `.lasagna/.lock`.
   - Staged changes are written to `.lasagna/tmp/init/` and validated.
   - Atomic rename swaps `.lasagna/baseline.json`, `lasagna.yaml`, `lasagna.lock`, and synthesized `manifest.yaml` files into place via filesystem rename.
   - On any I/O or validation failure, purges `.lasagna/tmp/init/`, restores git status to pre-init state, and exits with code `1`.

7. **Ledger Audit & Smoke Verification:**
   - Appends `AuditEvent { category: ToolingMutation, action: "init", forced: false }` to `.lasagna/audit/events.jsonl` and updates `.lasagna/audit/head.sig`.
   - Immediately invokes `domains/pipeline::run_check(Scope::Global)`.
   - Emits passing Day-1 Check HUD with zero errors, baselined debt summary, and terminates with Exit `0`.

---

## 9. Lifecycle Orchestration (`plugins/lifecycle-sdd`), CI & Exit Contract

### 9.1 Built-in Top-Down Progressive Stubbing (`plugins/lifecycle-sdd`)
Emits canonical `P0–P7` bounds enforcing spatial call sequence (`contracts` → `flow` → `core` → `adapters` → `apps`):

| Phase | Approval | Boundary Locks & Domain Mutability | Enforced `AstRuleKind` & Lexical Rules | Quarantine / `apps/*` | L4 Compiler & L5 Test Gates |
|---|---|---|---|---|---|
| **`P-Spike`** | `Auto` | Boundaries unlocked; domain internal writable | Zero AST rules; rapid exploratory discovery | Upstream N/A; `apps/*` `Forbidden` | L1–L2 only |
| **`P0`** | `Auto` | `contracts/*` locked; domain internal locked (metadata only) | Acyclic `depends_on`; unique namespace declarations; zero code; no compat shims | Upstream N/A; `apps/*` `Forbidden` | L1–L2 only |
| **`P1`** | `Signed` | `contracts/<dom>/*` writable; domain internal locked | `NoFunctionBodies`, `NoBranchingOrDefaults`, `NoUntypedEscapeHatches`, `NoLossyPrimitives` | Upstream $\ge P1$; `apps/*` `Forbidden` | L4 typechecks `contracts/` |
| **`P2`** | `Auto` | `contracts/*` additive; domain internal writable | `StubOnlyWithSentinel`, `MaxStubsPerFile(5)`, `NoSilentSlop`, `RequireDeterministicTests` | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.smoke.*` |
| **`P3`** | `Auto` | `contracts/*` locked; domain internal writable | `flow/`: `ZeroStubs`, purity checks, `NoErrorErasure`, `NoIoInLoops`; `core/`: frozen stubs | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.flow.*` on fakes |
| **`P4`** | `Auto` | `contracts/*` locked; domain internal writable | `core/`: `ZeroStubs`, `RequirePureValueSignatures`, `PureOnly`, `NoPrematureCaching`, `NoLossyPrimitives`; freeze baseline | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.unit.*` + `*.prop.*` |
| **`P5`** | `Auto` | `contracts/*` locked; domain internal writable | `ports/`: `RequireMinPortImplementations(2)`; `adapters/`: `EnforceNamespaceOwnership`, bounded I/O, idempotent mutations | Upstream $\ge P4$; `apps/*` `Staging` | L4 full build; L5 behavioral suites |
| **`P6`** | `Signed` | `contracts/*` locked; domain internal writable; `apps/*` prod mount | `apps/*`: composition wiring only; domain: `RequireReachabilityBfs`, `RequirePinnedDependencies`, expand/contract DDL | Upstream $\ge P5$; `apps/*` `Production` | L4 full build; L5 full E2E suite |
| **`P7`** | `Signed` | `contracts/*` & release lockfiles locked; domain internal writable | `RuleOfThreeClones`, `ZeroDeadExports`, `ZeroUnusedDeps`, `ZeroPragmas`, `ZeroPhantomOwnership`, `StrictSingleFileDir` | Upstream $\ge P6$; `apps/*` `Production` | L4 `--strict`; L5 bench + SLSA |

### 9.2 Transactional `promote` / `demote` Flow
1. Acquire OS-kernel `flock` / `LockFileEx` on `.lasagna/.lock` (auto-releases on `SIGKILL`).
2. Load active `LifecyclePlugin`; invoke `plan_promote` (enforces `PhaseSpec.allowed_next`, `approval` policy, and `slice_target <= manifest.phase`, else `SLICE_EXCEEDS_DOMAIN_PHASE` Exit `2`) or `plan_demote` (clamping/quarantining any `slices` above `target` on domain-wide demotion).
3. Execute all target-phase verification layers, `target_phase >= until` pragma expiries, target quarantine floors, and test globs returned in `TransitionPlan` / `DemotionPlan`. Abort on any diagnostic.
4. For `ApprovalPolicy::Signed` promotions, assert `--sign` or detached `--sig <path>`. Verify signature against `.lasagna/allowed_signers` via `ssh-keygen -Y verify` or CI OIDC token. Stage `AttestationBundle` in `.lasagna/tmp/`.
5. For `demote --restore`, compute `pre_restore_diff_hash` and pre-checkout `ArtifactRef`s before running `git checkout` (scoped to `slices.<id>.paths` when `--slice` is active). Record `phase_anchors.<current_phase>: <HEAD_sha>` (or `slices.<id>.phase_anchors.<current_phase>`) inside `manifest.yaml` and update target `phase`.
6. Atomically write updated `domains/<dom>/manifest.yaml` (`write temp -> fsync -> rename`), emit `LifecycleTransition` (`Promote | DemoteSoft | DemoteRestore`) `AuditEvent`, and synchronously flush remote SIEM/OTLP.
7. Regenerate `REPO_MAP.md` atomically, run `lasagna sync`, invoke `LifecyclePlugin::on_transitioned`, and atomically promote staged attestations from `.lasagna/tmp/` to `.lasagna/attestations/<domain>-<phase>.intoto.jsonl`. Restore original `manifest.yaml` and purge `.lasagna/tmp/` on failure before releasing the OS lock.

### 9.3 Deterministic Exit Codes (`0–7`)
Agents and CI pipelines branch on exact exit codes without scraping prose.
Under `--no-fail-fast`, the process exits with the **highest-priority exit code** according to the precedence ladder: `7 > 6 > 3 > 2 > 1 > 5 > 4 > 0`.

| Code | Meaning | Primary Subsystem | Priority |
|---|---|---|---|
| **`7`** | Plugin / Telemetry Sink / Internal Fault | `plugin-registry` / `sandbox` / `telemetry` | 1 (Highest) |
| **`6`** | Scope / Git Containment Violation | `containment` / `telemetry` | 2 |
| **`3`** | Dependency / Purity / Ast Violation | `rule-dag-purity` / `pipeline` | 3 |
| | *(Fails: DAG cycles, cross-unit imports, `LEGACY_IMPORT_CONTAGION`, `NoIoInLoops`, `NoExportAliasing`, `NoLossyPrimitives`, `NoPrematureCaching`, `RequireBoundedIo`, `NoUnboundedQueries`, `RequireIdempotentMutations`, `RequireMinPortImplementations`, `NoHighCardinalityLabels`, `NoSqlAliasMasking`, `ABI_PIN_MISMATCH`)* | | |
| **`2`** | Lifecycle / Contract / Approval Violation | `lifecycle-*` / `containment` | 4 |
| | *(Fails: breaking contract drift, unverified cutover, missing cryptographic signature, `PROMOTE_REQUIRES_CURRENT_COMPLETE`, `PROMOTE_BLOCKED_BY_TRAILING_SLICE`, `NoPreShipCompatShims`, `NoWireAliases`, `FreezeBaseline`, `EnforceExpandAndContractDdl`)* | | |
| **`1`** | Spatial Topology / Nominal Type / Manifest Violation | `rule-topology` | 5 |
| | *(Fails: illegal depth, invalid YAML, `LEGACY_EXPANSION_FORBIDDEN`, `UNMAPPED_FILE_ERROR`, `SLICE_FORBIDDEN_IN_FULL_DOMAIN`, `SLICE_IN_LOCKED_LAYER`, `ZERO_LOC_FILE_FORBIDDEN`, `NoTransparentTypeAliases`, `RequirePinnedDependencies`, `ZeroPhantomOwnership`, `StrictSingleFileDir`)* | | |
| **`5`** | Compiler / Test / Zombie Failure | `lang-*` / `rule-dag-purity` | 6 |
| | *(Fails: compiler delegate errors, red contract tests, `RequireDeterministicTests`, `NoSharedMutableTestState`, orphan zombie files)* | | |
| **`4`** | Token Budget / Stub Ceiling / Slop / Debug Noise | `ctx-bpe` / `pipeline` | 7 |
| | *(Fails: `NoSilentSlop`, `NoSilentResilience`, `NoDebugNoise`, `NoInsecureDevShortcuts`, `MaxStubsPerFile`, `INVALID_PRAGMA`, token caps)* | | |
| **`0`** | Pass | Pipeline | 8 (Lowest) |

**Report-sink & pagination exit conditions** (evaluated before the pipeline precedence ladder; the sink error overrides the pipeline exit code because an unwritten/misplaced report is a governance failure, not a diagnostic failure):

| Condition | Exit | Priority | Subsystem |
|---|---|---|---|
| `--output` resolves outside `reporting.output_dir` / `.lasagna/**` without `allow_out_of_scope` or `--allow-out-of-scope-write` | **`6`** | 2 | `containment` |
| `--output` resolves to a `hard_control_locks` entry (`.git/**`, `lasagna.yaml`, `lasagna.lock`, `REPO_MAP.md`, `AGENTS.md`, non-fenced `AGENT.md`) | **`1`** | 5 | `rule-topology` |
| `--output` resolves to a live unit source file (belt-and-suspenders with §4.0.3) | **`1`** | 5 | `rule-topology` |
| Config invalid at L1: `state_footer: none`, `default_page_size: 0`, `max_page_size: 0`, unknown `filename_template` variable, `default_page_size > max_page_size` | **`1`** | 5 | `rule-topology` (`CONFIG_RELAXATION_DENIED`) |
| Disk write failure (`ENOSPC`, `EACCES`, fsync/rename failure under `atomic_write: true`) | **`7`** | 1 | `platform` |
| `max_bytes` exceeded | unchanged | — | truncate + `"truncated": true` + `WARN` |
| `--limit > max_page_size` | unchanged | — | clamp + `WARN` |
| `--page > total_pages` | unchanged | — | empty `items[]` + `WARN` |
| `--page`/`--limit` under `--format sarif` | unchanged | — | full report emitted + `WARN` |
| `--page`/`--limit` under file sink (`bypass_on_file_output: true`) | unchanged | — | full report emitted + `WARN` |
| Parse-time rejection: `--limit 0`, `--page 0`, `ctx --page/--limit`, `mcp --output/--page/--limit`, plugin without `supports_report` receiving `--output` | **`1`** | 5 | `apps/cli` |

**Precedence interaction:** `7` (sink write failure) and `6` (containment) override the pipeline exit code — a failed report write means the CI artifact is missing, which is indistinguishable from a failed run. `1` (config/forbidden-target) merges with pipeline `1`; if the pipeline produced a stricter error (`2`, `3`, `5`), the stricter code wins because the diagnostic content matters more than the sink target being wrong — the footer will surface both.

---

## 10. Testing, Benchmarking & Self-Hosting Strategy

### 10.1 Test Pyramid
* **Pure Unit & Property Tests (`domains/*/tests/`, `plugins/*/tests/`):** `proptest` fuzzing `rule-dag-purity` against randomized cyclic/acyclic graphs, `forbidden_targets` + `except:` overrides, `semantic_drift` fuzzy/synonym collisions, `rule-topology` path traversal, `file_limits`, `warn_threshold`, `LifecycleSchema` rule evaluation, and `plugins/lifecycle-sdd` `P0–P7` transition invariants without touching disk.
* **Golden Snapshot Tests (`insta`):** Byte-exact snapshot assertions for `--format agent-json`, `CheckStateFooter` (`§3.4`), OCSF/SARIF 2.1.0 outputs, `Redactor` secret scrubbing, `ctx` stripped outputs, and fenced `sync` mutations.
* **Ephemeral Git Harness:** Integration suite creating temporary Git repositories via `tempfile` to verify `check` auto-refresh/CI parity of `REPO_MAP.md`, `external_roots` sibling contract verification, `preset create|validate`, `promote`, `demote --cascade`, `demote --restore` pre-checkout diff hashing and `max(current, target)` approval gating, `contract-diff`, worktree `sweep` pre-revert hashing, BLAKE3 + `head.sig` audit chain tamper detection, `in-toto` signature rejection, behavioral contract test suites, and plugin timeout recovery end-to-end.

### 10.2 Latency Benchmark Suite
Automated `criterion` benchmarks run against synthetic `10k`, `50k`, and `100k` LOC polyglot workspaces in CI. Any regression violating `50k LOC AST pass < 250 ms` (`§0.2`) blocks release tagging.

### 10.3 Self-Hosting CI Gate
`lasagna-cli` eats its own dogfood on every commit:
1. Build `./target/release/lasagna` from workspace source.
2. Execute `./target/release/lasagna check --strict` and `./target/release/lasagna ci --strict` against `lasagna-cli`'s own repository tree (`§2`).
3. Verify `cargo tree` across `apps/cli`, `domains/*`, and `plugins/*` confirms zero cross-domain and zero cross-plugin crate dependencies (`§2.2`).

---
*End of `lasagna-cli.architecture.md`*



