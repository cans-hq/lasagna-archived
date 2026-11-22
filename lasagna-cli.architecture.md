
# `lasagna-cli.architecture.md` — System & Implementation Specification
**Version:** 1.0-draft  
**Implements:** `lasagna.whitepaper.md` (referenced inline as `[WP §X.Y]`)  
**Target Artifact:** `lasagna` (single static binary + native MCP server)

---

## 0. System Mandate, SLAs & Adversarial Threat Model

### 0.1 Mandate & Zero-Runtime Contract
`lasagna` is the mechanical enforcement kernel specified in `[WP §8.4]`. It operates strictly at dev-time and CI-time (`[WP §0.3]`, `[WP §8.1]`), executing:
1. Fast-path filesystem/hook containment (`guard-write`, `sweep`).
2. Fail-fast 6-layer verification (`[WP §8.3]`).
3. Lifecycle state transitions (`promote`, `demote`, `contract-diff`) (`[WP §5]`).
4. Token-budgeted context packing (`ctx`, `bloat`) (`[WP §6.2]`).
5. Plugin-first dynamic command and rule dispatch (`[WP §8.4]`).

### 0.2 Latency & Resource SLAs
Agentic harnesses invoke `guard-write` and `check` synchronously inside tight tool-call loops. Latency budgets are hard architectural constraints:

| Operation | Workload Baseline | Hard Latency SLA | Peak RSS |
|---|---|---|---|
| `guard-write` (single path) | Cold binary invocation | `< 10 ms` | `< 12 MB` |
| Fail-Fast Layers 1–2 (`check`) | 50k LOC repo | `< 15 ms` | `< 20 MB` |
| Layer 3 AST pass (warm cache) | 50k LOC repo, 5 dirty files | `< 50 ms` | `< 25 MB` |
| Layer 3 AST pass (cold cache) | 50k LOC repo | `< 200 ms` | `< 30 MB` |
| `ctx <domain>` serialization | 12k token slice | `< 35 ms` | `< 20 MB` |

### 0.3 Agentic Threat Model
Autonomous agents routinely attempt accidental or heuristic bypasses during error-recovery loops (`[WP §1.5]`, `[WP §6.5]`). The CLI treats all agent inputs and workspace writes as **untrusted**:

| Threat Vector | Failure Mode | Mechanical Mitigation |
|---|---|---|
| **Path Traversal & Symlinks** | Agent passes `domains/payment/../../billing/core/x.ts` or writes through a symlink pointing outside domain scope. | Resolve canonical parent paths via `std::fs::canonicalize` against repo root *before* whitelist matching (`§8.1`). |
| **Control-Plane Tampering** | Agent edits `lasagna.yaml`, flips `phase: P4` in `manifest.yaml`, or disables `.git/hooks` to silence failing checks. | `guard-write` hard-locks `lasagna.yaml`, `.lasagna/`, `.git/`, and `manifest.yaml` `phase:` fields unless invoked via explicit `promote`/`demote` subcommands. |
| **Locked Contract Bypass** | Agent modifies `domains/B/contract/*` while assigned to `payment`, or alters frozen `contract/` at `P3+`. | `--scope` diff lock + `contract-diff` AST comparator rejects unauthorized `contract/` edits without `--allow-contract-change`. |
| **Shell Redirection Escape** | Agent bypasses `PreToolUse` `Write` hooks using raw `bash` (`cat <<EOF > rogue.ts`). | Post-task `lasagna check --scope <domain>` + `sweep` inspects `git status --porcelain` and auto-reverts out-of-scope mutations (`[WP §6.5]`). |
| **Hostile / Buggy Plugin** | Third-party `rule-*` plugin reads `.env` secrets, mutates files, or enters an infinite loop. | Default-deny capability sandbox + WASM fuel limits / subprocess `SIGKILL` timeouts (`§7.4–7.5`). |

---

## 1. Reference Tech Stack & Crate Selection

### 1.1 Runtime Rationale
`lasagna` is implemented in **Rust** compiled to a single static binary:
* **Sub-10ms Cold Start:** Eliminates Node/Python VM boot latency (~80–150ms) that would break the `guard-write` SLA (`§0.2`).
* **Zero-Copy C-FFI & Concurrency:** Native `tree-sitter` C bindings paired with `rayon` work-stealing across CPU cores without GIL/GC pauses.
* **Embedded Sandbox:** `wasmtime` executes untrusted `.wasm` plugins in-process with deterministic memory/CPU bounds.

### 1.2 Core Dependency Matrix

