**x = 4.**

| Part | Axis | Files touched |
|---|---|---|
| **1/4** | Config plane — canonical YAML schema + IR structs | `examples/lasagna.yaml`, `lasagna-cli.architecture.md §3.1` |
| **2/4** | Policy plane — Scope Resolution invariant + pagination semantics | `lasagna-cli.architecture.md §4.0, §6.1` |
| **3/4** | Interface plane — command table + clap shape | `lasagna-cli.architecture.md §4.1` |
| **4/4** | Enforcement plane — exit codes + whitepaper invariant | `lasagna-cli.architecture.md §9.3`, `lasagna.whitepaper.md §1.2` |

---

## Part 1/4 — Config plane

```diff
diff --git a/examples/lasagna.yaml b/examples/lasagna.yaml
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -457,6 +457,32 @@ telemetry:
     attestation:
       format: slsa-v1-intoto
       output_dir: .lasagna/attestations/
       require_signature_for_approval: Signed
       verifier: cosign                 # cosign | gpg | ssh-keygen
+
+# ==============================================================================
+# 8. REPORTING: OUTPUT SINKS, PAGINATION & FOOTER (ALL REPORT-EMITTING CMDS)
+# ==============================================================================
+reporting:
+  # --- Report sink (--output) ---
+  output: null                         # null | "-" | <file-or-dir>
+  output_dir: .lasagna/reports         # Base for relative --output & template expansion
+  filename_template: "report-{command}-{scope}-{trace_id}.{ext}"
+  atomic_write: true                   # tmp -> fsync -> rename
+  create_parent_dirs: true
+  max_bytes: 10485760                  # 10 MiB; overflow -> truncate + "truncated": true + WARN
+  allow_out_of_scope: false            # reject writes outside output_dir/.lasagna/** unless true
+
+  # --- Pagination (--page / --limit) ---
+  pagination:
+    default_page_size: 50              # Applied when --limit omitted (non-file sinks only)
+    max_page_size: 500                 # --limit ceiling; exceeding -> clamp + WARN
+    bypass_on_file_output: true        # --output <file> forces full non-paginated report
+    bypass_for_sarif: true             # SARIF single-doc spec; --page/--limit WARN if set
+
+  # --- State Footer (check/ci only; §6.1 invariant) ---
+  state_footer: auto                   # auto | stdout | stderr   (none: rejected at L1)
```

```diff
diff --git a/lasagna-cli.architecture.md b/lasagna-cli.architecture.md
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -174,6 +174,40 @@ pub struct ResolvedGlobalConfig {
     pub pipeline: PipelineConfig,
     pub platform: PlatformConfig,
     pub telemetry: TelemetryConfig,
+    pub reporting: ReportingConfig,
 }
 
+#[derive(Debug, Clone, Serialize, Deserialize)]
+#[serde(deny_unknown_fields)]
+pub struct ReportingConfig {
+    pub output: Option<String>,          // None => stdout; Some("-") == stdout explicit
+    pub output_dir: PathBuf,             // default .lasagna/reports
+    pub filename_template: String,       // {command} {scope} {trace_id} {phase} {timestamp} {ext}
+    pub atomic_write: bool,
+    pub create_parent_dirs: bool,
+    pub max_bytes: u64,
+    pub allow_out_of_scope: bool,
+    pub pagination: PaginationConfig,
+    pub state_footer: StateFooterSink,
+}
+
+#[derive(Debug, Clone, Serialize, Deserialize)]
+#[serde(deny_unknown_fields)]
+pub struct PaginationConfig {
+    pub default_page_size: u32,
+    pub max_page_size: u32,
+    pub bypass_on_file_output: bool,
+    pub bypass_for_sarif: bool,
+}
+
+#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
+pub enum ReportFormat { Tty, AgentJson, Sarif }
+
+#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
+pub enum StateFooterSink { Auto, Stdout, Stderr }
+// None is unrepresentable — §6.1 footer invariant is enforced at the type boundary.
+
 pub struct AstRulesConfig {
     pub rule_of_three: RuleOfThreeConfig,
     pub flow_constraints: FlowConstraintsConfig,
```


## Part 2/4 — Policy plane

