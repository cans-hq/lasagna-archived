
# `lasagna-cli.architecture.md` — System & Implementation Specification
**Version:** 1.0-draft  
**Implements:** `lasagna.whitepaper.md` (referenced inline as `[WP §X.Y]`)  
**Target Artifact:** `lasagna` (standalone native binary + `lasagna-mcp` binary)

---

## 0. System Mandate, SLAs & Adversarial Threat Model

### 0.1 Mandate & Zero-Runtime Contract
`lasagna` is the mechanical enforcement kernel specified in `[WP §8.4]`. It operates strictly at dev-time and CI-time (`[WP §0.3]`, `[WP §8.1]`), executing:
1. Fast-path containment and cleanup (`sweep`).
2. Fail-fast 7-stage (L0–L6) verification pipeline with AST clone detection and slop rejection (`[WP §8.3]`).
3. Lifecycle state transitions (`promote`, `demote`, `contract diff`) (`[WP §5]`).
4. Strict namespace isolation (`tables`, `cache`, `events`, `routes`, `env`).
5. Token-budgeted context packing (`ctx`) (`[WP §6.2]`).
6. Plugin-first dynamic command and rule dispatch (`[WP §8.4]`).
7. Local structured audit logging and signed phase approvals.

### 0.2 Latency & Resource SLAs
Agentic harnesses invoke `check` synchronously inside tight tool-call loops. Latency budgets are hard architectural constraints:

| Operation | Workload Baseline | Linux/macOS SLA | Windows Native SLA | Peak RSS |
|---|---|---|---|---|
| Fail-Fast Layers L0–L2 (`check`) | 50k LOC repo (in-process `gix` + static BPE) | `< 35 ms` | `< 65 ms` | `< 45 MB` |
| Layer 3 AST pass (warm cache) | 50k LOC repo, 5 dirty files | `< 50 ms` | `< 75 ms` | `< 50 MB` |
| Layer 3 AST pass (cold cache) | 50k LOC repo (single-pass `.scm` cursor) | `< 400 ms` | `< 650 ms` | `< 80 MB` |
| `ctx <domain>` serialization | 12k token slice | `< 35 ms` | `< 50 ms` | `< 20 MB` |

*WSL2 Note:* Latency SLAs on WSL2 apply exclusively to repositories stored on native ext4 VHDX mounts; `/mnt/c` 9p filesystems are unsupported for synchronous agent loops.

### 0.3 Agentic Threat Model
Autonomous agents routinely attempt accidental or heuristic bypasses during error-recovery loops (`[WP §1.5]`, `[WP §6.5]`). The CLI treats all agent inputs and workspace writes as **untrusted**:

| Threat Vector | Failure Mode | Mechanical Mitigation |
|---|---|---|
| **Path Traversal, Symlinks & Case Collisions** | Agent creates symlinks/hardlinks outside scope or case-colliding filenames (`Utils.ts` vs `utils.ts`). | Layer 1 rejects all symlinks/hardlinks and case collisions via canonical Git tree/index inspection (`gix`), independent of host FS case sensitivity; Layer 6 validates canonical dirty paths against repo root and `--scope`. |
| **Host Sandbox & Process Escapes** | Agent invokes `bash` to access `/etc`, execute raw sockets, or alter host environment. | Out of scope for `lasagna`. Kernel delegates host containment, file isolation outside the repo tree, and network blocks to external hypervisors/containers (Docker, Seatbelt, Landlock). `lasagna` strictly isolates repo tree and internal plugin executions. |
| **Control-Plane, Cache & Baseline Tampering** | Agent edits `lasagna.yaml`, `lasagna.lock`, unfenced `AGENTS.md`, `.lasagna/*`, or `.lasagna/baseline.json`, or tampers `manifest.yaml` phase anchors. | Layer 0 checks governance locks (`lasagna.yaml`, `lasagna.lock`, unfenced `AGENTS.md`, `.lasagna/**`) against head anchor (Exit 6). Unit `manifest.yaml` and `AGENT.md` are validated at L1/L6 via schema monotonicity and `PhaseSpec.write_rules`. `REPO_MAP.md` is ephemeral in feature worktrees. |
| **Forged / Unsigned Cutover Approval** | Unauthenticated process invokes `lasagna promote` or fabricates approvals on `Signed` gates (`P1`, `P4`, escalations). | `ApprovalPolicy::Signed` requires valid SSH signature matching `.lasagna/allowed_signers` via `ssh-keygen -Y verify`. |
| **Unchecked Demotion / Wipe** | Local caller demotes domain or runs `demote --restore` to wipe code without trace. | `demote` enforces `max(current.approval, target.approval)`, requires `--reason`, snapshots `pre_restore_diff_hash`, and requires `--sign` if target phase requires `Signed`. |
| **Locked Contract Bypass** | Agent modifies `contracts/B/*` while assigned to `payment`, or alters a published `P4` contract (`published_anchor != null`). | `--scope` diff lock + `contract diff` comparator rejects out-of-scope edits and published breaking edits without a `-v2` fork or signed cascade demotion. |
| **Shell Redirection Escape** | Process writes rogue files using raw `bash` (`cat <<EOF`, `sed`, `tee`). | Post-task `lasagna check --scope <domain>` inspects `git status --porcelain`; `sweep` auto-reverts out-of-scope and boundary mutations (`[WP §6.5]`). |
| **Hostile / Buggy Plugin** | Third-party `rule-*` plugin reads `.env` secrets, mutates files, or enters an infinite loop. | OS-enforced sandbox (Linux: `landlock` + `seccomp-bpf`; macOS: Seatbelt `sandbox-exec`; Windows: Win32 Job Object + Restricted Token), absolute binary resolution, `env_scrub`, post-exec git diff audit, and process-tree kill timeouts (`SIGKILL` / `TerminateJobObject`) (`§7.4–7.5`). |
| **Floating Remote Dependency Injection** | Dynamic branch tag (`@main`) mutates upstream plugin or preset behind CI's back. | Strict URI parser rejects mutable refs; requires 40-char commit SHA or HTTPS SHA-256; verification runs strictly offline (`§7.3`). |
| **Legacy Strangler Bypass** | Agent creates new files inside `legacy_paths` (`legacy/**`) to bypass AST purity, token caps, or contract locks. | Layer 1 diff inspection compares git untracked/added files against `legacy_paths`; emits `LEGACY_EXPANSION_FORBIDDEN` (Exit 1); `sweep` auto-quarantines additions. |
| **Namespace Hijacking** | Domain modifies foreign DB table, cache prefix, or route without declared ownership. | Mechanical verification of `owns_*` in `manifest.yaml` against parsed AST literals (`§5.3`). |
| **Silent Slop Insertion** | Agent inserts empty catch blocks or dummy returns (`return true`) to pass stub checks. | Rule `rule-dag-purity/no-silent-slop` AST inspection immediately exits with code `4` (`§5.4`). |

### 0.4 Platform Support Matrix

| Subsystem | Linux (`x86_64-unknown-linux-{gnu,musl}`, `aarch64-unknown-linux-gnu`) | macOS (`aarch64-apple-darwin`, `x86_64-apple-darwin`) | Windows (`x86_64-pc-windows-msvc`) |
|---|---|---|---|
| **Binary Linkage** | Static `musl` (embedded grammars) or dynamic `glibc >= 2.31` | Dynamic `libSystem` | Static CRT (`/MT`) MSVC |
| **Plugin Sandbox** | `landlock` (ABI $\ge 1$, kernel $\ge 5.13$) + `seccomp-bpf` | Seatbelt (`sandbox-exec`) | Win32 Job Object + Restricted Token |
| **Timeout Termination** | `setpgid` + `SIGKILL` | `setpgid` + `SIGKILL` | `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` + `TerminateJobObject` |
| **File Locking** | `flock` | `flock` | `LockFileEx` |
| **Atomic File Writes** | `.{name}.{pid}.tmp` + `sync_all` + `rename` | `.{name}.{pid}.tmp` + `sync_all` + `rename` | `.{name}.{pid}.tmp` + `sync_all` + `rename` w/ lock-retry backoff |
| **Shim Resolution** | Direct binary / `PATH` via `which` | Direct binary / `PATH` via `which` | `PATHEXT` (`.exe`/`.cmd`/`.bat`) via `which` (no `cmd.exe /c`) |

---

## 1. Reference Tech Stack & Crate Selection

### 1.1 Runtime Rationale
`lasagna` is implemented in **Rust** compiled to a standalone native binary with zero VM/runtime dependencies:
* **Sub-10ms Cold Start:** Eliminates Node/Python VM boot latency (~80–150ms) for ultra-fast L1–L2 CLI checks and State Footer rendering.
* **Zero-Copy C-FFI & Concurrency:** Statically linked `tree-sitter` grammars paired with `rayon` work-stealing across CPU cores without GIL/GC pauses. Dynamic `.so`/`.dylib`/`.dll` loading (`GrammarSource::DynamicLibrary`) is restricted to non-`musl` dev builds; release binaries link built-in grammars statically.

### 1.2 Core Dependency Matrix

| Crate | Subsystem | Selection Rationale |
|---|---|---|
| `clap` (v4, derive) | `apps/cli` | Supports `allow_external_subcommands` for dynamic `cmd-*` plugin dispatch (`§4.2`). |
| `ignore` | `apps/cli` | Depth-bounded, deterministically-sorted unit layer discovery via `WalkBuilder` (manifests/grammar assets), replacing hand-rolled BFS walkers. |
| `rayon` | `domains/pipeline` | Deterministic data-parallel parsing across modules in Layer 3. |
| `tree-sitter` | `domains/pipeline` | Native CST parsing executing `LanguagePlugin` grammars across worker threads. |
| `petgraph` | `plugins/rule-dag-purity` | Native Tarjan SCC cycle detection and adjacency-graph reachability for zombie-file pruning (`§5.3`). |
| `sqlparser` | `plugins/rule-dag-purity` | ANSI SQL AST table extraction (CTE-aware) for `CROSS_DOMAIN_TABLE_ACCESS`, replacing word-split heuristics. |
| `cargo_toml` | `plugins/lang-rust` | Typed `Cargo.toml` parsing for pinned-dependency and stale-feature gates, replacing line splitting. |
| `globset` | `contracts/plugin-abi`, `domains/containment` | Single glob engine for ABI rule targets and scope locks (`literal_separator` semantics; replaces hand-rolled backtracking matcher). |
| `saphyr-parser` | `apps/cli` | Streaming YAML 1.2 event scan enforcing `yaml_strict` (anchor/alias + duplicate keys, block and flow). |
| `tempfile` | `domains/*`, `platform/telemetry` | `NamedTempFile::persist` atomic writes with Windows sharing-violation backoff, replacing 4 copy-pasted helpers. |
| `wait-timeout` | `domains/containment` | Bounded child-process waits for signer and system-`git` delegation, replacing poll loops. |
| `hex` | `apps/cli` | SHA-256 pin decode/encode for lockfile verification. |
| `tiktoken-rs` | `plugins/ctx-bpe` | Exact `cl100k_base`/`o200k_base` BPE counting (`[WP §6.3]`). |
| `blake3` + `bincode` | `platform/cache` | High-throughput content hashing and zero-alloc binary IR deserialization. |
| `gix` | `domains/containment` | Read-only HEAD/status/diff/tree/blob inspection inside L0–L2 budgets; **all worktree mutations delegate to system `git`** (checkout/restore, index rm, clean). |
| `which` | `domains/pipeline`, `domains/sandbox` | Cross-platform executable and Windows `PATHEXT` shim resolution without shell invocation. |
| `serde_yml` + `serde_json` | `contracts/kernel-ir` | Control-plane YAML parsing (`lasagna.yaml`, `manifest.yaml`) and `agent-json` / JSON-RPC wire protocols. |
| `minijinja` | `plugins/cmd-scaffolder` | Lightweight Jinja2-compatible embedded templates for `init` presets and `domain add` (P2 — not yet wired). |
| `uuid` (v7) | `platform/telemetry` | Monotonic `trace_id` and `event_id` generation. |

*Note on Git Operations:* Read-only HEAD, status, and diff inspections run in-process via `gix` (`gitoxide`) to stay inside L0–L2 latency budgets; mutating worktrees, checkouts, and signed commits delegate to system `git`.

---

## 2. `lasagna-cli` Project Structure (Self-Hosted LASAGNA Topology)

`lasagna-cli` conforms to `[WP §3]` and compiles as a multi-crate **Cargo Workspace**. Each domain crate declares `[lib] path = "lib.rs"` in its `Cargo.toml`, eliminating Cargo's default `src/` nesting tier.

### 2.1 Full Repository Tree