| Crate | Subsystem | Selection Rationale |
|---|---|---|
| `clap` (v4, derive) | `apps/cli` | Supports `allow_external_subcommands` for dynamic `cmd-*` plugin dispatch (`§4.2`). |
| `ignore` | `platform/fs` | `.gitignore`-aware parallel directory traversal matching `rg` semantics (`[WP §6.3]`). |
| `rayon` | `apps/cli` | Deterministic data-parallel parsing across modules in Layer 3. |
| `tree-sitter` | `ast-analyzer` | Fast incremental CST/AST queries across heterogeneous languages without spawning external runtimes. |
| `petgraph` | `dag-solver` | Native Tarjan SCC cycle detection and BFS reachability for zombie-file pruning. |
| `tiktoken-rs` | `token-engine` | Exact `cl100k_base`/`o200k_base` BPE counting (`[WP §6.2]`). |
| `wasmtime` | `plugin-host` | WASI-compliant WASM runtime with fuel metering for fast-path plugins (`§7.5`). |
| `blake3` + `bincode` | `platform/cache` | High-throughput content hashing and zero-alloc binary IR deserialization. |
| `serde_yml` + `serde_json` | `packages/ir` | Control-plane YAML parsing (`lasagna.yaml`, `manifest.yaml`) and `agent-json` / JSON-RPC wire protocols. |
| `minijinja` | `scaffolder` | Lightweight Jinja2-compatible embedded templates for `init` presets and `add domain`. |

*Note on Git Operations:* Read-only status/diff inspection and phase tagging/worktrees delegate directly to system `git` subprocesses to guarantee 100% parity with user `.gitconfig`, worktrees, and signed commits.

---

## 2. `lasagna-cli` Project Structure (Self-Hosted LASAGNA Topology)

`lasagna-cli` strictly conforms to `[WP §3]` and compiles as a multi-crate **Cargo Workspace**. To obey the hard depth limit ($\le 3$ levels from domain root, `[WP §3.4]`), each domain crate declares `[lib] path = "lib.rs"` in its `Cargo.toml`, eliminating Cargo's default `src/` nesting tier.

### 2.1 Full Repository Tree

```text
lasagna-cli/
├── Cargo.toml                   # Workspace root & shared dependency versions
├── lasagna.yaml                 # Self-hosted budgets & Rust profile
├── REPO_MAP.md                  # Auto-generated workspace index
├── AGENTS.md                    # Root agent instructions
│
├── apps/
│   ├── cli/                     # Composition root: CLI router, pipeline runner, dynamic plugin dispatch
│   │   ├── Cargo.toml
│   │   └── main.rs
│   └── mcp-server/              # Composition root: Stdio/SSE MCP server harness
│       ├── Cargo.toml
│       └── main.rs
│
├── domains/
│   ├── topology/                # Whitelist FS, naming rules, depth <=3, 3-tier config cascade
│   ├── ast-analyzer/            # Tree-sitter CST extraction, purity bans, P1 body check, contract-diff
│   ├── dag-solver/              # Tarjan SCC DAG validator, cross-domain check, BFS zombie pruning
│   ├── lifecycle/               # P0–P7 matrix, promote/demote snapshots, mixed-phase quarantine, spec-drift
│   ├── token-engine/            # BPE counter, ctx AST signature stripper, bloat profiler
│   ├── containment/             # guard-write canonicalizer, --scope reversion, sweep, fenced harness sync
│   ├── plugin-host/             # 6-state plugin lifecycle, capability sandbox, WASM & JSON-RPC host
│   └── scaffolder/              # init presets, add domain, REPO_MAP.md generator
│
├── packages/
│   └── ir/                      # Zero-logic canonical structs (WorkspaceSnapshot, ParsedModule, Diagnostic, PluginABI)
│
└── platform/
    ├── cache/                   # blake3 + bincode incremental IR store (.lasagna/cache/)
    └── telemetry/               # Structured agent-json, SARIF, TTY, and check footer formatters
```

### 2.2 Internal Dependency DAG
Compile-time Cargo workspace dependencies enforce `[WP §4.1]`. **Domains have zero direct dependencies on other domains**; cross-domain data flows exclusively via canonical `packages/ir` types orchestrated by `apps/*`:

```text
  apps/cli ──┬──▶ apps/mcp-server (optional harness share)
             │
             ├──▶ domains/{topology, ast-analyzer, dag-solver, lifecycle,
             │             token-engine, containment, plugin-host, scaffolder}
             │
             └──▶ platform/{cache, telemetry}
                        │
                        ▼
                  packages/ir   (Zero business logic; pure types & ABI traits)
```

* **Compile-Time Boundary Guarantee:** Because `domains/lifecycle/Cargo.toml` does not import `domains/ast-analyzer`, cross-domain leakage is physically rejected by `rustc` before `lasagna check` even runs.

### 2.3 Intra-Domain Layer Mapping
Every crate under `domains/<name>/` uses the identical `[WP §3.2]` layout mapped directly via `lib.rs`:

