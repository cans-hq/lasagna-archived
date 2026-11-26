# LASAGNA CLI & TUI Screen Spec (`examples/screens/`)

> **Non-Governance Note:** Per `lasagna.whitepaper.md §2.2`, Markdown does not enforce invariants. Machine truth lives in `examples/screens/screen_dag_flow.json`, `contracts/kernel-ir` (`CheckReport`, `DiagnosticPage`), and the golden snapshot suite `platform/telemetry/tests/screen_parity.rs`, which renders every `.tty` fixture byte-for-byte from its typed report (`cargo test -p platform-telemetry --test screen_parity`).

---

## 1. Screen Registry

| `screen_id` | Command | Golden TTY Fixture | JSON Contract | Footer Required |
|---|---|---|---|---|
| `init.wizard` | `lasagna init` (TTY) | `lasagna-init.baseline.tty` | — (interactive) | No |
| `init.receipt` | `lasagna init --yes` / post-commit | `lasagna-init.frame2.tty`, `lasagna-init.fail.tty` | Summary envelope | Embedded (`L0–L6`) |
| `check.global` | `lasagna check` | `lasagna-check.tty`, `lasagna-check.nominal.tty`, `lasagna-check.early-wave.tty`, `lasagna-check.fail.tty`, `lasagna-check.precedence.tty` | `CheckReport` (`agent-json`) / `sarif` | **Yes** (`< 250` tokens) |
| `contract.codegen.report` | `lasagna contract codegen <id> --strict` | `lasagna-codegen.fail.tty` | `LasagnaAgentScreenEnvelope` | No |
| `ctx.pack` | `lasagna ctx <unit> [--budget]` | `lasagna-ctx.tty`, `lasagna-ctx.overflow.tty` | `LasagnaAgentScreenEnvelope` | No |
| `contract.diff.report` | `lasagna contract diff` | `lasagna-contract-diff.tty`, `lasagna-contract-diff.blast.tty` | `LasagnaAgentScreenEnvelope` | No |
| `promote.plan` / `receipt` | `lasagna promote` | `lasagna-promote.tty`, `lasagna-promote.blocked.tty`, `lasagna-promote.unsigned.tty` | `LasagnaAgentScreenEnvelope` | No |
| `demote.plan` | `lasagna demote` | `lasagna-demote.cascade.tty` | `LasagnaAgentScreenEnvelope` | No |
| `sweep.receipt` | `lasagna sweep` | `lasagna-sweep.tty`, `lasagna-sweep.tamper.tty` | `LasagnaAgentScreenEnvelope` | No |
| `plugin.list_doctor` | `lasagna plugin doctor` | `lasagna-plugin.doctor.fail.tty` | `LasagnaAgentScreenEnvelope` | No |

---

## 2. Six-Zone Anatomy (`check` TTY — Dense Bulk Grammar)

1. **Telemetry Header (2 lines):** `scope` · `branch @ sha` · `offline` · latency & cache % · `page X/Y` · `L0..L6` strip · `E/W` totals · `trace`.
2. **Phase Posture Strip:** `P0..P4` counts + `FAIL / DRIFT / OK` + frozen baseline debt count.
3. **Non-Nominal Unit Table:** Columns `UNIT · KIND · PH · STATE · E/W · LAYERS · STUB(A/X) · BPE% · DRT · LOCK`. Nominal units (`0E / 0W / 0 drift / <80% BPE`) collapse into `+N nominal hidden (--all to expand)`. Truncated at `--units-limit` (`12` default) with `--units --page <N>`.
4. **Cross-Phase Couplings & Quarantines:** Only degraded (`! ABI_PIN_MISMATCH`, `DIAMOND_CONFLICT`) or fake-bound (`~` + drop phase) edges.
5. **Clustered Diagnostics (`PHASE INVARIANTS & INTEGRITY VIOLATIONS`):** Sorted by exit precedence (`7 > 6 > 3 > 2 > 1 > 5 > 4 > 0`). Group repeated `(rule_id, exit/layer)` hits via `occurrences[]`: 1-line cluster header (`[N] E<exit>/L<layer> · <RULE_ID> (<count> hits) · fix: ...`) + dense 1-line-per-site sub-table + `[+K more · drill-down]`.
6. **Hygiene + Invariant `CheckStateFooter`:** Peak BPE hot files, pragma expiry pressure, baseline debt, dirty/tamper counts, followed by `EXIT <code> · <reason> · Next: ...`.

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

- **No Dead-End Screens:** Every blocked row, violation, and footer must provide an executable next command (`ctx`, `contract diff`, `promote`, `demote`, `--page 2`).
- **Phase Scope Integrity:** `lasagna check` screens assert 100% current-phase invariants. Target-phase lookahead belongs strictly to `lasagna promote --dry-run`.
- **Zero-LOC Rejection:** Empty file shells, `.gitkeep` sentinels, and unpopulated directories immediately trigger Layer 1 failures. Skeletons drop populated at `P2`.
- **Contract Purity & Published Anchors:** `contracts/*` screens enforce zero function bodies and pure wire ADTs/errors. Pre-ship contracts (`published_anchor: null`) are branch-mutable across `P1–P3` under L4 consumer compilation and become cryptographically locked upon `P4` promotion.
- **Footer Never Suppressed:** `reporting.state_footer: none` is rejected at L1 (`CONFIG_RELAXATION_DENIED`).
- **Out-of-Range Page:** `--page > total_pages` emits empty `items[]`, preserves `total_pages`, and warns on `stderr`.
- **Size Ceiling:** Reports exceeding `reporting.max_bytes` (`10 MiB`) truncate cleanly, mark `"truncated": true`, and emit `WARN` without changing pipeline exit precedence.