```text
lasagna-cli/
├── Cargo.toml                   # Workspace root & shared dependency versions
├── lasagna.yaml                 # Budgets, unit_roots ("domains/*": from_manifest), extensions: plugins
├── docs/test-plan/     # Declarative scenario catalogue, JSON schema & deslopify harness (root_allowlist)
├── infra/                       # Workspace container & deployment specs
├── REPO_MAP.md                  # Auto-generated workspace index
├── AGENTS.md                    # Root agent instructions
│
├── contracts/                   # Shared pure IR, traits, and (P3+) behavioral contract suites (0 business logic)
│   ├── kernel-ir/               # Pure data IR: WorkspaceSnapshot, ParsedModule, LifecycleSchema, RuleId, TelemetrySink
│   └── plugin-abi/              # 7 hook traits (LanguagePlugin, RulePlugin...), JSON-RPC wire types
│
├── apps/
│   ├── cli/
│   │   ├── Cargo.toml
│   │   ├── cli.routes.rs        # Thin CLI entry & clap external subcommand router
│   │   └── cli.wiring.rs        # Registers static built-in plugins + initializes kernel
│   └── mcp-server/
│       ├── Cargo.toml
│       ├── mcp-server.routes.rs
│       └── mcp-server.wiring.rs
│
├── frontend/                    # Presentation Units (kind: frontend)
│   └── web/                     # routes/, components/, hooks/, tests/
│
├── domains/                     # Lean microkernel units (kind: kernel)
│   ├── pipeline/                # L0–L6 fail-fast orchestrator, rayon pool, native tree-sitter host
│   ├── plugin-registry/         # Discovery, .lasagna/plugins.idx, SHA-256/ABI verification, dispatch
│   ├── sandbox/                 # Default-deny capability guard, batch JSON-RPC stdio, SIGKILL timeouts
│   └── containment/             # Git scope diff guard, worktree sweep, atomic promote/demote anchors
│
├── plugins/                     # First-class built-in plugins (kind: plugin, contract_mode: consumer)
│   ├── lang-typescript/         # Grammar + .scm queries + tsconfig resolver + tsc delegate
│   ├── lang-rust/               # Grammar + .scm queries + Cargo resolver + cargo delegate
│   ├── lang-go/                 # Grammar + .scm queries + go.mod resolver + go vet delegate
│   ├── lang-python/             # Grammar + .scm queries + package resolver + mypy delegate
│   ├── lifecycle-sdd/           # Default P0–P4 LifecycleSchema + transition planner
│   ├── rule-topology/           # Whitelist FS, depth<=3, banned stems, 3-tier config cascade
│   ├── rule-dag-purity/         # Tarjan SCC, cross-domain check, Rule-of-3 clones, BFS zombies, contract diff
│   ├── ctx-bpe/                 # tiktoken BPE counter, L2 token RulePlugin, signature stripper, budget profiler
│   ├── sync-harnesses/          # AGENTS.md fenced block injector
│   ├── cmd-scaffolder/          # init, preset, domain/contract add, REPO_MAP.md generator
│   └── codegen-idl/             # Strict IDL codegen for Protobuf/OpenAPI/JSON Schema
│
└── platform/
    ├── cache/                   # blake3 + bincode incremental IR store (.lasagna/cache/)
    └── telemetry/               # SARIF 2.1.0 taxonomies, local audit log, span timing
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
* **Constant Boundary Placement:** Cross-unit IR and ABI constants MUST reside in `contracts/*` (`ContractState.constants`); unit-private immutable `const`s MUST co-locate inside the consuming `core/` module; catch-all `constants`/`consts` modules are banned (`SEMANTIC_STEM_EVASION`, Exit `1`).

### 2.3 Intra-Domain Layer Mapping
Both kernel domains (`domains/<name>/`) and built-in plugins (`plugins/<name>/`) use full `[WP §3.2]` stratification (`[flow, core, ports, adapters, tests]`, with `plugins/*` adding `assets/` for static grammars, schemas, or templates) and identical `P0–P4` temporal enforcement:

```text
domains/containment/
├── Cargo.toml          # Depends strictly on `contracts/kernel-ir` and `contracts/plugin-abi`
├── manifest.yaml       # id: containment | kind: kernel | phase: P4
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
├── lib.rs              # Thin ABI wrapper wiring `flow` + `adapters` into `LanguagePlugin` (zero logic/stubs)
├── lang-rust.flow.rs   # Flat `flow` layer: hook orchestration (complete at P2)
├── lang-rust.ports.rs  # Flat `ports` layer: WorkspaceManifestPort, CompilerProbePort
├── core/               # Pure Cargo graph transforms & JSON diagnostic mapping (stubs at P2; pure at P3)
├── adapters/           # FS Cargo.toml reader, OS binary probes & `fakes/` (stubs at P2; live I/O at P3)
├── assets/             # rust.scm (exports, imports, stubs, sql, tests, purity, math, loop_io, primitives, slop, stems)
└── tests/              # resolver.unit.rs (authored strictly at P4)
```

* **Visibility Enforcement:** `domains/*/lib.rs` exports `pub mod flow;` and `pub mod adapters;` (`core` and `ports` remain crate-private). `plugins/*/lib.rs` exports only its `Plugin` trait struct wired to `flow` + `adapters` (`core`, `ports`, and `adapters` internals remain crate-private).

## 3. Canonical Domain Model & Intermediate Representation (IR)

All data structures in `contracts/kernel-ir` are pure, serializable (`serde`, `bincode`), and shared across kernel domains and plugins (`§2.2`).

### 3.1 `WorkspaceSnapshot`
Constructed by `domains/pipeline` prior to L1 execution:

```rust
pub struct WorkspaceSnapshot {
    pub schema_version: u32,
    pub repo_root: PathBuf,
    pub config: ResolvedGlobalConfig,
    pub legacy_paths: Vec<PathBuf>,
    pub lifecycle_schema: LifecycleSchema,
    pub resolver_configs_hash: [u8; 32], // blake3 of the serialized ResolvedGlobalConfig (package-manifest triggers from platform.invalidation_triggers pending)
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
    pub sha256: [u8; 32],
    pub commit_sha: Option<String>,
    pub hooks: Vec<PluginHookKind>,
    pub capabilities: CapabilitySpec,
    pub platform_binaries: Option<BTreeMap<PlatformTriple, String>>, // Rust target triple -> "https://...#sha256:<hex>"; mandatory for remote stdio
}

pub enum PlatformTriple {
    X86_64UnknownLinuxGnu,   // "x86_64-unknown-linux-gnu"
    X86_64UnknownLinuxMusl,  // "x86_64-unknown-linux-musl"
    Aarch64UnknownLinuxGnu,  // "aarch64-unknown-linux-gnu"
    Aarch64AppleDarwin,      // "aarch64-apple-darwin"
    X86_64AppleDarwin,       // "x86_64-apple-darwin"
    X86_64PcWindowsMsvc,     // "x86_64-pc-windows-msvc"
}

pub struct ControlFiles {
    pub agent_md_path: PathBuf,
    pub agent_md_bytes: u64,
    pub has_negative_invariants: bool, // Verifies `## Negative Invariants` heading presence
}

pub struct UnitId(pub String);

pub struct UnitState {
    pub manifest: DomainManifest,
    pub root_dir: PathBuf,
    pub layers: BTreeMap<LayerKind, Vec<PathBuf>>,
    pub root_files: Vec<PathBuf>,
    pub control_files: Option<ControlFiles>,
    pub topology_mode: TopologyLayout,
}

pub enum UnitKind { Domain, Kernel, Plugin, Contract, App, Frontend, Platform, Package, Infra }
pub enum LayerKind {
    Flow, Core, Ports, Adapters, Assets, Tests,
    Idl, Gen, Routes, Workers, Wiring, Components, Hooks, Manifests, Charts,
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
    pub phase: PhaseId,              // P1 Author | P2 BranchMutable | P3 BranchMutable | P4 PublishedLocked
    pub published_anchor: Option<String>, // None on pre-ship feature branches; commit SHA once promoted to P4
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
    pub pinned_abi_hash: String,     // Hex digest evaluated over breaking exported signatures only
    pub min_phase: Option<PhaseId>,  // Overrides PhaseSpec.quarantine.min_upstream_rank per edge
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
    pub kind: Option<UnitKind>,
    pub language: String,
    pub contract_mode: ContractMode,
    pub implements: Option<ContractId>,
    pub reachability: ReachabilitySpec,
    pub allowed_layers: Option<Vec<LayerKind>>,
    pub layout: Option<LayoutOverride>,
    pub phase: PhaseId,
    pub published_anchor: Option<String>,
    // Serde: All collections below default to empty when omitted (e.g. plugins / kernels)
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
    pub namespaces: NamespacesConfig,
    pub reachability: ReachabilityConfig,
    pub lifecycle: LifecycleConfig,
    pub containment: ContainmentConfig,
    pub plugins: PluginsConfig,
    pub pipeline: PipelineConfig,
    pub platform: PlatformConfig,
    pub telemetry: TelemetryConfig,
    pub reporting: ReportingConfig,
    pub plugin_configs: BTreeMap<String, serde_json::Value>,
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
    pub case_insensitive_collision_check: bool,
    pub barrel_policy: String,        // "domain_root_only": nested barrels re-exporting inside units emit NESTED_BARREL_FORBIDDEN
    pub root_allowlist: Vec<String>,
    pub legacy_paths: Vec<String>,
    pub flat_max_loc: u32,
    pub dir_required_loc: u32,
    pub max_loc_per_unit: u32,
    pub yaml_strict: YamlStrictConfig, // deny_unknown_fields | reject_duplicate_keys | reject_anchors_aliases
    pub file_limits: FileLimitsConfig,
    pub units: UnitsTopologyConfig,    // unit_roots globs, core roots, extensions
    pub naming: NamingConfig,
    pub defaults: BTreeMap<String, UnitDefaultConfig>,
    pub banned_stems: Vec<String>,
    pub banned_patterns: Vec<String>,
    pub exemptions: Option<ExemptionsConfig>, // codegen { paths, bypass_depth }
}

pub struct ContainmentConfig {
    pub isolation: IsolationConfig,             // env_scrub list
    pub negative_invariants: NegativeInvariantsConfig,
    pub hard_control_locks: Vec<String>,
    pub sync: SyncConfig,                      // fence_begin, fence_end, targets [{ file, strategy }]
    pub sweep: SweepConfig,                    // non_destructive, quarantine_dir, revert_out_of_scope, auto_purge_patterns
}

pub struct ReachabilityConfig {
    pub production_unit_kinds: Vec<UnitKind>, // Defaults to [App, Frontend, Contract]
    pub extra_production_roots: Vec<String>,  // e.g. ["legacy/**"]
    pub test_roots: Vec<String>,
    pub honor_dynamic_entrypoints: bool,
    pub external_roots: BTreeMap<String, PathBuf>, // alias -> sibling contract root; ingested by lang-* resolvers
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

pub struct LifecycleConfig {
    pub plugin: String,
    pub preset: String,
    pub enforce_monotonic_tightening: bool,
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

pub struct PhaseId(pub String);
pub enum ApprovalEscalationTrigger { ContractsChanged, SchemaChanged, PublicApiChanged }
pub struct QuarantineSpec { pub min_upstream_phase: Option<PhaseId>, pub allow_fake_fallback: bool }
pub enum MountPolicy { Forbidden, DevFlagged, Staging, Production }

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
    pub rules: Vec<ConfiguredRule>,
    pub lexical_bans: Vec<(LayerGlob, Vec<String>)>,
    pub quarantine: QuarantineSpec,
    pub ci_plan: CiPhasePlan,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfiguredRule {
    pub rule_id: RuleId,
    pub target: String,
    pub exclude: Option<String>,
    pub params: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RuleId(pub String);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CiPhasePlan {
    pub stages: Vec<u8>,
    pub test_globs: Vec<String>,
    pub app_mount_policy: MountPolicy,
    pub strict: bool,
}

/// Implemented by `platform/telemetry`; injected into `domains/*` by `apps/*` to preserve `§2.2` DAG isolation.
pub trait TelemetrySink: Send + Sync {
    fn record_span(&self, span: TraceSpan);
    fn record_audit(&self, event: AuditEvent);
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
```
* **Two-Phase Import & Package-Edge Resolution:** `domains/pipeline` emits `RawImport` specifiers; `LanguagePlugin::resolve_imports` resolves aliases and package-manifest edges (`Cargo.toml` path deps, `package.json`, `go.mod` `replace`) to canonical `ImportEdge`s. Cross-crate edges are resolved through the persisted `WorkspaceSnapshot` mapping (`.lasagna/cache/snapshot.json`, falling back to `lasagna.yaml` + `manifest.yaml` discovery): contract targets carry `dst_domain: contracts.<id>` (e.g. `contracts.kernel-ir`, matching `ContractId` keys), non-contract units carry their bare `manifest.id`, and crates under `reachability.external_roots` resolve to files inside the external root with `dst_domain: None`. Dynamic imports (`import()`, `require(expr)`, `importlib`, `#[path]`, `include!`) and `pub use` re-exports bypassing crate-private `core/` in `lib.rs` are rejected; flat-layer Rust entrypoints (`lib.rs`, `*.routes.rs`) declaring `#[path = "<unit>.<layer>.rs"]` per `topology.naming.flat_pattern` are exempt.

### 3.2 `ParsedModule` IR
Emitted once per source file by `domains/pipeline` via `LanguagePlugin` queries and cached by `platform/cache`:

```rust
pub struct ParsedModule {
    pub path: PathBuf,
    pub domain: Option<DomainId>,
    pub layer: Option<LayerKind>,
    pub blake3_hash: [u8; 32],
    pub bpe_tokens: u32,
    pub has_impl_bodies: bool,        // True if executable branching/bodies exist (forbidden in P1)
    pub is_fake_adapter: bool,
    pub exports: Vec<ExportedSymbol>,
    pub raw_imports: Vec<RawImport>,  // Unresolved specifiers; resolved post-cache via ImportResolver
    pub pragmas: Vec<InlinePragma>,   // e.g., `// lasagna-ignore: purity (reason: ...)`
    pub captures: BTreeMap<String, Vec<AstCaptureHit>>, // Named plugin query hits; rule semantics live in plugins
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AstCaptureHit {
    pub query_id: String,
    pub span: LineColSpan,
    pub symbol: Option<String>,
    pub payload: Option<String>,
    pub metadata: BTreeMap<String, String>,
}

pub struct ExportedSymbol {
    pub name: String,
    pub kind: SymbolKind,             // Type | Interface | Function | Event | ErrorUnion
    pub signature_span: ByteSpan,     // Retained by `ctx` dependency stripper
    pub body_span: Option<ByteSpan>,  // Stripped by `ctx`; inspected by `contract diff`
    pub normalized_sig_hash: u64,     // Local structural AST hash
    pub transitive_type_hash: u64,    // Closure hash including referenced upstream contract types
}
```

### 3.3 `DomainGraph` & `ReachabilityMap`
Constructed in `plugins/rule-dag-purity` via `petgraph`:
* **`DomainGraph`:** `DiGraph<DomainId, Vec<PathBuf>>` — nodes are domains; edges represent contract bindings.
* **`ModuleReachability`:** `DiGraph<PathBuf, ()>` — import graph seeded from `apps/*`, `contracts/*`, and `domains/*/tests/*` to detect zombie files.

### 3.4 `Diagnostic`, `AuditEvent` & State Footer Schema
Every violation emits a machine-actionable `Diagnostic`. `lasagna check` (in both TTY and `--format agent-json`) appends a **State Footer (`< 250` tokens)** replacing standalone handoff commands:

```rust
pub struct Diagnostic {
    pub rule_id: String,              // e.g. "DAG001", "PHASE_P1_BODY", "TOKEN_CAP"
    pub severity: Severity,           // Error | Warning
    pub domain: Option<DomainId>,
    pub file: PathBuf,
    pub span: Option<LineColSpan>,
    pub message: String,
    pub agent_fix_hint: String,       // Imperative 1-line remediation instruction
    pub exit_code: u8,
    pub pipeline_layer: PipelineLayer,
    pub unit: Option<String>,
    pub phase: Option<PhaseId>,
    pub symbol: Option<String>,
    pub snippet: Option<String>,
    pub actions: Vec<AgentAction>,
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
    Wave { target: String },
    Domain { target: String },
    App { target: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayerStatus { Pass, Warn, Fail, Skip }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitPhaseStatus {
    pub unit: UnitId,
    pub kind: UnitKind,
    pub current_phase: PhaseId,
    pub phase_status: PhaseStatus,
    pub errors: Option<u32>,
    pub warnings: Option<u32>,
    pub layer_health: BTreeMap<LayerKind, LayerHealth>,
    pub boundary_locks: Vec<String>,
    pub stubs_allowed: Option<u32>,
    pub stubs_illegal: Option<u32>,
    pub drill_down: Option<AgentAction>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PhaseStatus { Complete, Incomplete, DriftWarn }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayerHealth {
    Complete,
    Stubbed,
    Blocked,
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
    pub token_warn_files: Vec<TokenWarnEntry>,
    pub active_pragmas: Vec<PragmaStatus>,
    pub baseline_debt_count: u32,
    pub is_baseline_frozen: bool,
    pub dirty_files_count: u32,
    pub hard_lock_violations: u32,
    pub zero_loc_violations: u32,
    pub scope_violations: u32,
}

pub struct ActorIdentity {
    pub key_fingerprint: Option<String>,
}

pub struct AuditEvent {
    pub event_id: [u8; 16],           // UUIDv7
    pub timestamp_utc_ns: u64,
    pub trace_id: [u8; 16],           // W3C TraceContext
    pub span_id: [u8; 8],
    pub actor: ActorIdentity,
    pub repo_state: RepoContext,      // { repo_id, branch, head_sha, worktree, lock_hash }
    pub category: AuditCategory,      // PipelineCheck | ContainmentViolation | LifecycleTransition(TransitionKind) | SupplyChainChange | ContractOverride | ToolingMutation | PluginSandbox | PragmaOverride
    pub outcome: AuditOutcome,        // Allow | Deny | Revert | Fault
    pub exit_code: u8,
    pub forced: bool,                 // True when --force bypasses a safety precondition
    pub reason: Option<String>,       // Mandatory on demote, --force, and pragma overrides
    pub target_domain: Option<DomainId>,
    pub transition: Option<TransitionAuditDetail>, // { from_phase, to_phase, cascaded_domains, quarantined_paths, restored_from_sha, pre_restore_diff_hash }
    pub supply_chain: Option<SupplyChainAuditDetail>,
    pub artifacts: Vec<ArtifactRef>,  // { path, pre_blake3, post_blake3 }
}

pub struct TransitionAuditDetail {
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
```

**Phase-Gated Report HUD Layout:**
Emits deterministic current-phase completion matrix, active write permissions per unit, locked/quarantined layers,
cross-phase fake status, paginated diagnostics sorted by exit precedence, and actionable drill-down commands.

---

## 4.0 Scope Resolution & Pagination Invariants

### 4.0.1 Global Scope Default
Validation and containment commands (`check`, `sweep`) that omit `--scope` **MUST** execute against the global workspace.
Commands mutating lifecycle phase (`promote`, `demote`) or reading surgical implementation context (`ctx`) require an explicit target (`<unit>` or `--wave <phase>`). Omitting target arguments exits `1` immediately at parse time.

`sweep` without `--scope` checks the entire active worktree against the base commit: untracked debris matching `auto_purge_patterns`, additions to `legacy_paths`, mutations to `hard_control_locks`, and files violating `PhaseSpec.write_rules` are quarantined to `.lasagna/quarantine/`. Under `--scope <unit>`, `sweep` additionally quarantines edits outside `{unit_root}/**`.

Accepted `--scope` values: `global` | `<domain-id>` | `app:<id>` | `wave:<phase>`.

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
`--output` targeting an existing dir (or path ending `/`) synthesizes the filename from `reporting.filename_template`. Absolute paths bypass `output_dir` prefixing but still require `allow_out_of_scope` (config) or `--allow-out-of-scope-write` (CLI) when landing outside `output_dir` — else Exit 6. Paths inside `.lasagna/**` outside `output_dir` are hard-locked (`HARD_LOCK_TAMPER`, Exit 6).

`state_footer` (`Auto`) sinks `CheckStateFooter` (`§3.4`) to **stderr** whenever `--output` is a file OR `--format` is `agent-json`/`sarif` on stdout (with `CheckReport.footer` embedded in `agent-json`), and to **stdout** for `tty` stdout. `state_footer: none` is a parse-time config error at L1 (`CONFIG_RELAXATION_DENIED`).

---

## 4. Command Surface, Dynamic Dispatch & MCP Harness

### 4.1 Core Reserved Commands
Reserved kernel verbs cannot be overridden by plugins:

| Command | Primary Flags | Orchestrated Domains | Action |
|---|---|---|---|
| `lasagna init` | `[--preset <uri>]`, `[--lang <id>]`, `[--unit-root <glob>]`, `[--allow <globs>]`, `[--legacy <globs>]`, `[--adopt <map>]`, `[--domain <ids>]`, `[--yes]`, `--output <path>` | `cmd-scaffolder`, `telemetry` | Brownfield-by-default setup. Launches split-pane TTY wizard if terminal attached; non-interactive auto-sniffs roots, snapshots pre-existing debt to `.lasagna/baseline.json`, whitelists `root_allowlist`, freezes `legacy_paths`, syncs `AGENTS.md`, writes compact `lasagna.yaml`, and outputs Day-1 green HUD. `--output` captures summary log; **does not** redirect generated source. |
| `lasagna domain add <ids>...` | `--layout <flat\|dir>`, `--lang <id>`, `--output <path>` | `cmd-scaffolder`, `rule-topology` | Batch-scaffolds 1..N domains atomically (`P0` stubs), syncs `AGENTS.md`, and updates `REPO_MAP.md`. Aborts with Exit 1 and zero disk writes on collision or banned stem. |
| `lasagna contract <add\|extract\|diff\|codegen\|pin>` | `add <ids>... --idl <t>`; `extract --from <dom> --out <id>`; `diff --base <ref> [--allow-contract-change]`; `codegen <id> [--strict]`; `pin <id> --scope <dom>\|--all --reason <txt>`; `--output`, `--page`, `--limit` | `cmd-scaffolder`, `rule-dag-purity`, `codegen-idl`, `containment` | Unified contract lifecycle: batch-scaffold IDLs, extract `P1` contracts, run semantic AST diff, run strict IDL codegen (`contracts/*/gen/`), and update consumer `pinned_abi_hash`. |
| `lasagna check` | `[--scope <target>]`, `--strict`, `--no-fail-fast`, `--base <ref>`, `--tokens`, `--prune-baseline --reason <txt>`, `--no-sync`, `--format <tty\|agent-json\|sarif>`, `--output <path>`, `--page <N>`, `--limit <K>`, `--all`, `--units-page <N>`, `--allow-out-of-scope-write`, `--frozen` | `pipeline`, `containment`, `sync-harnesses`, active plugins | Single source of truth for local and CI verification. Executes 7-stage pipeline offline validating current-phase completion, auto-syncs harnesses on pass unless `--no-sync`, evaluates `--tokens` BPE budget breakdown, or prunes baseline debt. Scope defaults to global (`§4.0.1`). `--all` expands nominal units in the unit summary table; `--units-page <N>` paginates when workspace exceeds 12 non-nominal units. |
| `lasagna ctx <dom> \| --contracts-all` | `--app <id>`, `--layer <L>`, `--tier <auto\|full\|sigs\|used>`, `--budget`, `--cursor <token>`, `--output <path>`, `--allow-out-of-scope-write` | `ctx-bpe`, `ctx-*` | Packs targeted context slice or prints ranked BPE token footprint (`--budget`). Unit or `--contracts-all` is mandatory; omitting exits 1. `--cursor` is the pagination primitive. |
| `lasagna promote <dom> <phase> \| --wave <phase>` | `--dry-run`, `--sign`, `--sig <path>`, `--output <path>`, `--page <N>`, `--limit <K>` | `containment`, `lifecycle-*`, `sync-harnesses`, `telemetry` | Evaluates target-phase entry gates, advances phase, regenerates `REPO_MAP.md`, and syncs harnesses. Omitting target exits 1. |
| `lasagna demote <dom> <phase>` | `--reason <text>`, `--soft [--cascade]` \| `--restore [--force]`, `--sign`, `--sig <path>`, `--output <path>`, `--page <N>`, `--limit <K>` | `containment`, `lifecycle-*`, `sync-harnesses`, `telemetry` | Enforces `max(current, target)` approval and syncs harnesses. `--output` writes `DemotionPlan` + `ArtifactRef` hashes. |
| `lasagna sweep` | `[--restore <quarantine-id>]`, `--force --reason <text>`, `[--scope <dom>]`, `--output <path>` | `containment` | Non-destructive quarantine moves out-of-scope diffs, boundary violations, and untracked debris to `.lasagna/quarantine/` (`§8.3`). `--output` writes reverted paths + `ArtifactRef` hashes. Handles Windows file-lock contention via bounded backoff retries. |
| `lasagna preset` | `add <uri> \| update <id> \| list \| validate`; `--output <path>`, `--page <N>`, `--limit <K>` on `list`/`validate` | `cmd-scaffolder`, `lifecycle-*` | Installs, updates, and validates preset bundles. `list`/`validate` emit paged diagnostics. `add`/`update` emit summary logs. |
| `lasagna plugin` | `add \| list \| update \| remove \| doctor \| fetch [--frozen]`; `--output <path>`, `--page <N>`, `--limit <K>` on `list`/`doctor` | `plugin-registry`, `sandbox`, `telemetry` | Manages lockfile, preset/plugin pre-fetching, ABI health, cache. `list`/`doctor` paged; mutating verbs emit summary logs. |
| `lasagna mcp` | `--stdio` \| `--sse <addr>` | `apps/mcp-server` | Launches native MCP server harness. JSON-RPC is the sink; report flags are **rejected** (Exit 1). |

### 4.2 Dynamic Plugin Command Routing (`cmd-*`)
`apps/cli` parses `clap` with `allow_external_subcommands(true)`. To avoid spawning plugins on `--help` or unrelated core commands:

#### Shared Report & Scope Args (`clap` derive)
Report and scope flags are factored into reusable `Args` structs to prevent drift across ~18 subcommands. `global = true` permits `lasagna --output r.json check …` for wrapper scripts.

```rust
#[derive(clap::Args, Debug, Clone)]
pub struct OutputArgs {
    /// Write serialized report to PATH (`-` = stdout)
    #[arg(long, value_name = "PATH", global = true)]
    pub output: Option<String>,