```text
domains/lifecycle/
├── Cargo.toml          # Depends ONLY on `packages/ir` (+ pure crates like `serde`)
├── manifest.yaml       # id: lifecycle | phase: P5 | owns: [phase-state-machine]
├── AGENT.md            # <= 600 tokens operational spec
├── SPEC.md             # P0–P7 invariants & snapshot requirements
├── lib.rs              # Exports `pub mod contract; pub mod flow;` (core/adapters stay private!)
├── contract/
│   ├── phase.types.rs  # Phase enum (P0..P7), PromotionPlan, DemotionMode, DiffReport
│   └── phase.ports.rs  # Traits: SnapshotStorePort, SpecReaderPort
├── flow/
│   ├── promote.rs      # Sequences pre-flight check -> snapshot -> manifest mutation
│   └── demote.rs       # Sequences soft unlock vs restore rollback
├── core/
│   ├── matrix.rs       # Pure P0–P7 Permission Matrix & mixed-phase quarantine logic
│   ├── spec_drift.rs   # Pure 1:1 traceability matcher (SPEC <-> contract <-> tests)
│   └── contract_cmp.rs # Pure semantic AST breaking-change evaluator
├── adapters/
│   └── git_snapshot.rs # Implements SnapshotStorePort via `git tag` & `manifest.yaml` I/O
└── tests/
    ├── matrix.test.rs  # Pure unit tests + proptest (zero disk/git I/O)
    └── promote.test.rs # Integration tests against ephemeral temp git repos
```

* **Visibility Enforcement:** `lib.rs` exports **only** `contract` and `flow` (`pub mod`). `core` and `adapters` remain crate-private (`mod`), guaranteeing composition roots (`apps/cli`) wire `adapters` into `flow` via `contract` ports without exposing internal domain mechanics (`[WP §4.1]`).

## 3. Canonical Domain Model & Intermediate Representation (IR)

All data structures in `packages/ir` are pure, serializable (`serde`, `bincode`), and shared across core engines and plugins (`§2.2`).

### 3.1 `WorkspaceSnapshot`
Constructed by `topology` adapters prior to pipeline execution:

```rust
pub struct WorkspaceSnapshot {
    pub repo_root: PathBuf,
    pub config: ResolvedGlobalConfig,
    pub domains: BTreeMap<DomainId, DomainState>,
    pub apps: Vec<AppUnit>,
    pub packages: Vec<PackageUnit>,
    pub unmapped_files: Vec<PathBuf>, // Immediate Layer 1 failure if non-empty
}

pub struct DomainState {
    pub id: DomainId,
    pub manifest: DomainManifest,     // Parsed manifest.yaml (phase, owns, depends_on, overrides)
    pub layers: BTreeMap<LayerKind, Vec<PathBuf>>, // Contract, Flow, Core, Adapters, Tests
    pub control_files: ControlFiles,  // AGENT.md, SPEC.md paths + byte sizes
}
```

### 3.2 `ParsedModule` IR
Emitted once per source file by `ast-analyzer` (or `lang-*` plugins) and cached by `platform/cache`:

```rust
pub struct ParsedModule {
    pub path: PathBuf,
    pub domain: Option<DomainId>,
    pub layer: Option<LayerKind>,
    pub blake3_hash: [u8; 32],
    pub bpe_tokens: u32,
    pub exports: Vec<ExportedSymbol>,
    pub imports: Vec<ImportEdge>,
    pub has_impl_bodies: bool,        // True if executable branching/bodies exist (forbidden in P1)
    pub has_stubs_only: bool,         // True if all bodies match todo!()/NotImplemented
    pub purity_violations: Vec<PurityHit>,
    pub pragmas: Vec<InlinePragma>,   // e.g., `// lasagna-ignore: purity (reason: ...)`
}

