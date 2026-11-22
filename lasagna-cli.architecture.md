
# `lasagna-cli.architecture.md` — System & Implementation Specification
**Version:** 1.0-draft  
**Implements:** `lasagna.whitepaper.md` (referenced inline as `[WP §X.Y]`)  
**Target Artifact:** `lasagna` (single static binary + native MCP server)

---

## 0. System Mandate, SLAs & Adversarial Threat Model

### 0.1 Mandate & Zero-Runtime Contract
`lasagna` is the mechanical enforcement kernel specified in `[WP §8.4]`. It operates strictly at dev-time and CI-time (`[WP §0.3]`, `[WP §8.1]`), executing:
1. Fast-path containment and cleanup (`sweep`).
2. Fail-fast 6-layer verification with AST clone detection and slop rejection (`[WP §8.3]`).
3. Lifecycle state transitions (`promote`, `demote`, `contract-diff`) (`[WP §5]`).
4. Strict namespace isolation (`tables`, `cache`, `events`, `routes`, `env`).
5. Token-budgeted context packing (`ctx`, `bloat`) (`[WP §6.2]`).
6. Plugin-first dynamic command and rule dispatch (`[WP §8.4]`).
7. Granular kernel observability, BLAKE3-chained audit logging, and SLSA/in-toto phase attestation (`audit`).

### 0.2 Latency & Resource SLAs
Agentic harnesses invoke `check` synchronously inside tight tool-call loops. Latency budgets are hard architectural constraints:

| Operation | Workload Baseline | Hard Latency SLA | Peak RSS |
|---|---|---|---|
| Fail-Fast Layers 1–2 (`check`) | 50k LOC repo | `< 20 ms` | `< 30 MB` |
| Layer 3 AST pass (warm cache) | 50k LOC repo, 5 dirty files | `< 50 ms` | `< 40 MB` |
| Layer 3 AST pass (cold cache) | 50k LOC repo | `< 250 ms` | `< 60 MB` |
| `ctx <domain>` serialization | 12k token slice | `< 35 ms` | `< 20 MB` |

### 0.3 Agentic Threat Model
Autonomous agents routinely attempt accidental or heuristic bypasses during error-recovery loops (`[WP §1.5]`, `[WP §6.5]`). The CLI treats all agent inputs and workspace writes as **untrusted**:

| Threat Vector | Failure Mode | Mechanical Mitigation |
|---|---|---|
| **Path Traversal & Symlinks** | Agent attempts path escape or symlink mutation outside domain scope. | Layer 6 evaluates canonical paths of all dirty git objects against repo root and active `--scope` before passing. |
| **Control-Plane & Baseline Tampering** | Agent edits `lasagna.yaml`, `REPO_MAP.md`, `.lasagna/baseline.json`, flips `phase: P4` in `manifest.yaml`, or disables `.git/hooks`. | Layer 6 fails immediately if locked control files are modified outside dedicated kernel transactions (`check`, `promote`, `demote`, `baseline`, `plugin`). |
| **Self-Certification Bypass** | Agent invokes `lasagna promote` after writing dummy passes. | `approval_policy` blocks `CiOrHuman` transitions locally. Layer 6 rejects unauthorized phase ceiling promotions. |
| **Unchecked Demotion / Wipe** | Agent demotes a `P5+` domain locally or runs `demote --restore` to wipe code/locks without trace. | `demote` enforces `max(current.approval, target.approval)`, requires `--reason`, snapshots `pre_restore_diff_hash`, and emits signed attestation on `Signed` phases. |
| **Build-Artifact Stomping** | Concurrent agents share root `target/` or `dist/` directories, corrupting artifacts or blocking on cargo locks. | `containment.isolation` forces compiler/test delegates and MCP sessions to emit under `target/agent-<session>/`. |
| **Locked Contract Bypass** | Agent modifies `contracts/B/*` while assigned to `payment`, or alters frozen contract at `P2+`. | `--scope` diff lock + `contract-diff` AST comparator rejects unauthorized contract edits without `--allow-contract-change`. |
| **Shell Redirection Escape** | Agent writes rogue files using raw `bash` (`cat <<EOF`, `sed`, `tee`). | Post-task `lasagna check --scope <domain>` inspects `git status --porcelain`; `sweep` auto-reverts out-of-scope and locked-layer mutations (`[WP §6.5]`). |
| **Hostile / Buggy Plugin** | Third-party `rule-*` plugin reads `.env` secrets, mutates files, or enters an infinite loop. | Default-deny capability sandbox + WASM fuel limits / subprocess `SIGKILL` timeouts (`§7.4–7.5`). |
| **Namespace Hijacking** | Domain modifies foreign DB table, cache prefix, or route without declared ownership. | Mechanical verification of `owns_*` in `manifest.yaml` against parsed AST literals (`§5.3`). |
| **Silent Slop Insertion** | Agent inserts empty catch blocks or dummy returns (`return true`) to pass stub checks. | `AstRuleKind::NoSilentSlop` AST inspection immediately exits with code `4` (`§5.4`). |
| **Audit Log Tampering & Actor Spoofing** | Agent deletes/truncates gitignored `.lasagna/audit/events.jsonl` or spoofs `GIT_AUTHOR_EMAIL`/MCP `clientInfo`. | BLAKE3 chain anchored by `.lasagna/audit/head.sig` + rotation bridge hashes + synchronous category-driven SIEM flush; `ActorIdentity` binds OS `uid`/`ppid`, CI OIDC, or key fingerprint (`§3.4`, `§6.5`). |
| **Forged Phase Approval** | Agent fabricates `P6`/`P7` promotion without human/CI cryptographic sign-off. | `ApprovalPolicy::Signed` requires valid `cosign`/`gpg`/`ssh-keygen` signature over `in-toto` SLSA v1.0 provenance (`§9.2`). |
| **Telemetry Secret Leak** | AST diagnostic snippets or CLI args export credentials to external SIEM/OTLP sinks. | Pure `Redactor` pass scrubs all workspace `owns_env` keys, credential regexes, and high-entropy tokens prior to disk write or sink serialization (`§6.5`). |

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
│   ├── kernel-ir/               # WorkspaceSnapshot, ParsedModule, Diagnostic, CheckStateFooter
│   └── plugin-abi/              # 6 hook traits, LifecycleSchema, CapabilitySpec, JSON-RPC wire types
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
│   ├── sync-harnesses/          # AGENTS.md / CLAUDE.md / .cursor fenced block injector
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
      contracts/plugin-abi ──▶ contracts/kernel-ir