    /// Permit writes outside reporting.output_dir / .lasagna/** (Exit 6 otherwise)
    #[arg(long, global = true)]
    pub allow_out_of_scope_write: bool,
}

#[derive(clap::Args, Debug, Clone)]
pub struct PaginationArgs {
    /// Page number (1-indexed); ignored on file sinks and `--format sarif`
    #[arg(long, default_value_t = 1, global = true)]
    pub page: u32,

    /// Items per page (1..=reporting.pagination.max_page_size)
    #[arg(long, value_name = "N", global = true)]
    pub limit: Option<u32>,
}

#[derive(clap::Args, Debug, Clone)]
pub struct ScopeArgs {
    /// Scope: global | <domain> | app:<id> | wave:<phase>
    /// Defaults to `global` when omitted (Invariant §4.0.1).
    #[arg(long, value_name = "TARGET")]
    pub scope: Option<Scope>,
}
```

**Application:** diagnostic/list commands flatten `ScopeArgs` + `OutputArgs` + `PaginationArgs`; mutation/summary commands flatten `OutputArgs` (plus `PaginationArgs` where list-producing); `ctx` flattens `OutputArgs` only; `mcp` flattens neither.

**Parse-time rejections (Exit 1):** `--limit 0`, `--page 0`, unknown flags (`--page`/`--limit` on `ctx`, `--output`/`--page`/`--limit` on `mcp`), unknown `filename_template` variables outside `{command, scope, trace_id, phase, timestamp, ext}` at config load (L1).

**Runtime clamps (WARN, exit unchanged):** `--limit > max_page_size`; `--page > total_pages`; `--page/--limit` under `--format sarif`.

1. `domains/plugin-registry` maintains a pre-indexed manifest cache at `.lasagna/plugins.idx` storing registered `CommandSpec { name, about, plugin_id }`.
2. Unrecognized top-level verbs (e.g., `lasagna openapi diff`) resolve against `.lasagna/plugins.idx` in `<1ms` and dispatch via `cmd-*` hook (`§7.2`).
3. If a plugin command collides with a core reserved verb (`§4.1`), top-level registration fails at `plugin add`; users invoke it via explicit namespace `lasagna x <plugin_id> <args>`.

**Plugin `CommandSpec` extension:** external `cmd-*` plugins MAY opt into report/scope flags by declaring `supports_report: bool` and `supports_scope: bool` in their `CommandSpec`. When `supports_report: true`, `apps/cli` injects `ReportArgs`; the plugin's `run()` receives a `ReportSink` handle and MUST honor atomic write, `max_bytes`, and out-of-scope containment rules identically to core commands. When `false` (default), the flags are rejected at parse (Exit 1) — no silent no-ops.

### 4.3 Native MCP Server (`apps/mcp-server`)
Exposes all registered CLI commands dynamically through JSON-RPC tool definitions:
* `lasagna_ctx`: Accepts `domain`, optional `layer`, `tier`, `budget`; returns packed context with write locks and token budget counts.
* `lasagna_check`: Returns structured diagnostics and State Footer.
* `lasagna_promote`: Executes gate check and updates manifest.
* `lasagna_sweep`: Cleans out-of-scope debris within the active worktree.
* `lasagna_contract_diff`: Returns semantic AST drift and consumer blast radius.
* `lasagna_contract_pin`: Updates consumer `pinned_abi_hash` and checks diamond parity.

---

## 5. Core Engine Internals (`core/` Pure Logic)

All functions inside `domains/*/core/` and `plugins/*/core/` accept immutable `contracts/kernel-ir` structs and return `Result<T, E>` or `Vec<Diagnostic>` with **zero filesystem or subprocess side effects** (`[WP §4.2]`).

### 5.1 Topology & Whitelist Engine (`plugins/rule-topology/core`)
* **Allowlist & Legacy Whitelisting:** `topology.root_allowlist` supports recursive globs (`docs/**`, `.github/**`, `scripts/**`, `examples/**`) and bypasses `unmapped_files` checks cleanly. Paths matching `topology.legacy_paths` permit edits to existing files but unconditionally reject new untracked file additions (`LEGACY_EXPANSION_FORBIDDEN`, Exit 1).
* **Workspace Unit Discovery (`unit_roots`):** Globs mapped in `topology.unit_roots` (e.g. `crates/*`, `packages/*`) register units either via static `kind` or dynamically via co-located `manifest.yaml#kind`, preserving macro-unit boundary constraints regardless of physical folder root.
* **Granular Layout Resolver:** Evaluates configured `layout` per layer (`flat` vs `dir`). Rejects mixed conventions within the same layer directory.
* **Macro-Unit & Naming Resolver:** Enforces configured `topology.defaults` across all macro units (`domain`, `kernel`, `plugin`, `contract`, `app`, `platform`, `package`, `infra`), `naming.flat_pattern` (skipped when `enforce_flat_pattern: false`), `naming.fakes_dir` (populating `ParsedModule.is_fake_adapter`), `naming.test_tiers`, and `barrel_policy`.
* **Zero-LOC & Empty Shell Guillotine:** Scans tracked/staged files. Any source file with 0 LOC, any file matching `topology.banned_filenames` (`.gitkeep`), or any empty layer directory emits `ZERO_LOC_FILE_FORBIDDEN` or `TOPOLOGY_EMPTY_LAYER` (Exit 1). Domain layer directories (`flow/`, `core/`, `ports/`, `adapters/`) are created strictly at `P2` populated with compilable loud stubs. Domain `tests/` directories are scaffolded strictly at `P4`.
* **Premature Test Path Guillotine:** Scans working tree for test paths (`**/tests/**`, `**/*.tests.*`, `**/*.test.*`, `**/*.smoke.*`, `**/*.unit.*`, `**/*.prop.*`, `**/*.integration.*`, `**/*_test.*`). Any matching file or directory in any unit at `P0`, `P1`, or `P2` triggers `PREMATURE_TESTS` (Exit 1). Within `domains/<id>/**` and `plugins/<id>/**`, test paths remain forbidden through `P3` (`PREMATURE_DOMAIN_TESTS`, Exit 1) and are scaffolded strictly at `P4`. Contract suites (`contracts/*/tests/**`) and delivery smoke suites (`apps/**`) are permitted starting at `P3`.
* **Unit-Root Whitelist & Root Allowlist:** Unit roots whitelist control metadata, entrypoints, and package manifests. The repository root matches against `topology.root_allowlist` (`.github/**`, `README*`, `LICENSE*`, `docs/**`, `.*ignore*`, `.tool-versions*`), eliminating unmapped file failures for standard dev infra.
* **Auto-Mass Resolution:** When `manifest.layout` is omitted and unit LOC $< \texttt{flat\_max\_loc}$ (`500`), resolves to `flat` without `ports/` prior to falling back to `topology.defaults`.
* **Extension & Layer Whitelist Resolver:** Enforces configured `topology.units` (enabling `plugins/*` only when declared) and per-unit `allowed_layers` (`[flow, core, ports, adapters, tests]` for `domain`/`kernel`; `[flow, core, ports, adapters, assets, tests]` for `plugin`).
* **Unit Mass & Context Ceilings:** Enforces `flat_max_loc`, `dir_required_loc`, and `max_loc_per_unit`. Implementation file counts are uncapped provided the domain task slice under `lasagna ctx` stays within `token_budget.caps.task_pack` (`12,000` BPE).
* **Banned Stem & Identifier Matcher:** Rejects file stems and AST declaration identifiers (`class_declaration`, `function_item`, `struct_item`, `interface_declaration > identifier`) matching `utils`, `helpers`, `common`, `misc`, `shared`, `manager`, `constants`, `consts`, `temp`, `scratch`, `debug`, or regex `.*(_v\d+|_old|_copy|\.bak)$` (`SEMANTIC_STEM_EVASION`, Exit 1).
* **Structural File Limits:** Evaluates `topology.file_limits` on populated layers: `0` files in `dir` mode emits `TOPOLOGY_EMPTY_LAYER`; `1` file in non-exempt `dir` layers (`min_exempt_layers: [ports, assets, tests]`) emits `TOPOLOGY_SINGLE_FILE_DIR` (warning at `P0–P3`, error at `P4`); exceeding `dir_layer.max` (`8`) emits `DIR_LAYER_FILE_LIMIT`, `tests_max` (`20`) emits `TESTS_FILE_LIMIT`, and `contract_max` (`8` non-generated files, excluding `contracts/*/tests/**`, `contracts/*/gen/**`, and `topology.exemptions.codegen.paths`) emits `CONTRACT_FILE_LIMIT`, all failing L1.
* **Layout, Barrel & Filename Guillotine:** Layer dirs not declared in `allowed_layers` (manifest, else `topology.defaults.<kind>.allowed_layers`) emit `LAYER_NOT_ALLOWED`; a `flat`-configured layer containing a directory (or a `dir`-configured layer carrying `{unit}.{layer}.{ext}` files) emits `MIXED_LAYOUT_FORBIDDEN`; files violating `naming.flat_pattern` emit `FLAT_PATTERN_MISMATCH` (skipped when `enforce_flat_pattern: false`); nested `mod.rs`/`index.*`/`__init__.py` barrels re-exporting symbols inside a unit emit `NESTED_BARREL_FORBIDDEN` under `barrel_policy: domain_root_only`; files matching `topology.banned_filenames` (`.gitkeep`) emit `BANNED_FILENAME` (Exit 1). Files reported in `snapshot.unmapped_files` that match neither `root_allowlist` nor any unit root emit `UNMAPPED_FILE_ERROR` (Exit 1).
* **Layout Hysteresis & Filesystem Hygiene:** Domains `< 500` LOC enforce `flat` (`FLAT_LAYOUT_REQUIRED` when a layout-less unit below `flat_max_loc` declares layer directories); `500–800` LOC warn (`RECOMMEND_DIR_LAYOUT`); `> 800` LOC require `dir` (`REQUIRES_DIR_LAYOUT`); `max_loc_per_unit` (`8,000`) emits `MAX_LOC_PER_UNIT` (LOC estimated from BPE tokens at ~9 tokens/LOC). Maximum depth is `≤ 3` from unit root, overridable per-kind via `topology.defaults.<kind>.max_depth` (`apps`/`frontend`: `5`); paths matching `topology.exemptions.codegen.paths` bypass depth when `bypass_depth: true`. Rejects git-tracked symlinks, hardlinks, and case-colliding filenames. Untracked symlinks within gitignored directories (`node_modules`) are exempt.
* **Cross-Platform Path & Case Normalization:** Case-collision checks evaluate normalized in-memory Git tree/index entries (`gix`), defeating APFS/NTFS case-insensitivity. Windows backslashes (`\`) normalize to canonical forward slashes (`/`) prior to `globset` layer, boundary, and `legacy_paths` evaluation.
* **Frontend Isolation:** Units with `kind: frontend` restrict layers to `[routes, components, hooks, tests]` and allow imports strictly from `contracts/*` and `packages/*` (zero imports from `domains/*`).
* **Strict Control-Plane Parsing:** Rejects unknown YAML fields (`deny_unknown_fields`), duplicate keys, YAML anchors/aliases (`&`/`*`), and non-canonical `depends_on` shapes in L1.
* **Negative Invariants Guard & External Roots:** Verifies root `AGENTS.md` and every `AGENT.md` (mandatory on `kind: domain | kernel`, checked if present on `kind: app | plugin | platform`, forbidden on `contract | package | infra`) contain `containment.negative_invariants.anchor` (`## Negative Invariants`), and resolves `reachability.external_roots` sibling contract paths with canonical traversal guards.
* **Codegen Exemption & Tamper Parity:** Paths matching `topology.exemptions.codegen.paths` are exempt from AST cyclomatic, token caps, and (when `bypass_depth: true`) `max_depth`; verified by `blake3(idl_bytes || gen_bytes)` parity and clean temp-dir `codegen` diff in L4/CI.

### 5.2 3-Tier Config & Pragma Resolver (`plugins/rule-topology/core`)
Config precedence resolves deterministically from lowest to highest specificity:
$$\text{Preset Defaults} \prec \text{Root } \texttt{lasagna.yaml} \prec \text{Domain } \texttt{manifest.yaml} \prec \text{Inline Pragma}$$
* **Check vs. Parameter Reconciliation:** Parameter/output blocks (`token_budget`, `telemetry`, `containment.isolation`) deep-merge partial overrides over defaults and never silently disable check engines. `manifest.token_budget.per_file` acts as a monotonic ceiling clamped `<= global_per_file * token_multiplier`. Explicit `severity: off` overrides are rejected under `Strict` phase specs and `--strict`.
* **Declarative Layering Bans (`forbidden_targets`):** Evaluates `{ source, pattern, except, severity }` rules over import/config/doc paths prior to inline pragmas, eliminating per-file suppression clutter for declared architectural exceptions.
* **Legacy Import Containment:** AST visitors unconditionally reject imports from `legacy_paths` inside any governed `flow/` or `core/` layer (`LEGACY_IMPORT_CONTAGION`, Exit 3). New domains may only bind to legacy code through declared `ports/` implemented inside `adapters/`.
* **Baseline Freeze Policy:** `.lasagna/baseline.json` accepts new tech-debt baseline entries strictly before domain phase activates rule `rule-topology/freeze-baseline`. Modifications targeting frozen domains emit `BASELINE_FROZEN_ERROR` (Exit 2).
* **Phantom Ownership Rejection:** AST inspection cross-references `manifest.yaml` `owns_*` against verified sink literals in `adapters/` and `contracts/`. Declared resources lacking AST consumers or emitters emit `PHANTOM_OWNERSHIP_CLAIM` (Exit 1) when active `PhaseSpec` schedules rule `rule-topology/zero-phantom-ownership`.
* **Structural Dependency Pinning:** Package manifests (`Cargo.toml`, `package.json`, `go.mod`) are checked for SemVer wildcards (`*`, `^`, `~`, `latest`). Non-exact version specifications emit `UNPINNED_DEPENDENCY_ERROR` (Exit 1) when active `PhaseSpec` schedules rule `rule-dag-purity/require-pinned-dependencies`.
* **`phase_overrides` Merge Semantics:** Merges by `PhaseId`: `approval` and `quarantine.min_upstream_phase` take `max`; `write_rules` takes stricter `WriteAccess`; `rules`, `lexical_bans`, and `escalate_signed_if` take set union.
* **`ConfiguredRule` Glob Scoping:** Evaluates `target` globs minus optional `exclude` globs via standard `globset` matching (zero non-standard extglobs).
* **Monotonic Tightening Law:** When `lifecycle.enforce_monotonic_tightening: true`, `lasagna.yaml#lifecycle.phase_overrides` and `manifest.yaml` overrides may only add restrictions, raise `min_phase`/`approval`, or lower effective post-multiplier budgets (`manifest.token_budget.per_file <= base_cap * profile.token_multiplier`); relaxing invariants emits `CONFIG_RELAXATION_DENIED` (Exit `1`).
* **Mandatory Pragma Reason, Approval & Expiry:** Inline suppressions (`// lasagna-ignore: <rule_id> (reason: <text>, until: P<n>)`) missing a non-empty `reason:`, targeting `non_suppressible_rules`, exceeding `max_pragma_horizon_phases` (`current + 1`), or with `current_phase >= until` fail as `INVALID_PRAGMA` (Exit 4) at L3. At `P4`, surviving pragmas require `approved_by:` attribution and are capped by `MaxPragmasPerUnit` (counted only over units at `P4`). `DevFlagged` unmounted flows may carry `// stub-until: P4` during `P3`. Expired or malformed pragmas never silently suppress.

### 5.3 DAG & Zombie Guillotine (`plugins/rule-dag-purity/core`)
* **Two-Phase Import & Package-Edge Resolution:** `domains/pipeline` emits `RawImport` specifiers; `LanguagePlugin::resolve_imports` resolves aliases and package-manifest edges (`Cargo.toml` path deps, `package.json`, `go.mod` `replace`) to canonical `ImportEdge`s (cross-crate `dst_domain` per `§3.1`: `contracts.<id>` for contract targets, external-root crates carry `dst_domain: None`). Dynamic imports (`import()`, `require(expr)`, `importlib`, `#[path]`, `include!`) and `pub use` re-exports bypassing crate-private `core/` in `lib.rs` are rejected.
* **Pragma Validity Gate (L3):** Modules carrying inline pragmas are validated against every registered rule: missing `reason:`, non-suppressible targets, expired `until` (`current >= until`), horizon overflow, or unparseable `until` emit `INVALID_PRAGMA` (Exit 4) under the pragma's target rule id. Suppression is only granted while `current < until && until <= current + max_pragma_horizon_phases` and `reason:` is non-empty.
* **Cross-Unit Import Guillotine:** Direct imports between distinct units are rejected when the destination boundary is closed: edges from `domains/*`/`plugins/*` (and every non-`apps` source kind) into another `domain`/`plugin`/`kernel`/`platform`/`frontend`/`infra` unit fire `CROSS_DOMAIN_IMPORT` (Exit 3); `contracts/<id>` and `packages/*` destinations are open boundaries, and `apps/*` composition roots are exempt as sources. `dst_unit` resolves through the snapshot `contracts` map (`contracts.<id>` owner-domain entries) before path synthesis.
* **Core Boundary Enforcement:** `core/` functions MUST NOT accept state-capturing closures, interface/trait objects, or mutable references from external layers (`CORE_IMPURE_SIGNATURE`), and MUST NOT contain `unsafe`/`transmute`/`eval`/FFI or module-level mutable globals (`static mut`, `OnceLock`, `Mutex`, package `var`, module `let`). Pure non-capturing iterator transforms are permitted.
* **In-File Test AST Guillotine (L3):** Tree-sitter inspects module CSTs via `LanguagePlugin` queries for test structures (`#[cfg(test)]`/`#[test]` in Rust, `describe(`/`it(`/`test(` in TS, `def test_*`/@pytest in Python, `func Test*` in Go):
  1. In `P0–P2`, any test AST node anywhere in any unit (`domains/*`, `contracts/*`, `apps/*`, `plugins/*`) triggers `PREMATURE_TESTS` (Exit 3). Within `domains/<id>/**` and `plugins/<id>/**`, test AST nodes remain forbidden through `P3` (`PREMATURE_DOMAIN_TESTS`, Exit 3).
  2. In `P3–P4`, any test AST node inside `flow/`, `core/`, `ports/`, or `adapters/` triggers `TEST_IN_PRODUCTION_LAYER_FORBIDDEN` (Exit 3). All test code MUST reside inside dedicated `tests/` layers (`P4` for domains/plugins) or `contracts/<id>/tests/` (`P3+`).
* **Cycle Detection:** Runs `petgraph::algo::tarjan_scc` on both `DomainGraph` and intra-domain layer graphs. Any strongly connected component with `len() > 1` or self-loop triggers `DAG_CYCLE_DETECTED`. `LEGACY_IMPORT_CONTAGION` (Exit 3) matches import specifiers and resolved edge targets against `topology.legacy_paths` globs (never substring `"legacy"` symbol matching) inside governed `flow/` and `core/` layers.
* **Non-Flow Stub-Only Gate (L3 AST, `P2`):** When `rule-dag-purity/stub-only-impl` is active (`P2`), `flow/**` holds complete orchestration while every function/method body inside `core/**`, `adapters/**`, `routes/**`, `workers/**`, and `wiring/**` MUST consist strictly of a single loud `NotImplemented` sentinel (`todo!()`, `unimplemented!()`, `Err(NotImplemented)`, `throw new NotImplementedError()`). The gate fires whenever implemented bodies outnumber stub sentinels in the same file — mixing one `todo!()` alongside real business logic still emits `IMPL_FORBIDDEN_IN_P2` (Exit 3).
* **Core Determinism & Purity (L3 AST):** AST visitors in `domains/*/core/*` and `plugins/*/core/*` unconditionally reject non-deterministic calls: system clocks (`Date.now`, `SystemTime::now`, `time.time`), pseudo-randomness (`rand::*`, `Math.random`, `crypto.randomUUID`), and environment access (`std::env`, `process.env`, `os.environ`) (`CORE_IMPURE_CALL`, Exit 3).
* **Flow Role & Math Purity (L3 AST):** In `flow/**`, AST visitors reject `binary_expression` with arithmetic operators (`+`, `-`, `*`, `/`, `%`) operating on non-literal identifiers, as well as `regex_pattern`, `regex_literal`, and `Regex::new` (`FLOW_PURITY_LEAK`, Exit 3). Business math and validation belong strictly in `core/`.
* **Anti-N+1 Loop Guard (L3 AST):** Evaluates descendant `call_expression` targeting `ports.*` or `this.ports.*` within AST loop nodes (`for_statement`, `while_statement`, `for_in_statement`) or iterative closures (`.map(async ...)`, `.forEach(...)`) (`IO_IN_LOOP_DETECTED`, Exit 3). Chunked batches (`.chunks(N)`) and cursor pagination are natively permitted.
* **Nominal Type & Lossy Primitive Guard (L3 AST):** Evaluates type annotations in `contracts/**` and `ports/**`: primitive floats (`f32`, `f64`, `float`, `number`) on fields matching `(?i)(amount|balance|price|rate|fee)` or raw unbranded `string` on fields matching `(?i)(.*_id|id)` emit `LOSSY_PRIMITIVE_TYPE` (Exit 3).
* **Anti-Goodhart Proxy Hop Guard (L3 AST):** Functions containing exactly one child statement calling an inner port or adapter with identical forwarded parameter lists emit `PROXY_HOP_SLOP` (Exit 4).
* **Silent Slop & Dummy Return Guard (L3 AST):** Empty `catch_clause` statement blocks or functions with ADT/Result returns returning primitive dummy literals (`return true;`, `return 0;`, `return "";`, `pass`) emit `SILENT_SLOP_DETECTED` (Exit 4).
* **Export Aliasing Guillotine:** AST visitors reject export symbol renaming (`export { Foo as Bar }`) across all layers (`EXPORT_ALIASING_FORBIDDEN`, Exit 3) to preserve 1:1 `rg` navigability. Import symbol aliasing is permitted strictly to resolve local identifier conflicts.
* **Nominal Type Enforcement:** Transparent type aliases pointing to primitive scalars (`type Id = string;`, `type Money = f64;`) inside boundary layers (`contracts/` and `ports/`) emit `TRANSPARENT_PRIMITIVE_ALIAS` (Exit 1), requiring newtypes or branded types.
* **Wire Alias Guard:** AST rejects `#[serde(alias = "...")]`, `@JsonAlias`, and fallback deserializers whenever rule `rule-dag-purity/no-wire-aliases` is scheduled by the active `PhaseSpec` (`PRE_SHIP_WIRE_ALIAS`, Exit 2).
* **SQL Alias Resolution:** SQL AST visitors resolve all query table aliases to canonical table names prior to evaluating `owns_tables` / `reads_tables` ownership gates.
* **Anti-N+1 Loop Guard (L4 Semantic Pass):** Language-native semantic analyzers trace typed `ports/` dispatches inside `flow/` and `adapters/` and reject calls within unbounded loops (`ForStatement`, `WhileStatement`, `.iter().map()`) (`IO_IN_LOOP_DETECTED`, Exit 3). Explicit bounded constructs (`.chunks(N)`, fixed `0..N` loops, cursor pagination) are natively permitted.
* **Contract Blast-Radius & Topology Check:** Evaluates global `depends_on` counts against `contract.max_dependents`. If dependents exceed limit and `topology_mode` != `HubAndSpoke`, emits `CONTRACT_BLAST_RADIUS_EXCEEDED` (Exit 2).
* **Port Boundary Verification (L4):** Ports in `ports/` MUST wrap external system boundaries (DB, network, queue, clock, filesystem, legacy shims); pure in-memory ports emit `IN_MEMORY_PORT_FORBIDDEN` (Exit 3). Under `RequireValidPortBoundaries` (P3+), every port requires $\ge 1$ production adapter and $\ge 1$ contract-verified fake in `adapters/fakes/*`.
* **Telemetry Cardinality Guard:** Metric label assignments and trace span attribute calls in `adapters/` and `apps/` are validated against dynamic identifier regexes. Injection of unhashed IDs or variable URL paths emits `HIGH_CARDINALITY_TELEMETRY` (Exit 3) when active `PhaseSpec` schedules rule `rule-dag-purity/no-high-cardinality-labels`.
* **Idempotency Guard:** Mutating adapter entrypoints (`POST`/`PUT` handlers, queue workers, payment gateways) lacking explicit idempotency token parameters or row version fields emit `NON_IDEMPOTENT_MUTATION` (Exit 3) when active `PhaseSpec` schedules rule `rule-dag-purity/require-idempotent-mutations`.
* **Sink-Scoped Namespace & TxToken Check (L4):** Semantic analyzers resolve sink callsites in `adapters/` and validate table/route/cache literals against `owns_*` (`CROSS_DOMAIN_TABLE_ACCESS`, Exit 3), banning dynamic string formatting at sinks, cross-domain SQL foreign keys, and `TxToken` definitions outside `platform/db`. Runs `semantic_drift` across `contracts/*/exports` and `owns*` declarations.
* **ABI Pin & Diamond Parity Check:** Enforces `pin.pinned_abi_hash == contract.abi_hash` and consumer diamond parity for every `depends_on` targeting a published contract (`published_anchor.is_some()`). Pre-ship contracts (`published_anchor: None`) waive pin checks in favor of L4 branch compilation; `lifecycle-sdd/implements-parity` additionally requires `contract_mode: consumer` units to pin their `implements:` contract in `depends_on` (`lifecycle-sdd/implements-floor` enforces the quarantine floor, `lifecycle-sdd/implements-unknown-contract` rejects dangling declarations).
* **Stub Density Ceiling:** Enforces the `rule-dag-purity/max-stubs-per-file` plugin rule (`params.max: 15`) across named stub capture hits (`ParsedModule.captures`).
* **Technical Rule-of-Three (`plugins/rule-topology`):** Hashes normalized AST function subtrees in `domains/*/core/*` and `plugins/*/core/*`. Non-business utility subtrees appearing across $\ge 3$ units with node count $\ge 40$ (excluding trivial constructors/error propagation) emit `RULE_OF_THREE_CLONE` (`rule-topology/rule-of-three-clones`).
* **Schema Table Isolation:** Compares `ParsedModule.sql_tables` in `adapters/`: table reads must be declared in `manifest.owns_tables` or `manifest.reads_tables`; table mutations (`INSERT`, `UPDATE`, `DELETE`) on foreign tables or undeclared tables emit `CROSS_DOMAIN_TABLE_ACCESS`.
* **Production vs. Test Reachability & Gate Honesty:** When `RequireReachabilityBfs` is active, BFS seeds its queue from: (1) the entrypoints/roots of all resolved units where `unit.kind` matches `reachability.production_unit_kinds` (e.g. `crates/api-gateway`, `packages/contracts-billing`); (2) physical file matches from `reachability.extra_production_roots` (`legacy/**`); (3) explicit `manifest.reachability.entrypoint` on dynamic/hybrid units — separately from `test_roots` (`*/tests/**`). Implementation files reachable only from `tests/` emit `RESIDUAL_ZOMBIE_FILE`. Test-skip attributes (`#[ignore]`, `test.skip`, `t.Skip`, `@pytest.mark.skip`) and `adapters/fakes/*` imports are forbidden in `*.integration.*` and `contracts/*/tests/**`.
  * **P2–P3 Core Exemption:** For domains and plugins in `P2` or `P3`, exported symbols in `core/` not yet referenced by `flow/` are exempt from `RESIDUAL_ZOMBIE_FILE` rejection, preventing premature reachability failures prior to `P4` test suite construction.
* **Contract Mode Verification:** Evaluates `contract_mode: owned` (`contracts/<id>` coverage) vs `contract_mode: consumer` (signature parity against `implements: contracts/<abi>`).
* **App Mount Policy Gate (`MountPolicy`):** Evaluates `apps/*`/`frontend/*` units against `ci_plan.app_mount_policy` during `promote` and `demote`: `Forbidden` rejects any declared `depends_on` mounts (`lifecycle-sdd/app-mount-forbidden`); `DevFlagged` requires a feature-flag env in `owns_env` gating dev mounts (`lifecycle-sdd/app-mount-dev-unflagged`); `Staging`/`Production` enforce upstream `quarantine.min_upstream_phase` floors on every mounted contract (`lifecycle-sdd/app-mount-floor`). The gate check appears in `PromoteReport`/`DemotionPlan` as `app-mount-policy`.

### 5.4 Lifecycle Schema Evaluator & Branch-Aware `contract diff` (`domains/pipeline/core` & `plugins/rule-dag-purity/core`)
* **Schema-Driven Phase Evaluation:** Resolves `manifest.phase`, looks up merged `LifecycleSchema` (including inherited lower-phase rules when `inherit_lower_phase_rules: true`), and evaluates strictly against that active `PhaseSpec`—zero next-phase lookahead in `check`. Target-phase gates run strictly in `promote`.
* **Cumulative Rule Inheritance:** When `inherit_lower_phase_rules: true`, the AST checker for phase $P_k$ computes $\bigcup_{i=0}^{k} \text{inheritable\_ast\_rules}(P_i)$. Permanent invariants activated in $P_2$ (`zero-stubs` on `flow/**`) remain enforced across $P_3, P_4$; phase-transient shape rules (`P1` `no-function-bodies`, `no-branching-or-defaults`; `P2` `stub-only-impl`) are non-inheritable and apply strictly to their declaring phase.
* **Sequential Promotion Invariant:** `plan_promote` strictly verifies gates in order — `--wave` promotions are subject to the same sequential ladder (no phase skipping even in wave mode):
  1. **Current Phase Complete:** Target unit must have 0 errors and 0 unsuppressed warnings under its current phase (`PROMOTE_REQUIRES_CURRENT_COMPLETE`, Exit `2`).
  2. **Target Phase Gate:** Evaluates target-phase entry (`evaluate_target_phase_entry`) at $P_{k+1}$:
     * **Target-Phase Rules (`lifecycle-sdd/target-phase-rules`):** the target `PhaseSpec` must schedule the canonical gate rules (`P1` `no-function-bodies`; `P2` `zero-stubs` + `stub-only-impl`; `P3` `pure-only`; `P4` `zero-dead-exports`, `require-reachability-bfs`, `rule-of-three-clones`).
     * **Target Test Globs (`lifecycle-sdd/target-test-globs`):** at `P4`, `tests/` must hold authored `*.unit.*`, `*.prop.*`, and `*.integration.*` families.
     * **Stub Sentinels (`lifecycle-sdd/target-phase-incomplete`)** and **Expired Pragmas (`lifecycle-sdd/expired-pragma-target`)** at the target phase.
     * **Upstream quarantine floors** and pinned-contract parity via `pin_blockers` (pre-ship contracts waive ABI pins).
  3. **App Mount Policy Gate** per `ci_plan.app_mount_policy` (`§5.3`).
* **Implements Parity:** `contract_mode: consumer` units must pin their `implements:` contract in `depends_on` (`lifecycle-sdd/implements-parity`), reference a known contract (`lifecycle-sdd/implements-unknown-contract`), and satisfy `quarantine.min_upstream_phase` floors (`lifecycle-sdd/implements-floor`).
* **Branch-Aware `contract diff` Protocol:**
  1. **Pre-Ship (`published_anchor: None`):** Breaking signature edits are permitted on feature branches without `-v2` forks. `lasagna contract diff` reports consumer blast radius; changes pass (`Exit 0`) when L4 compilation and behavioral test suites pass across consumers.
  2. **Published (`published_anchor: Some(sha)`):** Removed `ExportedSymbol` or mutated `normalized_sig_hash` / `transitive_type_hash` triggers `CONTRACT_DRIFT_DETECTED` (Exit 2), requiring `lasagna contract add <id>-v2` or `lasagna demote <domain> P1 --soft --cascade --reason <text> --sign`.

### 5.5 Context & Token Engine (`plugins/ctx-bpe/core`)
* **Normalized Token Cap & Early Warning:** Computes `effective_cap = base_cap * profile.token_multiplier` (`[WP §7.1]`). Emits a Layer 2 warning at `token_budget.warn_threshold` (`0.8`) and fails at `1.0` (`per_file` or `AGENT.md > 600` BPE tokens).
* **Target & Dependency Assembly (`ctx`):**
  1. **Target Domain / Wave Scope:** Reads target layer files (or `--layer <L>` scope). Global mode (`--contracts-all`) collects all `contracts/*` signatures and unit `manifest.yaml` definitions.
     * **Tier 3 Execution Slice:** Slices include `tests/` strictly when `manifest.phase >= P4`. When `phase < P4`, missing domain `tests/` directories are omitted silently without degrading task packaging.
     * **Unit-Root Resolution:** `WRITABLE NOW`/`{unit_root}` expansion resolves the unit root from the slice's target domain via `topology.units.unit_roots` (macro-root priority order `domains, apps, frontend, plugins, crates, packages, platform, infra, contracts`), falling back to the common module prefix — empty `P0`/`P1` units no longer leave `{unit_root}` unexpanded.
  2. **Contract Ingestion:** Ingests types and signatures from `contracts/<dep>/*` (and declared `reachability.external_roots` aliases) per `manifest.yaml` `depends_on`. Ignores non-code files (`manifest.yaml`, `README*`). Foreign domain implementation files are never read.
  3. **Tier Fallbacks & Pagination:** Emits full contract signatures + full target domain (Tier B), then strips private/local function bodies (Tier C). When output exceeds `12,000` tokens, emits deterministic pagination cursor.
* **Syntax-Preserving Tier C Stripping:** Tier C replaces local function bodies with language-valid no-op sentinels and re-parses CST syntax in-memory (`< 5 ms`), rolling back to Tier B on any CST syntax error.


## 6. Verification Pipeline, Parallelism & Incremental Caching

### 6.1 The 7-Stage Fail-Fast Pipeline (`apps/cli`)
Implements `[WP §8.3]`. Execution short-circuits immediately after the first stage producing `Severity::Error` (bypassed only via `--no-fail-fast`). **Regardless of early exit, `apps/cli` MUST emit the `CheckStateFooter` (`§3.4`) and flush `TraceSpan`/`AuditEvent` telemetry (`§6.5`) before terminating.**
When `--scope` is omitted, validation runs globally across all workspace units, verifying each file strictly against its unit's declared current phase and formatting output as a paginated Phase HUD.
On a passing run (`Exit 0`), local `lasagna check` atomically refreshes `REPO_MAP.md` and syncs harnesses (unless `--no-sync`) if the snapshot hash changed; `lasagna check --strict` asserts `REPO_MAP.md` byte-parity and fails (`Exit 1`) on drift without writing to disk.
Pre-pipeline **Layer 0 (`<2ms`)** verifies `.lasagna/**` and `containment.hard_control_locks` (`lasagna.yaml`, `lasagna.lock`, and unfenced regions of `AGENTS.md`) against the head anchor—aborting with Exit 6 `HARD_LOCK_TAMPER` on tamper before reading `.lasagna/plugins.idx` or `.lasagna/cache/*`, and enforcing strict allocation bounds on `bincode` deserialization. Unit `**/manifest.yaml` and `**/AGENT.md` are validated at L1/L6; `REPO_MAP.md` is exempt in non-main worktrees.

**Report sink write** occurs after the highest-priority exit code is finalized (`§9.3`) and before process termination. Serialization follows `--format`; destination follows `--output`; both are orthogonal. Writes are atomic (`.{filename}.{pid}.tmp → sync_all → rename` with Windows `PermissionDenied` exponential backoff retry) unless `reporting.atomic_write: false`. Pagination is bypassed for file sinks and `sarif` per `§4.0.2`. The `CheckStateFooter` is emitted on **every** exit path (`§6.1` invariant) — to stderr when a file sink is active.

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
  [L3] Fast Syntactic CST (Tree-sitter: cycles, aliasing, syntax bans, clones) ─▶ Error? Exit 1, 2, 3, or 4 + Footer
         │
         ▼ (affected-only pruned)
  [L4] Native Compiler + Semantic Analyzers (loops, purity, sinks, ports) ──▶ Error? Exit 3 or 5 + Footer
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
* **Snapshot Cache (`.lasagna/cache/snapshot.json`):** The full `WorkspaceSnapshot` is atomically persisted by `prepare()` before the pipeline runs and re-loaded by `run_check`; `lang-*` resolvers read it as the unit/contract mapping source for cross-crate `ImportEdge` resolution (`§3.1`), falling back to `lasagna.yaml` + per-unit `manifest.yaml` discovery when the cache is absent.
* **Compiled Lifecycle Schema (`.lasagna/cache/lifecycle/<blake3(preset_sha256 || phase_overrides)>.bin`):** Caches merged `LifecycleSchema` (`preset` + `phase_overrides`) so L1–L3 and L6 read boundary locks, `approval` parity, and AST rules in `<1ms` without spawning plugins.
* **Worktree Head Anchor:** Evaluates dirty paths strictly against the worktree start commit SHA.
* **Legacy Baseline Ratchet (`.lasagna/baseline.json`):** Keyed by `(rule_id, file, normalized_ast_hash)`; frozen at `P3+`. `lasagna check` passes baselined errors as debt, failing immediately on net-new violations.
* **Plugin Command Index (`.lasagna/plugins.idx`):** Pre-parsed registry of external `cmd-*` `CommandSpec` definitions (`§4.2`), keeping core startup under `3ms`.
* **Ephemeral Map Handling:** In non-main working trees, `REPO_MAP.md` is generated on demand into `.lasagna/cache/REPO_MAP.md` (`lasagna ctx --map`) to eliminate worktree merge conflicts. Root `REPO_MAP.md` parity is checked on `main` integration passes only.
* **Audit Log:** `.lasagna/audit/events.jsonl` records lifecycle transitions and pre-sweep diff hashes.

### 6.4 Affected-Only Graph Pruning
When `--base <git-ref>` or `--affected` is supplied:
1. Collect modified paths via `git diff --name-only <base>...HEAD`.
2. Map paths to seed domains $D_{\text{dirty}}$.
3. Compute reverse topological closure $D_{\text{affected}}$ across `DomainGraph` (`§3.3`).
4. Execute L4 compilers and L5 test suites **strictly on $D_{\text{affected}}$**; L1–L3 static invariants and full-workspace `PhaseSpec.quarantine` parity still execute globally (`<50ms` warm).

### 6.5 Local Observability, SARIF & Audit Hook (`platform/telemetry`)
1. **Span Timing & Trace Injection:** `apps/cli` and `apps/mcp-server` inject `Arc<dyn TelemetrySink>` into `domains/*`, recording per-layer latency, cache hit ratios, and BPE pack degradations.
2. **SARIF 2.1.0:** Populates `tool.driver.taxa` with `CWE`, `SOC2`, and `ISO27001` rule mappings.
3. **Local Audit Append & Plugin Hooks:** Appends transition and sweep `AuditEvent` records to `.lasagna/audit/events.jsonl`; external SIEM/OTLP pipelines attach through `cmd-*` or lifecycle plugins.

---

## 7. Plugin-First Architecture, Lifecycle & Stdio ABI

### 7.1 Microkernel Rule
The kernel (`domains/pipeline`, `domains/plugin-registry`, `domains/sandbox`, `domains/containment`) contains **zero hardcoded language syntax, lifecycle phase names, or domain rules**. Built-in stacks (`plugins/lang-*`, `plugins/lifecycle-sdd`, `plugins/rule-*`, `plugins/ctx-bpe`, `plugins/sync-harnesses`, `plugins/cmd-scaffolder`, `plugins/codegen-idl`) compile statically into `apps/cli` using the **exact same `contracts/plugin-abi` traits** exposed to external stdio plugins.

### 7.2 The Seven Extension Hooks (`contracts/plugin-abi`)

```rust
// Uses PhaseId, UnitState, LifecycleSchema, RuleId, TelemetrySink from `contracts/kernel-ir`

pub struct LanguageGrammar {
    pub language_id: String,
    pub grammar_source: GrammarSource,
    /// Canonical capture keys: "exports", "imports", "stubs", "sql_tables", "tests",
    /// "purity", "flow_math", "loop_io", "primitives", "slop", "stems"
    pub queries_scm: BTreeMap<String, String>,
}

pub enum GrammarSource {
    BuiltIn,                           // Statically linked into lasagna binary
    DynamicLibrary(PathBuf),           // Non-musl dev/test only: Path to native tree-sitter .so / .dylib / .dll
}

pub trait LanguagePlugin {
    fn grammar(&self) -> LanguageGrammar;
    fn resolve_imports(&self, root: &Path, modules: &[ParsedModule]) -> Vec<ImportEdge>;
    fn compiler_cmd(&self, unit: &UnitState) -> Option<CompilerSpec>;
    fn semantic_analyzer_cmd(&self, unit: &UnitState) -> Option<CompilerSpec>;
    fn evaluate_semantics(&self, input: &SemanticEvalInput) -> Vec<Diagnostic>;
    fn behavioral_test_cmd(&self, contract: &ContractState) -> Option<CompilerSpec>;
    fn unit_test_cmd(&self, unit: &UnitState, globs: &[String]) -> Option<CompilerSpec>;
}

pub struct SemanticEvalInput<'a> {
    pub unit: &'a UnitState,
    pub modules: &'a [ParsedModule],
    pub graph: &'a DomainGraph,
    pub compiler_diagnostics: &'a [Diagnostic],
    pub target_phase: PhaseId,
    pub published_contracts: &'a BTreeSet<ContractId>,
}
pub trait RulePlugin {
    fn target_layer(&self) -> PipelineLayer;
    fn evaluate(&self, batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic>;
}
pub trait ContractDiffHook {
    fn diff_contracts(
        &self,
        base_ref: &str,
        target: Option<&str>,
        allow_contract_change: bool,
        snap: &WorkspaceSnapshot,
    ) -> ContractDiffReport;
}
pub struct LifecycleEvalInput<'a> {
    pub unit: &'a UnitState,
    pub modules: &'a [ParsedModule],
    pub graph: &'a DomainGraph,
    pub snapshot: &'a WorkspaceSnapshot,
}
pub trait LifecyclePlugin {
    /// Compiled & cached into `.lasagna/cache/lifecycle/` for <1ms hot-path enforcement
    fn describe(&self, cfg: &Value) -> Result<LifecycleSchema, PluginErr>;
    /// Custom semantic checks beyond declarative `RuleId` plugin rules (runs in L3/L5)
    fn evaluate_domain(&self, input: &LifecycleEvalInput) -> Vec<Diagnostic>;
    fn plan_promote(
        &self, unit: &UnitState, target: &PhaseId, opts: &PromoteOpts, graph: &DomainGraph, snap: &WorkspaceSnapshot,
    ) -> Result<TransitionPlan, PromoteBlocked>;
    fn plan_demote(
        &self, unit: &UnitState, target: &PhaseId, opts: &DemoteOpts, graph: &DomainGraph, snap: &WorkspaceSnapshot,
    ) -> Result<DemotionPlan, DemoteBlocked>;
    fn build_transition_manifests(
        &self, unit: &UnitState, target: &PhaseId, anchor_sha: &str, cascaded_domains: &[DomainId], cascade: bool, snap: &WorkspaceSnapshot,
    ) -> Vec<(PathBuf, DomainManifest)>;
    fn on_transitioned(&self, event: TransitionEvent) -> Result<(), PluginErr>;
}
pub struct PromoteOpts { pub wave: Option<PhaseId>, pub dry_run: bool }
pub struct DemoteOpts { pub mode: DemoteMode, pub reason: String, pub forced: bool }
pub trait ContextPlugin {
    fn serialize(&self, slice: &ContextSlice) -> Result<ContextPackReport, PluginErr>;
}
pub trait SyncPlugin {
    fn target_files(&self, root: &Path) -> Vec<PathBuf>;
    fn render_fence(&self, map: &RepoMapSummary) -> String;
}
pub trait CodegenPlugin {
    fn compile_idl(&self, idl_path: &Path, out_dir: &Path, strict: bool) -> Result<CodegenReport, PluginErr>;
    fn supported_idls(&self) -> Vec<String>; // "proto", "openapi", "smithy"
}
pub trait CommandPlugin {
    fn spec(&self) -> CommandSpec;
    fn run(&self, args: &[String], snapshot: Option<&WorkspaceSnapshot>, scope: Option<ExecutionScope>, report_sink: Option<&dyn ReportSink>) -> ExitCode;
}

pub trait ScopeVerifyHook: Send + Sync {
    fn verify_l0_hard_locks(&self, root: &Path, hard_locks: &[String]) -> Result<Vec<Diagnostic>, PluginErr>;
    fn verify_l6_scope_batch(&self, root: &Path, scope: &ExecutionScope, units: &[UnitScopeSpec], legacy_paths: &[PathBuf]) -> Result<Vec<Diagnostic>, PluginErr>;
    fn dirty_paths(&self, root: &Path, base_ref: Option<&str>) -> Result<Vec<String>, PluginErr>;
    fn head_metadata(&self, root: &Path) -> Result<(String, String), PluginErr>;
}

pub struct CompilerSpec {
    pub program: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub cwd: PathBuf,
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
Remote stdio plugins MUST declare pre-built platform binaries via `platform_binaries.<PlatformTriple>` using canonical Rust target triples (`x86_64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-gnu`, `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`) with explicit SHA-256 digests.

#### Cold-Start Preset Scaffolding (`lasagna init`)
When `--preset <uri>` is supplied to `init`:
1. Resolver parses `SourceUri` and asserts 40-char commit SHA or HTTPS SHA-256.
2. Fetches bundle into temporary memory buffer, validates preset schema and topology templates.
3. Emits scaffolded files, generates `lasagna.yaml` referencing the URI, and writes `lasagna.lock` containing the `presets` entry with verified SHA-256 atomically.

#### A. Management Lifecycle (`lasagna plugin`)
* `add <uri>`: Fetches artifact into `.lasagna/cache/sources/` using git clone (sparse, depth=1) or HTTPS GET → asserts `40-char-sha` and `sha256` payload digest → parses plugin manifest & requested capabilities → prompts capability grant (or flags `--trust`) → updates `lasagna.lock` → refreshes `.lasagna/plugins.idx`.
* `list` / `update` / `remove`: Inspects lockfile pins, updates checksums, and purges stale `.lasagna/cache/` entries.
* `fetch [--frozen]`: Pre-downloads and verifies all locked presets and plugins into `.lasagna/cache/sources/`.
* `doctor`: Verifies lockfile checksums, probes OS sandbox readiness (Linux Landlock ABI $\ge 1$ / macOS Seatbelt / Windows Job Objects), resolves external binaries (`tsc`, `cargo`, etc.) via `which`, and reports ABI mismatches (Exit `7` on missing Linux Landlock unless `--unsandboxed-unsafe`).
* **Offline Runtime Mandate:** CLI verification pipelines (`check`, `promote`, `demote`, `ctx`) forbid all socket syscalls (`net: false`). All remote assets MUST exist in local cache with verified checksums.

#### B. Runtime Execution Lifecycle (6-State Machine)
Every active plugin traverses six deterministic states per invocation:
1. **`DISCOVER`:** Resolve enabled plugins from `lasagna.yaml` + `.lasagna/plugins.idx`.
2. **`VERIFY`:** Assert binary SHA-256 against `lasagna.lock` and check `abi_version` SemVer major equality. Mismatch aborts immediately (Exit `7`).
3. **`HANDSHAKE`:** Send `InitRequest { abi_version, repo_root, plugin_config, active_domains }` → receive `PluginManifest { id, abi_version, hooks, commands, requested_caps }`.
4. **`CAPABILITY_SANDBOX`:** Enforce `§7.4` permissions via OS-native containment; abort with Exit `7` if unsupported or denied:
   - **Linux:** Require Landlock ABI $\ge 1$ (kernel $\ge 5.13$) + `seccomp-bpf` socket filter unless `--unsandboxed-unsafe` is passed.
   - **macOS:** Wrap child execution with Seatbelt (`sandbox-exec`) profile restricting paths and network.
   - **Windows:** Assign child to a Win32 Job Object (`CreateJobObjectW`) with a `CreateRestrictedToken` security token.
5. **`EXECUTE`:** Dispatch batch IR payload (`rule-*`, `lifecycle-*`, `lang-*`) or hand over stdio (`cmd-*`) with W3C `traceparent` under strict execution bounds.
6. **`TEARDOWN`:** Issue `shutdown` signal, record execution duration, and kill lingering child process trees after `10s` default timeout (`TimeoutKilled`, Exit `7`):
   - **POSIX:** Spawn in dedicated process group (`setpgid`); issue `SIGKILL` to `-pgid`.
   - **Windows:** Set `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`; invoke `TerminateJobObject`.

### 7.4 Default-Deny Capability Model
Plugins carry zero implicit OS privileges. Permissions are granted strictly per hook class in `lasagna.lock`:

| Hook Class | `fs_read` | `fs_write` | `exec` (Subprocess) | `net` |
|---|---|---|---|---|
| `rule-*`, `ctx-*` | Workspace only | **Denied** | **Denied** | **Denied** |
| `lang-*` | Workspace only | **Denied** | Compiler delegate only | **Denied** |
| `codegen-*` | `contracts/*/idl/**` | `contracts/*/gen/**` only | IDL compiler only | **Denied** |
| `lifecycle-*` | Workspace + Git RO | **Denied** | Test/bench tools (declared) | **Denied** |
| `sync-*`, `cmd-*` | Workspace only | Declared target paths only | Declared only | Explicit opt-in |

### 7.5 Batch Execution Protocol
* **Batch JSON-RPC over Stdio:** External executables (`lasagna-plugin-<name>`) communicate via newline-delimited JSON-RPC 2.0 on `stdin`/`stdout`. **Single-spawn batching:** CLI sends all target modules in **one batch request** per invocation—spawning one process per file is forbidden.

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
4. Validates every dirty file against the active `PhaseSpec.write_rules` for that file's owning unit; dirty files with **no owning unit** are validated against the write-rule union of all units — a path is granted only when some unit's active phase marks it `Writable`/`AdditiveContractOnly`, otherwise the denying unit's `PhaseSpec` emits `SCOPE_MUTATION_ESCAPE`/boundary diagnostics (Exit 6).
   - **Kernel Stamp Exemption:** `REPO_MAP.md` is exempt from `--scope` rejection if its working-tree BLAKE3 digest matches `.lasagna/cache/repo_map.blake3` produced during the active execution.
5. Fails at Layer 0 if any governance lock (`lasagna.yaml`, `lasagna.lock`, non-fenced `AGENTS.md`) is modified outside stamped kernel transactions; validates unit `**/manifest.yaml` and `**/AGENT.md` against `PhaseSpec.write_rules` at Layer 6. Atomic `lasagna contract pin` transactions across branch consumers bypass single-domain `--scope`.
6. Scrubs `env_scrub` variables and resolves `exec` paths strictly to absolute binaries.
7. Any mutation violating scope or boundary locks triggers Layer 6 exit code `6`; `lasagna sweep` reverts violating paths.

### 8.2 Smart Harness Detector & Fenced Injector
Automatically invoked by `init`, `domain add`, `promote`, `demote`, and `check` via `plugins/sync-harnesses` (`[WP §6.5]`):
1. Resolves sync targets from `containment.sync.targets` (`[{ file, strategy: fenced_replace }]`; default `AGENTS.md` at repo root) and fence markers from `containment.sync.fence_begin`/`fence_end` (default `<!-- lasagna:begin -->` / `<!-- lasagna:end -->`); the plugin reads `lasagna.yaml` directly since the `SyncPlugin` ABI carries only the repo root.
2. Renders a compact `<400`-token summary of `REPO_MAP.md`, active phase matrix, and mandatory `lasagna check` protocol.
3. Replaces text **strictly inside** the configured fence markers. If a detected file lacks markers, appends the fenced block at EOF. **Never overwrites user-authored instructions outside the fence.** Transition flows pass the snapshot's `containment.sync.fence_*` values into `WorktreePort::sync_harnesses_batch`; the rootless `SyncPlugin::inject_fence` ABI method uses the default markers.

### 8.3 Worktree Anchors, Demotion & Non-Destructive Sweeper
* **Branch-Safe Phase Anchors:** `promote` records `phase_anchors.<PhaseId>: <git_HEAD_sha>` directly inside `domains/<dom>/manifest.yaml` before bumping `phase`, eliminating cross-branch global tag collisions. `demote` stamps the **from-phase** anchor with the demotion SHA and preserves the historical `phase_anchors.<target>` entry (insert-if-absent) so future `demote --restore` still resolves the original clean target commit.
* **Demotion Mechanics:**
  * `demote <dom> <target> --reason <text> --soft [--cascade]`: Enforces `max(current_phase.approval, target_phase.approval)`, rejects upward/same-phase targets, propagates transitive revocation approvals when `--cascade` affects downstream `Signed` domains, sets domain phase to target, revokes downstream cutover readiness and `apps/*` production mount eligibility (app-mount gates re-evaluated at the demoted phase), leaving intra-domain implementations intact for continuous iteration.
  * `demote <dom> <target> --reason <text> --restore [--force]`: Enforces `max(current_phase.approval, target_phase.approval)`, verifies clean working tree under `domains/<dom>/` (unless `--force`), snapshots `pre_restore_diff_hash` + `ArtifactRef` hashes into `AuditEvent`, reads `phase_anchors.<target>` SHA from `manifest.yaml`, executes `git checkout <sha> -- domains/<dom>/` excluding `manifest.yaml` while restoring/quarantining linked `contracts/<dom>/` and `apps/*` mounts per `DemotionPlan` (quarantine location `containment.sweep.quarantine_dir`, classification honoring `topology.legacy_paths` globs), **deletes zombie files committed between the target anchor and `HEAD`** (git-tree diff additions under the unit root, removed from disk and index) and prunes emptied directories, then writes the updated `manifest.yaml` post-checkout.
* **Non-Destructive Quarantine Sweeper (`sweep`):** Inspects working tree diffs against the base commit SHA. Captures `pre_blake3` hashes and moves violating, untracked, or out-of-scope files atomically into `containment.sweep.quarantine_dir` (default `.lasagna/quarantine/<timestamp>/`) rather than deleting or hard-reverting them. Emits an audit event containing the quarantine manifest; files can be inspected or restored via `lasagna sweep --restore <quarantine-id>`.
* **Legacy Freeze Enforcement:** `sweep` unconditionally purges from the working tree (quarantining per the non-destructive policy above) any untracked or newly staged files located inside `topology.legacy_paths` (glob-matched; the default root `legacy/**` applies when no `legacy_paths` are configured).

### 8.4 Tree-Sitter Pool & Compiler Delegate Adapters
* **Native Grammar & Single-Pass Query Pool:** `domains/pipeline` compiles `tree-sitter` natively and merges each `LanguageGrammar`'s 11 canonical `.scm` query blocks (`exports`, `imports`, `stubs`, `sql_tables`, `tests`, `purity`, `flow_math`, `loop_io`, `primitives`, `slop`, `stems`) into a unified single-pass `QueryCursor` executed across Rayon thread-local parsers; `LanguagePlugin::resolve_imports` maps `RawImport`s post-cache.
* **Normalized Compiler Parsers:** Thin adapters resolve `spec.program` via `which::which` (supporting Windows `PATHEXT` `.exe`/`.cmd`/`.bat` shims without spawning `cmd.exe /c`) and execute directly via OS `Command::new(resolved).args(&spec.args)` with injected `spec.env` (`isolation_env`). Shell invocation (`sh -c`, `bash -c`, `cmd /c`) is strictly forbidden.

### 8.5 Scaffolder Template Engine (`plugins/cmd-scaffolder`)
Embeds `minijinja` blueprints via `include_dir!` (`ts-api`, `rust-workspace`, `go-service`, `python-worker`) plus built-in lifecycle presets (`sdd-5`, `lean-4`, `lib-3`) and supports `lasagna preset list|validate|add|update` for custom org topology/lifecycle packs. Scaffolded `AGENTS.md` and `AGENT.md` templates emit the mandatory `## Negative Invariants` heading. Generated output contains **zero references or dependencies** on `lasagna` (`[WP §8.1]`).

### 8.6 Brownfield Onboarding & TTY Protocol (`apps/cli` & `plugins/cmd-scaffolder`)
* **Interactive Terminal Split-Pane (`apps/cli`):** On bare `lasagna init` with TTY, launches `crossterm`/`ratatui` UI displaying live repo tree preview, detected workspace crates, and preset selection. Non-TTY or `--yes` executes headless.
* **LOC Disqualification Gate:** If sniffed repo mass is $< 5,000$ LOC, emits mandatory low-mass ROI warning prior to blueprint generation.

### 8.7 `lasagna init` Transactional Backend Sequence
The `init` backend operates as an atomic two-phase commit (2PC) pipeline inside `plugins/cmd-scaffolder`:

1. **Workspace Inspection & Auto-Sniff (<15 ms):**
   - Traverses workspace roots using parallel `ignore::WalkBuilder`.
   - Inspects existing manifests (`Cargo.toml#workspace.members`, `pnpm-workspace.yaml`, `package.json#workspaces`, `go.work`).
   - Classifies existing directories into `root_allowlist` (`docs/**`, `.github/**`, `scripts/**`, `examples/**`), `legacy_paths` (`src/**`, `legacy/**`), and `unit_roots` (`crates/*`, `packages/*`, `domains/*`).
   - Sniffs existing AI harnesses (`AGENTS.md`).

2. **Preset Fetch & Lock Pinning:**
   - Resolves target `preset` (builtin or remote `SourceUri`). Asserts immutable commit SHA.
   - Calculates `preset_sha256 = blake3(preset_bundle_bytes)`.
   - Staged write: Prepares `lasagna.lock` pinning resolved preset digest and builtin plugin capabilities.

3. **Manifest & Topology Synthesis:**
   - Synthesizes `lasagna.yaml` containing resolved `unit_roots`, `root_allowlist`, `legacy_paths`, and `production_unit_kinds: [app, frontend, contract]`.
   - **Adopted Units:** Synthesizes `manifest.yaml` inside existing unit folders, stamped strictly at `phase: P3` (never `P4`), populating `phase_anchors.P3: <git_HEAD_sha>`. `P4` promotion requires draining baselined debt to zero (`ZeroBaselinedDebt`).
   - **New Batch Units:** If `--domain <ids>...` is passed, scaffolds initial `P0` skeletons (`manifest.yaml`, `AGENT.md` with `## Negative Invariants`) atomically.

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
   - Appends `AuditEvent { category: ToolingMutation, forced: false }` to `.lasagna/audit/events.jsonl`.
   - Immediately invokes `domains/pipeline::run_check(Scope::Global)`.
   - Emits passing Day-1 Check HUD with zero errors, baselined debt summary, and terminates with Exit `0`.

---

## 9. Lifecycle Orchestration (`plugins/lifecycle-sdd`), CI & Exit Contract

### 9.1 Built-in Top-Down Progressive Stubbing (`plugins/lifecycle-sdd`)
Emits canonical `P0–P4` bounds enforcing spatial call sequence (`contracts` → `flow` → `core` → `adapters` → `apps`):

| Phase | Approval | Boundary Locks & Domain Mutability | Enforced Rule IDs & Lexical Rules | Quarantine / `apps/*` | L4 Compiler & L5 Test Gates |
|---|---|---|---|---|---|
| **`P0`** | `Auto` | `contracts/*` locked; domain internal locked (metadata only) | Acyclic `depends_on`; unique namespace declarations; zero code; `no-premature-tests` | Upstream N/A; `apps/*` `Forbidden` | L1–L2 only |
| **`P1`** | `Signed` | `contracts/<dom>/*` writable (signatures only, zero tests); domain internal locked | `no-function-bodies` (non-inheritable), `no-branching-or-defaults` (non-inheritable), `no-untyped-escape-hatches`, `no-lossy-primitives`, `no-premature-tests` | Upstream $\ge P1$; `apps/*` `Forbidden` | L4 typechecks `contracts/` |
| **`P2`** | `Auto` | `contracts/*` additive (zero tests); `flow/` writable (`zero-stubs`); `core/`, `adapters/`, `apps/*` stubs-only; `tests/` forbidden | `flow/`: `zero-stubs`, `max-complexity(8)`, `no-error-erasure`, `no-io-in-loops`; non-flow (`core/`, `adapters/`, `routes/`, `workers/`, `wiring/`): `stub-only-impl` (non-inheritable), `stubs-with-sentinels`, `max-stubs-per-file`; global: `no-silent-slop`, `no-premature-tests` | Upstream $\ge P1$; `apps/*` `DevFlagged` (stubbed) | L4 compile/typecheck (stub unused/dead-code warnings permitted); L5 disabled |
| **`P3`** | `Auto` | `contracts/*` branch-mutable (`tests/*` allowed); unit `flow/`, `core/`, `ports/`, `adapters/`, and `apps/*` staging wiring writable (`tests/` forbidden in domains/plugins) | `rule-dag-purity/zero-stubs` (incl. `apps/*`), `pure-only`, `require-pure-value-signatures`, `ports/require-valid-port-boundaries`, `adapters/enforce-namespace-ownership`, `freeze-baseline`, `no-premature-domain-tests` | Upstream $\ge P3$; `apps/*` `Staging` | L4 build + semantic analyzers; L5 runs `contracts/**/tests/*` & `apps/*` smoke suites |
| **`P4`** | `Signed` | `contracts/*` cryptographically locked (`published_anchor`); `apps/*` prod mount; `tests/` mandatory | `rule-dag-purity/zero-stubs`, `zero-baselined-debt`, `require-reachability-bfs`, `require-pinned-dependencies`, `rule-of-three-clones`, `zero-dead-exports`, `zero-unused-deps`, `max-pragmas-per-unit(3)`, `rule-topology/zero-phantom-ownership`, `rule-topology/strict-single-file-dir`, `rule-dag-purity/no-stale-feature-flags` | Upstream $\ge P4$; `apps/*` `Production` | L4 `--strict`; L5 runs `["*"]` (requires `*.unit.*`, `*.prop.*`, `*.integration.*` authored & green) |

### 9.2 Transactional `promote` / `demote` Flow
1. Acquire OS-kernel `flock` / `LockFileEx` on `.lasagna/.lock` (auto-releases on process termination).
2. Load active `LifecyclePlugin`; invoke `plan_promote` (enforces `PhaseSpec.allowed_next` and `approval` policy) or `plan_demote`.
3. Execute all target-phase verification layers (`evaluate_target_phase_entry`: canonical target-phase rule set, `*.unit.*`/`*.prop.*`/`*.integration.*` test families at `P4`, app-mount policy, stub sentinels), `target_phase >= until` pragma expiries, target quarantine floors, and test globs returned in `TransitionPlan` / `DemotionPlan`. Abort on any diagnostic. `--wave` promotions repeat the same per-unit gates — sequential ordering is never waived in wave mode.
4. For `ApprovalPolicy::Signed` promotions, assert `--sign` or detached `--sig <path>`. Resolve `ssh-keygen` from system paths (Linux/macOS OpenSSH or Windows `System32\OpenSSH`) and verify signature against `.lasagna/allowed_signers` via `ssh-keygen -Y verify`.
5. For `demote --restore`, compute `pre_restore_diff_hash` and pre-checkout `ArtifactRef`s before running `git checkout`; delete post-anchor zombie files under the unit root (`§8.3`). Record `phase_anchors.<current_phase>: <HEAD_sha>` inside `manifest.yaml` and update target `phase`; demotions preserve the historical target anchor.
6. Atomically write updated `domains/<dom>/manifest.yaml` (`.manifest.yaml.{pid}.tmp -> sync_all -> rename` w/ Windows lock retry) and append `LifecycleTransition` (`Promote | DemoteSoft | DemoteRestore`) `AuditEvent` to `.lasagna/audit/events.jsonl`.
7. Regenerate `REPO_MAP.md` atomically, sync harnesses, and invoke `LifecyclePlugin::on_transitioned`. Restore original `manifest.yaml` and purge `.lasagna/tmp/` on failure before releasing the OS lock.

### 9.3 Deterministic Exit Codes (`0–7`)
Agents and CI pipelines branch on exact exit codes without scraping prose.
Under `--no-fail-fast`, the process exits with the **highest-priority exit code** according to the precedence ladder: `7 > 6 > 3 > 2 > 1 > 5 > 4 > 0`.

| Code | Meaning | Primary Subsystem | Priority |
|---|---|---|---|
| **`7`** | Plugin / Sandbox / Lockfile / Disk Fault | `plugin-registry` / `sandbox` / `platform` | 1 (Highest) |
| **`6`** | Scope / Git Containment Violation | `containment` | 2 |
| **`3`** | Dependency / Purity / Ast Violation | `rule-dag-purity` / `pipeline` | 3 |
| | *(Fails: DAG cycles, cross-unit imports, `LEGACY_IMPORT_CONTAGION`, `TEST_IN_PRODUCTION_LAYER_FORBIDDEN`, `PREMATURE_TESTS` (AST), `PREMATURE_DOMAIN_TESTS` (AST), `IMPL_FORBIDDEN_IN_P2`, `CORE_IMPURE_CALL`, `FLOW_PURITY_LEAK`, `IO_IN_LOOP_DETECTED`, `LOSSY_PRIMITIVE_TYPE`, `NoExportAliasing`, `NoPrematureCaching`, `RequireBoundedIo`, `NoUnboundedQueries`, `RequireIdempotentMutations`, `RequireValidPortBoundaries`, `NoHighCardinalityLabels`, `NoSqlAliasMasking`, `ABI_PIN_MISMATCH`)* | | |
| **`2`** | Lifecycle / Contract / Approval Violation | `lifecycle-*` / `containment` | 4 |
| | *(Fails: breaking contract drift (`BREAKING_CONTRACT_DRIFT`, waived pre-ship), unverified cutover, missing cryptographic signature, `PROMOTE_REQUIRES_CURRENT_COMPLETE`, `NoPreShipCompatShims`, `NoWireAliases`, `FreezeBaseline`, `EnforceExpandAndContractDdl`, `lifecycle-sdd/*` gate diagnostics — `target-phase-rules`, `target-test-globs`, `implements-parity`/`implements-floor`/`implements-unknown-contract`, `app-mount-forbidden`/`app-mount-dev-unflagged`/`app-mount-floor`, `non-sequential-phase`)* | | |
| **`1`** | Spatial Topology / Nominal Type / Manifest Violation | `rule-topology` | 5 |
| | *(Fails: illegal depth, invalid YAML, `LEGACY_EXPANSION_FORBIDDEN`, `UNMAPPED_FILE_ERROR`, `ZERO_LOC_FILE_FORBIDDEN`, `PREMATURE_TESTS`, `PREMATURE_DOMAIN_TESTS`, `SEMANTIC_STEM_EVASION`, `NoTransparentTypeAliases`, `RequirePinnedDependencies`, `ZeroPhantomOwnership` (`OWNED_CONTRACT_MANIFEST_FORBIDDEN`), `StrictSingleFileDir` (`LAYER_NOT_ALLOWED`, `MIXED_LAYOUT_FORBIDDEN`, `FLAT_PATTERN_MISMATCH`, `NESTED_BARREL_FORBIDDEN`, `BANNED_FILENAME`, `TOPOLOGY_EMPTY_LAYER`, `TOPOLOGY_SINGLE_FILE_DIR`, `DIR_LAYER_FILE_LIMIT`, `TESTS_FILE_LIMIT`, `CONTRACT_FILE_LIMIT`, `MAX_LOC_PER_UNIT`, `REQUIRES_DIR_LAYOUT`, `MAX_DEPTH_EXCEEDED`), `ZeroBaselinedDebt`)* | | |
| **`5`** | Compiler / Test / Zombie Failure | `lang-*` / `rule-dag-purity` | 6 |
| | *(Fails: compiler delegate errors, red contract tests, `RequireDeterministicTests`, `NoSharedMutableTestState`, orphan zombie files)* | | |
| **`4`** | Token Budget / Stub Ceiling / Slop / Debug Noise | `ctx-bpe` / `pipeline` | 7 |
| | *(Fails: `SILENT_SLOP_DETECTED`, `PROXY_HOP_SLOP`, `NoSilentResilience`, `NoDebugNoise`, `NoInsecureDevShortcuts`, `MaxStubsPerFile`, `INVALID_PRAGMA`, token caps)* | | |
| **`0`** | Pass | Pipeline | 8 (Lowest) |

**Report-sink & pagination exit conditions** (evaluated before the pipeline precedence ladder; the sink error overrides the pipeline exit code because an unwritten/misplaced report is a governance failure, not a diagnostic failure):

| Condition | Exit | Priority | Subsystem |
|---|---|---|---|
| `--output` resolves outside `reporting.output_dir` without `allow_out_of_scope` or `--allow-out-of-scope-write`, or hits `.lasagna/**` outside `output_dir` | **`6`** | 2 | `containment` |
| `--output` resolves to a governance lock (`.git/**`, `lasagna.yaml`, `lasagna.lock`, unfenced `AGENTS.md`) | **`6`** | 2 | `containment` |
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
* **Spatial & Temporal Test Stratification:**
  * `docs/test-plan/`: `root_allowlist` (`docs/**`) ledger legal from `P0`; uses `test-plan/` and `scenarios.*.json` (zero `tests/` or `*.test.*` path segments) to avoid premature-test rejections.
  * `contracts/*/tests/**` & `apps/*/tests/*.smoke.*`: Unlocked at `P3+`; zero `adapters/fakes/*` or mock doubles.
  * `plugins/*/tests/**`: Pure unit, `proptest`, and `insta` suites (`allowed_layers: [core, assets, tests]`).
  * `domains/*/tests/**`: `*.unit.*`, `*.prop.*`, `*.integration.*` authored strictly at `P4` (`PREMATURE_DOMAIN_TESTS` in `P0–P3`).
* **No-Fake / No-Mock & Real Execution Mandate:**
  * **Zero mocks or `adapters/fakes/*` in `contracts/*/tests/`, `*.integration.*`, and `apps/*/tests/`:** Integration and E2E suites MUST execute the real compiled `lasagna` / `lasagna-mcp` binary, real `git`/`gix`, real `tree-sitter` grammars, real `tiktoken-rs` BPE, real `ssh-keygen -Y verify`, real OS sandboxes (Landlock/Seatbelt/JobObject), and real spawned stdio child binaries for external plugin tests (never in-memory trait mocks).
  * **Strict Unit Scope for Fakes:** Only pure `*.unit.*` / `*.prop.*` tests may bind `ports/` via contract-verified `adapters/fakes/*`.
  * **Isolation & Determinism:** Zero shared static mutable state (`NoSharedMutableTestState`), isolated `TempDir` per case, `net: false` (offline-only), and zero `sleep`-polling (bounded waits allowed strictly for plugin timeout kill tests).
* **Pure Unit, Property & Roundtrip Tests (`domains/*/tests/`, `plugins/*/tests/`):** `proptest` fuzzing `rule-dag-purity` (randomized DAGs, `forbidden_targets` + `except:`, `semantic_drift`), `rule-topology` (path normalization, `file_limits`, `warn_threshold`), `LifecycleSchema` (`P0–P4` transitions), plus lossless `bincode`/`serde_json` IR roundtrips and Tier C CST-strip syntax roundtrips in-memory.
* **Golden Snapshot Tests (`insta`):** Byte-exact snapshot assertions for `CheckReport` (`tty`, `agent-json`, `sarif`), `CheckStateFooter` (`§3.4`, `<= 250` tokens), `ctx` stripped outputs, `REPO_MAP.md`, and fenced `sync-harnesses` blocks.
* **Idempotency & Differential Oracle Verification:**
  * **Idempotent Execution:** Repeated runs of `check` (warm vs cold cache), `sweep`, `ctx`, `sync-harnesses`, and `REPO_MAP.md` generation on unchanged trees MUST emit byte-identical outputs (excluding `trace_id`/`timestamp_utc_ns`) and preserve `.lasagna/` lock/atomic-rename integrity.
  * **Differential Git Oracle:** Integration tests cross-check in-process `gix` tree/diff/case-collision inspection against system `git status --porcelain` and `git diff --name-only`.
* **Programmatic Fixtures & E2E Catalogue (`apps/cli/tests/catalogue.smoke.rs`):** Static broken fixture repos are prohibited. `WorkspaceBuilder` synthesizes isolated `tempfile` Git repositories at runtime from `docs/test-plan/scenarios.*.json` (validated against `catalogue.schema.json` with `additionalProperties: false`) and executes compiled `lasagna` / `lasagna-mcp` binaries across:
  * L0–L6 verification, exit precedence (`7 > 6 > 3 > 2 > 1 > 5 > 4 > 0`), and sink/pagination routing (`§4.0`, `§9.3`).
  * `check --strict` parity, `external_roots`, `preset list|validate`, `promote`, `demote --cascade|--restore`, `contract diff|pin`, `sweep --restore`, `.lasagna/allowed_signers`, and OS sandbox timeouts (`SIGKILL` / `TerminateJobObject`).
* **Confusion Matrix Mandate:** Every enforced `RuleId`, CLI sink invariant, and `§0.3` threat vector requires explicit scenarios across all four quadrants and all built-in languages (`rust`, `typescript`, `go`, `python`):
  * `TP`: Violating input fails at exact `layer_health`, `rule_id`, and `exit_code`.
  * `TN`: Canonical valid/exempt constructs pass (`Exit 0`, e.g., `.chunks(N)` loop batching, `P2` `core/` `todo!()`).
  * `FP_guard`: Lexically suspicious but structurally valid code passes (comments, pure non-capturing `.iter().map(...)` in `core/`).
  * `FN_evasion`: Adversarial bypasses (`async .map()`, `export { A as B }`, `struct Manager`, `utils_v2`, bash escapes, case collisions, lock tampering) fail deterministically.
* **Deslopify & Mutant Kill-Switch Harness (`docs/test-plan/harness.json`):**
  * **Completeness Gate:** Fails if any `RuleId`, `ExitCode` (`0–7`), or `§0.3` threat vector lacks `TP + TN + FN_evasion` scenarios across L1–L3 polyglot stacks.
  * **Test-Slop Ban:** Rejects skip directives (`#[ignore]`, `test.skip`, `t.Skip`, `@pytest.mark.skip`), tautology assertions (`assert!(true)`), empty test bodies, sleep-polling outside timeout specs, and `adapters/fakes/*` or mock libraries in integration/contract/E2E suites.
  * **Detector Kill-Switches:** Runs `catalogue.smoke` under `--features deslopify-mutants` with each rule detector toggled to no-op; any surviving green mutant fails CI.

### 10.2 Latency Benchmark Suite
Automated `criterion` benchmarks run against synthetic `10k`, `50k`, and `100k` LOC polyglot workspaces in CI. Any regression violating `50k LOC AST pass < 400 ms` (`§0.2`) blocks release tagging.

### 10.3 Self-Hosting Bootstrap & CI Gate
`lasagna-cli` enforces itself across both cold-start bootstrap and steady-state CI:
* **Bootstrap Boot Order:** Lock `contracts/kernel-ir` and `contracts/plugin-abi` at `P1`; complete `flow/` orchestration across `domains/*` and `plugins/*` with loud `todo!()`/`NotImplemented` stubs only across `core/`, `adapters/`, and `apps/*` at `P2`; advance the check-critical slice (`domains/{pipeline,plugin-registry,containment}`, `plugins/{lang-rust,lifecycle-sdd,rule-topology,rule-dag-purity}`, `apps/cli`) to `P3` prior to implementing remaining plugins (`ctx-bpe`, `sync-harnesses`, `cmd-scaffolder`, `codegen-idl`, `mcp-server`, additional `lang-*`).
* **Stage-0 Working-Tree Guard:** While kernel or rule crates are dirty/uncompilable, pre-build verification MUST run `just dag-guard` (`cargo tree` zero cross-domain/plugin edges), `just bootstrap-verify` (`cargo check --workspace` + structural path checks), and a pinned prior-tag `lasagna-prev check` binary before compiling the candidate binary.

Every commit MUST pass the full self-hosting CI gate:
1. Run `just bootstrap-verify` (validating `docs/test-plan/scenarios.*.json` against `catalogue.schema.json` + completeness/test-slop gates) and `just dag-guard` (confirming zero cross-domain/plugin `Cargo.toml` edges).
2. Build and test workspace under `LASAGNA_RES=min` across `ubuntu-latest`, `macos-latest`, and `windows-latest`, plus release verification for `x86_64-unknown-linux-musl`, `aarch64-apple-darwin`, and `x86_64-pc-windows-msvc`.
3. Execute `cargo test -p cli --features deslopify-mutants --test catalogue.smoke` confirming every `harness.json` detector kill-switch fails as expected.
4. Execute `./target/release/lasagna check --strict` against `lasagna-cli`'s own repository tree (`§2`).
5. Verify `cargo tree` across `apps/cli`, `domains/*`, and `plugins/*` confirms zero cross-domain and zero cross-plugin crate dependencies (`§2.2`).

---
*End of `lasagna-cli.architecture.md`*



