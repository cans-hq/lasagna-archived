# `lasagna-cli` Test & Scenario Plan

Executable specification for verifying `lasagna` and `lasagna-mcp` across spatial layers, temporal phases (`P0–P4`), confusion-matrix quadrants, and `§0.3` adversarial threat vectors.

---

## 1. Spatial & Temporal Placement Rules

* **Why `docs/examples/test-plan/`:** Covered by `topology.root_allowlist: ["docs/**"]`. Uses `test-plan/` and `scenarios.*.json` (never `tests/` or `*.test.*`) so it never triggers `PREMATURE_TESTS` during `P0–P2` bootstrap.
* **No static broken fixture repos:** All workspaces are generated programmatically at runtime in `tempfile` via `WorkspaceBuilder`.

| Crate / Path | Test Tier | Earliest Phase | Prohibited |
|---|---|---|---|
| `contracts/*/tests/` | Contract behavioral suites | `P3+` | `adapters/fakes/*`, skip attributes |
| `apps/*/tests/*.smoke.*` | CLI & MCP E2E binary suites | `P3+` | `adapters/fakes/*`, skip attributes |
| `plugins/*/tests/` | Unit, `proptest`, `insta` snapshots | `P3/P4` | Cross-plugin imports |
| `domains/*/tests/` | `*.unit.*`, `*.prop.*`, `*.integration.*` | `P4` only | Any test path/AST in `P0–P3` (`PREMATURE_DOMAIN_TESTS`) |
| `flow/`, `core/`, `ports/`, `adapters/` | — | Never | Inline `#[cfg(test)]` / `#[test]` (`TEST_IN_PRODUCTION_LAYER_FORBIDDEN`) |

---

## 2. Catalogue Layout

```text
docs/examples/test-plan/
├── README.md                    # This guide
├── catalogue.schema.json        # Strict JSON Schema (additionalProperties: false)
├── scenarios.pipeline.json      # L0–L6 rule coverage + exit precedence
├── scenarios.lifecycle.json     # P0–P4 gates, promote, demote, contract diff/pin
├── scenarios.cli-sink.json      # Scope, --output, pagination, SARIF, footer routing
├── scenarios.adversarial.json   # §0.3 Threat model (symlinks, tamper, hostile plugins)
├── scenarios.deslopify.json     # Anti-slop, anti-Goodhart, polyglot evasion corpus
└── deslopify-harness.json       # Completeness gate + test-slop bans + mutant kill-switches
