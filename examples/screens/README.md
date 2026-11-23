# LASAGNA CLI & TUI Screen Spec (`examples/screens/`)

> **Non-Governance Note:** Per `lasagna.whitepaper.md §2.2`, Markdown does not enforce invariants. Machine truth lives in `examples/screens/screen_dag_flow.json`, `contracts/kernel-ir` (`CheckReport`, `DiagnosticPage`), and `insta` golden snapshot tests.

---

## 1. Screen Registry

| `screen_id` | Command | Golden TTY Fixture | JSON Contract | Footer Required |
|---|---|---|---|---|
| `init.wizard` | `lasagna init` (TTY) | `lasagna-init.baseline.tty` | — (interactive) | No |
| `init.receipt` | `lasagna init --yes` / post-commit | `lasagna-init.frame2.tty`, `lasagna-init.fail.tty` | Summary envelope | Embedded (`L0–L6`) |
| `check.global` | `lasagna check` | `lasagna-check.tty`, `lasagna-check.fail.tty`, `lasagna-check.precedence.tty` | `CheckReport` (`agent-json`) / `sarif` | **Yes** (`< 250` tokens) |
| `ci.global` | `lasagna ci --strict` | `lasagna-ci.fail.tty` | `CheckReport` (`agent-json`) / `sarif` | **Yes** (`< 250` tokens) |
| `codegen.report` | `lasagna codegen <id> --strict` | `lasagna-codegen.fail.tty` | `LasagnaAgentScreenEnvelope` | No |
| `baseline.report` | `lasagna baseline init\|prune` | `lasagna-baseline.fail.tty` | `LasagnaAgentScreenEnvelope` | No |
| `ctx.slice` | `lasagna ctx <unit>` | `lasagna-ctx.tty`, `lasagna-ctx.overflow.tty` | `LasagnaAgentScreenEnvelope` | No |
| `bloat.report` | `lasagna bloat` | `lasagna-bloat.tty`, `lasagna-bloat.fail.tty` | `LasagnaAgentScreenEnvelope` | No |
| `contract_diff.report` | `lasagna contract-diff` | `lasagna-contract-diff.tty`, `lasagna-contract-diff.blast.tty` | `LasagnaAgentScreenEnvelope` | No |
| `promote.plan` / `receipt` | `lasagna promote` | `lasagna-promote.tty`, `lasagna-promote.blocked.tty`, `lasagna-promote.unsigned.tty` | `LasagnaAgentScreenEnvelope` | No |
| `demote.plan` | `lasagna demote` | `lasagna-demote.cascade.tty` | `LasagnaAgentScreenEnvelope` | No |
| `sweep.receipt` | `lasagna sweep` | `lasagna-sweep.tty`, `lasagna-sweep.tamper.tty` | `LasagnaAgentScreenEnvelope` | No |
| `audit.verify` | `lasagna audit verify` | `lasagna-audit.fail.tty` | `LasagnaAgentScreenEnvelope` | No |
| `plugin.list_doctor` | `lasagna plugin doctor` | `lasagna-plugin.doctor.fail.tty` | `LasagnaAgentScreenEnvelope` | No |

---

## 2. Six-Zone Anatomy (`check` / `ci` TTY)

Every verification screen renders top-to-bottom in strict priority order:

1. **Telemetry Header (2 lines)**  
   `scope` · `branch @ sha` · `offline` · latency & cache % · `L0..L6` health strip · `trace` ID.
2. **Phase Posture Strip**  
   Aggregate counts (`P0..P7`) + `Complete`, `Incomplete`, `Drift`.
3. **Unit Phase Completion Table**  
   Columns: `UNIT` · `PARITY` · `PHASE` · `STATUS` · `LAYER HEALTH` · `BOUNDARY LOCKS` · `STUBS (ALLOW/BAD)` · `DRILL-DOWN`.
4. **Cross-Phase Couplings & Quarantines**  
   Explicit `ABI_PIN_MISMATCH` (`!`) and active `adapters/fakes/*` bindings (`~` + drop phase).
