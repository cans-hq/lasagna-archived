# LASAGNA CLI & TUI Screen Spec (`examples/screens/`)

> **Non-Governance Note:** Per `lasagna.whitepaper.md §2.2`, Markdown does not enforce invariants. Machine truth lives in `examples/screens/screen_dag_flow.json`, `contracts/kernel-ir` (`CheckReport`, `DiagnosticPage`), and `insta` golden snapshot tests.

---

## 1. Screen Registry

| `screen_id` | Command | Golden TTY Fixture | JSON Contract | Footer Required |
|---|---|---|---|---|
| `init.wizard` | `lasagna init` (TTY) | `lasagna-init.baseline.tty` | — (interactive) | No |
| `init.receipt` | `lasagna init --yes` / post-commit | `lasagna-init.frame2.tty` | Summary envelope | Embedded (`L0–L6`) |
| `check.global` | `lasagna check` / `lasagna ci` | `lasagna-check.tty` | `CheckReport` (`agent-json`) / `sarif` | **Yes** (`< 250` tokens) |

---

## 2. Six-Zone Anatomy (`check` / `ci` TTY)

Every verification screen renders top-to-bottom in strict priority order:

1. **Telemetry Header (2 lines)**  
   `scope` · `branch @ sha` · `offline` · latency & cache % · `L0..L6` health strip · isolation `target/agent-<session>` · `trace` ID.
2. **Phase Posture Strip**  
   Aggregate counts (`P0..P7`) + `Promotable`, `Blocked`, `Clean`.
3. **Unit Phase & Gate Readiness Table**  
   Columns: `UNIT` · `PHASE (NEXT)` · `GATE STATUS` · `WRITABLE NOW` · `LOCKED / QUARANTINED` · `STUBS (CUR/NEXT)` · `DRILL-DOWN`.
4. **Cross-Phase Couplings & Quarantines**  
   Explicit `ABI_PIN_MISMATCH` (`!`) and active `adapters/fakes/*` bindings (`~` + drop phase).
5. **Paginated Diagnostics (`PHASE VIOLATIONS & GATE BLOCKERS`)**  
   Sorted by exit-code precedence (`7 > 6 > 3 > 2 > 1 > 5 > 4 > 0`). Format per item:  
   `N. [<PHASE> · <RULE_ID> · E<exit>/L<layer>]` → `file:line:col (unit@phase)` → summary → `fix: <executable command/hint>`.
6. **Hygiene + Invariant `CheckStateFooter`**  
   Token warnings (`>= 80%`), expiring pragmas, baseline debt, dirty count, lock status, followed by `EXIT <code> · <reason> · Next: ...`.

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
| `──▶` | Next phase / dependency edge | Unit table, couplings |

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
- **Footer Never Suppressed:** `reporting.state_footer: none` is rejected at L1 (`CONFIG_RELAXATION_DENIED`).
- **Out-of-Range Page:** `--page > total_pages` emits empty `items[]`, preserves `total_pages`, and warns on `stderr`.
- **Size Ceiling:** Reports exceeding `reporting.max_bytes` (`10 MiB`) truncate cleanly, mark `"truncated": true`, and emit `WARN` without changing pipeline exit precedence.