```

* **Compile-Time Boundary Guarantee:** Because `domains/containment/Cargo.toml` does not import `domains/pipeline`, and `plugins/lang-rust` cannot import `plugins/rule-dag-purity`, cross-unit leakage is physically rejected by `rustc` before `lasagna check` runs.

### 2.3 Intra-Domain Layer Mapping
Kernel domains under `domains/<name>/` use `[WP §3.2]`, while built-in extensions under `plugins/<name>/` use the lean `allowed_layers: [core, assets, tests]` preset:

```text
domains/containment/
├── Cargo.toml          # Depends strictly on `contracts/kernel-ir` and `contracts/plugin-abi`
├── manifest.yaml       # id: containment | kind: kernel | phase: P5
├── AGENT.md            # <= 600 tokens operational spec
├── lib.rs              # Exports `pub mod flow;` (core, ports, adapters remain crate-private)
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

* **Visibility Enforcement:** `domains/*/lib.rs` exports **only** `flow` (`pub mod`); `core`, `ports`, and `adapters` remain crate-private (`mod`). `plugins/*/lib.rs` exports only its `Plugin` trait implementation struct.

## 3. Canonical Domain Model & Intermediate Representation (IR)

All data structures in `contracts/kernel-ir` are pure, serializable (`serde`, `bincode`), and shared across kernel domains and plugins (`§2.2`).

### 3.1 `WorkspaceSnapshot`
Constructed by `domains/pipeline` prior to L1 execution:

```rust
pub struct WorkspaceSnapshot {
    pub repo_root: PathBuf,
    pub config: ResolvedGlobalConfig,
    pub lifecycle_schema: LifecycleSchema,
    pub resolver_configs_hash: [u8; 32], // Hash of tsconfig.json, Cargo.toml, go.mod, pyproject.toml
    pub external_roots: BTreeMap<String, PathBuf>, // Resolved canonical sibling contract roots
    pub domains: BTreeMap<DomainId, DomainState>,
    pub plugins: BTreeMap<DomainId, DomainState>, // Populated when topology.units.extensions is enabled
    pub contracts: BTreeMap<ContractId, ContractState>,
    pub apps: Vec<CommonUnit>,
    pub packages: Vec<CommonUnit>,
    pub platforms: Vec<CommonUnit>,
    pub infra: Vec<CommonUnit>,
    pub unmapped_files: Vec<PathBuf>, // Immediate Layer 1 failure if non-empty
}

pub struct ControlFiles {
    pub agent_md_path: PathBuf,
    pub agent_md_bytes: u64,
    pub has_negative_invariants: bool, // Verifies `## Negative Invariants` heading presence
}

pub struct DomainState {
    pub id: DomainId,
    pub manifest: DomainManifest,     // phase: PhaseId, owns, owns_tables, depends_on, quarantined_fakes, phase_anchors
    pub layers: BTreeMap<LayerKind, Vec<PathBuf>>, // Flow, Core, Ports, Adapters, Assets, Tests
    pub control_files: Option<ControlFiles>, // AGENT.md path + byte size (optional for kind: plugin)
    pub topology_mode: TopologyLayout, // Flat | Dir | Hybrid(LayerConfig)
}

pub struct CommonUnit {
    pub id: String,
    pub kind: UnitKind,
    pub root_dir: PathBuf,
    pub layers: BTreeMap<LayerKind, Vec<PathBuf>>,
    pub root_files: Vec<PathBuf>,
}

pub enum UnitKind { Domain, Kernel, Plugin, Contract, App, Platform, Package, Infra }
pub enum LayerKind {
    Flow, Core, Ports, Adapters, Assets, Tests,
    Idl, Gen, Routes, Workers, Wiring, Manifests, Charts,
}
/// Canonicalized at parse time (`contracts/foo` -> `contracts.foo`) so `implements` and `depends_on` share keys.
pub struct ContractId(pub String);
pub enum ContractMode { Owned, Consumer }
pub enum DiscoveryMode { Static, Dynamic, Hybrid }
pub struct ReachabilitySpec {
    pub discovery: DiscoveryMode,
    pub entrypoint: Option<PathBuf>,
}

pub struct ContractState {
    pub id: ContractId,
    pub owner_domain: DomainId,
    pub external_root: Option<String>, // Present when resolved from `reachability.external_roots`
    pub version: String,             // e.g. "v1", "v2"
    pub content_hash: [u8; 32],      // blake3 hash of exported types/constants
    pub abi_hash: [u8; 32],          // Structural hash of breaking public signatures only
    pub exported_types: Vec<ExportedSymbol>,
    pub constants: Vec<ExportedConstant>,
    pub phase: PhaseId,              // P1 Draft | P6 Immutable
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
    pub max_cyclomatic: u16,
    pub fn_fingerprints: Vec<FnFingerprint>, // AST subtree hash for Rule-of-Three clone detection
    pub loud_stubs: Vec<LoudStubSite>,      // Verified todo!()/unimplemented!() with phase targets
    pub silent_slop_hits: Vec<SilentSlopSite>, // Illegal empty catch or mock returns
    pub purity_violations: Vec<PurityHit>,
    pub pragmas: Vec<InlinePragma>,   // e.g., `// lasagna-ignore: purity (reason: ...)`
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
    pub trace_id: [u8; 16],           // Correlates footer directly to OTLP/SIEM AuditEvent
    pub scope: String,                // "all" or active domain
    pub phase_summary: Vec<(DomainId, PhaseId)>,
    pub passed_layers: u8,            // e.g., 4 of 6
    pub loud_stubs: (u32, u32),       // (active_allowed, next_gate_blockers)
    pub dirty_files_count: u32,
    pub task_tokens: (u32, u32),      // (current, budget_cap)
    pub token_warn: bool,             // True when current >= budget_cap * warn_threshold
}

pub enum ActorAuthStrength { VerifiedOidc, SignedKey, LocalOsCred, UnverifiedClaim }