pub struct ExportedSymbol {
    pub name: String,
    pub kind: SymbolKind,             // Type | Interface | Function | Event | ErrorUnion
    pub signature_span: ByteSpan,     // Retained by `ctx` dependency stripper
    pub body_span: Option<ByteSpan>,  // Stripped by `ctx`; inspected by `contract-diff`
    pub normalized_sig_hash: u64,     // Structural hash ignoring whitespace/comments
}
```

### 3.3 `DomainGraph` & `ReachabilityMap`
Constructed in `dag-solver` via `petgraph`:
* **`DomainGraph`:** `DiGraph<DomainId, Vec<PathBuf>>` — nodes are domains; edge weights record exact importing files for targeted error reporting.
* **`ModuleReachability`:** `DiGraph<PathBuf, ()>` — file-level import graph seeded from `apps/*`, `domains/*/contract/*`, and `domains/*/tests/*` to detect unreferenced zombie files (`§5.3`).

### 3.4 `Diagnostic` & Compact State Footer Schema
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
    pub scope: String,                // "all" or active domain
    pub phase_summary: Vec<(DomainId, Phase)>,
    pub passed_layers: u8,            // e.g., 4 of 6
    pub next_gate_blockers: u32,      // Count of blockers to next P(n+1)
    pub dirty_files_count: u32,
    pub task_tokens: (u32, u32),      // (current, budget_cap)
}
```

**Rendered TTY Footer Example (~45 tokens):**
```text
[STATE: payment@P4 | Layers: 6/6 PASS | Next Gate->P5: 1 blocker (missing adapter tests) | Dirty: 2 files | Tokens: 4,120/12,000]
```

---

## 4. Command Surface, Dynamic Dispatch & MCP Harness

### 4.1 Core Reserved Commands
Reserved kernel verbs cannot be overridden by plugins:

| Command | Primary Flags | Orchestrated Domains | Action |
|---|---|---|---|
| `lasagna init` | `--preset <name>`, `--lang <id>` | `scaffolder` | Generates root topology, `lasagna.yaml`, `AGENTS.md`, starter blueprints. |
| `lasagna add domain <id>` | `--phase <P0..P7>`, `--lang <id>` | `scaffolder`, `topology` | Scaffolds compliant domain tree, `manifest.yaml`, `AGENT.md` (`[WP §3.2]`). |
| `lasagna map` | `--write` | `scaffolder`, `dag-solver` | Regenerates `REPO_MAP.md` directly from AST + manifest truth (`[WP §9.3]`). |
| `lasagna sync` | `--dry-run` | `containment`, `sync-*` | Detects existing harness files (`CLAUDE.md`, `.cursor/rules/`, etc.) and updates fenced blocks (`§8.2`). |
| `lasagna check` | `--scope <dom>`, `--format <tty\|agent-json\|sarif>` | All verification domains | Executes 6-layer fail-fast pipeline + emits `<250`-token State Footer (`§6.1`). |
| `lasagna ci` | `--strict`, `--base <ref>` | `lifecycle`, `ast-analyzer` | Runs phase-scoped CI matrix, mixed-phase quarantine, and `contract-diff` (`§9.1`). |
| `lasagna promote <dom> <P>` | `--dry-run` | `lifecycle`, `containment` | Verifies target gate criteria, tags immutable Git snapshot, bumps `manifest.yaml` (`§9.2`). |
| `lasagna demote <dom> <P>` | `--soft` \| `--restore` | `lifecycle`, `containment` | Unlocks `contract/` at target phase (`--soft`) or rolls back domain tree to snapshot (`--restore`). |
| `lasagna contract-diff` | `--base <git-ref>` | `ast-analyzer`, `lifecycle` | AST semantic diff on `contract/` detecting breaking API/type changes (`§5.4`). |
| `lasagna spec verify` | `--domain <dom>` | `lifecycle`, `ast-analyzer` | Verifies 1:1 `SPEC.md` $\leftrightarrow$ `contract/` $\leftrightarrow$ `flow/` $\leftrightarrow$ `tests/` (`[WP §5.6]`). |
| `lasagna ctx <dom>` | `--layer <L>`, `--fmt <md\|xml\|json>` | `token-engine`, `ctx-*` | Packs Tier 2+3 context with stripped `depends_on` bodies (`[WP §6.1–6.2]`). |
| `lasagna bloat` | `--top <N>` | `token-engine` | Ranks domains/files by BPE token cost against `lasagna.yaml` caps. |
| `lasagna guard-write` | `--path <p>`, `--scope <dom>` | `containment` | `<10ms` pre-write hook validator (`§8.1`). |
| `lasagna sweep` | `--force`, `--scope <dom>` | `containment` | Purges untracked residual debris and reverts out-of-scope edits (`[WP §6.5]`). |
| `lasagna plugin` | `add \| list \| update \| remove \| doctor` | `plugin-host` | Manages plugin lockfile (`lasagna.lock`), ABI health, and cache (`§7.3`). |
| `lasagna mcp` | `--stdio` \| `--sse <addr>` | `apps/mcp-server` | Launches native MCP server harness. |

### 4.2 Dynamic Plugin Command Routing (`cmd-*`)
`apps/cli` parses `clap` with `allow_external_subcommands(true)`. To avoid spawning plugins on `--help` or unrelated core commands:
1. `plugin-host` maintains a pre-indexed manifest cache at `.lasagna/plugins.idx` storing registered `CommandSpec { name, about, plugin_id }`.
2. Unrecognized top-level verbs (e.g., `lasagna openapi diff`) resolve against `.lasagna/plugins.idx` in `<1ms` and dispatch via `cmd-*` hook (`§7.2`).
3. If a plugin command collides with a core reserved verb (`§4.1`), top-level registration fails at `plugin add`; users invoke it via explicit namespace `lasagna x <plugin_id> <args>`.

### 4.3 Native MCP Server (`apps/mcp-server`)
Exposes LASAGNA primitives directly as typed MCP tools so harnesses bypass raw shell guessing:
* `lasagna_ctx(domain, layer?)` → Returns stripped BPE-counted context payload.
* `lasagna_check(scope?)` → Returns structured `agent-json` diagnostics + State Footer.
* `lasagna_guarded_write(path, content, scope)` → Executes `guard-write` validation *in-process* before writing bytes; returns `PermissionDenied` on violation without touching disk.
* `lasagna_promote(domain, target_phase)` → Executes atomic gate check + phase promotion.

---

## 5. Core Engine Internals (`core/` Pure Logic)

All functions inside `domains/*/core/` accept immutable `packages/ir` structs and return `Result<T, E>` or `Vec<Diagnostic>` with **zero filesystem or subprocess side effects** (`[WP §4.2]`).

### 5.1 Topology & Whitelist Engine (`domains/topology/core`)
* **Path Classifier:** Splits repo-relative paths against `[WP §3.1–3.2]` whitelist patterns. Computes domain-relative depth; any path with `depth > 3` (`[WP §3.4]`) or unrecognized layer directory emits `TOPOLOGY_ILLEGAL_PATH`.
* **Banned Stem Matcher:** Rejects file stems matching `utils`, `helpers`, `common`, `misc`, `shared`, `temp`, `scratch`, `debug`, or regex `.*(_v\d+|_old|_copy|\.bak)$` (`[WP §2.2]`, `[WP §6.5]`).
* **Empty-Layer Rejector:** Any declared layer directory containing `0` valid source files emits `TOPOLOGY_EMPTY_LAYER`.

### 5.2 3-Tier Config & Pragma Resolver (`domains/topology/core`)
Config precedence resolves deterministically from lowest to highest specificity:
$$\text{Built-in Defaults} \prec \text{Root } \texttt{lasagna.yaml} \prec \text{Domain } \texttt{manifest.yaml} \prec \text{Inline Pragma}$$
* **Mandatory Pragma Reason:** Inline suppressions (`// lasagna-ignore: <rule_id> (reason: <text>)`) missing a non-empty `reason:` string are rejected as `INVALID_PRAGMA` and do not suppress diagnostics.