5. **Paginated Diagnostics (`PHASE INVARIANTS & INTEGRITY VIOLATIONS`)**  
   Sorted by exit-code precedence (`7 > 6 > 3 > 2 > 1 > 5 > 4 > 0`). Format per item:  
   `N. [<PHASE> · <RULE_ID> · E<exit>/L<layer>]` → `file:line:col (unit@phase)` → summary → `fix: <executable command/hint>`.
6. **Hygiene + Invariant `CheckStateFooter`**  
   Token warnings (`>= 80%`), active pragmas, baseline debt, dirty count, lock status, followed by `EXIT <code> · <reason> · Next: ...`.

---

## 3. Glyph & Status Grammar (Frozen)

| Glyph | Meaning | Used In |
|---|---|---|
| `✓` | Stage passed (`Pass`) | `L0–L6` header strip |
| `!` | Stage warning (`Warn`) or pin drift | `L0–L6` strip, couplings |
| `✗` | Stage failed (`Fail`) | `L0–L6` strip |
| `·` | Stage skipped (`Skip`) | `L0–L6` strip |
| `✔` | Committed atomic mutation | `init.receipt` |
| `~` | Quarantined fake active | Cross-phase couplings |
| `──▶` | Transition edge / coupling target | Couplings, `promote` screens |

---

## 4. Interactive TUI Rules (`lasagna init`)

- **Preview Before Mutate:** Split-pane UI pairs selectors (left) with `LIVE REPO PREVIEW` + `BUDGET & RULES` (right) before touching disk.
- **Reproducible Headless Output:** Completing the TUI **must** print the exact equivalent non-interactive `lasagna init ...` CLI invocation (`lasagna-init.frame2.tty`).
- **Immediate Day-1 Verification:** Post-commit screen must run `lasagna check` and display `L0..L6` status + `Exit 0`.

---

## 5. Orthogonal Axes & Degradation Matrix

Scope (`--scope`), pruning (`--base`), format (`--format`), sink (`--output`), and window (`--page`/`--limit`) never implicitly alter each other.

| Mode / Flags | Output Rendering | Pagination (`default: 50`, `max: 500`) | `CheckStateFooter` |
|---|---|---|---|
| Attached TTY (`--format tty`) | Aligned tables, glyphs, ANSI | Active (`Page X of Y`) | `stdout` |
| Piped / Non-TTY (`--yes`) | Headless / plain text, no TUI | Active | `stdout` |
| `--output <file>` | ANSI stripped, atomic write (`tmp → fsync → rename`) | **Bypassed** (`bypass_on_file_output: true`, warns if `--page`/`--limit` passed) | **`stderr`** (keeps file artifact pure) |
| `--format agent-json` | Structured envelope + typed `actions[]` | Active (`DiagnosticPage` + cursor/next argv) | Embedded `footer` (+ `stderr` if file sink) |
| `--format sarif` | SARIF 2.1.0 (`CWE`, `SOC2`, `ISO27001`) | **Bypassed** (`bypass_for_sarif: true`, warns if `--page`/`--limit` passed) | **`stderr`** (always preserved) |

---

## 6. Hard UI/UX Invariants

- **No Dead-End Screens:** Every blocked row, violation, and footer must provide an executable next command (`ctx`, `contract-diff`, `promote`, `demote`, `--page 2`).
- **Phase Scope Integrity:** `lasagna check` screens assert 100% current-phase invariants. Target-phase lookahead belongs strictly to `lasagna promote --dry-run`.
- **Zero-LOC Rejection:** Empty file shells, `.gitkeep` sentinels, and unpopulated directories immediately trigger Layer 1 failures. Skeletons drop populated at `P2`.
- **Contract Purity:** `contracts/*` screens enforce zero function bodies, pure wire ADTs/errors, and locked mutation policies at `P3+`.
- **Footer Never Suppressed:** `reporting.state_footer: none` is rejected at L1 (`CONFIG_RELAXATION_DENIED`).
- **Out-of-Range Page:** `--page > total_pages` emits empty `items[]`, preserves `total_pages`, and warns on `stderr`.
- **Size Ceiling:** Reports exceeding `reporting.max_bytes` (`10 MiB`) truncate cleanly, mark `"truncated": true`, and emit `WARN` without changing pipeline exit precedence.