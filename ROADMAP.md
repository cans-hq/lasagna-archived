# `lasagna-cli` Roadmap — Post-v1.0 High-ROI Upgrades

**Baseline:** `lasagna-cli.architecture.md` (v1.0-draft)  
**Mandate:** Cut agent token waste, eliminate post-hoc `sweep` churn, and remove brownfield adoption friction without breaking `< 35ms` L0–L2 SLAs.

---

## Horizon 1: Zero-Waste Agent Loops (Pre-Write & Diff-Time)
*Stop catching agent mistakes after 4k tokens of bad code are already on disk.*

### H1.1 Pre-Write MCP Gate (`lasagna_check_import` / `lasagna_placement`)
* **Target:** `apps/mcp-server`, `plugins/rule-dag-purity/core`, `plugins/rule-topology/core`
* **Inspiration:** TangleGuard, Archprint
* **Change:** Add read-only pre-flight MCP tools:
  * `lasagna_check_import(src_unit, dst_specifier)` → returns `Allow | Deny(RuleId, fix_hint)` + whether edge creates a Tarjan SCC cycle or violates `owns_*` / `depends_on`.
  * `lasagna_placement(symbol_kind, domain)` → returns exact target layer (`flow/`, `core/`, `ports/`, `adapters/`) and naming pattern before file creation.
  * `lasagna_diff_edges(base_ref)` → returns **only** net-new `ImportEdge` deltas between `HEAD` and dirty worktree (`architecture_viewer` pattern).
* **Exit Gate:** Sub-`15ms` warm latency via cached `DomainGraph`.

### H1.2 Edit-Time Graph-Neighbor Hook (`lasagna enforce`)
* **Target:** `apps/cli`, `plugins/sync-harnesses`
* **Inspiration:** Crumbex (`enforce`), Groundrule (stop hook)
* **Change:** Add `lasagna enforce --file <path>` for Claude Code / Codex `PreToolUse` & `PostToolUse` hooks. When touching `contracts/**` or `ports/**`, injects 1-hop `DomainGraph` consumers, active `PhaseSpec.write_rules`, and `ContractEpochPin` blast radius in `< 200` BPE tokens.
* **Exit Gate:** Wired automatically by `plugins/sync-harnesses` hook templates.

### H1.3 Differential `ctx` Cache + Lockfile Shield + Output Compression
* **Target:** `plugins/ctx-bpe`, `platform/cache`, `domains/pipeline`
* **Inspiration:** Tokenjar, Headroom
* **Change:**
  * **Lockfile/Bundle Shield:** Intercept `Cargo.lock`, `package-lock.json`, `pnpm-lock.yaml`, `go.sum` inside `ctx` and MCP reads; emit surgical resolved-version deltas (`?query=<pkg>`) instead of raw lockfile dumps.
  * **Differential Session Cursor:** Track served `(path, blake3_hash)` per `ctx --cursor` session; return `[UNCHANGED: <hash>]` or minimal diff headers on repeat turns (guarded so tiny files never emit headers larger than raw content).
  * **L4/L5 Tool-Output Compressor:** Deduplicate repeated stack traces, compiler noise, and boilerplate from `tsc`/`cargo`/`pytest` stdout/stderr inside `CheckReport` and MCP payloads while preserving exact failing assertions and line spans.

### H1.4 Symbol-Level LSP Surgery in `lasagna-mcp`
* **Target:** `apps/mcp-server`, `contracts/plugin-abi` (`LanguagePlugin`)
* **Inspiration:** Serena
* **Change:** Add optional LSP-backed primitives (`find_symbol`, `find_referencing_symbols`) to `LanguagePlugin` and expose via `lasagna-mcp` so agents fetch one `ports/` trait and its 3 callers instead of pulling a 12k-token domain slice.

---

## Horizon 2: Frictionless Brownfield Onboarding
*Kill manual YAML authoring and false-positive zombie failures on real repos.*

### H2.1 Statistical Rule Inference & Review Inbox (`init --infer`)
* **Target:** `plugins/cmd-scaffolder`, `plugins/rule-topology`
* **Inspiration:** Archprint (Wilson score inference), Crumbex (Louvain clustering), Groundrule (`scan`)
* **Change:**
  * Run Louvain community detection on the parse-once `ImportEdge` graph during `lasagna init` on unstructured monoliths (`src/**`) to propose candidate `domain add` splits instead of dumping everything into `legacy_paths`.
  * Score candidate `forbidden_targets` with Wilson lower-bound confidence (e.g., *"98% of `routes/` avoid `db/` directly — 3 exceptions"*), writing proposals to `.lasagna/inferred.yaml` and seeding `.lasagna/baseline.json` automatically.

### H2.2 Config Migration (`lasagna init --migrate`) & Native Export (`lasagna export`)
* **Target:** `plugins/cmd-scaffolder`, `plugins/rule-topology`
* **Inspiration:** Fallow (`migrate`), Skif (`migrate`), Archprint (`eject`)
* **Change:**
  * **`--migrate`:** Import existing `.dependency-cruiser.js`, `knip.json`, `tach.toml`, `arch-lint.toml`, `.importlinter`, or `go-arch-lint.yml` into `lasagna.yaml` + `legacy_paths`.
  * **`lasagna export --native`:** Compile `lasagna.yaml` boundary rules back out to native `dependency-cruiser`, `import-linter`, `go-arch-lint`, or `ArchUnit` configs. Removes vendor lock-in objection.