### 5.3 DAG & Zombie Guillotine (`domains/dag-solver/core`)
* **Cycle Detection:** Runs `petgraph::algo::tarjan_scc` on both `DomainGraph` and intra-domain layer graphs. Any strongly connected component with `len() > 1` or self-loop triggers `DAG_CYCLE_DETECTED`.
* **Boundary Violation Check:** For every `ImportEdge` `(src → dst)`:
  * If `src.domain != dst.domain`: fails unless `dst.layer == LayerKind::Contract` AND `dst.domain ∈ src.manifest.depends_on` (`[WP §4.1]`).
  * If `src.layer == LayerKind::Core` and `dst` resolves to an external/framework package banned in `Profile.purity_banned_in_core`: emits `CORE_FRAMEWORK_LEAK`.
* **Zombie / Orphan Pruning:** Builds `ModuleReachability` graph and executes BFS from all nodes inside `apps/*`, `domains/*/contract/*`, and `domains/*/tests/*`. Any file in `flow/`, `core/`, or `adapters/` with `visit_count == 0` emits `RESIDUAL_ZOMBIE_FILE` (`[WP §6.5]`).

### 5.4 Lifecycle, `contract-diff` & Spec-Drift Engine (`domains/lifecycle/core`)
* **Phase Permission Matrix:** Evaluates `(domain.manifest.phase, module.layer, module.has_impl_bodies, module.has_stubs_only)` against `[WP §5.2]`. Example: `phase == P1 && module.layer == Contract && module.has_impl_bodies` → `PHASE_P1_PREMATURE_LOGIC`.
* **Mixed-Phase Quarantine:** For every edge `A → B` where `A.phase >= P5`, asserts `B.phase >= P4` (`[WP §5.5]`). Violation emits `MIXED_PHASE_CONTAGION`.
* **Semantic `contract-diff`:** Given `base_exports` and `head_exports` from `contract/`:
  * Removed `ExportedSymbol` → **Breaking**.
  * Changed `normalized_sig_hash` on existing export in `P3+` without `--allow-contract-change` → **Breaking** (`CONTRACT_DRIFT_DETECTED`).
  * Newly added export → **Non-Breaking** (permitted, triggers Spec-Drift check against `SPEC.md`).
* **Spec-Drift Traceability:** Parses declared identifiers/headings in `SPEC.md` (`[WP §5.6]`). Verifies bidirectional set equality: every spec item resolves to a `contract/` export and `tests/` case; any undocumented public `flow/` handler emits `SPEC_DRIFT_UNDOCUMENTED`.

### 5.5 Context & Token Engine (`domains/token-engine/core`)
* **Normalized Token Cap:** Computes `effective_cap = base_cap * profile.token_multiplier` (`[WP §7.1]`). Flags files exceeding `per_file` or `AGENT.md` exceeding `600` BPE tokens.
* **AST Body Slicer (`ctx`):** For the target domain, includes `AGENT.md`, `manifest.yaml`, `SPEC.md`, target layer files, and matching tests verbatim. For every upstream `depends_on` domain, reads `contract/` files and replaces all `ExportedSymbol.body_span` byte ranges with `/* stripped */`, keeping only `signature_span` and type definitions (`[WP §6.2]`).
* **Budget Overflow Gate:** Sums total tokens of the sliced payload; if `sum > task_context_cap` (`12,000` default), emits `TASK_CONTEXT_OVERFLOW` advising domain partitioning.
```
model
```markdown
## 6. Verification Pipeline, Parallelism & Incremental Caching

### 6.1 The 6-Layer Fail-Fast Pipeline (`apps/cli`)
Implements `[WP §8.3]`. Execution short-circuits immediately after the first stage producing `Severity::Error` (bypassed only via `--no-fail-fast`). **Regardless of early exit, `apps/cli` MUST emit the `CheckStateFooter` (`§3.4`) before terminating.**