```diff
diff --git a/lasagna-cli.architecture.md b/lasagna-cli.architecture.md
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -318,6 +318,44 @@ pub trait TelemetrySink: Send + Sync {
 
 ---
 
+## 4.0 Scope Resolution & Pagination Invariants
+
+### 4.0.1 Global Scope Default
+Every **scope-aware** command (`check`, `ci`, `ctx`, `bloat`, `sweep`) that omits `--scope` **MUST** execute against the global workspace. `--scope global` is an accepted alias with byte-identical behavior. Scoping is orthogonal to `--base`/`--affected` pruning (which narrows only L4–L5, per §6.4) and to `--format`/`--output`/`--page`/`--limit`.
+
+Commands requiring an explicit target (`promote`, `demote`, `pin`, `contract-diff`) are exempt. Bulk forms (`--wave`, `--all`, `--contracts-all`) default to global when the selector is omitted.
+
+`sweep` without `--scope` or `--session` reverts **untracked debris only** (`auto_purge_patterns`) and emits a single stderr `WARN` (`sweep: no --scope/--session; untracked-only global pass`). Tracked-file reverts require `--session`.
+
+Accepted `--scope` values: `global` | `<domain-id>` | `app:<id>` | `wave:<phase>` | `slice:<domain>.<slice-id>`.
+
+### 4.0.2 Pagination Semantics
+`--page` (1-indexed, `≥1`) and `--limit` (`1..=reporting.pagination.max_page_size`) apply to **list/diagnostic-producing** commands only. `--limit 0` and `--page 0` are rejected at parse time (Exit 1).
+
+| `--format` | Behavior |
+|---|---|
+| `tty` | Paged. ANSI stripped on file sinks. `--limit` defaults to `reporting.pagination.default_page_size` (`50`). |
+| `agent-json` | Paged. Emits `DiagnosticPage { page, total_pages, next_cursor }`. |
+| `sarif` | **Bypassed** (`bypass_for_sarif: true`). Single flat `results[]` doc per SARIF 2.1.0. Explicit `--page`/`--limit` emits one stderr `WARN`; full report emitted. |
+
+**File-sink bypass:** when `--output` resolves to a file and `bypass_on_file_output: true`, pagination is skipped and the full non-paginated report is written (`DiagnosticPage { page: 1, total_pages: 1 }`). One stderr `WARN`: `--output targets a file; --page/--limit ignored (writing full report)`. Artifacts MUST be complete and diffable.
+
+**Out-of-range pages:** `--page > total_pages` emits an empty `items[]` with correct `total_pages` echoed and a stderr `WARN`. Cursor loops terminate cleanly.
+
+`--limit` exceeding `max_page_size` clamps to the ceiling and emits one stderr `WARN`.
+
+### 4.0.3 Report Sink Precedence
+```
+CLI flag  >  reporting.{output,format}  >  stdout ("-") / telemetry.default_format
+```
+`--output` targeting an existing dir (or path ending `/`) synthesizes the filename from `reporting.filename_template`. Absolute paths bypass `output_dir` prefixing but still require `allow_out_of_scope` (config) or `--allow-out-of-scope-write` (CLI) when landing outside `output_dir`/`.lasagna/**` — else Exit 6.
+
+`state_footer` sinks the `CheckStateFooter` (`§3.4`) to **stderr** when `--output` is a file, keeping file artifacts pure and agent-visible footers intact. `state_footer: none` is a parse-time config error at L1 (`CONFIG_RELAXATION_DENIED`).
+
 ---
 
 ## 4. Command Surface, Dynamic Dispatch & MCP Harness
```

```diff
diff --git a/lasagna-cli.architecture.md b/lasagna-cli.architecture.md
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -732,6 +732,12 @@ Implements `[WP §8.3]`. Execution short-circuits immediately after the first st
 On a passing run (`Exit 0`), local `lasagna check` atomically refreshes `REPO_MAP.md` if the snapshot hash changed (kernel-exempt from `--scope` containment); `lasagna ci` / `--strict` asserts `REPO_MAP.md` byte-parity and fails (`Exit 1`) on drift without writing to disk.
 Pre-pipeline **Layer 0 (`<2ms`)** verifies `.lasagna/**`, `lasagna.yaml`, and `lasagna.lock` git/checksum integrity before reading `.lasagna/plugins.idx` or `.lasagna/cache/*`, and enforces strict allocation bounds on `bincode` deserialization.
 
+**Report sink write** occurs after the highest-priority exit code is finalized (`§9.3`) and before process termination. Serialization follows `--format`; destination follows `--output`; both are orthogonal. Writes are atomic (`tmp → fsync → rename`) unless `reporting.atomic_write: false`. Pagination is bypassed for file sinks and `sarif` per `§4.0.2`. The `CheckStateFooter` is emitted on **every** exit path (`§6.1` invariant) — to stderr when a file sink is active.
+
+When `--scope` is omitted, validation runs globally across all workspace units (`§4.0.1`); `--base`/`--affected` pruning narrows L4–L5 only (§6.4) and does not affect L1–L3 static invariants or `PhaseSpec.quarantine` parity.
+
 ```text
   WorkspaceSnapshot (§3.1)
          │
```

Part 3/4 on signal.



## Part 3/4 — Interface plane

```diff
diff --git a/lasagna-cli.architecture.md b/lasagna-cli.architecture.md
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -360,43 +360,54 @@ Reserved kernel verbs cannot be overridden by plugins:
 
 | Command | Primary Flags | Orchestrated Domains | Action |
 |---|---|---|---|
-| `lasagna init` | `--preset <name\|uri>`, `--lifecycle <preset>`, `--lang <id>` | `cmd-scaffolder` | Generates root topology, compact `lasagna.yaml`, `AGENTS.md`, and atomic `lasagna.lock` containing the locked preset. |
-| `lasagna fetch` | `--frozen`, `--timeout <ms>` | `plugin-registry`, `cmd-scaffolder` | Pre-downloads all locked remote presets and plugins into `.lasagna/cache/sources/` for air-gapped / offline CI runners. |
-| `lasagna preset` | `add <uri> \| update <id> \| list \| validate` | `cmd-scaffolder`, `lifecycle-*` | Installs, updates commit hashes, and validates local or remote preset bundles. |
-| `lasagna add domain <id>` | `--layout <flat\|dir>`, `--lang <id>` | `cmd-scaffolder`, `rule-topology` | Scaffolds domain tree under requested topology mode with initial `P0` manifest. |
-| `lasagna add contract <id>` | `--idl <proto\|openapi\|native>` | `cmd-scaffolder` | Scaffolds dedicated `contracts/<id>` crate/package. |
-| `lasagna codegen <id>` | `--strict` | `plugin-registry`, `sandbox`, `codegen-*` | Compiles IDL in `contracts/<id>/idl/` to `contracts/<id>/gen/` via `codegen-*` plugin. |
-| `lasagna sync` | `--dry-run` | `containment`, `sync-harnesses` | Detects harness files (`CLAUDE.md`, `.cursor/rules/`, etc.) and updates fenced blocks (`ToolingMutation` audited). |
-| `lasagna check` | `[--scope <target>]`, `--page <N>`, `--limit <K>`, `--offline`, `--frozen`, `--format <tty\|agent-json\|sarif>` | `pipeline`, `containment`, active plugins | Executes 6-layer pipeline; scope defaults to global; paginates diagnostics; outputs Phase HUD. |
-| `lasagna ci` | `--strict`, `--offline`, `--frozen`, `--base <ref>` | `pipeline`, `lifecycle-*`, `rule-dag-purity` | Executes CI phase plan; network calls or unpinned lockfiles fail with Exit 7. |
-| `lasagna promote [<dom>] <phase>` | `--wave <phase>`, `--slice <id>`, `--dry-run`, `--walk`, `--approve`, `--sign`, `--sig <path>` | `containment`, `lifecycle-*`, `telemetry` | Advances phase; supports `--wave` for batch atomic global transitions (`P0–P2`); updates `phase_anchors` and ABI pins. |
-| `lasagna demote <dom> <phase>` | `--slice <id>`, `--reason <text>`, `--soft [--cascade]` \| `--restore [--force]`, `--sign`, `--sig <path>` | `containment`, `lifecycle-*`, `telemetry` | Enforces `max(current, target)` approval, captures `pre_restore_diff_hash`, quarantines/restores domain or slice, refreshes `REPO_MAP.md`, and emits audited `LifecycleTransition` (`§9.2`). |
-| `lasagna pin <contract_id>` | `--scope <dom>`, `--all`, `--reason <text>` | `containment`, `rule-dag-purity`, `telemetry` | Safely updates `pinned_abi_hash` in `manifest.yaml` to match compiled contract ABI; verifies diamond parity across apps; emits `ContractOverride` audit. |
-| `lasagna contract-diff` | `--base <git-ref>` | `pipeline`, `rule-dag-purity`, `lifecycle-*` | Semantic AST diff on `contracts/<id>` detecting breaking API/type changes (`§5.4`). |
-| `lasagna ctx [<dom>]` | `--contracts-all`, `--app <id>`, `--slice <id>`, `--layer <L>`, `--tier <auto\|full\|sigs\|used>`, `--cursor <token>` | `ctx-bpe`, `ctx-*` | Packs context; global mode packs contract signatures + topologies with cursor pagination when exceeding task budget. |
-| `lasagna bloat` | `--top <N>` | `ctx-bpe` | Ranks domains/files by BPE token cost against `lasagna.yaml` caps. |
-| `lasagna sweep` | `--force --reason <text>`, `--scope <dom>`, `--session` | `containment` | Purges untracked residual debris and reverts session-dirty out-of-scope edits (`[WP §6.5]`). |
-| `lasagna baseline` | `init \| prune --reason <text>` | `pipeline`, `telemetry` | Initializes (`CiOrHuman` gated; keyed by `(rule_id, file, normalized_ast_hash)`) or trims `.lasagna/baseline.json` under `ToolingMutation` audit. |
-| `lasagna audit` | `verify [--attestations] \| export --format <ocsf\|sarif\|slsa> --since <ref>` | `platform/telemetry` | Verifies `.lasagna/audit/events.jsonl` BLAKE3 chain + `.lasagna/audit/head.sig` + rotation bridges + `.lasagna/attestations/`, or exports redacted bundles (`§6.5`). |
-| `lasagna plugin` | `add \| list \| update \| remove \| doctor` | `plugin-registry`, `sandbox`, `telemetry` | Manages plugin lockfile (`lasagna.lock`), ABI health, and cache; emits `SupplyChainChange` audit events (`§7.3`). |
-| `lasagna mcp` | `--stdio` \| `--sse <addr>` | `apps/mcp-server` | Launches native MCP server harness. |
+| `lasagna init` | `--preset <name\|uri>`, `--lifecycle <preset>`, `--lang <id>`, `--output <path>` | `cmd-scaffolder` | Generates root topology, compact `lasagna.yaml`, `AGENTS.md`, and atomic `lasagna.lock`. `--output` captures summary log (files written, lockfile hash); **does not** redirect generated source. |
+| `lasagna fetch` | `--frozen`, `--timeout <ms>`, `--output <path>` | `plugin-registry`, `cmd-scaffolder` | Pre-downloads all locked remote assets. `--output` writes the download/verify manifest (id, URI, SHA-256) — CI provenance artifact. |
+| `lasagna preset` | `add <uri> \| update <id> \| list \| validate`; `--output <path>`, `--page <N>`, `--limit <K>` on `list`/`validate` | `cmd-scaffolder`, `lifecycle-*` | Installs, updates, and validates preset bundles. `list`/`validate` emit paged diagnostics. `add`/`update` emit summary logs. |
+| `lasagna add domain <id>` | `--layout <flat\|dir>`, `--lang <id>`, `--output <path>` | `cmd-scaffolder`, `rule-topology` | Scaffolds domain tree with initial `P0` manifest. `--output` captures summary log only. |
+| `lasagna add contract <id>` | `--idl <proto\|openapi\|native>`, `--output <path>` | `cmd-scaffolder` | Scaffolds `contracts/<id>`. `--output` captures summary log only. |
+| `lasagna codegen <id>` | `--strict`, `--output <path>`, `--page <N>`, `--limit <K>` | `plugin-registry`, `sandbox`, `codegen-*` | Compiles IDL → `contracts/<id>/gen/`. Diagnostics paginated; `--output` writes the delegate report. |
+| `lasagna sync` | `--dry-run`, `--output <path>` | `containment`, `sync-harnesses` | Detects harness files and updates fenced blocks. `--output` writes the rewrite list (`path`, `pre_blake3`, `post_blake3`) for PR review. |
+| `lasagna check` | `[--scope <target>]`, `--format <tty\|agent-json\|sarif>`, `--output <path>`, `--page <N>`, `--limit <K>`, `--allow-out-of-scope-write`, `--offline`, `--frozen` | `pipeline`, `containment`, active plugins | Executes 6-layer pipeline. Scope defaults to global (§4.0.1). Report sink + pagination per §4.0.2–4.0.3. Footer→stderr on file sink. |
+| `lasagna ci` | `--strict`, `--offline`, `--frozen`, `--base <ref>`, `[--scope <target>]`, `--format`, `--output <path>`, `--page <N>`, `--limit <K>`, `--allow-out-of-scope-write` | `pipeline`, `lifecycle-*`, `rule-dag-purity` | Executes CI phase plan. `--base` narrows L4–L5 only (§6.4); scope defaults to global. Report sink identical to `check`. |
+| `lasagna promote [<dom>] <phase>` | `--wave <phase>`, `--slice <id>`, `--dry-run`, `--walk`, `--approve`, `--sign`, `--sig <path>`, `--output <path>`, `--page <N>`, `--limit <K>` | `containment`, `lifecycle-*`, `telemetry` | Advances phase. `--output` writes `TransitionPlan` + gate diagnostics. |
+| `lasagna demote <dom> <phase>` | `--slice <id>`, `--reason <text>`, `--soft [--cascade]` \| `--restore [--force]`, `--sign`, `--sig <path>`, `--output <path>`, `--page <N>`, `--limit <K>` | `containment`, `lifecycle-*`, `telemetry` | Enforces `max(current, target)` approval. `--output` writes `DemotionPlan` + `ArtifactRef` hashes. |
+| `lasagna pin <contract_id>` | `--scope <dom>`, `--all`, `--reason <text>`, `--output <path>`, `--page <N>`, `--limit <K>` | `containment`, `rule-dag-purity`, `telemetry` | Updates `pinned_abi_hash`. `--output` writes per-consumer diamond-parity diagnostics. |
+| `lasagna contract-diff` | `--base <git-ref>`, `--output <path>`, `--page <N>`, `--limit <K>` | `pipeline`, `rule-dag-purity`, `lifecycle-*` | Semantic AST diff. `--output` writes the breaking-change report. |
+| `lasagna ctx [<dom>]` | `--contracts-all`, `--app <id>`, `--slice <id>`, `--layer <L>`, `--tier <auto\|full\|sigs\|used>`, `--cursor <token>`, `--output <path>`, `--allow-out-of-scope-write` | `ctx-bpe`, `ctx-*` | Packs context. Global default per §4.0.1. `--cursor` is the pagination primitive; `--page`/`--limit` are **rejected** (Exit 1). |
+| `lasagna bloat` | `--top <N>`, `[--scope <target>]`, `--format`, `--output <path>`, `--page <N>`, `--limit <K>`, `--allow-out-of-scope-write` | `ctx-bpe` | Ranks domains/files by BPE cost. Scope defaults to global. `--top` caps the ranked list; pagination windows it. |
+| `lasagna sweep` | `--force --reason <text>`, `[--scope <dom>]`, `--session`, `--output <path>` | `containment` | Reverts debris per §4.0.1 (global untracked-only when neither `--scope` nor `--session`). `--output` writes the reverted-path list + `ArtifactRef` hashes. |
+| `lasagna baseline` | `init \| prune --reason <text>`; `--output <path>`, `--page <N>`, `--limit <K>` | `pipeline`, `telemetry` | Initializes/trims `.lasagna/baseline.json`. `--output` writes the entries touched. |
+| `lasagna audit` | `verify [--attestations] \| export --format <ocsf\|sarif\|slsa> --since <ref>`; `--output <path>`, `--page <N>`, `--limit <K>` | `platform/telemetry` | Verifies BLAKE3 chain + head sig + rotation bridges, or exports redacted bundles. `audit export` is the canonical paged event stream. |
+| `lasagna plugin` | `add \| list \| update \| remove \| doctor`; `--output <path>`, `--page <N>`, `--limit <K>` on `list`/`doctor` | `plugin-registry`, `sandbox`, `telemetry` | Manages lockfile, ABI health, cache. `list`/`doctor` paged; mutating verbs emit summary logs. |
+| `lasagna mcp` | `--stdio` \| `--sse <addr>` | `apps/mcp-server` | Launches native MCP server harness. JSON-RPC is the sink; report flags are **rejected** (Exit 1). |
```

```diff
diff --git a/lasagna-cli.architecture.md b/lasagna-cli.architecture.md
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -404,6 +404,46 @@ Reserved kernel verbs cannot be overridden by plugins:
 
 ### 4.2 Dynamic Plugin Command Routing (`cmd-*`)
 `apps/cli` parses `clap` with `allow_external_subcommands(true)`. To avoid spawning plugins on `--help` or unrelated core commands:
+
+#### Shared Report & Scope Args (`clap` derive)
+Report and scope flags are factored into reusable `Args` structs to prevent drift across ~18 subcommands. `global = true` permits `lasagna --output r.json check …` for wrapper scripts.
+
+```rust
+#[derive(clap::Args, Debug, Clone)]
+pub struct ReportArgs {
+    /// Write serialized report to PATH (`-` = stdout)
+    #[arg(long, value_name = "PATH", global = true)]
+    pub output: Option<String>,
+
+    /// Page number (1-indexed); ignored on file sinks and `--format sarif`
+    #[arg(long, default_value_t = 1, global = true)]
+    pub page: u32,
+
+    /// Items per page (1..=reporting.pagination.max_page_size)
+    #[arg(long, value_name = "N", global = true)]
+    pub limit: Option<u32>,
+
+    /// Permit writes outside reporting.output_dir / .lasagna/** (Exit 6 otherwise)
+    #[arg(long, global = true)]
+    pub allow_out_of_scope_write: bool,
+}
+
+#[derive(clap::Args, Debug, Clone)]
+pub struct ScopeArgs {
+    /// Scope: global | <domain> | app:<id> | wave:<phase> | slice:<dom>.<id>
+    /// Defaults to `global` when omitted (Invariant §4.0.1).
+    #[arg(long, value_name = "TARGET")]
+    pub scope: Option<Scope>,
+}
+```
+
+**Application:** diagnostic/list commands flatten both `ScopeArgs` + `ReportArgs`; mutation/summary commands flatten `ReportArgs` only; `ctx` flattens `ReportArgs` minus `--page`/`--limit` (rejected at parse via `conflicts_with`); `mcp` flattens neither.
+
+**Parse-time rejections (Exit 1):** `--limit 0`, `--page 0`, `ctx --page/--limit`, `mcp --output/--page/--limit`, unknown `filename_template` variables at config load (L1).
+
+**Runtime clamps (WARN, exit unchanged):** `--limit > max_page_size`; `--page > total_pages`; `--page/--limit` under `--format sarif`.
+
 1. `domains/plugin-registry` maintains a pre-indexed manifest cache at `.lasagna/plugins.idx` storing registered `CommandSpec { name, about, plugin_id }`.
 2. Unrecognized top-level verbs (e.g., `lasagna openapi diff`) resolve against `.lasagna/plugins.idx` in `<1ms` and dispatch via `cmd-*` hook (`§7.2`).
 3. If a plugin command collides with a core reserved verb (`§4.1`), top-level registration fails at `plugin add`; users invoke it via explicit namespace `lasagna x <plugin_id> <args>`.
+
+**Plugin `CommandSpec` extension:** external `cmd-*` plugins MAY opt into report/scope flags by declaring `supports_report: bool` and `supports_scope: bool` in their `CommandSpec`. When `supports_report: true`, `apps/cli` injects `ReportArgs`; the plugin's `run()` receives a `ReportSink` handle and MUST honor atomic write, `max_bytes`, and out-of-scope containment rules identically to core commands. When `false` (default), the flags are rejected at parse (Exit 1) — no silent no-ops.
```

Part 4/4 on signal.



## Part 4/4 — Enforcement plane

```diff
diff --git a/lasagna-cli.architecture.md b/lasagna-cli.architecture.md
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -1024,6 +1024,17 @@ Under `--no-fail-fast`, the process exits with the **highest-priority exit code**
 | **`0`** | Pass | Pipeline | 8 (Lowest) |
 
+**Report-sink & pagination exit conditions** (evaluated before the pipeline precedence ladder; the sink error overrides the pipeline exit code because an unwritten/misplaced report is a governance failure, not a diagnostic failure):
+
+| Condition | Exit | Priority | Subsystem |
+|---|---|---|---|
+| `--output` resolves outside `reporting.output_dir` / `.lasagna/**` without `allow_out_of_scope` or `--allow-out-of-scope-write` | **`6`** | 2 | `containment` |
+| `--output` resolves to a `hard_control_locks` entry (`.git/**`, `lasagna.yaml`, `lasagna.lock`, `REPO_MAP.md`, `AGENTS.md`, non-fenced `AGENT.md`) | **`1`** | 5 | `rule-topology` |
+| `--output` resolves to a live unit source file (belt-and-suspenders with §4.0.3) | **`1`** | 5 | `rule-topology` |
+| Config invalid at L1: `state_footer: none`, `default_page_size: 0`, `max_page_size: 0`, unknown `filename_template` variable, `default_page_size > max_page_size` | **`1`** | 5 | `rule-topology` (`CONFIG_RELAXATION_DENIED`) |
+| Disk write failure (`ENOSPC`, `EACCES`, fsync/rename failure under `atomic_write: true`) | **`7`** | 1 | `platform` |
+| `max_bytes` exceeded | unchanged | — | truncate + `"truncated": true` + `WARN` |
+| `--limit > max_page_size` | unchanged | — | clamp + `WARN` |
+| `--page > total_pages` | unchanged | — | empty `items[]` + `WARN` |
+| `--page`/`--limit` under `--format sarif` | unchanged | — | full report emitted + `WARN` |
+| `--page`/`--limit` under file sink (`bypass_on_file_output: true`) | unchanged | — | full report emitted + `WARN` |
+| Parse-time rejection: `--limit 0`, `--page 0`, `ctx --page/--limit`, `mcp --output/--page/--limit`, plugin without `supports_report` receiving `--output` | **`1`** | 5 | `apps/cli` |
+
+**Precedence interaction:** `7` (sink write failure) and `6` (containment) override the pipeline exit code — a failed report write means the CI artifact is missing, which is indistinguishable from a failed run. `1` (config/forbidden-target) merges with pipeline `1`; if the pipeline produced a stricter error (`2`, `3`, `5`), the stricter code wins because the diagnostic content matters more than the sink target being wrong — the footer will surface both.
+
 ---
 
 ## 10. Testing, Benchmarking & Self-Hosting Strategy
```

```diff
diff --git a/lasagna.whitepaper.md b/lasagna.whitepaper.md
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -78,6 +78,8 @@ Deploying autonomous coding agents onto conventional repositories exposes five s
 
 | Failure Mode | Root Cause in Conventional Repos | Operational Consequence |
 |---|---|---|
 | **1.1 Context Budget Exhaustion** | Horizontal file grouping (`controllers/`, `services/`, `models/`) scatters one feature across distant paths. | Agents over-read irrelevant domains, saturating context windows and degrading reasoning accuracy. |
 | **1.2 Navigation Entropy** | Deep nesting, barrel re-exports (`index.ts`), and implicit DI containers hide call graphs from `rg`/`grep`. | Agents burn tool-call budgets guessing file locations and tracing hidden runtime wiring. |
 | **1.3 Contract-to-Impl Drift** | Contracts live in passive docs detached from compiled types and downstream bindings. | Contracts rot immediately; agents break consumers or silently violate invariants. |
 | **1.4 Phase Blindness** | Repositories lack lifecycle state awareness per domain. | Agents prematurely write DB queries and business logic before system-wide type signatures stabilize, causing cascading rewrites. |
 | **1.5 Residual & Orphan Pollution** | Agents lack write-scope containment during panic debugging or refactoring. | Codebases accumulate unreferenced zombie files (`*_v2`, `temp.*`, `debug.*`) and cross-domain boundary leaks. |
+| **1.6 Report Scatter & Ambiguous Defaults** | Commands silently default to different scopes; machine-readable output is only via shell redirection; pagination is per-command folklore. | Agents and CI scripts guess at scoping, lose diagnostics to shell-buffer truncation, and cannot reliably archive SARIF/JSON artifacts for audit. |
 
 ---
 
 ## 2. Architectural Axioms & Hard Invariants
```

```diff
diff --git a/lasagna.whitepaper.md b/lasagna.whitepaper.md
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -109,6 +109,10 @@ The key words **MUST**, **MUST NOT**, **REQUIRED**, and **SHOULD** in this speci
 4. **Shell-Native Navigability**  
    The filesystem MUST serve as the primary navigation interface. File names MUST explicitly declare their singular responsibility so agents can predict file contents via `find` and `rg` without AST indexing.
 
 5. **Functional Core, Imperative Shell**  
    Domain business logic (`core/
 
+6. **Deterministic Defaults, Explicit Sinks**  
+   Every scope-aware command MUST default to `global` scope when `--scope` is omitted (§4.0.1 of the CLI spec). Every report-emitting command MUST support `--output` for file-sink capture, atomically written under `reporting.output_dir` by default. Shell redirection MUST NOT be the only path to a machine-readable artifact — governance requires first-class sinks, not `> report.json` folklore.
+
+7. **Footer Invariant**  
+   `lasagna check` and `lasagna ci` MUST emit a `CheckStateFooter` on every exit path, regardless of `--output` or `--format`. Suppressing the footer is unrepresentable in the type system (`StateFooterSink` has no `None` variant) and rejected at config parse (L1) when expressed as YAML. This preserves the agent-facing contract even when the human-facing report lands in a file.
+
+8. **Orthogonal Axes**  
+   Scope (what), pruning (which), format (how), sink (where), and pagination (window) are independent axes. No axis MAY imply another: `--base` MUST NOT narrow scope; `--format sarif` MUST NOT disable the footer; `--output <file>` MUST NOT change the exit-code precedence ladder.
+
 (Numbering continues in original §2.1 axioms 6–9 — this block inserts new axioms 6–8 and renumbers existing 6–9 to 9–12.)
```

---

## Consistency check (cross-part)

| Invariant | Where enforced |
|---|---|
| Global scope default | WP §2.1 axiom 6 · CLI §4.0.1 · CLI §6.1 · CLI §9.3 (no scope-related exit) |
| `--output` on every report-emitting command | CLI §4.1 table · CLI §4.2 `ReportArgs` · CLI §6.1 write-after-exit-code · CLI §9.3 forbidden-target Exit 1 · CLI §9.3 out-of-scope Exit 6 |
| `--page`/`--limit` list-only | CLI §4.0.2 · CLI §4.1 table (`ctx`/`mcp` reject) · CLI §4.2 `conflicts_with` |
| Footer always emitted | YAML `state_footer: auto` · `StateFooterSink` (no `None`) · CLI §6.1 · WP axiom 7 · CLI §9.3 config-invalid Exit 1 |
| Atomic file writes | YAML `atomic_write: true` · CLI §4.0.3 · CLI §6.1 · CLI §9.3 disk-failure Exit 7 |
| Redaction before sink | CLI §6.5 unchanged — applies to all sinks · CLI §4.0.3 |

**End of 4/4.**


Part 2/4 ready on signal.


Total parts: **3**.

* **Part 1/3:** `examples/lasagna.yaml` (Contradiction fixes, topology root allowlists, rule relaxation)
* **Part 2/3:** `lasagna.whitepaper.md` (Axiom count fix, 7-stage pipeline alignment, sandbox containment boundary)
* **Part 3/3:** `lasagna-cli.architecture.md` (Threat model sandbox boundaries, L0–L6 normalization, AST rule resolution)

---

### Part 1/3: `examples/lasagna.yaml`

```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -14,7 +14,19 @@
 topology:
   max_depth: 3                         # Relative from unit root; exceeding -> TOPOLOGY_DEPTH_EXCEEDED
   enforce_strict_whitelist: true       # Unmapped files fail Layer 1 immediately
-  reject_symlinks_and_hardlinks: true  # Absolute ban on filesystem indirection
+  reject_symlinks_and_hardlinks:       # Absolute ban on tracked filesystem indirection
+    enabled: true
+    scope: git_tracked_only            # Permits untracked pnpm/nix runtime node_modules symlinks
+  root_allowlist:
+    - "README*"
+    - "LICENSE*"
+    - "docs/**"
+    - ".github/**"
+    - ".gitignore"
+    - ".gitattributes"
+    - ".editorconfig"
+    - ".tool-versions"
+    - "REPO_MAP.md"
+    - "AGENTS.md"
   case_insensitive_collision_check: true
   barrel_policy: domain_root_only      # deny | domain_root_only | allow
 
@@ -58,6 +70,7 @@
       layout: dir
     app:
       allowed_layers: [routes, workers, wiring, tests]
+      max_depth: 5                     # Permits nested file-system routing conventions
       layout: flat
     platform:
       allowed_layers: [core, adapters, tests]
@@ -131,8 +144,8 @@
   flow_constraints:
     max_cyclomatic: 4
     prohibit_raw_queries: true
     prohibit_business_math: true
-    forbid_io_in_loops: true
+    forbid_unbounded_io_in_loops: true # Permitted strictly via explicit pagination/retry pragmas
     forbid_error_erasure: true
 
   core_constraints:
-    forbid_closures: true
+    forbid_capturing_closures: true    # Prohibits closures capturing mutable external state or ports
     forbid_interface_ports: true
     forbid_mutable_references: true
     forbid_global_mutable_state: true
@@ -141,7 +154,7 @@
     forbid_lossy_primitives: true
     forbid_premature_caching: true
     forbid_transparent_type_aliases: true
 
   aliasing_constraints:
-    forbid_import_alias: true
+    forbid_import_alias: false         # Permitted for local identifier conflict resolution
     forbid_export_alias: true
     forbid_wire_aliases: true          # Temporal enforcement window defined by NoWireAliases in lifecycle
     forbid_sql_alias_masking: true
@@ -213,7 +226,6 @@
       ast_rules:
         - { target: "flow/**|core/**", kind: StubOnlyWithSentinel }
         - { target: "flow/**|core/**", kind: MaxStubsPerFile, value: 5 }
-        - { target: "ports/**", kind: RequireMinPortImplementations, value: 2 }
         - { target: "**", kind: NoSilentSlop }
         - { target: "**", kind: NoWireAliases }
         - { target: "tests/**", kind: RequireDeterministicTests }
@@ -242,6 +254,7 @@
       approval: Agent
       escalate_signed_if: [SchemaChanged]
       write_rules:
         - { target: "contracts/{unit}/**|{unit_root}/flow/**|{unit_root}/core/**|{unit_root}/ports/**", access: Locked }
         - { target: "{unit_root}/adapters/**|{unit_root}/tests/**", access: Writable }
       ast_rules:
+        - { target: "ports/**", kind: RequireMinPortImplementations, value: 2 }
         - { target: "adapters/**", kind: EnforceNamespaceOwnership }
         - { target: "adapters/**", kind: RequireBoundedIo }
         - { target: "adapters/**", kind: NoUnboundedQueries }
```

---

Awaiting signal for **Part 2/3: `lasagna.whitepaper.md`**.

### Part 2/3: `lasagna.whitepaper.md`

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -19,7 +19,9 @@
 ### 0.3 Scope
 * **Zero-Runtime:** Production binaries/bundles MUST contain zero imports or runtime dependencies on LASAGNA tooling.
 * **Language-Agnostic:** Universal invariants decoupled from language-specific syntax profiles (Rust, TypeScript, Go, Python).
-* **Mechanically Enforced:** Rules are governed by CLI static/AST validation, git scope containment, and CI gates—never by passive documentation alone.
+* **Mechanically Enforced:** Rules are governed by CLI static/AST validation, git scope containment, and CI gates—never by passive documentation alone.
+* **Containment Boundary:** LASAGNA enforces repository integrity, worktree state, and internal plugin execution. Host OS sandboxing, root filesystem protection, and outbound network filtering are strictly delegated to external container virtualization runtimes.
 
 ---
 
@@ -38,7 +40,7 @@
 
 The key words **MUST**, **MUST NOT**, **REQUIRED**, and **SHOULD** in this specification are to be interpreted as described in RFC 2119.
 
-### 2.1 The Nine Core Axioms
+### 2.1 The Ten Core Axioms
 
 1. **Vertical Domain Ownership**  
    Systems MUST be partitioned primarily by business bounded contexts (`domains/<domain>`), not by technical file roles. Each domain is an autonomous unit of ownership, data, and verification.
@@ -82,14 +84,14 @@
 * **NO Cross-Unit Imports:** `domains/A` **MUST NOT** import `domains/B/*`, and `plugins/A` **MUST NOT** import `plugins/B/*` or `domains/*`. Inter-unit couplings target only independent `contracts/*` or `packages/*`.
 * **NO Framework Leakage in Core:** `core/` **MUST NOT** import web frameworks, ORMs, HTTP clients, filesystem APIs, or environment readers.
-* **NO Import/Export Symbol Aliasing:** Code across all layers **MUST NOT** rename symbols on import or export (`import { A as B }`, `export { A as B }`). Identifiers MUST match their upstream declaration to preserve shell-native (`rg`) navigability.
+* **NO Export Symbol Aliasing:** Code across all layers **MUST NOT** rename symbols on export (`export { A as B }`). Identifiers MUST match their upstream declaration to preserve shell-native (`rg`) navigability. Local import aliasing (`import { A as B }`) is permitted strictly to resolve naming collisions.
 * **NO Transparent Type Aliases for Domain Primitives:** Domain IDs, money, and rates **MUST NOT** use transparent type aliases over primitive types (`type AccountId = string`) when nominal typing is scheduled. True nominal wrappers (newtypes, branded types) are REQUIRED.
 * **NO Deserialization Aliasing Under `NoWireAliases`:** Contracts and DTOs **MUST NOT** use deserializer field aliases (`#[serde(alias)]`, `@JsonAlias`) while `NoWireAliases` is active in the phase schedule.
 * **NO SQL Table Alias Masking:** Persistence queries in `adapters/` **MUST NOT** use SQL table aliases to obscure, multiplex, or bypass declared `owns_tables` boundaries.
 * **NO Pre-Ship Compatibility Shims:** Code MUST NOT contain backward-compatibility layers, field alias adapters, deprecation annotations, or versioned path redirects (`_v1`/`_v2`) when scheduled by `NoPreShipCompatShims`.
 * **NO Premature Caching or Concurrency Optimization:** In-memory caches, background batch workers, and mutex locks MUST NOT exist while `NoPrematureCaching` is enforced.
-* **NO Speculative Port Interfaces:** Port interfaces in `ports/` MUST NOT exist without at least two concrete adapter implementations (fakes excluded) under `RequireMinPortImplementations`.
+* **NO Speculative Port Interfaces:** Port interfaces in `ports/` MUST NOT exist without at least two concrete adapter implementations (fakes excluded) under `RequireMinPortImplementations` (enforced at P5+).
 * **NO Error Type Erasure:** Domain workflows MUST NOT erase error types using generic strings, `anyhow::Error`, or untyped exceptions under `NoErrorErasure`.
 * **NO Unbounded I/O, Queries, or Payloads:** Adapters MUST NOT execute HTTP/RPC requests without hard timeouts, query SQL without `LIMIT` clauses, or accept unmetered payloads under `RequireBoundedIo` and `NoUnboundedQueries`.
 * **NO Lossy Domain Primitives:** Financial amounts, exchange rates, and quantities MUST NOT use floating-point types (`f32`/`f64`/`float`). Entity keys MUST NOT use primitive strings under `NoLossyPrimitives`.
 * **NO Non-Idempotent Network Writes:** State-modifying network adapters MUST NOT execute mutations without idempotency keys or optimistic lock versions under `RequireIdempotentMutations`.
-* **NO Loops Over Port Calls:** Orchestration functions in `flow/` and `adapters/` MUST NOT invoke ports or I/O sinks inside loops or iterator closures under `NoIoInLoops`.
+* **NO Unbounded Loops Over Port Calls:** Orchestration functions in `flow/` and `adapters/` MUST NOT invoke ports or I/O sinks inside unbounded loops or iterator closures under `NoIoInLoops`. Controlled batching, pagination cursors, and retries require explicit bounded loops or inline pragmas.
 * **NO High-Cardinality Metrics or Traces:** Raw entity IDs, timestamps, and unsanitized paths MUST NOT be emitted as telemetry tags or span attributes under `NoHighCardinalityLabels`.
 * **NO Floating Dependencies in Live Releases:** Production configurations and manifests MUST NOT use dynamic version ranges (`*`, `^`, `~`, `latest`) when `RequirePinnedDependencies` is active.
@@ -100,6 +102,6 @@
 * **NO Mutable Remote Dependencies:** Plugins and presets sourced from remote repositories MUST be pinned to immutable commit SHAs or cryptographic digests. Dynamic URLs (`latest`, `main`) are strictly banned.
 * **NO Verification-Time Network Operations:** Architectural validation (`check`, `ci`) MUST execute entirely offline. Network fetches are restricted strictly to explicit fetch/install commands (`lasagna fetch`, `lasagna plugin add`, `lasagna preset add`). CI environments MUST prime caches using `lasagna fetch` prior to running offline verification.
 * **NO Global Mutable State, `unsafe`, or Dynamic Eval in Core:** `core/` **MUST NOT** contain module-level mutable state (`static mut`, `OnceLock`, package `var`, module `let`), `unsafe`/FFI blocks, or dynamic evaluation (`eval`, `exec`, `importlib`).
-* **NO Impure Inversion in Core:** `core/` functions **MUST NOT** accept closures, mutable references to external state, or interface/trait-object ports. `core/` processes pure value data only.
+* **NO Impure Inversion in Core:** `core/` functions **MUST NOT** accept impure or state-capturing closures, mutable references to external state, or interface/trait-object ports. Pure iterator transforms (`map`, `filter`) with non-capturing closures are permitted. `core/` processes pure value data only.
 * **NO Dumping-Ground Files:** Generic catch-all filenames (`utils.*`, `helpers.*`, `common.*`, `misc.*`, `shared.*`) **MUST NOT** exist inside domains, plugins, or packages.
 * **NO Barrel-File Masking:** Re-export index files (`index.ts`, `__init__.py` re-exports) **SHOULD NOT** obscure direct module paths from `rg`/grep traversal, except as explicit public domain entry points.
-* **NO Unmapped, Symlinked, or Orphan Files:** Files outside declared LASAGNA topology, symlinks/hardlinks, or implementations unreferenced by production roots at `P6+` **MUST NOT** persist in the repository.
+* **NO Unmapped, Tracked-Symlinked, or Orphan Files:** Files outside declared LASAGNA topology, git-tracked symlinks/hardlinks, or implementations unreferenced by production roots at `P6+` **MUST NOT** persist in the repository. Untracked symlinks generated by package managers in `.gitignore` are excluded from topology enforcement.
@@ -118,6 +120,8 @@
 A repository MUST be partitioned into six core top-level unit classes, plus an optional extension unit class (`plugins/*` or `extensions/*`) when explicitly declared in `lasagna.yaml`:
 
 ```text
+repo/
+├── .github/             # CI workflows & repository configuration (root allowlist)
+├── README.md            # Repository documentation (root allowlist)
 ├── REPO_MAP.md          # Auto-generated global index
 ├── AGENTS.md            # Root operational protocol
 ├── lasagna.yaml         # Global defaults, profiles & token budgets
@@ -192,6 +196,7 @@
 * **`flat`:** Suffix-scoped files at domain root (`<dom>.flow.ts`, `<dom>.core.ts`, `<dom>.adapter.ts`).
 * **`dir`:** Dedicated layer subdirectories (`flow/*.ts`, `core/*.ts`, `adapters/*.ts`).
 * **Naming, Test Tiers & Macro Defaults:** All macro units (`domain`, `kernel`, `plugin`, `contract`, `app`, `platform`, `package`, `infra`) declare explicit `allowed_layers`, `layout`, `naming` templates, and `test_tiers` globs in `lasagna.yaml`.
+* **Depth Overrides:** Maximum depth is $\le 3$ levels from unit root by default. Macro units with nested routing specifications (`apps/**`) MAY declare explicit overrides (`max_depth: 5`).
 * **Mixed Chaos Banned:** A layer configured as `dir` MUST NOT contain root-level suffixed files, and vice versa. Depth remains $\le 3$ levels from unit root (exempting declared codegen paths) with `barrel_policy: domain_root_only`.
 * **Bounded File Mass:** Phase-unlocked `dir` code layers (`flow`, `core`, `adapters`) MUST satisfy `[2..8]` files (single-file `dir` layers collapse to `flat`; `ports`, `assets`, and `tests` are exempt from `min: 2` and capped at `max: 8` / `20`), unit implementations MUST NOT exceed `16` files, and contracts MUST NOT exceed `6` non-generated files.
@@ -370,6 +375,7 @@
 
 * **Mandatory Worktree Fencing:** Agents MUST operate inside ephemeral `git worktree` branches rooted at immutable commit SHAs.
+* **Host Sandbox Boundary:** Worktree fencing and file sweeping govern working-tree modifications only. Execution isolation of agent CLI processes (restricting raw network sockets, host filesystem access outside the repo, and process signaling) MUST be provided by the host harness via container or kernel virtualization.
 * **Phase-Aware Sweeper:** `lasagna sweep` inspects working tree diffs against the base commit SHA. Files mutated outside declared `--scope` or violating active `write_rules` are reverted immediately.
 * **Zombie & Orphan Pruning:** Static graph analysis from production entry points (`apps/`, `contracts/*`, plus `manifest.yaml#reachability.entrypoint` for `dynamic`/`hybrid` units) MUST flag any unreferenced or test-only implementation file as a residual zombie and block completion whenever `RequireReachabilityBfs` is scheduled.
@@ -458,7 +464,7 @@
 
-### 8.3 The 6-Layer Enforcement Stack
-The enforcement engine MUST execute checks in **fail-fast latency order**, terminating invalid agent loops in milliseconds before invoking heavy compilers:
+### 8.3 The 7-Stage Enforcement Pipeline (L0–L6)
+The enforcement engine MUST execute checks in **fail-fast latency order** across seven distinct stages (Bootstrap Layer 0 followed by Verification Layers 1–6), terminating invalid agent loops in milliseconds before invoking heavy compilers:
 
 | Order | Layer | Mechanism | Latency Target | Enforced Invariants |
 |---|---|---|---|---|
```

---

Awaiting signal for **Part 3/3: `lasagna-cli.architecture.md`**.

### Part 3/3: `lasagna-cli.architecture.md`

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -10,7 +10,7 @@
 ### 0.1 Mandate & Zero-Runtime Contract
 `lasagna` is the mechanical enforcement kernel specified in `[WP §8.4]`. It operates strictly at dev-time and CI-time (`[WP §0.3]`, `[WP §8.1]`), executing:
 1. Fast-path containment and cleanup (`sweep`).
-2. Fail-fast 6-layer verification with AST clone detection and slop rejection (`[WP §8.3]`).
+2. Fail-fast 7-stage (L0–L6) verification pipeline with AST clone detection and slop rejection (`[WP §8.3]`).
 3. Lifecycle state transitions (`promote`, `demote`, `contract-diff`) (`[WP §5]`).
 4. Strict namespace isolation (`tables`, `cache`, `events`, `routes`, `env`).
 5. Token-budgeted context packing (`ctx`, `bloat`) (`[WP §6.2]`).
@@ -21,7 +21,7 @@
 Agentic harnesses invoke `check` synchronously inside tight tool-call loops. Latency budgets are hard architectural constraints:
 
 | Operation | Workload Baseline | Hard Latency SLA | Peak RSS |
 |---|---|---|---|
-| Fail-Fast Layers 1–2 (`check`) | 50k LOC repo | `< 20 ms` | `< 30 MB` |
+| Fail-Fast Layers L0–L2 (`check`) | 50k LOC repo | `< 20 ms` | `< 30 MB` |
 | Layer 3 AST pass (warm cache) | 50k LOC repo, 5 dirty files | `< 50 ms` | `< 40 MB` |
 | Layer 3 AST pass (cold cache) | 50k LOC repo | `< 250 ms` | `< 60 MB` |
 | `ctx <domain>` serialization | 12k token slice | `< 35 ms` | `< 20 MB` |
@@ -34,7 +34,8 @@
 | Threat Vector | Failure Mode | Mechanical Mitigation |
 |---|---|---|
 | **Path Traversal, Symlinks & Case Collisions** | Agent creates symlinks/hardlinks outside scope or case-colliding filenames (`Utils.ts`). | Layer 1 rejects all symlinks/hardlinks and case collisions; Layer 6 validates canonical dirty paths against repo root and `--scope`. |
-| **Control-Plane, Cache & Baseline Tampering** | Agent edits `lasagna.yaml`, `AGENT.md`, `.lasagna/plugins.idx`, `.lasagna/cache/*`, `.lasagna/baseline.json`, or runs `baseline init` to mask new errors. | Layer 0 (`<2ms`) rejects `.lasagna/**` and `lasagna.*` tampering before deserializing caches/indexes; `baseline init` requires `CiOrHuman`; Layer 6 enforces `hard_control_locks` including non-fenced `AGENT.md`/`AGENTS.md`. |
+| **Host Sandbox & Process Escapes** | Agent invokes `bash` to access `/etc`, execute raw sockets, or alter host environment. | Out of scope for `lasagna`. Kernel delegates host containment, file isolation outside the repo tree, and network blocks to external hypervisors/containers (Docker, Seatbelt, Landlock). `lasagna` strictly isolates repo tree and internal plugin executions. |
+| **Control-Plane, Cache & Baseline Tampering** | Agent edits `lasagna.yaml`, `AGENT.md`, `.lasagna/plugins.idx`, `.lasagna/cache/*`, `.lasagna/baseline.json`, or runs `baseline init` to mask new errors. | Layer 0 (`<2ms`) rejects `.lasagna/**` and `lasagna.*` tampering before deserializing caches/indexes; `baseline init` requires `CiOrHuman`; Layer 6 enforces `hard_control_locks` including non-fenced `AGENT.md`/`AGENTS.md`. |
 | **Self-Certification Bypass** | Agent invokes `lasagna promote` after writing dummy passes. | `approval_policy` blocks `CiOrHuman` transitions locally. Layer 6 rejects unauthorized phase ceiling promotions. |
 | **Unchecked Demotion / Wipe** | Agent demotes a `P5+` domain locally or runs `demote --restore` to wipe code/locks without trace. | `demote` enforces `max(current.approval, target.approval)`, requires `--reason`, snapshots `pre_restore_diff_hash`, and emits signed attestation on `Signed` phases. |
@@ -232,8 +233,9 @@
 * **Granular Layout Resolver:** Evaluates configured `layout` per layer (`flat` vs `dir`). Rejects mixed conventions within the same layer directory.
 * **Macro-Unit & Naming Resolver:** Enforces configured `topology.defaults` across all macro units (`domain`, `kernel`, `plugin`, `contract`, `app`, `platform`, `package`, `infra`), `naming.flat_pattern` (skipped when `enforce_flat_pattern: false`), `naming.fakes_dir` (populating `ParsedModule.is_fake_adapter`), `naming.test_tiers`, and `barrel_policy`.
-* **Unit-Root Whitelist:** Control metadata (`manifest.yaml`, `AGENT.md`), language resolver configs (`Cargo.toml`, `package.json`, `tsconfig.json`, `go.mod`, `pyproject.toml`), and unit entrypoints (`lib.rs`, `main.rs`, `bootstrap.rs`, `index.ts`) are whitelisted at every unit root.
+* **Unit-Root Whitelist & Root Allowlist:** Unit roots whitelist control metadata, entrypoints, and package manifests. The repository root matches against `topology.root_allowlist` (`.github/**`, `README*`, `LICENSE*`, `docs/**`, `.*ignore*`, `.tool-versions*`), eliminating unmapped file failures for standard dev infra.
 * **Auto-Mass Resolution:** When `manifest.layout` is omitted and unit LOC $< \texttt{min\_viable\_mass\_loc}$, resolves to `flat` without `ports/` prior to falling back to `topology.defaults`.
 * **Slice Layout Constraint:** Any layer targeted by `manifest.slices.<id>.paths` MUST use `dir` layout (`SLICE_REQUIRES_DIR_LAYOUT`, Exit `1`); `flat` layers always inherit `manifest.phase`.
 * **Extension & Layer Whitelist Resolver:** Enforces configured `topology.units` (enabling `plugins/*` only when declared) and per-unit `allowed_layers` (`[flow, core, ports, adapters, tests]` default; custom subsets such as `[core, assets, tests]` when configured).
 * **Unit Mass & Ceiling Guard:** Enforces `min_viable_mass_loc` (flat floor), `max_loc_per_unit`, and `max_files_per_layer`.
 * **Banned Stem Matcher:** Rejects file stems matching `utils`, `helpers`, `common`, `misc`, `shared`, `temp`, `scratch`, `debug`, or regex `.*(_v\d+|_old|_copy|\.bak)$`.
 * **Phase-Gated File Limits:** Evaluates `topology.file_limits` strictly on phase-unlocked layers: `0` files in `dir` mode emits `TOPOLOGY_EMPTY_LAYER`; `1` file in non-exempt `dir` layers (`min_exempt_layers: [ports, assets, tests]`) emits `TOPOLOGY_SINGLE_FILE_DIR` (warn until escalated to error via `AstRuleKind::StrictSingleFileDir` or `--strict`, recommending `flat`); exceeding `dir_layer.max` (`8`), `unit_impl_max` (`16`), `contract_max` (`6`), or `tests_max` (`20`) fails L1.
-* **Layout Hysteresis & Filesystem Hygiene:** Domains `< 500` LOC enforce `flat`; `500–800` LOC warn (`RECOMMEND_DIR_LAYOUT`); `> 800` LOC require `dir`. Rejects symlinks, hardlinks, and case-colliding filenames (`Utils.ts` vs `utils.ts`).
+* **Layout Hysteresis & Filesystem Hygiene:** Domains `< 500` LOC enforce `flat`; `500–800` LOC warn (`RECOMMEND_DIR_LAYOUT`); `> 800` LOC require `dir`. Maximum depth is enforced at $\le 3$ from unit root (allowing unit-level config overrides like `apps: max_depth: 5`). Rejects git-tracked symlinks, hardlinks, and case-colliding filenames. Untracked symlinks within gitignored directories (`node_modules`) are exempt.
 * **Strict Control-Plane Parsing:** Rejects unknown YAML fields (`deny_unknown_fields`), duplicate keys, YAML anchors/aliases (`&`/`*`), and non-canonical `depends_on` shapes in L1.
 * **Negative Invariants Guard & External Roots:** Verifies root `AGENTS.md` and every `AGENT.md` (mandatory on `kind: domain | kernel`, checked if present on `kind: plugin`) contain `containment.negative_invariants.anchor` (`## Negative Invariants`), and resolves `reachability.external_roots` sibling contract paths with canonical traversal guards.
 
@@ -275,10 +277,10 @@
 * **Cross-Unit Import Guillotine:** Any direct import between distinct `domains/*` or `plugins/*` (`src.unit != dst.unit`) is immediately rejected. Inter-unit edges MUST target `contracts/<id>` or `packages/*`.
-* **Core Boundary Enforcement:** `core/` functions MUST NOT accept closures, interface/trait objects, or mutable references from external layers (`CORE_IMPURE_SIGNATURE`), and MUST NOT contain `unsafe`/`transmute`/`eval`/FFI or module-level mutable globals (`static mut`, `OnceLock`, `Mutex`, package `var`, module `let`).
+* **Core Boundary Enforcement:** `core/` functions MUST NOT accept state-capturing closures, interface/trait objects, or mutable references from external layers (`CORE_IMPURE_SIGNATURE`), and MUST NOT contain `unsafe`/`transmute`/`eval`/FFI or module-level mutable globals (`static mut`, `OnceLock`, `Mutex`, package `var`, module `let`). Pure non-capturing iterator transforms are permitted.
 * **Flow Role Purity:** `flow/` functions allow arbitrary control-flow branching over `Result`/`Option` and port calls. Functions containing business calculations, arithmetic operations, raw SQL, or regex emit `FLOW_PURITY_LEAK`.
 * **Env Lookup Ban:** AST pass bans calls to `std::env::*` or `process.env` in `domains/*/core/*` and `domains/*/adapters/*`. Violations emit `ENV_LEAK_IN_DOMAIN`.
-* **Symbol Aliasing Guillotine:** AST visitors reject import/export symbol renaming (`import { Foo as Bar }`, `use a::Foo as Bar`, `export { Foo as Bar }`) across all layers (`SYMBOL_ALIASING_FORBIDDEN`, Exit 3). Preserves 1:1 `rg` navigability.
+* **Export Aliasing Guillotine:** AST visitors reject export symbol renaming (`export { Foo as Bar }`) across all layers (`EXPORT_ALIASING_FORBIDDEN`, Exit 3) to preserve 1:1 `rg` navigability. Import symbol aliasing is permitted strictly to resolve local identifier conflicts.
 * **Nominal Type Enforcement:** Transparent type aliases pointing to primitive scalars (`type Id = string;`, `type Money = f64;`) in `contracts/` and `core/` emit `TRANSPARENT_PRIMITIVE_ALIAS` (Exit 1). Mandates newtypes/nominal brands.
 * **Wire Alias Guard:** AST rejects `#[serde(alias = "...")]`, `@JsonAlias`, and fallback deserializers whenever `AstRuleKind::NoWireAliases` is scheduled by the active `PhaseSpec` (`PRE_SHIP_WIRE_ALIAS`, Exit 2).
 * **SQL Alias Resolution:** SQL AST visitors resolve all query table aliases to canonical table names prior to evaluating `owns_tables` / `reads_tables` ownership gates.
-* **Anti-N+1 Loop Guard:** AST visitors reject invocations of `ports/` traits within loop AST nodes (`ForStatement`, `WhileStatement`, `.iter().map()`, `forEach`) inside `flow/` and `adapters/` (`IO_IN_LOOP_DETECTED`, Exit 3).
+* **Anti-N+1 Loop Guard:** AST visitors reject unbounded invocations of `ports/` traits within loop AST nodes (`ForStatement`, `WhileStatement`, `.iter().map()`, `forEach`) inside `flow/` and `adapters/` (`IO_IN_LOOP_DETECTED`, Exit 3). Controlled batching, cursor pagination, and retries are permitted via explicit bounded iteration or pragma annotations.
-* **Speculative Indirection Guillotine:** Ports defined in `ports/` lacking at least 2 distinct concrete implementations across `adapters/*` (excluding `adapters/fakes/*`) emit `SPECULATIVE_ABSTRACTION` (Exit 3) when active `PhaseSpec` schedules `AstRuleKind::RequireMinPortImplementations`.
+* **Speculative Indirection Guillotine:** Ports defined in `ports/` lacking at least 2 distinct concrete implementations across `adapters/*` (excluding `adapters/fakes/*`) emit `SPECULATIVE_ABSTRACTION` (Exit 3) when active `PhaseSpec` schedules `AstRuleKind::RequireMinPortImplementations` (active at P5+).
 * **Telemetry Cardinality Guard:** Metric label assignments and trace span attribute calls in `adapters/` and `apps/` are validated against dynamic identifier regexes. Injection of unhashed IDs or variable URL paths emits `HIGH_CARDINALITY_TELEMETRY` (Exit 3) when active `PhaseSpec` schedules `AstRuleKind::NoHighCardinalityLabels`.
 
@@ -311,7 +313,7 @@
 ## 6. Verification Pipeline, Parallelism & Incremental Caching
 
-### 6.1 The 6-Layer Fail-Fast Pipeline (`apps/cli`)
+### 6.1 The 7-Stage Fail-Fast Pipeline (`apps/cli`)
 Implements `[WP §8.3]`. Execution short-circuits immediately after the first stage producing `Severity::Error` (bypassed only via `--no-fail-fast`). **Regardless of early exit, `apps/cli` MUST emit the `CheckStateFooter` (`§3.4`) and flush `TraceSpan`/`AuditEvent` telemetry (`§6.5`) before terminating.**
 When `--scope` is omitted, validation runs globally across all workspace units, evaluating each file against its unit's active phase constraints and formatting output as a paginated Phase HUD.
 On a passing run (`Exit 0`), local `lasagna check` atomically refreshes `REPO_MAP.md` if the snapshot hash changed (kernel-exempt from `--scope` containment); `lasagna ci` / `--strict` asserts `REPO_MAP.md` byte-parity and fails (`Exit 1`) on drift without writing to disk.
@@ -421,7 +423,7 @@
 pub enum AstRuleKind {
     NoFunctionBodies, NoBranchingOrDefaults, NoUntypedEscapeHatches, NoInfraAnnotations,
     StubOnlyWithSentinel, MaxStubsPerFile(u16), ZeroStubs, NoSilentSlop, PureOnly, RequirePureValueSignatures,
-    NoGlobalMutableState, NoUnsafeOrTransmute, NoDynamicEval, NoTestSkips, NoFakesInIntegration,
+    NoGlobalMutableState, NoCapturingClosures, NoUnsafeOrTransmute, NoDynamicEval, NoTestSkips, NoFakesInIntegration,
     NoPreShipCompatShims, NoPrematureCaching, RequireMinPortImplementations(u8), RequireBoundedIo,
     NoStaleFeatureFlags, NoDebugNoise, NoSilentResilience, RequireDeterministicTests,
     NoInsecureDevShortcuts, NoErrorErasure, NoUnboundedQueries, NoLossyPrimitives,
@@ -429,7 +431,7 @@
     ZeroPhantomOwnership, NoSharedMutableTestState, FreezeBaseline,
     EnforceExpandAndContractDdl,
-    NoSymbolAliasing,
+    NoExportAliasing,
     NoTransparentTypeAliases,
     NoWireAliases,
     StrictSingleFileDir,
@@ -518,8 +520,8 @@
 | Phase | Approval | Permitted Layer Mutability | Enforced `AstRuleKind` & Lexical Rules | Quarantine / `apps/*` | L4 Compiler & L5 Test Gates |
 |---|---|---|---|---|---|
 | **`P0`** | `Agent` | `manifest.yaml`, `AGENT.md`; code locked | Acyclic `depends_on`; unique namespace declarations; zero code; no compat shims | Upstream N/A; `apps/*` `Forbidden` | L1–L2 only |
 | **`P1`** | `Agent` | `contracts/<dom>/*`; domain code locked | `NoFunctionBodies`, `NoBranchingOrDefaults`, `NoUntypedEscapeHatches`, `NoLossyPrimitives` | Upstream $\ge P1$; `apps/*` `Forbidden` | L4 typechecks `contracts/` |
-| **`P2`** | `Agent` | `ports/*`, `flow/*`, `core/*` stubs, `adapters/fakes/*`, `apps/*` dev wiring | `StubOnlyWithSentinel`, `MaxStubsPerFile(5)`, `NoSilentSlop`, `RequireMinPortImplementations(2)`, `RequireDeterministicTests`; real adapters locked | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.smoke.*` |
+| **`P2`** | `Agent` | `ports/*`, `flow/*`, `core/*` stubs, `adapters/fakes/*`, `apps/*` dev wiring | `StubOnlyWithSentinel`, `MaxStubsPerFile(5)`, `NoSilentSlop`, `RequireDeterministicTests`; real adapters locked | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.smoke.*` |
 | **`P3`** | `Agent` | `flow/*`, local `ports/*`; `core/` locked stubs | `flow/`: `ZeroStubs`, purity checks, `NoErrorErasure`, `NoIoInLoops`; `core/`: frozen stubs; real adapters locked | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.flow.*` on fakes |
 | **`P4`** | `Agent` | `core/*`, `*.unit.*`; real adapters locked | `core/`: `ZeroStubs`, `RequirePureValueSignatures`, `PureOnly`, `NoPrematureCaching`, `NoSilentResilience`, `NoLossyPrimitives`, `NoSharedMutableTestState`; freeze baseline debt | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.unit.*` + `*.prop.*` |
-| **`P5`** | `Agent` (branch) | `adapters/*`, `*.integration.*`; `core/` locked | `adapters/`: `EnforceNamespaceOwnership`, `RequireBoundedIo`, `NoUnboundedQueries`, `RequireIdempotentMutations`, `NoDebugNoise`, `NoInsecureDevShortcuts`, `NoHighCardinalityLabels` | Upstream $\ge P4$; `apps/*` `Staging` | L4 full build; L5 behavioral suites |
+| **`P5`** | `Agent` (branch) | `adapters/*`, `*.integration.*`; `core/` locked | `ports/`: `RequireMinPortImplementations(2)`; `adapters/`: `EnforceNamespaceOwnership`, `RequireBoundedIo`, `NoUnboundedQueries`, `RequireIdempotentMutations`, `NoDebugNoise`, `NoInsecureDevShortcuts`, `NoHighCardinalityLabels` | Upstream $\ge P4$; `apps/*` `Staging` | L4 full build; L5 behavioral suites |
 | **`P6`** | `CiOrHuman` | `apps/*` production mounts, `*.e2e.*`; domain locked | `apps/*`: composition wiring only; domain: `RequireReachabilityBfs`, `RequirePinnedDependencies`, `EnforceExpandAndContractDdl` | Upstream $\ge P5$; `apps/*` `Production` | L4 full build; L5 full E2E suite |
```

---
All 3 parts delivered. Spec, config, and architecture aligned to canonical Day-1 invariants.


Total parts: **3**.

* **Part 1/3:** `examples/lasagna.yaml` (Contract topology governance, cognitive complexity, quarantine sweeper, phase-bound audit fail-closed, anti-Goodhart rules)
* **Part 2/3:** `lasagna.whitepaper.md` (North Star axiom, `P-Spike` phase, contract topology modes, empirical falsification protocol, quarantine stash)
* **Part 3/3:** `lasagna-cli.architecture.md` (Context compile self-test, contract blast-radius checks, anti-proxy slop AST engine, non-destructive sweep)

---

### Part 1/3: `examples/lasagna.yaml`

```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -95,6 +95,31 @@
     codegen:
       paths: ["contracts/*/gen/**"]    # Exempt from depth, AST cyclomatic & token caps; IDL parity enforced
       bypass_depth: true
 
+# ==============================================================================
+# 1B. CONTRACT TOPOLOGY & BLAST-RADIUS GOVERNANCE
+# ==============================================================================
+contracts:
+  default_mode: domain_federated        # consumer_driven | hub_and_spoke | domain_federated
+  default_max_dependents: 8             # Exceeding -> CONTRACT_BLAST_RADIUS_EXCEEDED
+  enforce_consumer_parity: true         # Consumer ABI pins must match exported signatures
+  modes:
+    consumer_driven:
+      max_dependents: 4
+      require_consumer_tests: true      # Consumer domains must supply contract suites
+    hub_and_spoke:
+      max_dependents: unlimited
+      require_additive_only: true       # Zero deprecations/removals allowed at P2+
+      enforce_abi_compat_depth: 3       # Must maintain backward compat across 3 git minor tags
+    domain_federated:
+      max_dependents: 8
+
 # ==============================================================================
 # 2. SPATIAL ISOLATION: NAMESPACES & REACHABILITY
 # ==============================================================================
@@ -142,7 +167,7 @@
     non_error_default_action: warn     # Escalates to error when PhaseSpec includes RuleOfThreeClones
 
   flow_constraints:
-    max_cyclomatic: 4
+    max_cognitive: 8                   # Cognitive Complexity <= 8 (replaces rigid cyclomatic limit)
     prohibit_raw_queries: true
     prohibit_business_math: true
     forbid_unbounded_io_in_loops: true # Permitted strictly via explicit pagination/retry pragmas
@@ -165,6 +190,8 @@
     reject_empty_catch: true
     reject_dummy_returns: true
     reject_silent_resilience: true
+    forbid_proxy_hop_slop: true         # Flags trivial wrapper methods written solely to bypass size caps
+    forbid_type_coercion_evasion: true  # Flags casting hacks built to cheat sentinels
     forbid_debug_noise: true
     forbid_insecure_dev_shortcuts: true
     forbid_test_skips_in_gates: true
@@ -213,6 +240,16 @@
   # Sparse PhaseSpec deltas merged over active preset (100% owner of temporal gates)
   phase_overrides:
+    P-Spike:
+      approval: Agent
+      write_rules:
+        - { target: "{unit_root}/**", access: Writable }
+      ast_rules: []
+      quarantine: { min_upstream_phase: P0, allow_fake_fallback: true }
+      ci_plan: { l1_l6_scope: [0, 1], test_globs: [], app_mount_policy: Forbidden, strict: false }
+
     P0:
       approval: Agent
       write_rules:
@@ -265,6 +302,7 @@
       approval: CiOrHuman
       escalate_signed_if: [ContractsChanged, SchemaChanged, PublicApiChanged]
       write_rules:
         - { target: "domains/**|contracts/**", access: Locked }
         - { target: "apps/**|tests/**", access: Writable }
       ast_rules:
@@ -321,7 +359,8 @@
 
   sweep:
-    revert_out_of_scope: true
-    revert_phase_ceiling_violations: true
+    non_destructive: true               # Move to quarantine stash instead of hard deleting
+    quarantine_dir: ".lasagna/quarantine"
+    revert_out_of_scope: true
+    revert_phase_ceiling_violations: true
     auto_purge_patterns:
@@ -440,7 +479,9 @@
     rotate_keep: 10
     rotation_lock_timeout_ms: 2000
-    fail_closed_on_sink_error: false   # Set true in CI / hardened pipelines
+    fail_closed_policy: escalate_at_p5 # P0-P4: false (local velocity); P5-P7: true (hard CI failure)
 
   exporters:
```

---

Awaiting signal for **Part 2/3: `lasagna.whitepaper.md`**.


### Part 2/3: `lasagna.whitepaper.md`

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -4,6 +4,7 @@
 **Status:** Architectural Specification (Zero-Runtime · Language-Agnostic · Contract-Driven)  
 
 > *"Good code has layers. Great agents know which layer to eat."*  
+> *"Architecture must constrain accidental complexity without constraining necessary evolution."*
 
 ---
 
@@ -128,7 +129,7 @@
 ├── apps/                # Delivery Units (Composition roots)
 ├── domains/             # Business Units (Bounded contexts)
-├── contracts/           # Independent Contract Packages (Public IDLs, ADTs, Interfaces, Constants, Tests)
+├── contracts/           # Independent Contract Packages (Configurable: Consumer-Driven | Hub-and-Spoke | Federated)
 ├── plugins/             # Optional Extension Units (Declared in lasagna.yaml topology.units.extensions)
 ├── platform/            # Technical Units (Observability, security, config)
 └── packages/            # Technical Units (Zero-logic primitives & IDLs)
@@ -148,7 +149,7 @@
 | Layer | Responsibility | Allowed Contents | Prohibited Contents |
 |---|---|---|---|
-| `flow/` | Use-case orchestration | Sequencing calls between `core/` and local `ports/`. Control flow, Result/Option unwrap, dispatch. | Business calculations, arithmetic rules, raw SQL/HTTP, regex. |
+| `flow/` | Use-case orchestration | Sequencing calls between `core/` and local `ports/`. Cognitive Complexity <= 8. Multi-contract op dispatch. | Business calculations, arithmetic rules, raw SQL/HTTP, regex. |
 | `core/` | Functional business engine | Pure value-to-value functions, state machines, invariants. | Frameworks, I/O, traits/ports, closures, mutable state. |
 | `adapters/` | Imperative shell & I/O | DB repos, API clients, fakes, queue publishers implementing local `ports/`. | Domain business logic, cross-domain mutations. |
 | `ports/` | Local port interfaces | Crate-private interfaces implemented by `adapters/`. | Public cross-domain APIs, execution logic. |
@@ -218,6 +219,13 @@
   * `dynamic` | `hybrid`: Unit `manifest.yaml` `reachability.entrypoint` serves as a valid BFS reachability root for dynamically loaded/registered units.
 
+### 3.6 Contract Topology Modes
+Contracts in `contracts/*` govern boundary fan-in based on declared `topology_mode`:
+* **`consumer_driven`:** Narrow contracts owned or targeted to specific consumers. Strict blast-radius limit (`max_dependents: 4`).
+* **`hub_and_spoke`:** High-fan-in shared schemas (identity, core event buses). Unlimited dependents permitted, but enforces additive-only non-breaking evolution across git minor tags.
+* **`domain_federated` (Default):** Producer-owned context contracts with configurable dependent ceilings (`max_dependents: 8`).
+
 ---
 
 ## 4. Dependency & Purity Calculus
@@ -275,6 +283,7 @@
 Temporal development strictly follows spatial execution topology (`contracts` → `flow` → `core` → `adapters` → `apps`). Systems compile and link green from day one through explicit loud stubs. Silent fallbacks are mechanically prohibited.
 
 ### 5.0 Temporal Execution Modes
 Temporal development operates under two distinct execution dynamics:
+0. **Exploratory Spike (`P-Spike`):** Optional un-gated branch-scoped phase for rapid prototyping and boundary discovery prior to freezing contracts. Code can be promoted to `P0`/`P1` via `lasagna contract extract`.
 1. **Global Scaffolding Waves (`P0–P2`, `P6`):** Multi-unit or workspace-wide execution (`--scope` omitted or `--wave`). Agents establish system boundaries, write public contracts (`contracts/*`), instantiate typed skeletons with loud stubs across all domains, and mount dev harnesses in `apps/*`.
 2. **Vertical Domain Sprints (`P3–P5`):** Isolated single-domain execution (`--scope <domain>`). Independent agents implement pure core invariants, orchestrate flows, and write concrete adapters without cross-domain interference.
 
@@ -282,6 +291,7 @@
 
 | Phase | Name | Primary Deliverable | Exit Criterion |
 |---|---|---|---|
+| **P-Spike**| Spike / Exploration | Unconstrained prototype in branch/slice. | Working prototype ready for contract extraction. |
 | **P0** | Discovery | Boundaries, `AGENT.md`, `manifest.yaml` namespaces. | Acyclic `depends_on`, unique namespaces claimed, zero code. |
 | **P1** | Contract | Public `contracts/<domain>/*` (ADTs, ports, errors, constants). | 100% typed signatures, zero bodies, zero defaults, compiles clean. |
@@ -319,7 +329,7 @@
 ### 5.3 Progressive Stubbing Laws
 1. **Loud Sentinels Mandatory:** Stubs MUST panic or return explicit typed sentinels (`todo!()`, `unimplemented!()`, `throw new NotImplementedError()`, `Err(NotImplemented)`).
-2. **Silent Slop Banned:** Empty catch blocks, mock returns (`return true`, `return []`), and default payloads pretending completion trigger immediate failure (`NO_SILENT_SLOP`).
+2. **Anti-Slop & Anti-Goodhart Guards:** Empty catch blocks, mock returns (`return true`), trivial wrapper hops created solely to cheat file/complexity limits (`PROXY_HOP_SLOP`), and dummy type coercions (`TYPE_COERCE_EVASION`) trigger immediate failure.
 3. **Phase-Bound Pragmas & Stub Caps:** Files MUST NOT exceed `max_stubs_per_file` (`5`). Transient loud stubs MUST declare `// stub-until: P<n>`, and inline suppressions MUST declare `// lasagna-ignore: <rule> (reason: <text>, until: P<n>)` targeting at most `current_phase + 1` and excluding non-suppressible safety rules. Reaching `current_phase >= until` or `P7` with any active pragma fails verification (`ZeroPragmas`).
 
@@ -359,7 +369,7 @@
 
 ### 5.7 Contract Drift & Controlled Evolution
-* **1:1 Contract Coverage:** Under `contract_mode: owned`, every public operation declared in `contracts/<id>` MUST map to a concrete `flow/` handler at `P3+` and adapter binding at `P5+`. Under `contract_mode: consumer`, the unit MUST implement all required hooks of its declared `implements: contracts/<abi>` target.
+* **Semantic Contract Fulfillment:** Public operations in `contracts/<id>` represent behavioral guarantees and wire schemas. They MAY be fulfilled by arbitrary internal handler configurations (1:N or N:1 mappings in `flow/`), provided behavioral contract test suites in `contracts/<id>/tests/` pass green.
 * **Breaking Change Protocol:** Modifying a locked `contracts/<id>` file at `P2+` triggers semantic `contract-diff`. Additive changes require `--allow-contract-change`; breaking changes require new major packages (`contracts/<id>-v2`) or cascading demotion (`demote --cascade`).
 * **ABI Pin & Diamond Parity:** Every `depends_on` entry enforces `pinned_abi_hash` equality against live contract ABIs, and all consumers within an `apps/*` graph MUST agree on a single `pinned_abi_hash` per dependency.
@@ -377,7 +387,7 @@
 * **Mandatory Worktree Fencing:** Agents MUST operate inside ephemeral `git worktree` branches rooted at immutable commit SHAs.
 * **Host Sandbox Boundary:** Worktree fencing and file sweeping govern working-tree modifications only. Execution isolation of agent CLI processes (restricting raw network sockets, host filesystem access outside the repo, and process signaling) MUST be provided by the host harness via container or kernel virtualization.
-* **Phase-Aware Sweeper:** `lasagna sweep` inspects working tree diffs against the base commit SHA. Files mutated outside declared `--scope` or violating active `write_rules` are reverted immediately.
+* **Non-Destructive Quarantine Sweeper:** `lasagna sweep` inspects working tree diffs against the base commit SHA. Files mutated outside declared `--scope` or violating active `write_rules` are safely moved to `.lasagna/quarantine/<timestamp>/` rather than permanently destroyed, with restoration available via `lasagna sweep --restore <id>`.
 * **Zombie & Orphan Pruning:** Static graph analysis from production entry points (`apps/`, `contracts/*`, plus `manifest.yaml#reachability.entrypoint` for `dynamic`/`hybrid` units) MUST flag any unreferenced or test-only implementation file as a residual zombie and block completion whenever `RequireReachabilityBfs` is scheduled.
 
@@ -398,6 +408,7 @@
 * **Default Caps & Early Warning:** `AGENT.md` MUST NOT exceed `600` tokens; source files MUST NOT exceed `3,000` tokens; a full Tier 2 + Tier 3 task slice MUST remain below `12,000` tokens. Reaching `80%` (`warn_threshold: 0.8`) triggers an early split warning in the verification footer.
 * **Tiered Contract Injection:** `lasagna ctx` injects dependent domain types directly from `contracts/<dep>/*` without scanning producer domain implementations.
+* **Context Integrity Self-Validation:** `lasagna ctx` executes an in-memory compilation pass over the packed context slice. If stripping unreferenced symbols induces syntax or type errors in the target slice, the context engine rolls back to the previous disclosure tier to prevent hallucination.
 
 ---
 
@@ -482,7 +493,7 @@
 2. **Tamper-Anchored Forensics:** Local audit logs MUST maintain a `BLAKE3` hash chain anchored by a signed/external rolling tip checkpoint and rotation bridge hashes. Containment sweeps and `--restore` demotions MUST hash violating/discarded diffs prior to reverting working tree state, flushing high-severity denials and privileged state mutations synchronously to out-of-band SIEM sinks.
 3. **Complete Control-Plane & Actor Accounting:** Lifecycle transitions (promote and demote), supply-chain lockfile changes (`lasagna.lock`), `--allow-contract-change` overrides, `--force` bypasses, baseline debt mutations, and `// lasagna-ignore` pragmas MUST emit structured `AuditEvent`s bound to verified OS/OIDC/key-fingerprint actor provenance.
 4. **Secret Redaction Boundary:** Audit and trace exporters MUST scrub all workspace `owns_env` keys, deterministic credential patterns, and high-entropy tokens prior to disk write or network serialization.
-5. **Cryptographic Phase Provenance:** Lifecycle gates requiring `Signed` approval MUST produce verified **SLSA v1.0 / in-toto** provenance attestations binding verified commit SHAs, lockfile digests, and passing L1–L6 checks.
+5. **Phase-Bound Audit Fail-Closed Policy:** Exporters operate with `fail_closed: false` during local development (`P0–P4`), allowing work to proceed offline. Starting at `P5` through `P7`, audit export failures fail closed immediately with Exit 7 to prevent unmonitored promotions.
 
 ---
 
@@ -499,6 +510,12 @@
 | **Parallel Conflict Rate** | Merge conflicts per 100 concurrent multi-agent task executions. | Approaches zero after `P1` contract freeze. |
 | **Contract-Drift Rate** | Breaking contract mutations, unbacked ports, or dead exports detected post-task. | Zero (mechanically blocked at merge). |
 
+### 9.2 The Empirical Falsification Protocol
+To prove architectural superiority independent of model or prompt bias, LASAGNA mandates a dual-harness benchmark:
+1. **Control (Repo A):** An idiomatic, layered monorepo without LASAGNA metadata, using standard language linters and build tools.
+2. **Treatment (Repo B):** Identical functional code (~20k LOC) structured under LASAGNA with active CLI enforcement.
+3. **Evaluation:** An autonomous agent executes 30 standardized tasks (10 bugfixes, 10 feature additions, 10 cross-domain changes) under fixed model seeds, temperatures, and system prompts.
+4. **Falsification Threshold:** If Repo B does not demonstrate at least **25% lower total token consumption** and **20% higher first-shot CI pass rate** at equal or lower total task wall-clock time, the LASAGNA architectural hypothesis is rejected.
+
 ### 9.3 Disqualification Criteria (When NOT to Use LASAGNA)
```

---

Awaiting signal for **Part 3/3: `lasagna-cli.architecture.md`**.

### Part 3/3: `lasagna-cli.architecture.md`

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -73,6 +73,12 @@
 pub struct ContractId(pub String);
 pub enum ContractMode { Owned, Consumer }
+pub enum ContractTopologyMode { ConsumerDriven, HubAndSpoke, DomainFederated }
 pub enum DiscoveryMode { Static, Dynamic, Hybrid }
 pub struct ReachabilitySpec {
     pub discovery: DiscoveryMode,
@@ -82,6 +88,8 @@
 pub struct ContractState {
     pub id: ContractId,
     pub owner_domain: DomainId,
+    pub topology_mode: ContractTopologyMode,
+    pub max_dependents: Option<u32>,
     pub external_root: Option<String>, // Present when resolved from `reachability.external_roots`
     pub version: String,             // e.g. "v1", "v2"
@@ -156,7 +164,7 @@
 #[derive(Debug, Clone, Serialize, Deserialize)]
 #[serde(deny_unknown_fields)]
 pub struct FlowConstraintsConfig {
-    pub max_cyclomatic: u16,
+    pub max_cognitive: u16,            // Cognitive Complexity threshold (default: 8)
     pub prohibit_raw_queries: bool,
     pub prohibit_business_math: bool,
     pub forbid_io_in_loops: bool,
@@ -201,7 +209,9 @@
     pub infra_annotations: Vec<String>, // ORM/SQL/HTTP framework tags (@Entity, #[sqlx], etc.)
     pub sql_tables: Vec<String>,      // Extracted table/collection literals for schema isolation
-    pub max_cyclomatic: u16,
+    pub max_cognitive: u16,
     pub fn_fingerprints: Vec<FnFingerprint>, // AST subtree hash for Rule-of-Three clone detection
     pub loud_stubs: Vec<LoudStubSite>,      // Verified todo!()/unimplemented!() with phase targets
     pub silent_slop_hits: Vec<SilentSlopSite>, // Illegal empty catch or mock returns
+    pub proxy_hop_slop: Vec<ProxyHopSite>,  // Trivial single-hop wrappers evading limits
+    pub type_coercion_evasion: Vec<CoercionSite>, // Cast hacks bypassing sentinels
     pub purity_violations: Vec<PurityHit>,
@@ -218,6 +228,7 @@
 | `lasagna add domain <id>` | `--layout <flat\|dir>`, `--lang <id>` | `cmd-scaffolder`, `rule-topology` | Scaffolds domain tree under requested topology mode with initial `P0` manifest. |
 | `lasagna add contract <id>` | `--idl <proto\|openapi\|native>` | `cmd-scaffolder` | Scaffolds dedicated `contracts/<id>` crate/package. |
+| `lasagna contract extract` | `--from <domain>`, `--out <id>` | `cmd-scaffolder`, `rule-dag-purity` | Extracts public types and ports from a `P-Spike` prototype into a draft `P1` contract package. |
 | `lasagna codegen <id>` | `--strict` | `plugin-registry`, `sandbox`, `codegen-*` | Compiles IDL in `contracts/<id>/idl/` to `contracts/<id>/gen/` via `codegen-*` plugin. |
 | `lasagna sync` | `--dry-run` | `containment`, `sync-harnesses` | Detects harness files (`CLAUDE.md`, `.cursor/rules/`, etc.) and updates fenced blocks (`ToolingMutation` audited). |
@@ -227,5 +238,5 @@
 | `lasagna bloat` | `--top <N>` | `ctx-bpe` | Ranks domains/files by BPE token cost against `lasagna.yaml` caps. |
-| `lasagna sweep` | `--force --reason <text>`, `--scope <dom>`, `--session` | `containment` | Purges untracked residual debris and reverts session-dirty out-of-scope edits (`[WP §6.5]`). |
+| `lasagna sweep` | `[--restore <quarantine-id>]`, `--force --reason <text>`, `--scope <dom>`, `--session` | `containment` | Safely moves untracked debris and session-dirty out-of-scope edits to `.lasagna/quarantine/` without data loss. |
 | `lasagna baseline` | `init \| prune --reason <text>` | `pipeline`, `telemetry` | Initializes (`CiOrHuman` gated; keyed by `(rule_id, file, normalized_ast_hash)`) or trims `.lasagna/baseline.json` under `ToolingMutation` audit. |
@@ -282,6 +293,7 @@
 * **SQL Alias Resolution:** SQL AST visitors resolve all query table aliases to canonical table names prior to evaluating `owns_tables` / `reads_tables` ownership gates.
 * **Anti-N+1 Loop Guard:** AST visitors reject unbounded invocations of `ports/` traits within loop AST nodes (`ForStatement`, `WhileStatement`, `.iter().map()`, `forEach`) inside `flow/` and `adapters/` (`IO_IN_LOOP_DETECTED`, Exit 3). Controlled batching, cursor pagination, and retries are permitted via explicit bounded iteration or pragma annotations.
+* **Contract Blast-Radius & Topology Check:** Evaluates global `depends_on` counts against `contract.max_dependents`. If dependents exceed limit and `topology_mode` != `HubAndSpoke`, emits `CONTRACT_BLAST_RADIUS_EXCEEDED` (Exit 2).
 * **Speculative Indirection Guillotine:** Ports defined in `ports/` lacking at least 2 distinct concrete implementations across `adapters/*` (excluding `adapters/fakes/*`) emit `SPECULATIVE_ABSTRACTION` (Exit 3) when active `PhaseSpec` schedules `AstRuleKind::RequireMinPortImplementations` (active at P5+).
 * **Telemetry Cardinality Guard:** Metric label assignments and trace span attribute calls in `adapters/` and `apps/` are validated against dynamic identifier regexes. Injection of unhashed IDs or variable URL paths emits `HIGH_CARDINALITY_TELEMETRY` (Exit 3) when active `PhaseSpec` schedules `AstRuleKind::NoHighCardinalityLabels`.
@@ -317,6 +329,7 @@
   3. **Tier Fallbacks & Pagination:** Strips unreferenced exported symbols (Tier B), then strips private implementations (Tier C). When output exceeds `12,000` tokens, emits deterministic pagination cursor.
-* **Syntax-Preserving Stripping & Overflow Gate:** Tier C replaces function bodies with AST-valid no-op sentinels per language (`{ /* stripped */ }` for Rust/TS, `...` for Python, `{ panic("stripped") }` for Go) to prevent syntax breakage. If Tier C still exceeds `12,000` tokens, applies `--focus <symbol>` tree-shaking; if still over budget, emits `TASK_CONTEXT_OVERFLOW`.
+* **Syntax-Preserving Stripping & Context Self-Validation:** Tier C replaces function bodies with AST-valid no-op sentinels per language. Before returning context to the agent, the packer compiles the stripped slice in-memory. If stripping unreferenced symbols induces syntax or type errors in the target slice, it automatically rolls back to Tier B to guarantee semantic integrity.
 
 ---
 
@@ -345,7 +358,8 @@
    * **SARIF 2.1.0:** Populates `tool.driver.taxa` with `CWE`, `SOC2`, and `ISO27001` rule mappings for compliance dashboards.
-4. **Category- & Severity-Gated Flush Policy:** Standard `Exit 0`/`1`/`5` runs append locally, update `.lasagna/audit/head.sig`, and flush OTLP asynchronously so `§0.2` latency SLAs (`<20ms` L1–L2) hold. High-severity exit codes (`emit_on_exit_codes: [2, 3, 4, 6, 7]`) **and** privileged audit categories (`emit_on_categories: [LifecycleTransition, ContainmentViolation, SupplyChainChange, PragmaOverride, ContractOverride]`, regardless of `Exit 0`) block process exit until remote SIEM/OTLP delivery confirms, failing with Exit `7` when `fail_closed_on_sink_error: true`.
+4. **Phase-Bound Fail-Closed Audit Escalation:** Standard runs buffer audit events locally (`fail_closed: false`) during local development phases (`P0–P4`). From phase `P5` through `P7`, audit delivery to configured sinks becomes strictly fail-closed (`fail_closed: true`), terminating the CLI immediately with Exit 7 if SIEM/OTLP delivery fails.
 
 ---
 
@@ -432,6 +446,8 @@
     StubOnlyWithSentinel, MaxStubsPerFile(u16), ZeroStubs, NoSilentSlop, PureOnly, RequirePureValueSignatures,
+    NoProxyHopSlop, NoTypeCoercionEvasion,
     NoGlobalMutableState, NoCapturingClosures, NoUnsafeOrTransmute, NoDynamicEval, NoTestSkips, NoFakesInIntegration,
     NoPreShipCompatShims, NoPrematureCaching, RequireMinPortImplementations(u8), RequireBoundedIo,
@@ -470,8 +486,8 @@
-### 8.3 Worktree Anchors, Demotion & Phase-Aware Sweeper
-* **Branch-Safe Phase Anchors:** `promote` records `phase_anchors.<PhaseId>: <git_HEAD_sha>` directly inside `domains/<dom>/manifest.yaml` before bumping `phase`, eliminating cross-branch global tag collisions.
-* **Phase-Aware Sweeper (`sweep`):** Inspects working tree diffs against the base commit SHA. Captures `pre_blake3` hashes and target paths into `AuditEvent.artifacts` (`ocsf_class_uid: 1001`) before reverting untracked debris, out-of-scope edits, and `write_rules` violations, and prunes `target/agent-*` session caches exceeding `ttl_hours`.
+### 8.3 Worktree Anchors, Demotion & Non-Destructive Sweeper
+* **Branch-Safe Phase Anchors:** `promote` records `phase_anchors.<PhaseId>: <git_HEAD_sha>` directly inside `domains/<dom>/manifest.yaml` before bumping `phase`, eliminating cross-branch global tag collisions.
+* **Non-Destructive Quarantine Sweeper (`sweep`):** Inspects working tree diffs against the base commit SHA. Captures `pre_blake3` hashes and moves violating, untracked, or out-of-scope files atomically into `.lasagna/quarantine/<timestamp>/` rather than deleting or hard-reverting them. Emits an audit event containing the quarantine manifest; files can be inspected or restored via `lasagna sweep --restore <quarantine-id>`.
 
 ---
 
@@ -518,6 +534,7 @@
 | Phase | Approval | Permitted Layer Mutability | Enforced `AstRuleKind` & Lexical Rules | Quarantine / `apps/*` | L4 Compiler & L5 Test Gates |
 |---|---|---|---|---|---|
+| **`P-Spike`** | `Agent` | Unrestricted within target slice/domain | Zero AST rules; rapid exploratory discovery | Upstream N/A; `apps/*` `Forbidden` | L1–L2 only |
 | **`P0`** | `Agent` | `manifest.yaml`, `AGENT.md`; code locked | Acyclic `depends_on`; unique namespace declarations; zero code; no compat shims | Upstream N/A; `apps/*` `Forbidden` | L1–L2 only |
 | **`P1`** | `Agent` | `contracts/<dom>/*`; domain code locked | `NoFunctionBodies`, `NoBranchingOrDefaults`, `NoUntypedEscapeHatches`, `NoLossyPrimitives` | Upstream $\ge P1$; `apps/*` `Forbidden` | L4 typechecks `contracts/` |
```

---
All 3 parts delivered. Fully reconciled: North Star axiom, empirical falsification protocol, non-destructive quarantine, granular contract topologies, cognitive complexity $\le 8$, context compile self-validation, anti-Goodhart rules, and phase-bound audit fail-closed policies.