### H2.3 Framework Entrypoint Sniffing & Route-to-Handler Graph
* **Target:** `plugins/lang-*`, `plugins/rule-dag-purity`
* **Inspiration:** Fallow (framework config plugins), Codebase-memory-mcp
* **Change:** Statically parse `next.config.*`, `vite.config.*`, `playwright.config.*`, `Cargo.toml` `[[bin]]`, and framework route decorators (`Axum`, `FastAPI`, `NestJS`, `Gin`, `Spring`) to auto-seed `reachability.extra_production_roots` and cross-check `manifest.owns_routes` without false `RESIDUAL_ZOMBIE_FILE` alerts.

### H2.4 Auto-Shrinking Baseline & Stale Pragma Guillotine
* **Target:** `plugins/rule-topology`, `domains/pipeline`
* **Inspiration:** Skif (auto-ratchet), Fallow (stale suppression check)
* **Change:**
  * Automatically prune resolved entries from `.lasagna/baseline.json` on every green `lasagna check` (no manual `--prune-baseline` ceremony needed unless shrinking frozen `P3+` debt intentionally).
  * Flag `// lasagna-ignore` pragmas that no longer suppress any actual violation (`STALE_PRAGMA`, Exit `4`).

---

## Horizon 3: Deep Semantic, Data-Ownership & Doc Gates
*Catch what local tree-sitter CST queries miss.*

### H3.1 L4 Semantic Reflection Predicates & Handler Isolation
* **Target:** `contracts/plugin-abi` (`LanguagePlugin::evaluate_semantics`), `plugins/lang-*`, `plugins/rule-dag-purity`
* **Inspiration:** ArchUnit, NetArchTest / Roslyn, `lintkit/archcheck`
* **Change:**
  * Extend L4 semantic evaluation to enforce cross-file type predicates: *"all `impl Repository` / `IRepository` types must reside in `adapters/`"*, *"ORM entities must match `owns_tables`"*, *"value objects in `core/` must be immutable"*.
  * Add **Handler Isolation** rule (`rule-dag-purity/isolate-handlers`): `apps/*/routes/*` and MCP tool handlers cannot import sibling handlers directly—communication goes strictly through `domains/*` or `contracts/*`.

### H3.2 Immutable ADR Hash-Locking
* **Target:** `domains/containment`, `plugins/rule-topology`, `contracts/kernel-ir`
* **Inspiration:** Polylint `adrlint` (`adrlint.lock`)
* **Change:** Optional `containment.adr_locks: ["docs/adr/**"]` pinning SHA-256 hashes of `Status: Accepted` ADRs inside `lasagna.lock`. Agent edits to accepted architectural records abort at L0 (`HARD_LOCK_TAMPER`, Exit `6`) unless unlocked via `--sign --reason`.

### H3.3 Production Coverage Sidecar for `P4` Reachability
* **Target:** `plugins/rule-dag-purity`, `contracts/kernel-ir`
* **Inspiration:** Fallow (`fallow-cov-protocol`)
* **Change:** Add optional `--coverage <cov.json>` input to L5 `require-reachability-bfs` so runtime/CI coverage profiles validate reflection-invoked or dynamically dispatched code paths in `P4` without blanket `legacy_paths` exemptions.

---

## Horizon 4: Pre-Execution Containment & Multi-IDE Sync
*Stop relying on post-hoc `sweep` when you can prevent the escape at `execve`.*

### H4.1 Scoped Agent Wrapper (`lasagna wrap -- <agent-cmd>`)
* **Target:** `apps/cli`, `domains/sandbox`, `domains/containment`
* **Inspiration:** `nolabs-ai/nono`, Capsid
* **Change:** Compile active `PhaseSpec.write_rules` + `--scope <domain>` directly into Landlock (Linux), Seatbelt (macOS), or Job Object (Windows) filesystem/network profiles + scoped credential-proxy tokens before spawning `claude` / `codex` / `opencode`. Turns containment from reactive `sweep` into kernel-enforced pre-execution isolation.

### H4.2 Scoped Multi-Harness Instruction Fan-Out
* **Target:** `plugins/sync-harnesses`
* **Inspiration:** Groundrule (`sync`), Geremmyas
* **Change:** Compile `lasagna.yaml` + `manifest.yaml` rules into native path-scoped harness files beyond `AGENTS.md`:
  * `.github/instructions/<unit>.instructions.md` (`applyTo` globs)
  * `.cursor/rules/<unit>.mdc`
  * `CLAUDE.md` + `AGENTS.md` fenced blocks
  * **Invariant:** Path-scoped rules load only when the agent opens that unit/layer, cutting baseline prompt bloat.

### H4.3 In-Process Test Macro & Session SDK (`lasagna-test`)
* **Target:** `apps/cli` (optional dev-helper crate/package)
* **Inspiration:** `ynishi/arch-lint` (`check!()`), ArchUnit
* **Change:** Ship thin native test bindings (`lasagna::check!()` in Rust, `lasagnaCheck()` in Vitest/Pytest/Go `testing`) so developers fail architecture invariants right inside `cargo test` / IDE test runners without invoking a separate CLI step.

---

## Priority Execution Order

| Phase | Items | Primary Metric Moved |
|---|---|---|
| **v1.1 (Agent Velocity)** | H1.1, H1.2, H1.3 | Cuts agent retry loops & token burn by 50–80% |
| **v1.2 (Adoption Wedge)** | H2.1, H2.2, H2.3, H2.4 | Drops brownfield `init` setup from days to `< 5 min` |
| **v1.3 (Semantic Rigor)** | H3.1, H3.2, H3.3, H1.4 | Closes CST blind spots (inheritance, ORM parity, ADR drift) |
| **v1.4 (Hard Containment)** | H4.1, H4.2, H4.3 | Zero-escape pre-execution sandbox + native IDE/test loop |