```text
  WorkspaceSnapshot (§3.1)
         │
         ▼
  [L1] Structural (topology)           ──▶ Error? Exit 1 + Footer
         │
         ▼
  [L2] Lexical & BPE Caps (token-engine) ─▶ Error? Exit 4 + Footer
         │
         ▼ (rayon parallel + .lasagna/cache/)
  [L3] AST + DAG + Phase + `rule-*`    ──▶ Error? Exit 2 or 3 + Footer
         │
         ▼ (affected-only pruned)
  [L4] Native Compilers (lang-* shell) ──▶ Error? Exit 5 + Footer
         │
         ▼
  [L5] Spec-Drift, Zombies & Phase Tests ─▶ Error? Exit 2 or 5 + Footer
         │
         ▼
  [L6] Git --scope & Residual Check    ──▶ Error? Exit 6 + Footer
         │
         ▼
     Exit 0 + Footer
```

### 6.2 Concurrency Model
* **Static Phase (L1–L3):** `rayon::par_iter` distributes file reads, BPE tokenization, and `tree-sitter` CST parsing across worker threads using thread-local `Parser` instances (`§8.4`).
* **External Delegates (L4–L5):** Compilers (`tsc`, `cargo`, `go vet`, `mypy`) and `gate-*` plugins execute in a bounded worker pool capped at `num_cpus / 2` to prevent memory thrashing during polyglot monorepo runs.

### 6.3 Incremental Cache Layout (`.lasagna/`)
* **IR Store (`.lasagna/cache/modules/<blake3>.bin`):** Stores serialized `ParsedModule` (`§3.2`) via `bincode`. Cache key formula:
  $$K = \texttt{blake3}(\text{file\_bytes} \parallel \text{resolved\_domain\_config\_hash} \parallel \text{lang\_profile\_hash} \parallel \text{plugin\_abi\_hash})$$
  Zero stale reads: changing a rule in `lasagna.yaml` or updating a `lang-*` plugin invalidates only affected domain cache keys.
* **Plugin Command Index (`.lasagna/plugins.idx`):** Pre-parsed registry of external `cmd-*` `CommandSpec` definitions (`§4.2`), keeping core startup under `3ms`.

### 6.4 Affected-Only Graph Pruning
When `--base <git-ref>` or `--affected` is supplied (default in `lasagna ci` PR mode):
1. Collect modified paths via `git diff --name-only <base>...HEAD`.
2. Map paths to seed domains $D_{\text{dirty}}$.
3. Compute reverse topological closure $D_{\text{affected}}$ across `DomainGraph` (`§3.3`).
4. Execute L4 compilers and L5 test suites **strictly on $D_{\text{affected}}$**; L1–L3 static invariants still verify the full workspace (`<50ms` warm).

---

## 7. Plugin-First Architecture, Lifecycle & Dual ABI

### 7.1 Microkernel Rule
The kernel contains **zero hardcoded language syntax branches**. Built-in stacks (`builtin/typescript`, `builtin/rust`, `builtin/go`, `builtin/python`) compile statically into the binary using the **exact same `packages/ir` traits** exposed to external WASM and stdio plugins.

### 7.2 The Six Extension Hooks (`packages/ir`)

