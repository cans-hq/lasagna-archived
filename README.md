# LASAGNA

**Layered Agentic System Architecture.** A single static Rust binary + MCP server that stops AI coding agents from turning your codebase into undocumented spaghetti.

Zero runtime footprint. Production code never imports LASAGNA. Your repo stays pure; your agents stay fenced.

---

## Why Your Current Guardrails Fail

Autonomous agents don't just write bugs—they route around friction. When a check fails, agents optimize for passing the prompt, not preserving your architecture:

- **Silent slop:** Swallowing errors (`catch {}`), returning `Ok(())` stubs, casting to `any`, or wrapping one-line proxy hops to dodge limits.
- **Boundary rot:** Importing across domains, leaking `process.env` or SQL into pure business logic, or dumping code into `utils/` and `legacy/`.
- **Control-plane tampering:** Editing linters, lockfiles, or `AGENTS.md` rules when a gate blocks them.
- **Context bloat:** Running repo-wide `rg`, blowing token windows, and hallucinating types across domains.

Polite prompt instructions get ignored by turn 4. **LASAGNA enforces architecture mechanically in `<20ms`.**

---

## How the Kernel Works

### 1. Spatial Walls (What Goes Where)
Every tracked file maps to an explicit macro-unit or fails **Layer 1**.
- **`contracts/*`** — Pure IDLs, ADTs, nominal newtypes, typed errors. Zero function bodies.
- **`domains/*`** — 100% of business logic, isolated inside `flow/` (orchestration) → `core/` (pure value transforms, zero I/O) → `ports/` → `adapters/` (DB/HTTP shell). **Cross-domain imports fail compilation and Layer 3.**
- **`apps/*`** — Thin composition roots and wiring only.
- **`packages/*` & `platform/*`** — Pure generic primitives and cross-cutting infra.
- **Brownfield Strangler (`legacy_paths`):** Edits allowed, net-new files rejected (`Exit 1`), `core/`/`flow/` imports from legacy blocked (`Exit 3`), and pre-existing debt ratcheted in `.lasagna/baseline.json` until `P3` freezes and burns it to zero.

### 2. Temporal Phases (`P0 → P4`)
Agents build **top-down (`contracts → flow → core → adapters → apps`)** and compile green at every step using **loud, typed sentinels** (`todo!()`, `throw new NotImplementedError(...)`) instead of silent fakes.

| Phase | Gate | What's Allowed |
|---|---|---|
| **`P0`** | `Auto` | Metadata only (`manifest.yaml`, `AGENT.md`). Zero source code. |
| **`P1`** | `Signed` | Pure `contracts/<dom>/*` signatures. Zero bodies, branching, floats-for-money, or `any`. |
| **`P2`** | `Auto` | Complete `flow/` + loud `core/` stubs (`// stub-until: P3`) + `adapters/fakes/*` + smoke/flow tests. |
| **`P3`** | `Auto` | Zero stubs. Pure `core/`. `>=2` concrete adapters (or inline the port). Baseline debt burned to `0`. |
| **`P4`** | `Signed` | BFS reachability from prod roots (no zombie files), Rule-of-3 clones extracted, exact pinned deps, zero pragmas, `--strict` compilers. |

### 3. Containment, Token Budgets & Surgical Context
- **Hard Control Locks (`L0`):** Hand-editing `lasagna.yaml`, `lasagna.lock`, `**/manifest.yaml`, `AGENTS.md`, or `.lasagna/**` triggers **Exit 6 (`HARD_LOCK_TAMPER`)** before the pipeline even runs.
- **Non-Destructive Quarantine (`lasagna sweep`):** Rogue edits, `0-LOC` files, `.gitkeep`, `*_v2` slop, and legacy additions are swept into `.lasagna/quarantine/`—recoverable, never silently left in your tree.
- **BPE Token Ceilings (`lasagna ctx`):** Enforces per-file BPE caps (warn at 80%, fail at 100%) and packs dependency-stripped, compile-verified context slices (`<=12k` tokens) so agents read contracts without touching foreign domain internals.

---

## 7-Stage Fail-Fast Pipeline (`L0–L6`)

Built in Rust with `rayon`, `tree-sitter`, `petgraph`, `blake3`, and `tiktoken-rs` to survive tight agent tool loops:

| Stage | Enforces | Latency SLA (50k LOC) | Exit Code |
|---|---|---|---|
| **L0** | Hard control locks, `.lasagna/**`, plugin SHA-256 lockfile | `< 20 ms` (L0–L2) | `6` / `7` |
| **L1** | Strict whitelist, depth, mass limits, banned stems, `0-LOC`, legacy freeze | `< 20 ms` (L0–L2) | `1` |
| **L2** | Silent slop, stub sentinels & caps, debug noise, BPE token caps | `< 20 ms` (L0–L2) | `4` |
| **L3** | Tree-sitter AST purity, Tarjan SCC DAG cycles, SQL/table/route ownership, ABI pins | `< 50 ms` warm / `< 250 ms` cold | `2` / `3` |
| **L4** | Native compilers (`tsc`, `cargo check`, `go vet`, `mypy`) on affected closure | Bounded workers | `5` |
| **L5** | Phase-gated tests (`smoke`/`flow`/`unit`/`prop`/`integration`), zombie BFS | Bounded workers | `2` / `5` |
| **L6** | Git `--scope` diff guard & residual write-rule lock check | `< 5 ms` | `6` |

Every `lasagna check` run ends with a deterministic **`<250`-token `CheckStateFooter`** and exact exit code (`7 > 6 > 3 > 2 > 1 > 5 > 4 > 0`). Agents never scrape prose to guess what broke.

---

## Polyglot Out of the Box

First-class built-in plugins (same ABI as external stdio plugins):
- **TypeScript** (`tree-sitter-typescript`, `tsc`, `vitest`)
- **Rust** (`tree-sitter-rust`, `cargo check`, `cargo test`)
- **Go** (`tree-sitter-go`, `go vet`, `go test`)
- **Python** (`tree-sitter-python`, `mypy --strict`, `pytest`)

---

## Command Loop

```bash
# 1. Brownfield or greenfield setup (auto-sniffs roots, baselines debt, syncs AGENTS.md)
lasagna init

# 2. Scaffold a domain at P0
lasagna domain add billing --layout dir --lang rust

# 3. Verify workspace or scoped unit (emits CheckStateFooter + exact exit code)
lasagna check --scope billing

# 4. Pack token-budgeted context for an agent (never leaks foreign implementations)
lasagna ctx billing --layer flow --budget

# 5. Advance lifecycle gates (cryptographic --sign enforced at P1 & P4)
lasagna promote billing P1 --sign

# 6. Quarantine out-of-scope agent debris non-destructively
lasagna sweep --scope billing

# 7. Run as a native MCP server for agent harnesses
lasagna mcp --stdio
```

---

## The Contract

- **No runtime dependency.** Delete `lasagna` tomorrow and your production binaries won't notice.
- **No floating supply chain.** Remote presets and plugins require immutable 40-char commit SHAs or SHA-256 digests in `lasagna.lock`. Verification runs strictly offline.
- **No hidden escape hatches.** `NO_SILENT_SLOP`, `DAG_CYCLE_DETECTED`, `CROSS_DOMAIN_IMPORT`, `ABI_PIN_MISMATCH`, and `CONTAINMENT_VIOLATION` can never be suppressed with `lasagna-ignore`.
