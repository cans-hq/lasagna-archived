# LASAGNA Executable Test Plan & Scenario Catalogue

Executable architectural specification, confusion-matrix test catalogue, and anti-slop verification harness for `lasagna` and `lasagna-mcp`.

---

## 1. Test Architecture & Tier Isolation

All test assets in the repository follow strict spatial and temporal bounds:

| Tier | Path | Purpose | Execution Engine | Earliest Phase |
|---|---|---|---|---|
| **Spec & Fixture Catalog** | `docs/test-plan/` | Relational source of truth: schema, base hulls, scenarios | `just test-plan-lint` / `catalogue.smoke.rs` | `P0` |
| **E2E Binary Smoke** | `apps/*/tests/*.smoke.*` | Binary verification of CLI, MCP, and external plugins | Real compiled binary in isolated `TempDir` | `P3+` |
| **Behavioral Contracts** | `contracts/*/tests/` | Consumer-verified behavioral suites for shared ABIs | Real compiled binary; zero fakes/doubles | `P3+` |
| **Unit & Property Tests** | `<unit>/tests/` | Pure algorithmic and AST transforms | In-process Rayon parser / memory store | `P4` (`domains/*`, `plugins/*`) |

*Production and Flow Prohibition:* Test paths and inline `#[test]` / `#[cfg(test)]` attributes are strictly forbidden inside `flow/`, `core/`, `ports/`, and `adapters/` (`TEST_IN_PRODUCTION_LAYER_FORBIDDEN`, Exit 3).

---

## 2. File Organization

```text
docs/test-plan/
├── README.md               # Architecture and execution protocol
├── INDEX.md                # Auto-generated human ledger (generated via `just test-plan-index`)
├── catalogue.schema.json   # Machine schema for scenario definitions
├── fixtures.json           # Canonical base hulls (p1_empty_contract, p2_flow_stubbed, etc.)
├── harness.json            # Completeness gates, mutant kill-switches, test-slop bans
└── scenarios/
    ├── rules.json          # L1-L3 AST purity, anti-slop, Goodhart evasion, anti-N+1
    ├── pipeline.json       # L0-L6 pipeline stages, exit precedence, baseline ratchets
    ├── lifecycle.json      # P0-P4 state transitions, sequential promote gates, diff/pin
    ├── cli.json            # CLI scope resolution, pagination clamping, report sinks, ctx
    └── adversarial.json    # §0.3 Threat vectors (symlinks, tamper, hostile plugins)
```

---

## 3. ID Naming Law & Relational Coupling

All scenarios must declare an immutable ID conforming to:
```text
SCN-<AREA>-<QUADRANT>-<LANG>-<NNN>
```
* **AREA:** `RULE` (Purity/AST), `PIPE` (Pipeline/L0-L6), `LIFE` (Lifecycle/Promote/Demote), `CLI` (Sink/Output/Ctx/MCP), `ADV` (Threat Model/Security).
* **QUADRANT:** `TP` (True Positive), `TN` (True Negative), `FP` (False Positive Guard), `FN` (False Negative Evasion).
* **LANG:** `RS` (Rust), `TS` (TypeScript), `GO` (Go), `PY` (Python), `POLY` (Polyglot), `AG` (Language-Agnostic).
* **NNN:** Deterministic 3-digit zero-padded index.

Every scenario references a base hull from `fixtures.json` and declares isolated AST or working tree `mutations`, evaluated across sequential `steps` containing exact `invoke` arguments and `expected` exit codes, rule IDs, and footer statuses.

---

## 4. Verification & Generation Tooling

* **Lint Scenario Data:** `just test-plan-lint` validates JSON Schema adherence, asserts rule IDs match active plugins, and runs syntax parsers over embedded mutation snippets.
* **Generate Human Ledger:** `just test-plan-index` compiles all `scenarios/*.json` files into `INDEX.md`.