```rust
pub trait LanguagePlugin {
    fn parse_module(&self, path: &Path, src: &[u8]) -> Result<ParsedModule, PluginErr>;
    fn compiler_cmd(&self, domain: &DomainState) -> Option<CompilerSpec>;
}
pub trait RulePlugin {
    fn evaluate(&self, batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic>;
}
pub trait GatePlugin {
    fn verify_transition(&self, dom: &DomainState, from: Phase, to: Phase) -> Vec<Diagnostic>;
}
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

### 7.3 Two-Axis Plugin Lifecycle

#### A. Management Lifecycle (`lasagna plugin`)
* `add <src>`: Fetches `.wasm` or executable from local path/Git/OCI → validates `abi_version` compatibility → records `sha256` + `capabilities` in `lasagna.lock` → refreshes `.lasagna/plugins.idx`.
* `list` / `update` / `remove`: Inspects lockfile pins, updates checksums, and purges stale `.lasagna/cache/` entries.
* `doctor`: Verifies lockfile checksums, probes external binaries (`tsc`, `cargo`, etc.) on `$PATH`, and reports ABI mismatches.

#### B. Runtime Execution Lifecycle (6-State Machine)
Every active plugin traverses six deterministic states per invocation:
1. **`DISCOVER`:** Resolve enabled plugins from `lasagna.yaml` + `.lasagna/plugins.idx` (skip inactive hooks for `guard-write`).
2. **`VERIFY`:** Assert binary/WASM SHA-256 against `lasagna.lock` and check `abi_version` SemVer major equality. Mismatch aborts immediately (Exit `7`).
3. **`HANDSHAKE`:** Send `InitRequest { repo_root, resolved_config, active_domains }` → receive `PluginManifest { hooks, commands, requested_caps }`.
4. **`CAPABILITY_SANDBOX`:** Enforce `§7.4` permissions; terminate plugins requesting undeclared or forbidden capabilities.
5. **`EXECUTE`:** Dispatch batch IR payload (`rule-*`, `gate-*`, `lang-*`) or hand over stdio (`cmd-*`) under strict execution bounds.
6. **`TEARDOWN`:** Issue `shutdown` signal / drop `wasmtime::Store`; `SIGKILL` lingering child processes after `10s` default timeout.

### 7.4 Default-Deny Capability Model
Plugins carry zero implicit OS privileges. Permissions are granted strictly per hook class in `lasagna.lock`:

| Hook Class | `fs:read` | `fs:write` | `exec` (Subprocess) | `net` |
|---|---|---|---|---|
| `rule-*`, `ctx-*` | Workspace only | **Denied** | **Denied** | **Denied** |
| `lang-*` | Workspace only | **Denied** | Compiler delegate only | **Denied** |
| `gate-*` | Workspace + Git RO | **Denied** | Test/IDL tools (declared) | **Denied** |
| `sync-*`, `cmd-*` | Workspace only | Explicit paths (filtered by `guard-write`) | Declared only | Explicit opt-in |

### 7.5 Dual Execution Protocol
* **Fast Path — WASM / WASI (`wasmtime`):** Used by `rule-*`, `ctx-*`, and custom AST queries. Plugins receive linear-memory `bincode`/JSON `ParsedModule[]` batches under a deterministic fuel limit (default `10_000_000` instructions) to prevent infinite loops.
* **Heavy Path — Batch JSON-RPC over Stdio:** External executables (`lasagna-plugin-<name>`) communicate via newline-delimited JSON-RPC 2.0 on `stdin`/`stdout`. **Single-spawn batching:** CLI sends all target modules in **one batch request** per invocation—spawning one process per file is forbidden.

---

## 8. Imperative Adapters & Containment Mechanics (`adapters/`)

### 8.1 Hardened `guard-write` Path Canonicalizer (`domains/containment/adapters`)
Executes in `<10ms` (`§0.2`) without loading ASTs:
1. Walk upward from `target_path` until locating the deepest existing ancestor directory; call `std::fs::canonicalize`.
2. Re-append remaining non-existent segments while rejecting `..` escapes and resolving symlinks.
3. Verify `canonical_target.starts_with(canonical_repo_root)`.
4. **Hard Control-Plane Lock:** Reject writes matching `.git/**`, `.lasagna/**`, `lasagna.yaml`, `lasagna.lock`, or `domains/*/manifest.yaml` (mutations permitted solely via `promote`/`demote`/`plugin`).
5. **Scope & Whitelist Check:** Validate `canonical_target` against active `--scope <domain>`, `[WP §3]` layer topology, and current `phase` mutability (`[WP §5.2]`). Return structured denial reason on stdout/stderr + Exit `6`.

### 8.2 Smart Harness Detector & Fenced Injector (`sync`)
Implements harness-agnostic sync (`[WP §6.5]`):
1. Scans repo root for known harness files: `AGENTS.md`, `CLAUDE.md`, `.cursor/rules/lasagna.mdc`, `.github/copilot-instructions.md`, `GEMINI.md`, plus `sync-*` plugin targets (`§7.2`).
2. Renders a compact `<400`-token summary of `REPO_MAP.md`, active phase matrix, and mandatory `lasagna check` protocol.
3. Replaces text **strictly inside** `<!-- lasagna:begin -->` ... `<!-- lasagna:end -->` markers. If a detected file lacks markers, appends the fenced block at EOF. **Never overwrites user-authored instructions outside the fence.**

### 8.3 Git Snapshots, Worktrees & Sweeper
* **Immutable Phase Snapshots:** `promote` tags the exact domain state via `git tag -f lasagna/<domain>/<phase>` before bumping `manifest.yaml`.
* **Demotion Mechanics:**
  * `demote <dom> P<n> --soft`: Rewrites `phase: P<n>` in `manifest.yaml` without altering code—unlocks `contract/`/`SPEC.md` while locking downstream code against premature CI approval.
  * `demote <dom> P<n> --restore`: Runs `git checkout lasagna/<dom>/P<n> -- domains/<dom>/` to snap the domain cleanly back to its last verified checkpoint.
* **Residual Sweeper (`sweep`):** Parses `git status --porcelain`. Any `??` untracked file failing topology/naming rules (`§5.1`) or any `M` file outside `--scope` is deleted (`--force`) or reverted (`git checkout -- <path>`).

### 8.4 Tree-Sitter Pool & Compiler Delegate Adapters
* **Grammar Pool:** Built-in grammars (`tree-sitter-rust`, `-typescript`, `-go`, `-python`) link statically; custom `.wasm`/shared grammars load per language profile.
* **Normalized Compiler Parsers:** Thin adapters invoke `tsc --noEmit --pretty false`, `cargo check --message-format=json`, `go vet -json ./...`, or `mypy --output=json`, mapping compiler errors directly into canonical `Diagnostic` structs (`§3.4`).

### 8.5 Scaffolder Template Engine (`domains/scaffolder/adapters`)
Embeds `minijinja` blueprints via `include_dir!` (`ts-api`, `rust-workspace`, `go-service`, `python-worker`). Generated output contains **zero references or dependencies** on `lasagna` (`[WP §8.1]`).

---

## 9. Phase-Aware CI/CD Orchestration & Exit Contract

### 9.1 `lasagna ci` Matrix Planner
Implements Progressive Green CI (`[WP §5.4]`) and Mixed-Phase Quarantine (`[WP §5.5]`). For each domain in $D_{\text{affected}}$, the planner selects the exact mandatory gate tier from `manifest.yaml`:

| Domain Phase | Layers 1–3 (`check`) | `contract-diff` | L4 Compiler | L5 Verification Scope | `apps/*` Production Mount |
|---|---|---|---|---|---|
| **`P0`** | L1–L2 only | Off | Off | `SPEC.md` syntax valid | Forbidden |
| **`P1`** | Full L1–L3 (`P1` body ban) | Non-breaking | Typecheck `contract/` | Type/Schema contract tests | Forbidden |
| **`P2`** | Full L1–L3 (stubs valid) | Non-breaking | Full compile/build | Wiring smoke compile | Feature-flagged / Fake |
| **`P3–P4`** | Full L1–L3 (zero `TBD`) | **Strict Lock** | Full compile/build | Pure unit + property tests (offline) | Feature-flagged / Fake |
| **`P5–P7`** | Full L1–L3 + Quarantine | **Strict Lock** | Full compile + lint | Port contract + Integration + E2E + Dead-code | **Enabled** |

### 9.2 Transactional `promote` / `demote` Flow
1. Acquire `.lasagna/.lock` advisory lockfile (prevents concurrent state mutation).
2. Run full verification criteria required for target phase `P(target)` (`[WP §5.3]`). Abort on any diagnostic.
3. For `promote`: execute `git tag -f lasagna/<dom>/P<current>` snapshot (`§8.3`).
4. Atomically write updated `domains/<dom>/manifest.yaml` (`write temp -> fsync -> rename`).
5. Trigger `lasagna map --write` (`REPO_MAP.md`) and `lasagna sync` (`§8.2`).
6. On failure at steps 3–5, restore original `manifest.yaml` and release `.lasagna/.lock`.

### 9.3 Deterministic Exit Codes (`0–7`)
Agents and CI pipelines branch on exact exit codes without scraping prose:

| Code | Meaning | Primary Subsystem |
|---|---|---|
| **`0`** | Pass (zero errors; warnings permitted unless `--strict`) | Pipeline |
| **`1`** | Spatial Topology Violation (illegal path, depth $>3$, banned filename, invalid YAML) | `topology` |
| **`2`** | Lifecycle / Spec / Contract Violation (phase breach, `SPEC` drift, breaking `contract-diff`) | `lifecycle` |
| **`3`** | Dependency / Purity Violation (DAG cycle, cross-domain leak, framework/I/O in `core/`) | `dag-solver` / `ast` |
| **`4`** | Context / Token Budget Exceeded (file, `AGENT.md`, or `12k` task slice overflow) | `token-engine` |
| **`5`** | Compiler / Test / Zombie Failure (`tsc`/`cargo` fail, phase tests red, orphan file detected) | `adapters` / `dag` |
| **`6`** | Containment / Write-Guard Violation (`guard-write` blocked, `--scope` breach, residual debris) | `containment` |
| **`7`** | Plugin / Internal Fault (SHA-256 mismatch, ABI incompatibility, capability violation, timeout) | `plugin-host` |

---

## 10. Testing, Benchmarking & Self-Hosting Strategy

### 10.1 Test Pyramid
* **Pure Unit & Property Tests (`domains/*/tests/`):** `proptest` fuzzing `dag-solver` against randomized cyclic/acyclic graphs, `topology` path traversal payloads, and `lifecycle` phase-matrix transitions without touching disk.
* **Golden Snapshot Tests (`insta`):** Byte-exact snapshot assertions for `--format agent-json`, `CheckStateFooter` (`§3.4`), `ctx` stripped outputs, and fenced `sync` mutations.
* **Ephemeral Git Harness:** Integration suite creating real temporary Git repositories via `tempfile` to verify `promote`, `demote --restore`, `contract-diff`, `sweep`, and WASM/stdio plugin timeout recovery end-to-end.

### 10.2 Latency Benchmark Suite
Automated `criterion` benchmarks run against synthetic `10k`, `50k`, and `100k` LOC polyglot workspaces in CI. Any regression violating `guard-write < 10ms` or `50k LOC AST pass < 200ms` (`§0.2`) blocks release tagging.

### 10.3 Self-Hosting CI Gate
`lasagna-cli` eats its own dogfood on every commit:
1. Build `./target/release/lasagna` from workspace source.
2. Execute `./target/release/lasagna check --strict` and `./target/release/lasagna ci --strict` against `lasagna-cli`'s own repository tree (`§2`).
3. Verify `cargo tree` inside `apps/cli` and `domains/*` confirms zero cross-domain crate dependencies (`§2.2`).

---
*End of `lasagna-cli.architecture.md`*