pub struct ActorIdentity {
    pub kind: ActorKind,              // Human | Agent | Ci
    pub id: String,
    pub session_id: Option<String>,
    pub host: String,
    pub os_uid: Option<u32>,
    pub ppid_comm: Option<String>,
    pub key_fingerprint: Option<String>,
    pub oidc_subject: Option<String>,
    pub auth_strength: ActorAuthStrength,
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

**Rendered TTY Footer Example (~45 tokens):**
```text
[STATE: payment@P3 | Layers: 6/6 PASS | Stubs: 3 allowed (2 blocking P4) | Clones: 0 | Dirty: 1 | Tokens: 9,840/12,000 [WARN >=80%] | trace:9f8a1c02]
```

---

## 4. Command Surface, Dynamic Dispatch & MCP Harness

### 4.1 Core Reserved Commands
Reserved kernel verbs cannot be overridden by plugins:

| Command | Primary Flags | Orchestrated Domains | Action |
|---|---|---|---|
| `lasagna init` | `--preset <name>`, `--lifecycle <preset>`, `--lang <id>` | `cmd-scaffolder` | Generates root topology, compact `lasagna.yaml`, `AGENTS.md`, starter blueprints. |
| `lasagna preset` | `create <name> --from <dir> \| list \| validate` | `cmd-scaffolder`, `lifecycle-*` | Authors, validates, and lists portable topology + lifecycle preset bundles. |
| `lasagna add domain <id>` | `--layout <flat\|dir>`, `--lang <id>` | `cmd-scaffolder`, `rule-topology` | Scaffolds domain tree under requested topology mode with initial `P0` manifest. |
| `lasagna add contract <id>` | `--idl <proto\|openapi\|native>` | `cmd-scaffolder` | Scaffolds dedicated `contracts/<id>` crate/package. |
| `lasagna codegen <id>` | `--strict` | `plugin-registry`, `sandbox`, `codegen-*` | Compiles IDL in `contracts/<id>/idl/` to `contracts/<id>/gen/` via `codegen-*` plugin. |
| `lasagna sync` | `--dry-run` | `containment`, `sync-harnesses` | Detects harness files (`CLAUDE.md`, `.cursor/rules/`, etc.) and updates fenced blocks (`ToolingMutation` audited). |
| `lasagna check` | `--scope <dom>`, `--format <tty\|agent-json\|sarif>` | `pipeline`, `containment`, active plugins | Executes 6-layer fail-fast pipeline, atomically updates `REPO_MAP.md` on local pass (asserts parity in `--strict`), and emits `<250`-token State Footer (`§6.1`). |
| `lasagna ci` | `--strict`, `--base <ref>` | `pipeline`, `lifecycle-*`, `rule-dag-purity` | Executes plugin-defined `CiPhasePlan`, asserts `REPO_MAP.md` parity, checks mixed-phase quarantine, and runs `contract-diff` (`§9.1`). |
| `lasagna promote <dom> <phase>` | `--slice <id>`, `--dry-run`, `--walk`, `--approve`, `--sign`, `--sig <path>` | `containment`, `lifecycle-*`, `telemetry` | Validates `plan_promote`, enforces `approval_policy` & SLSA attestation signing, records `phase_anchors`, bumps `manifest.yaml` (`§9.2`). |
| `lasagna demote <dom> <phase>` | `--slice <id>`, `--reason <text>`, `--soft [--cascade]` \| `--restore [--force]`, `--sign`, `--sig <path>` | `containment`, `lifecycle-*`, `telemetry` | Enforces `max(current, target)` approval, captures `pre_restore_diff_hash`, quarantines/restores domain or slice, refreshes `REPO_MAP.md`, and emits audited `LifecycleTransition` (`§9.2`). |
| `lasagna contract-diff` | `--base <git-ref>` | `pipeline`, `rule-dag-purity`, `lifecycle-*` | Semantic AST diff on `contracts/<id>` detecting breaking API/type changes (`§5.4`). |
| `lasagna ctx <dom>` | `--slice <id>`, `--layer <L>`, `--tier <auto\|full\|sigs\|used>` | `ctx-bpe`, `ctx-*` | Packs Tier 2+3 context with tiered `depends_on` body/doc/symbol stripping (`[WP §6.1–6.2]`). |
| `lasagna bloat` | `--top <N>` | `ctx-bpe` | Ranks domains/files by BPE token cost against `lasagna.yaml` caps. |
| `lasagna sweep` | `--force --reason <text>`, `--scope <dom>`, `--session` | `containment` | Purges untracked residual debris and reverts session-dirty out-of-scope edits (`[WP §6.5]`). |
| `lasagna baseline` | `init \| prune --reason <text>` | `pipeline`, `telemetry` | Initializes or trims `.lasagna/baseline.json` legacy tech-debt ratchet under `ToolingMutation` audit. |
| `lasagna audit` | `verify [--attestations] \| export --format <ocsf\|sarif\|slsa> --since <ref>` | `platform/telemetry` | Verifies `.lasagna/audit/events.jsonl` BLAKE3 chain + `.lasagna/audit/head.sig` + rotation bridges + `.lasagna/attestations/`, or exports redacted bundles (`§6.5`). |
| `lasagna plugin` | `add \| list \| update \| remove \| doctor` | `plugin-registry`, `sandbox`, `telemetry` | Manages plugin lockfile (`lasagna.lock`), ABI health, and cache; emits `SupplyChainChange` audit events (`§7.3`). |
| `lasagna mcp` | `--stdio` \| `--sse <addr>` | `apps/mcp-server` | Launches native MCP server harness. |

### 4.2 Dynamic Plugin Command Routing (`cmd-*`)
`apps/cli` parses `clap` with `allow_external_subcommands(true)`. To avoid spawning plugins on `--help` or unrelated core commands:
1. `domains/plugin-registry` maintains a pre-indexed manifest cache at `.lasagna/plugins.idx` storing registered `CommandSpec { name, about, plugin_id }`.
2. Unrecognized top-level verbs (e.g., `lasagna openapi diff`) resolve against `.lasagna/plugins.idx` in `<1ms` and dispatch via `cmd-*` hook (`§7.2`).
3. If a plugin command collides with a core reserved verb (`§4.1`), top-level registration fails at `plugin add`; users invoke it via explicit namespace `lasagna x <plugin_id> <args>`.

### 4.3 Native MCP Server (`apps/mcp-server`)
Exposes all registered CLI commands dynamically through JSON-RPC tool definitions:
* **Identity & Trace Binding:** Extracts `clientInfo.name` and `session_id` (tagged `auth_strength: UnverifiedClaim`) alongside OS `uid`/`ppid` and W3C `_meta.traceparent` into `ActorIdentity` (`kind: Agent`) and `TraceSpan` context.
* **Build Isolation Binding:** Binds active `session_id` to `target/agent-<session_id>/` when `containment.isolation.mode: require-target-prefix` is active.
* `lasagna_ctx`: Accepts `domain`, optional `slice`, `layer`, `tier`; returns packed context with write locks and token budget counts.
* `lasagna_check`: Returns structured diagnostics and State Footer.
* `lasagna_promote`: Executes gate check and updates manifest.
* `lasagna_sweep`: Cleans out-of-scope debris within the active worktree.

---

## 5. Core Engine Internals (`core/` Pure Logic)

All functions inside `domains/*/core/` and `plugins/*/core/` accept immutable `contracts/kernel-ir` structs and return `Result<T, E>` or `Vec<Diagnostic>` with **zero filesystem or subprocess side effects** (`[WP §4.2]`).

### 5.1 Topology & Whitelist Engine (`plugins/rule-topology/core`)
* **Granular Layout Resolver:** Evaluates configured `layout` per layer (`flat` vs `dir`). Rejects mixed conventions within the same layer directory.
* **Macro-Unit & Naming Resolver:** Enforces configured `topology.defaults` across all macro units (`domain`, `kernel`, `plugin`, `contract`, `app`, `platform`, `package`, `infra`), `naming.flat_pattern` (skipped when `enforce_flat_pattern: false`), `naming.fakes_dir` (populating `ParsedModule.is_fake_adapter`), `naming.test_tiers`, and `barrel_policy`.
* **Unit-Root Whitelist:** Control metadata (`manifest.yaml`, `AGENT.md`), language resolver configs (`Cargo.toml`, `package.json`, `tsconfig.json`, `go.mod`, `pyproject.toml`), and unit entrypoints (`lib.rs`, `main.rs`, `bootstrap.rs`, `index.ts`) are whitelisted at every unit root.
* **Auto-Mass Resolution:** When `manifest.layout` is omitted and unit LOC $< \texttt{min\_viable\_mass\_loc}$, resolves to `flat` without `ports/` prior to falling back to `topology.defaults`.
* **Slice Layout Constraint:** Any layer targeted by `manifest.slices.<id>.paths` MUST use `dir` layout (`SLICE_REQUIRES_DIR_LAYOUT`, Exit `1`); `flat` layers always inherit `manifest.phase`.
* **Extension & Layer Whitelist Resolver:** Enforces configured `topology.units` (enabling `plugins/*` only when declared) and per-unit `allowed_layers` (`[flow, core, ports, adapters, tests]` default; custom subsets such as `[core, assets, tests]` when configured).
* **Unit Mass & Ceiling Guard:** Enforces `min_viable_mass_loc` (flat floor), `max_loc_per_unit`, and `max_files_per_layer`.
* **Banned Stem Matcher:** Rejects file stems matching `utils`, `helpers`, `common`, `misc`, `shared`, `temp`, `scratch`, `debug`, or regex `.*(_v\d+|_old|_copy|\.bak)$`.
* **Phase-Gated File Limits:** Evaluates `topology.file_limits` strictly on phase-unlocked layers: `0` files in `dir` mode emits `TOPOLOGY_EMPTY_LAYER`; `1` file in non-exempt `dir` layers (`min_exempt_layers: [ports, assets, tests]`) emits `TOPOLOGY_SINGLE_FILE_DIR` (warn in `P2–P6`, error in `P7` / `--strict`, recommending `flat`); exceeding `dir_layer.max` (`8`), `unit_impl_max` (`16`), `contract_max` (`6`), or `tests_max` (`20`) fails L1.
* **Negative Invariants Guard & External Roots:** Verifies root `AGENTS.md` and every `AGENT.md` (mandatory on `kind: domain | kernel`, checked if present on `kind: plugin`) contain `containment.negative_invariants.anchor` (`## Negative Invariants`), and resolves `reachability.external_roots` sibling contract paths with canonical traversal guards.
* **Codegen Exemption:** Paths matching `topology.exemptions.codegen.paths` are exempt from AST cyclomatic, token caps, and (when `bypass_depth: true`) `max_depth`; verified solely by IDL checksum parity against `contracts/*/idl/**`.

### 5.2 3-Tier Config & Pragma Resolver (`plugins/rule-topology/core`)
Config precedence resolves deterministically from lowest to highest specificity:
$$\text{Preset Defaults} \prec \text{Root } \texttt{lasagna.yaml} \prec \text{Domain } \texttt{manifest.yaml} \prec \text{Inline Pragma}$$
* **Check vs. Parameter Reconciliation:** Parameter/output blocks (`token_budget`, `telemetry`, `containment.isolation`) deep-merge partial overrides over defaults and never silently disable check engines. Explicit `severity: off` overrides are rejected at `P7` and `--strict`.
* **Declarative Layering Bans (`forbidden_targets`):** Evaluates `{ source, pattern, except, severity }` rules over import/config/doc paths prior to inline pragmas, eliminating per-file suppression clutter for declared architectural exceptions.
* **`phase_overrides` Merge Semantics:** Merges by `PhaseId`: `approval` and `quarantine.min_upstream_phase` take `max`; `write_rules` takes stricter `WriteAccess`; `ast_rules`, `lexical_bans`, and `escalate_signed_if` take set union.
* **Monotonic Tightening Law:** When `lifecycle.enforce_monotonic_tightening: true`, `lasagna.yaml#lifecycle.phase_overrides` and `manifest.yaml` overrides may only add restrictions, raise `min_phase`/`approval`, set `slice.phase <= manifest.phase` (with disjoint `paths`), or lower effective post-multiplier budgets (`manifest.token_budget.per_file <= base_cap * profile.token_multiplier`); relaxing invariants emits `CONFIG_RELAXATION_DENIED` (Exit `1`).
* **Mandatory Pragma Reason & Expiry:** Inline suppressions (`// lasagna-ignore: <rule_id> (reason: <text>, until: P<n>)`) missing a non-empty `reason:` or expired/invalid `until:` target are rejected as `INVALID_PRAGMA` and do not suppress diagnostics.

### 5.3 DAG & Zombie Guillotine (`plugins/rule-dag-purity/core`)
* **Two-Phase Import Resolution:** `domains/pipeline` emits `RawImport` specifiers; `LanguagePlugin::resolve_imports` maps path aliases (`tsconfig.json`, `Cargo.toml`, `go.mod`, Python packages) to canonical repo `ImportEdge`s before graph construction.
* **Cycle Detection:** Runs `petgraph::algo::tarjan_scc` on both `DomainGraph` and intra-domain layer graphs. Any strongly connected component with `len() > 1` or self-loop triggers `DAG_CYCLE_DETECTED`.
* **Cross-Unit Import Guillotine:** Any direct import between distinct `domains/*` or `plugins/*` (`src.unit != dst.unit`) is immediately rejected. Inter-unit edges MUST target `contracts/<id>` or `packages/*`.
* **Core Boundary Enforcement:** `core/` functions MUST NOT accept closures, interface/trait objects, or mutable references from external layers (`CORE_IMPURE_SIGNATURE`).
* **Flow Role Purity:** `flow/` functions allow arbitrary control-flow branching over `Result`/`Option` and port calls. Functions containing business calculations, arithmetic operations, raw SQL, or regex emit `FLOW_PURITY_LEAK`.
* **Env Lookup Ban:** AST pass bans calls to `std::env::*` or `process.env` in `domains/*/core/*` and `domains/*/adapters/*`. Violations emit `ENV_LEAK_IN_DOMAIN`.
* **Namespace & Semantic Drift Check:** Validates parsed AST literals in `adapters/` against declared manifest keys (`owns_tables`, `owns_cache_prefixes`, `owns_events`, `owns_routes`, `owns_env`), emitting `NAMESPACE_COLLISION` with deterministic edit-distance `did you mean` hints in `agent_fix_hint`. Runs `semantic_drift` (Levenshtein `<= 2`, `min_word_length: 5`, configured `synonyms`) across `contracts/*/exports` and `manifest.yaml` `owns*` declarations.
* **Stub Density Ceiling:** Enforces `ast_rules.anti_slop.max_stubs_per_file` (`5`) across `ParsedModule.loud_stubs`.
* **Technical Rule-of-Three:** Hashes normalized AST function subtrees in `domains/*/core/*`. Non-business utility subtrees appearing across $\ge 3$ domains with node count $\ge 15$ emit `RULE_OF_THREE_CLONE`.
* **Schema Table Isolation:** Compares `ParsedModule.sql_tables` in `adapters/`: table reads must be declared in `manifest.owns_tables` or `manifest.reads_tables`; table mutations (`INSERT`, `UPDATE`, `DELETE`) on foreign tables or undeclared tables emit `CROSS_DOMAIN_TABLE_ACCESS`.
* **Zombie / Orphan Pruning:** When active `PhaseSpec` enables `RequireReachabilityBfs`, builds `ModuleReachability` and runs BFS from `apps/*`, `contracts/*`, `*/tests/*`, plus `manifest.reachability.entrypoint` for units with `discovery: dynamic | hybrid`. Any unvisited implementation file in `flow/`, `core/`, `adapters/`, or `plugins/` emits `RESIDUAL_ZOMBIE_FILE` (`[WP §6.5]`).
* **Contract Mode Verification:** Evaluates `contract_mode: owned` (`contracts/<id>` coverage) vs `contract_mode: consumer` (signature parity against `implements: contracts/<abi>`).

### 5.4 Lifecycle Schema Evaluator & Transitive `contract-diff` (`domains/pipeline/core` & `plugins/rule-dag-purity/core`)
* **Schema-Driven Phase & Slice Evaluation:** Resolves effective `PhaseId` per file via `manifest.slices` (falling back to `manifest.phase`), looks up merged `LifecycleSchema` (`preset` + `phase_overrides` in `.lasagna/cache/lifecycle/`), and evaluates every `ScopedAstRule` + `lexical_bans` against `ParsedModule`s—zero hardcoded phase names in the evaluator. Rejects overlapping slice paths (`SLICE_PATH_CONFLICT`, Exit `1`).
* **Intra-Domain & Cross-Domain Mixed-Phase Quarantine:** Resolves `PhaseSpec.quarantine.min_upstream_phase` to rank and evaluates `max(phase_rank, depends_on[i].min_phase)` over `DomainGraph`. Inside a domain, files at phase $P_a$ MUST NOT import slice files at phase $P_b < P_a$ unless routed through `naming.fakes_dir` or flagged port (`SLICE_PHASE_CONTAGION`, Exit `2`).
* **Transitive `contract-diff`:** Given `base_exports` and `head_exports` from `contracts/<id>`:
  * Removed `ExportedSymbol` → **Breaking**.
  * Changed `normalized_sig_hash` or `transitive_type_hash` (upstream type mutation affecting signature ABI) when active `PhaseSpec` enforces `Locked` or `AdditiveContractOnly` → **Breaking** (`CONTRACT_DRIFT_DETECTED`).
  * Newly added export → **Non-Breaking** (permitted under `AdditiveContractOnly` with `--allow-contract-change`).

### 5.5 Context & Token Engine (`plugins/ctx-bpe/core`)
* **Normalized Token Cap & Early Warning:** Computes `effective_cap = base_cap * profile.token_multiplier` (`[WP §7.1]`). Emits a Layer 2 warning at `token_budget.warn_threshold` (`0.8`) and fails at `1.0` (`per_file` or `AGENT.md > 600` BPE tokens).
* **Target & Dependency Assembly (`ctx`):**
  1. **Target Domain:** Reads active layer files matching current phase (or `--slice <id>` scope). **Files marked `QuarantinedFuture` or belonging to unrelated slices are unconditionally excluded.**
  2. **Contract Ingestion:** Ingests types and signatures from `contracts/<dep>/*` (and declared `reachability.external_roots` aliases) per `manifest.yaml` `depends_on`. Foreign domain implementation files are never read.
  3. **Tier Fallbacks:** If token count exceeds budget, strips unreferenced exported symbols (Tier B), then strips private implementations (Tier C). Semantic contract docstrings are preserved.
* **Budget Overflow Gate:** If Tier C still exceeds `task_context_cap` (`12,000`), emits `TASK_CONTEXT_OVERFLOW` advising domain partitioning.


## 6. Verification Pipeline, Parallelism & Incremental Caching

### 6.1 The 6-Layer Fail-Fast Pipeline (`apps/cli`)
Implements `[WP §8.3]`. Execution short-circuits immediately after the first stage producing `Severity::Error` (bypassed only via `--no-fail-fast`). **Regardless of early exit, `apps/cli` MUST emit the `CheckStateFooter` (`§3.4`) and flush `TraceSpan`/`AuditEvent` telemetry (`§6.5`) before terminating.**
On a passing run (`Exit 0`), local `lasagna check` atomically refreshes `REPO_MAP.md` if the snapshot hash changed (kernel-exempt from `--scope` containment); `lasagna ci` / `--strict` asserts `REPO_MAP.md` byte-parity and fails (`Exit 1`) on drift without writing to disk.

```text
  WorkspaceSnapshot (§3.1)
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
  [L6] Git --scope, target/agent-* Isolation & Residual Check ──▶ Error? Exit 6 + Footer
         │
         ▼
     Exit 0 + Footer
```

### 6.2 Concurrency Model
* **Static Phase (L1–L3):** `rayon::par_iter` distributes file reads, BPE tokenization, and `tree-sitter` CST parsing across worker threads using thread-local `Parser` instances (`§8.4`).
* **External Delegates (L4–L5):** Compilers (`tsc`, `cargo`, `go vet`, `mypy`) and `lifecycle-*` plugins execute in a bounded worker pool capped at `num_cpus / 2` to prevent memory thrashing during polyglot monorepo runs.

### 6.3 Incremental Cache Layout (`.lasagna/`)
* **IR Store (`.lasagna/cache/modules/<blake3>.bin`):** Stores serialized `ParsedModule` (`§3.2`) via `bincode`. Cache key formula:
  $$K = \texttt{blake3}(\text{file\_bytes} \parallel \text{resolved\_domain\_config\_hash} \parallel \text{lang\_profile\_hash} \parallel \text{resolver\_configs\_hash} \parallel \text{external\_contracts\_hash} \parallel \text{plugin\_abi\_hash})$$
  Zero stale reads: changing a rule in `lasagna.yaml` or updating a `lang-*` plugin invalidates only affected domain cache keys.
* **Compiled Lifecycle Schema (`.lasagna/cache/lifecycle/<blake3(preset_or_plugin_hash || phase_overrides)>.bin`):** Caches merged `LifecycleSchema` (`preset` + `phase_overrides`) so L1–L3 and L6 read phase write-locks, `approval` parity, and AST rules in `<1ms` without spawning plugins.
* **Worktree Head Anchor:** Evaluates dirty paths strictly against the worktree start commit SHA.
* **Legacy Baseline Ratchet (`.lasagna/baseline.json`):** Records existing topology/cycle/token violations in brownfield codebases. `lasagna check` passes existing baseline errors as technical debt, but immediately fails if net-new violations are introduced.
* **Plugin Command Index (`.lasagna/plugins.idx`):** Pre-parsed registry of external `cmd-*` `CommandSpec` definitions (`§4.2`), keeping core startup under `3ms`.
* **Map Fingerprint Cache (`.lasagna/cache/repo_map.blake3`):** Avoids rewriting unchanged `REPO_MAP.md` on warm `check` passes.
* **Audit Ledger, Anchor & Attestations:** `.lasagna/audit/events.jsonl` (append-only BLAKE3 hash-chained store with rotation bridge headers), `.lasagna/audit/head.sig` (signed/anchored rolling tip hash preventing local truncation), and `.lasagna/attestations/<domain>[.<slice>]-<phase>.intoto.jsonl` (git-tracked signed SLSA v1.0 provenance bundles protected by Layer 6 `hard_control_locks`).

### 6.4 Affected-Only Graph Pruning
When `--base <git-ref>` or `--affected` is supplied (default in `lasagna ci` PR mode):
1. Collect modified paths via `git diff --name-only <base>...HEAD`.
2. Map paths to seed domains $D_{\text{dirty}}$.
3. Compute reverse topological closure $D_{\text{affected}}$ across `DomainGraph` (`§3.3`).
4. Execute L4 compilers and L5 test suites **strictly on $D_{\text{affected}}$**; L1–L3 static invariants still verify the full workspace (`<50ms` warm).

### 6.5 Granular Observability, Redaction & SIEM Export (`platform/telemetry`)
Every CLI and MCP invocation emits deterministic `TraceSpan`s and `AuditEvent`s strictly within the governance kernel (preserving zero-runtime production purity):

1. **DAG-Isolated Instrumentation & Verified Actor Binding:** `apps/cli` and `apps/mcp-server` bootstrap `platform/telemetry` (resolving `LASAGNA_OTLP_ENDPOINT` / `LASAGNA_SIEM_SINK`), bind `ActorIdentity` (`LocalOsCred`, `VerifiedOidc`, `SignedKey`, or `UnverifiedClaim`), and inject `Arc<dyn TelemetrySink>` into `domains/*`. Root invocations inject W3C `traceparent` headers into `stdio` plugin JSON-RPC envelopes and compiler/test subprocess environments, capturing per-layer latency, cache hit/miss ratios, BPE pack tier degradations, `wasmtime` fuel consumption, and peak RSS.
2. **Mandatory Pre-Export Redaction:** `platform/telemetry` executes a pure `Redactor` over all exported `Diagnostic` messages, CLI arguments, and code snippets—scrubbing values matching *all* workspace `owns_env` keys, deterministic secret patterns (DSNs, private keys, AWS/GitHub/JWT/Bearer tokens), and strings exceeding `telemetry.redaction.entropy_threshold` before disk write or network flush.
3. **Enterprise Standard Mapping:**
   * **OCSF (`ocsf-jsonl`) / CEF / RFC 5424 Syslog:** Maps findings to OCSF `2004`, containment sweeps to `1001`, and phase promotions to `3002`. Active inline pragmas (`// lasagna-ignore`) emit explicit `PragmaOverride` risk-acceptance events.
   * **SARIF 2.1.0:** Populates `tool.driver.taxa` with `CWE`, `SOC2`, and `ISO27001` rule mappings for compliance dashboards.
4. **Category- & Severity-Gated Flush Policy:** Standard `Exit 0`/`1`/`5` runs append locally, update `.lasagna/audit/head.sig`, and flush OTLP asynchronously so `§0.2` latency SLAs (`<20ms` L1–L2) hold. High-severity exit codes (`emit_on_exit_codes: [2, 3, 4, 6, 7]`) **and** privileged audit categories (`emit_on_categories: [LifecycleTransition, ContainmentViolation, SupplyChainChange, PragmaOverride, ContractOverride]`, regardless of `Exit 0`) block process exit until remote SIEM/OTLP delivery confirms, failing with Exit `7` when `fail_closed_on_sink_error: true`.

---

## 7. Plugin-First Architecture, Lifecycle & Dual ABI

### 7.1 Microkernel Rule
The kernel (`domains/pipeline`, `domains/plugin-registry`, `domains/sandbox`, `domains/containment`) contains **zero hardcoded language syntax, lifecycle phase names, or domain rules**. Built-in stacks (`plugins/lang-*`, `plugins/lifecycle-sdd`, `plugins/rule-*`, `plugins/ctx-bpe`, `plugins/sync-harnesses`, `plugins/cmd-scaffolder`) compile statically into `apps/cli` using the **exact same `contracts/plugin-abi` traits** exposed to external WASM and stdio plugins.

### 7.2 The Six Extension Hooks (`contracts/plugin-abi`)

```rust
pub struct PhaseId(pub String);

pub struct LanguageGrammar {
    pub language_id: String,
    pub grammar_source: GrammarSource, // Statically compiled native library (built-in) or WASM bytecode (plugin)
    pub queries_scm: GrammarQueries, // S-expressions for exports, raw_imports, stubs, annotations, sql_tables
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
pub struct PromoteOpts { pub slice: Option<String>, pub walk: bool, pub approve: bool }
pub struct DemoteOpts { pub slice: Option<String>, pub mode: DemoteMode, pub reason: String, pub forced: bool }
pub trait ContextPlugin {
    fn serialize(&self, slice: &ContextSlice) -> Result<String, PluginErr>;
}
pub trait SyncPlugin {
    fn target_files(&self, root: &Path) -> Vec<PathBuf>;
    fn render_fence(&self, map: &RepoMapSummary) -> String;
}
pub trait CommandPlugin {
    fn spec(&self) -> CommandSpec;
    fn run(&self, args: &[String], snapshot: &WorkspaceSnapshot) -> ExitCode;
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
    pub approval: ApprovalPolicy,                    // Agent | CiOrHuman | Signed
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
    MaxFlowCyclomatic(u16), NoExternalIo, ZeroCrossDomainImports,
    EnforceNamespaceOwnership, RequireBehavioralContractPass, RequireReachabilityBfs,
    RuleOfThreeClones, ZeroDeadExports, ZeroUnusedDeps, ZeroPragmas,
}
```

### 7.3 Two-Axis Plugin Lifecycle

#### A. Management Lifecycle (`lasagna plugin`)
* `add <src>`: Fetches `.wasm` or executable from local path/Git/OCI → validates `abi_version` compatibility → records `sha256` + `capabilities` in `lasagna.lock` → refreshes `.lasagna/plugins.idx` and `.lasagna/cache/lifecycle/`.
* `list` / `update` / `remove`: Inspects lockfile pins, updates checksums, and purges stale `.lasagna/cache/` entries.
* `doctor`: Verifies lockfile checksums, probes external binaries (`tsc`, `cargo`, etc.) on `$PATH`, and reports ABI mismatches.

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
1. Inspects active worktree via `git diff --name-only` and `git status --porcelain`.
2. Validates all modified files against active `--scope <domain>` and declared `write_rules` in `PhaseSpec`.
3. Fails immediately if `.lasagna/`, `lasagna.yaml`, `lasagna.lock`, `REPO_MAP.md`, or `manifest.yaml` are modified outside kernel transactions (`check`, `promote`, `demote`, `baseline`, `plugin`).
4. Under `containment.isolation.mode: require-target-prefix` when running in MCP, worktree, or `--session` scope, injects and verifies isolated compiler/test output paths (`target/agent-<session>/`) and rejects shared root build-output mutations.
5. Any mutation violating scope, isolation prefix, or phase ceiling triggers Layer 6 exit code `6`; `lasagna sweep` reverts violating paths.

### 8.2 Smart Harness Detector & Fenced Injector (`sync`)
Implements harness-agnostic sync via `plugins/sync-harnesses` (`[WP §6.5]`):
1. Scans repo root for known harness files: `AGENTS.md`, `CLAUDE.md`, `.cursor/rules/lasagna.mdc`, `.github/copilot-instructions.md`, `GEMINI.md`, plus `sync-*` plugin targets (`§7.2`).
2. Renders a compact `<400`-token summary of `REPO_MAP.md`, active phase matrix, and mandatory `lasagna check` protocol.
3. Replaces text **strictly inside** `<!-- lasagna:begin -->` ... `<!-- lasagna:end -->` markers. If a detected file lacks markers, appends the fenced block at EOF. **Never overwrites user-authored instructions outside the fence.**

### 8.3 Worktree Anchors, Demotion & Phase-Aware Sweeper
* **Branch-Safe Phase Anchors:** `promote` records `phase_anchors.<PhaseId>: <git_HEAD_sha>` directly inside `domains/<dom>/manifest.yaml` before bumping `phase`, eliminating cross-branch global tag collisions.
* **Demotion Mechanics:**
  * `demote <dom> <target> --reason <text> --soft [--cascade]`: Enforces `max(current_phase.approval, target_phase.approval)`, sets domain phase to target, and moves all artifacts in phases `> target` into `QuarantinedFuture` state (excluded from `lasagna ctx` and L4/L5 checks).
  * `demote <dom> <target> --reason <text> --restore [--force]`: Enforces `max(current_phase.approval, target_phase.approval)`, verifies clean working tree under `domains/<dom>/` (unless `--force`), snapshots `pre_restore_diff_hash` + `ArtifactRef` hashes into `AuditEvent` (`ocsf_class_uid: 1001` + `3002`), reads `phase_anchors.<target>` SHA from `manifest.yaml`, and executes `git checkout <sha> -- domains/<dom>/`.
* **Phase-Aware Sweeper (`sweep`):** Inspects working tree diffs against the base commit SHA. Captures `pre_blake3` hashes and target paths into `AuditEvent.artifacts` (`ocsf_class_uid: 1001`) before immediately reverting untracked debris, out-of-scope edits, and `write_rules` violations.

### 8.4 Tree-Sitter Pool & Compiler Delegate Adapters
* **Native Grammar & Query Pool:** `domains/pipeline` compiles `tree-sitter` natively and executes `LanguageGrammar` (`.wasm` grammars + `.scm` S-expression queries) across Rayon thread-local parsers; `LanguagePlugin::resolve_imports` maps `RawImport`s post-cache.
* **Normalized Compiler Parsers:** Thin adapters invoke `tsc --noEmit --pretty false`, `cargo check --message-format=json`, `go vet -json ./...`, or `mypy --output=json`, mapping compiler errors directly into canonical `Diagnostic` structs (`§3.4`).

### 8.5 Scaffolder Template Engine (`plugins/cmd-scaffolder`)
Embeds `minijinja` blueprints via `include_dir!` (`ts-api`, `rust-workspace`, `go-service`, `python-worker`) plus built-in lifecycle presets (`sdd-8`, `lean-4`, `lib-3`) and supports `lasagna preset create|list|validate` for custom org topology/lifecycle packs. Scaffolded `AGENTS.md` and `AGENT.md` templates emit the mandatory `## Negative Invariants` heading. Generated output contains **zero references or dependencies** on `lasagna` (`[WP §8.1]`).

---

## 9. Lifecycle Orchestration (`plugins/lifecycle-sdd`), CI & Exit Contract

### 9.1 Built-in Top-Down Progressive Stubbing (`plugins/lifecycle-sdd`)
Emits canonical `P0–P7` bounds enforcing spatial call sequence (`contracts` → `flow` → `core` → `adapters` → `apps`):

| Phase | Approval | Permitted Layer Mutability | Enforced `AstRuleKind` & Lexical Rules | Quarantine / `apps/*` | L4 Compiler & L5 Test Gates |
|---|---|---|---|---|---|
| **`P0`** | `Agent` | `manifest.yaml`, `AGENT.md`; code locked | Acyclic `depends_on`; unique namespace declarations; zero code | Upstream N/A; `apps/*` `Forbidden` | L1–L2 only |
| **`P1`** | `Agent` | `contracts/<dom>/*`; domain code locked | `NoFunctionBodies`, `NoBranchingOrDefaults`, `NoUntypedEscapeHatches` | Upstream $\ge P1$; `apps/*` `Forbidden` | L4 typechecks `contracts/` |
| **`P2`** | `Agent` | `ports/*`, `flow/*`, `core/*` stubs, `adapters/fakes/*`, `apps/*` dev mount | `StubOnlyWithSentinel`, `MaxStubsPerFile(5)`, `NoSilentSlop`, `NoExternalIo` in fakes; real adapters locked | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.smoke.*` |
| **`P3`** | `Agent` | `flow/*`, local `ports/*`; `core/` locked stubs | `flow/`: `ZeroStubs`, purity checks; `core/`: frozen stubs + `MaxStubsPerFile(5)`; real adapters locked | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.flow.*` on fakes |
| **`P4`** | `Agent` | `core/*`, `*.unit.*`; real adapters locked | `core/`: `ZeroStubs`, `RequirePureValueSignatures`, `PureOnly` | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.unit.*` + `*.prop.*` |
| **`P5`** | `Agent` (branch) | `adapters/*`, `*.integration.*`; `core/` locked | `adapters/`: `EnforceNamespaceOwnership`, zero business logic | Upstream $\ge P4$; `apps/*` `Staging` | L4 full build; L5 runs behavioral contract suites |
| **`P6`** | `CiOrHuman` | `apps/*` production mounts, `*.e2e.*`; domain locked | `apps/*`: composition wiring only; domain: `RequireReachabilityBfs` | Upstream $\ge P5$; `apps/*` `Production` | L4 full build; L5 full E2E suite |
| **`P7`** | `Signed` | Performance tuning; contracts & dependencies `Locked` | `RuleOfThreeClones`, `ZeroDeadExports`, `ZeroUnusedDeps`, `ZeroPragmas`, strict caps | Upstream $\ge P5$; `apps/*` `Production` | L4 `--strict`; L5 regression bench + SLSA/in-toto attestation |

### 9.2 Transactional `promote` / `demote` Flow
1. Acquire `.lasagna/.lock` advisory lockfile (prevents concurrent state mutation).
2. Load active `LifecyclePlugin`; invoke `plan_promote` (enforces `PhaseSpec.allowed_next`, `approval` policy, and `slice_target <= manifest.phase`, else `SLICE_EXCEEDS_DOMAIN_PHASE` Exit `2`) or `plan_demote` (clamping/quarantining any `slices` above `target` on domain-wide demotion).
3. Execute all verification layers and test globs returned in `TransitionPlan` / `DemotionPlan`. Abort on any diagnostic.
4. For `ApprovalPolicy::Signed` promotions or demotions out of `require_signature_for_phases`, generate the SLSA v1.0 `in-toto` transition/revocation statement, sign via `--sign` or attach detached `--sig <path>`, verify signature via configured verifier (`cosign` | `gpg` | `ssh-keygen`), and persist `AttestationBundle` to `.lasagna/attestations/<domain>[.<slice>]-<phase>.intoto.jsonl`.
5. For `demote --restore`, compute `pre_restore_diff_hash` and pre-checkout `ArtifactRef`s before running `git checkout` (scoped to `slices.<id>.paths` when `--slice` is active). Record `phase_anchors.<current_phase>: <HEAD_sha>` (or `slices.<id>.phase_anchors.<current_phase>`) inside `manifest.yaml` and update target `phase`.
6. Atomically write updated `domains/<dom>/manifest.yaml` (`write temp -> fsync -> rename`), emit `LifecycleTransition` (`Promote | DemoteSoft | DemoteRestore`) `AuditEvent`, and synchronously flush remote SIEM/OTLP.
7. Regenerate `REPO_MAP.md` atomically, run `lasagna sync`, and invoke `LifecyclePlugin::on_transitioned`. Restore original `manifest.yaml` on failure and release `.lasagna/.lock`.

### 9.3 Deterministic Exit Codes (`0–7`)
Agents and CI pipelines branch on exact exit codes without scraping prose:

| Code | Meaning | Primary Subsystem |
|---|---|---|
| **`0`** | Pass (zero errors; warnings permitted unless `--strict`) | Pipeline |
| **`1`** | Spatial Topology Violation (illegal path, depth $>3$, `file_limits`, missing `## Negative Invariants`, invalid `external_roots`, banned filename, invalid YAML) | `rule-topology` |
| **`2`** | Lifecycle / Contract / Approval Violation (phase rule breach, approval policy denied, quarantine contagion, breaking `contract-diff`) | `lifecycle-*` / `containment` |
| **`3`** | Dependency / Purity Violation (DAG cycle, cross-unit leak, `forbidden_targets`, `semantic_drift`, framework/I/O in `core/`) | `rule-dag-purity` / `pipeline` |
| **`4`** | Token Budget, Stub Ceiling, Silent Slop, or Expired Stub Violation (`MaxStubsPerFile`, `NoSilentSlop`, expired `// stub-until`, budget cap) | `ctx-bpe` / `pipeline` |
| **`5`** | Compiler / Test / Zombie Failure (`tsc`/`cargo` fail, phase tests red, orphan file detected) | `lang-*` / `rule-dag-purity` |
| **`6`** | Scope / Git Containment Violation (unauthorized mutation outside `--scope`, `target/agent-*` isolation breach, phase ceiling breach, control-plane/audit-ledger tampering) | `containment` / `telemetry` |
| **`7`** | Plugin / Telemetry Sink / Internal Fault (SHA-256 mismatch, ABI incompatibility, capability violation, timeout, fail-closed SIEM/OTLP error) | `plugin-registry` / `sandbox` / `telemetry` |

---

## 10. Testing, Benchmarking & Self-Hosting Strategy

### 10.1 Test Pyramid
* **Pure Unit & Property Tests (`domains/*/tests/`, `plugins/*/tests/`):** `proptest` fuzzing `rule-dag-purity` against randomized cyclic/acyclic graphs, `forbidden_targets` + `except:` overrides, `semantic_drift` fuzzy/synonym collisions, `rule-topology` path traversal, `file_limits`, `warn_threshold`, `LifecycleSchema` rule evaluation, and `plugins/lifecycle-sdd` `P0–P7` transition invariants without touching disk.
* **Golden Snapshot Tests (`insta`):** Byte-exact snapshot assertions for `--format agent-json`, `CheckStateFooter` (`§3.4`), OCSF/SARIF 2.1.0 outputs, `Redactor` secret scrubbing, `ctx` stripped outputs, and fenced `sync` mutations.
* **Ephemeral Git Harness:** Integration suite creating temporary Git repositories via `tempfile` to verify `check` auto-refresh/CI parity of `REPO_MAP.md`, `external_roots` sibling contract verification, `target/agent-*` build-artifact isolation, `preset create|validate`, `promote`, `demote --cascade`, `demote --restore` pre-checkout diff hashing and `max(current, target)` approval gating, `contract-diff`, worktree `sweep` pre-revert hashing, BLAKE3 + `head.sig` audit chain tamper detection, `in-toto` signature rejection, behavioral contract test suites, and plugin timeout recovery end-to-end.

### 10.2 Latency Benchmark Suite
Automated `criterion` benchmarks run against synthetic `10k`, `50k`, and `100k` LOC polyglot workspaces in CI. Any regression violating `50k LOC AST pass < 200ms` (`§0.2`) blocks release tagging.

### 10.3 Self-Hosting CI Gate
`lasagna-cli` eats its own dogfood on every commit:
1. Build `./target/release/lasagna` from workspace source.
2. Execute `./target/release/lasagna check --strict` and `./target/release/lasagna ci --strict` against `lasagna-cli`'s own repository tree (`§2`).
3. Verify `cargo tree` across `apps/cli`, `domains/*`, and `plugins/*` confirms zero cross-domain and zero cross-plugin crate dependencies (`§2.2`).

---
*End of `lasagna-cli.architecture.md`*



