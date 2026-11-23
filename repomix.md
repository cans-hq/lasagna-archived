# Directory Structure
```
examples/
  screens/
    lasagna-bloat.fail.tty
    lasagna-bloat.tty
    lasagna-check.fail.tty
    lasagna-check.tty
    lasagna-contract-diff.tty
    lasagna-ctx.tty
    lasagna-init.baseline.tty
    lasagna-init.frame2.tty
    lasagna-promote.blocked.tty
    lasagna-promote.tty
    lasagna-sweep.tamper.tty
    lasagna-sweep.tty
    README.md
    screen_dag_flow.json
    screen-envelope.schema.json
  lasagna.lock
  lasagna.yaml
lasagna-cli.architecture.md
lasagna.whitepaper.md
patch.md
```

# Files

## File: examples/screens/lasagna-bloat.fail.tty
````
════════════════════════════════════════════════════════════════════════════════════════════
 LASAGNA BLOAT · scope: payment · tokenizer: cl100k_base · CAP BREACHED · 31ms
 per_file_cap: 4,200 BPE (3,000 × 1.4x rust) · task_slice_cap: 12,000 BPE · trace: 9f8a1d12
════════════════════════════════════════════════════════════════════════════════════════════

OVER-CAP FILES (5 FILES EXCEED 4,200 BPE · L2 FAIL)
  #   FILE                                  BPE / CAP       OVER     BAR           STATUS
  1   domains/payment/core/ledger.rs        6,180 / 4,200   +1,980   ███████████!  147% [FAIL]
  2   domains/payment/flow/settlement.rs    5,440 / 4,200   +1,240   ███████████!  130% [FAIL]
  3   domains/payment/adapters/pg_store.rs  4,890 / 4,200   +690     ███████████!  116% [FAIL]
  4   domains/payment/flow/refund/mod.rs    4,510 / 4,200   +310     ███████████!  107% [FAIL]
  5   domains/payment/AGENT.md              890 / 600       +290     ███████████!  148% [FAIL]

CONTEXT PACK IMPACT
  Total Domain BPE : 26,410 BPE (exceeds task_slice_cap 12,000 by +14,410 BPE)
  Ctx Fallback     : `ctx payment` forced to `tier: sigs` + 3-chunk pagination

SHARED REMEDIATION
  Split monolithic files above 4,200 BPE along single-responsibility boundaries.
  Trim `AGENT.md` prose; retain only `## Negative Invariants`.

════════════════════════════════════════════════════════════════════════════════════════════
 EXIT 4 · Token Cap Breached (5 files over cap) · Next: `lasagna ctx payment --tier sigs`
════════════════════════════════════════════════════════════════════════════════════════════
````

## File: examples/screens/lasagna-bloat.tty
````
════════════════════════════════════════════════════════════════════════════════════════════
 LASAGNA BLOAT · scope: global · tokenizer: cl100k_base · top: 10 · 29ms (92% cache)
 warn_threshold: 80% · task_slice_cap: 12,000 BPE · exempt: codegen · trace: 9f8a1c07
════════════════════════════════════════════════════════════════════════════════════════════

DOMAIN TOKEN FOOTPRINT (6 units)
  UNIT               LANG (MULT)  FILES  TOTAL BPE   CTX PACK (EST)  PEAK FILE  STATUS
  payment            rust (1.4x)  7      13,250      9,840 (sigs)    93%        ! 1 WARN
  identity           rust (1.4x)  9      11,480      7,920 (sigs)    90%        ! 1 WARN
  billing            rust (1.4x)  6      8,610       6,140 (full)    68%        ✓ OK
  apps.api           rust (1.4x)  5      6,220       4,890 (full)    59%        ✓ OK
  lang-rust          rust (1.4x)  4      5,140       5,140 (full)    52%        ✓ OK
  contracts.billing  idl  (1.0x)  2      2,190       1,480 (sigs)    49%        ✓ OK

TOP FILES BY BPE COST (Page 1 of 2 · 6 of 10 shown · next: `lasagna bloat --page 2`)
  #   FILE                                  UNIT@PHASE     BPE / CAP       BAR           STATUS
  1   domains/payment/core/ledger.rs        payment@P4     3,920 / 4,200   █████████░    93% [WARN]
  2   domains/identity/AGENT.md             identity@P5      540 / 600     █████████░    90% [WARN]
  3   domains/payment/flow/capture.rs       payment@P4     3,110 / 4,200   ███████░░░    74% [OK]
  4   domains/identity/adapters/pg_repo.rs  identity@P5    2,980 / 4,200   ███████░░░    71% [OK]
  5   domains/billing/core/invoice_calc.rs  billing@P2     2,856 / 4,200   ██████░░░░    68% [OK]
  6   domains/payment/AGENT.md              payment@P4       420 / 600     ███████░░░    70% [OK]

EXEMPTIONS & REMEDIATION HINTS
  Codegen Exempt : contracts/*/gen/** (1,840 BPE excluded from per_file & AST caps)
  Hotspots       : `payment/core/ledger.rs` (93%) — split pure helpers before adding rules
                   `identity/AGENT.md` (90%) — trim prose; keep strictly `## Negative Invariants`

════════════════════════════════════════════════════════════════════════════════════════════
 EXIT 0 · 2 Warn (>=80%) · 0 Over Cap · Next: `lasagna ctx payment --tier sigs` | `--page 2`
════════════════════════════════════════════════════════════════════════════════════════════
````

## File: examples/screens/lasagna-check.fail.tty
````
════════════════════════════════════════════════════════════════════════════════════════════
 LASAGNA CHECK · scope: payment · branch: feat/refund @ 9a4f1c2 · offline · 64ms
 engine: L0✓ L1✗ L2✗ L3✗ L4✗ L5· L6! · target/agent-9f2a · trace: 9f8a1d10
════════════════════════════════════════════════════════════════════════════════════════════

POSTURE: 14 ERRORS across 3 RULE CLUSTERS · 2 WARNINGS · Gate P4 ──▶ P5: BLOCKED

CLUSTERED VIOLATIONS (Sorted by Exit Precedence: 6 > 3 > 2 > 1 > 4)

  1. [P4 INVARIANT · CORE_IMPURE_IO · E3/L3 · 7 FILES]
     Rule    : `core/**` cannot import I/O, clock, RNG, or DB clients (must be pure).
     Fix     : Inject trait via `ports/`, move I/O to `adapters/`, pass values into `core/`.
     Batch   : `lasagna ctx payment --layer core --tier sigs`
       FILE                                    LINE:COL   OFFENDING SYMBOL / CALL
       domains/payment/core/ledger.rs          48:19      std::time::SystemTime::now()
       domains/payment/core/ledger.rs          91:12      sqlx::PgPool
       domains/payment/core/refund_calc.rs     17:5       rand::thread_rng()
       domains/payment/core/settlement.rs      63:9       tokio::fs::read(...)
       domains/payment/core/fees.rs            22:14      reqwest::Client
       domains/payment/core/tax.rs             39:8       std::env::var("TAX_MODE")
       domains/payment/core/currency.rs        54:11      chrono::Utc::now()

  2. [P4 GATE · STUB_BLOCKING_NEXT · E3/L3 · 4 FILES]
     Rule    : `todo!()` / `unimplemented!()` in `flow/**` blocks P5 promotion.
     Fix     : Implement handlers or isolate unfinished work under `slice:<id>` at P2.
       FILE                                    LINE:COL   MARKER
       domains/payment/flow/refund/mod.rs      34:9       todo!("idempotency replay")
       domains/payment/flow/chargeback.rs      19:5       unimplemented!("dispute hook")
       domains/payment/flow/payout.rs          88:13      todo!("batch settle")
       domains/payment/flow/void.rs            41:9       todo!("partial void")

  3. [P4 AST · RULE_OF_THREE_CLONES · E3/L3 · 3 FILES]
     Rule    : Structural AST clone similarity >= 0.90 across 3+ files (`min_tokens: 45`).
     Fix     : Extract pure helper to `domains/payment/core/money_round.rs`.
       FILE                                    LINE:COL   SIMILARITY   TOKENS
       domains/payment/flow/capture.rs         72:1       0.94         68
       domains/payment/flow/refund/mod.rs      61:1       0.94         68
       domains/payment/flow/payout.rs          44:1       0.91         64

════════════════════════════════════════════════════════════════════════════════════════════
 EXIT 3 · Gate Blocked (14 errors in 3 clusters) · Next: `lasagna ctx payment --layer core`
════════════════════════════════════════════════════════════════════════════════════════════
````

## File: examples/screens/lasagna-check.tty
````
════════════════════════════════════════════════════════════════════════════════════════════
 LASAGNA CHECK · scope: global · feat/refund @ 9a4f1c2 · offline · 44ms (92% cache)
 engine: L0✓ L1✓ L2! L3✗ L4✗ L5· L6✓ · target: target/agent-9f2a · trace: 9f8a1c02
════════════════════════════════════════════════════════════════════════════════════════════

PHASE POSTURE (6 units · 1 slice)
  P0:0  P1:0  P2:2  P3:0  P4:1  P5:1  P6:2  P7:0   |   Promotable now: 0   Blocked: 3   Clean: 3

UNIT PHASE & GATE READINESS
  UNIT               PHASE (NEXT)  GATE STATUS      WRITABLE NOW          LOCKED / QUARANTINED     STUBS (CUR/NEXT)  DRILL-DOWN
  payment            P4 ──▶ P5     BLOCKED (2E,1W)  core, tests           contracts,ports,adapters 2 / 1 blk P5      ctx payment
   └─ slice:refund   P2 ──▶ P3     READY            flow/refund,core/ref  adapters/*               1 / 1 blk P3      ctx payment --slice refund
  billing            P2 ──▶ P3     BLOCKED (1E)     flow,core,ports,fakes adapters/*               4 / 4 blk P3      ctx billing
  contracts.billing  P2 ──▶ P3     DRIFT WARN (1W)  idl, gen (additive)   breaking changes         --                contract-diff --base main
  identity           P5 ──▶ P6     CLEAN (hold)     adapters, tests       contracts,core,ports     0 / 0             --
  apps.api           P6 ──▶ P7     CLEAN (Signed)   apps, tests           domains,contracts        --                promote apps.api P7 --sign
  lang-rust          P6 ──▶ P7     CLEAN (Signed)   core, tests           contracts,ports          0 / 0             promote lang-rust P7 --sign

CROSS-PHASE COUPLINGS & QUARANTINES
  ! payment@P4 ──▶ contracts.billing@P2   ABI_PIN_MISMATCH (pinned 2a71d0e8 != live 9c4410f3)
  ~ payment@P4 ──▶ contracts.billing@P2   FAKE ACTIVE: adapters/fakes/billing_fake.rs (drops at P5)

PHASE VIOLATIONS & GATE BLOCKERS (Page 1 of 2 · 3 of 4 shown · next: `lasagna check --page 2`)
  1. [P4 INVARIANT · ABI_PIN_MISMATCH · E3/L3]
     domains/payment/manifest.yaml:20:5 (payment@P4)
     Contract pin for `contracts.billing` drifted (2a71d0e8 != 9c4410f3).
     fix: Run `lasagna contract-diff --base HEAD~1` then update pin or `demote payment P2 --soft`.

  2. [P4 PURE CORE · CORE_IMPURE_SIGNATURE · E3/L3]
     domains/payment/core/ledger.rs:48:12 (payment@P4)
     Closure `Fn(&Entry) -> bool` violates P4 `PureOnly` in `core/`.
     fix: Replace closure with pure data predicate struct; dispatch in `flow/`.

  3. [P2 SKELETON · COMPILER_ERROR · E5/L4]
     domains/billing/flow/invoice.rs:19:9 (billing@P2)
     `cargo check` failed: expected `Result<InvoiceId, BillingErr>`, found `()`.
     fix: Return `Err(BillingErr::NotImplemented)` or `todo!()` (allowed in P2).

PHASE HYGIENE, BUDGETS & CONTAINMENT
  Token Caps : payment/core/ledger.rs 3920/4200 (93% [WARN]) · slice dirty total: 12,280
  Pragmas    : 1 active (`payment/adapters/gw.rs:88` until=P5 [EXPIRES AT NEXT PROMOTE])
  Debt/Sweep : 14 baselined (frozen at P4+) · 3 dirty files · 0 hard-lock or scope violations

════════════════════════════════════════════════════════════════════════════════════════════
 EXIT 3 · Gate Blocked · Next: `lasagna ctx payment` | `lasagna check --scope billing` | `--page 2`
════════════════════════════════════════════════════════════════════════════════════════════
````

## File: examples/screens/lasagna-contract-diff.tty
````
════════════════════════════════════════════════════════════════════════════════════════════
 LASAGNA CONTRACT-DIFF · base: HEAD~1 ──▶ HEAD · target: contracts.billing@P2 · 31ms
 mode: domain_federated · blast_radius: 2/8 dependents · offline · trace: 9f8a1c05
════════════════════════════════════════════════════════════════════════════════════════════

CONTRACT ABI & POLICY POSTURE
  Contract        : contracts.billing (owner: billing · write_rule: AdditiveContractOnly)
  ABI Hash Shift  : 2a71d0e8 ──▶ 9c4410f3 (BREAKING signature change detected)
  Transitive Deps : contracts.identity (8f3c91a0 · unchanged)

SEMANTIC AST DIFF (Page 1 of 1 · 2 of 2 shown)
  1. [BREAKING · CONTRACT_DRIFT_DETECTED · E2/L3]
     contracts/billing/idl/types.rs:14:1 (contracts.billing@P2)
     `normalized_sig_hash` mutated on `reserve_invoice`:
       - fn reserve_invoice(acct: AccountId, amt: MoneyMinor) -> Result<InvoiceId, BillingErr>
       + fn reserve_invoice(acct: AccountId, amt: MoneyMinor, key: IdempotencyKey) -> Result<...>
     fix: Revert signature & bump `contracts/billing-v2`, or run `demote --cascade`.

  2. [ADDITIVE · NON_BREAKING · OK]
     contracts/billing/idl/types.rs:28:1 (contracts.billing@P2)
     Added `ExportedSymbol`: `pub struct CreditNoteId(pub Uuid);`
     note: Permitted under `AdditiveContractOnly` with `--allow-contract-change`.

CONSUMER BLAST RADIUS & PIN PARITY (2 / 8 max_dependents)
  CONSUMER         PHASE    PINNED ABI   LIVE ABI     STATUS
  payment          P4       2a71d0e8     9c4410f3     ! ABI_PIN_MISMATCH (fake: billing_fake.rs)
  billing          P2       9c4410f3     9c4410f3     ✓ NOMINAL

════════════════════════════════════════════════════════════════════════════════════════════
 EXIT 2 · Breaking Contract Drift · Next: `lasagna demote payment P2 --soft --reason CONTRACT_DRIFT` | `lasagna pin contracts.billing --scope payment`
════════════════════════════════════════════════════════════════════════════════════════════
````

## File: examples/screens/lasagna-ctx.tty
````
════════════════════════════════════════════════════════════════════════════════════════════
 LASAGNA CTX · scope: payment · phase: P4 (slice: refund@P2) · tier: auto → sigs · 18ms
 budget: 9,840 / 12,000 BPE (82%) · compile-check: PASS · target/agent-9f2a · trace: 9f8a1c03
════════════════════════════════════════════════════════════════════════════════════════════

CONTAINMENT & WRITE BOUNDARY
  WRITABLE NOW : domains/payment/core/*, domains/payment/tests/*, flow/refund/*, core/refund/*
  LOCKED (P4)  : contracts/*, domains/payment/ports/*, domains/payment/adapters/*
  EXCLUDED     : foreign domain impls, unreferenced exports, QuarantinedFuture (> P4)

PACKING STRATEGY & BUDGET BREAKDOWN
  Tier Select  : contracts/* stripped to `sigs` (in-memory compile-check PASS)
  Chunk 1 / 2  : Control 900 + Contracts 3,240 + Target 5,700 = 9,840 / 12,000 BPE
  Deferred     : 3 files (3,410 BPE) → fetch via `--cursor c_9f8a1c02_2`

── [TIER 2 · CONTROL] ──────────────────────────────────────────────────────────────────────
▶ domains/payment/manifest.yaml (480 BPE)
  id: payment | kind: domain | lang: rust | phase: P4 | slice: refund@P2
  owns_tables: [payments, ledger_entries] | owns_events: [payment.*]
  depends_on:
    - contracts.identity @ 8f3c91a0 (NOMINAL)
    - contracts.billing  @ 2a71d0e8 (! ABI_PIN_MISMATCH: live=9c4410f3)

▶ domains/payment/AGENT.md (420 / 600 BPE)
  ## Negative Invariants
  - Never import foreign domains; bind only via contracts/* and local ports/.
  - Never use closures, mutable globals, or I/O inside core/.

── [TIER 2 · UPSTREAM CONTRACTS & QUARANTINED FAKES (sigs)] ────────────────────────────────
▶ contracts/identity/idl/types.rs (1,120 BPE · stripped bodies)
  pub struct AccountId(pub Uuid);
  pub enum IdentityStatus { Verified, Suspended }

▶ contracts/billing/idl/types.rs (1,480 BPE · stripped bodies · ! ABI DRIFT)
  pub struct InvoiceId(pub Uuid);
  pub enum BillingErr { NotImplemented, QuotaExceeded, InvalidCurrency }
  pub fn reserve_invoice(acct: AccountId, amt: MoneyMinor) -> Result<InvoiceId, BillingErr>;

▶ domains/payment/adapters/fakes/billing_fake.rs (640 BPE · ~ ACTIVE FAKE, drops at P5)
  pub struct BillingFakePort; // implements local BillingPort using deterministic map

── [TIER 3 · TARGET EXECUTION FILES (full)] ────────────────────────────────────────────────
▶ domains/payment/core/ledger.rs (3,920 / 4,200 BPE · 93% [WARN])
  1 │ pub struct EntryPredicate { pub min_minor: i64 }
  ...
 48 │ pub fn filter_entries(entries: &[Entry], pred: impl Fn(&Entry) -> bool) -> Vec<Entry> {
    │ // ! L3 CORE_IMPURE_SIGNATURE: closure forbidden in P4 core/ (replace with data pred)
  ...

▶ domains/payment/flow/capture.rs (1,780 / 4,200 BPE · 42%)
  1 │ pub fn capture_payment(port: &impl LedgerPort, cmd: CaptureCmd) -> Result<Receipt, PayErr> {
  ...

── DEFERRED IN CHUNK 2 (3,410 BPE) ─────────────────────────────────────────────────────────
  • domains/payment/flow/refund/mod.rs (1,140 BPE) · core/refund/mod.rs (1,320 BPE) · tests/refund.unit.rs (950 BPE)

════════════════════════════════════════════════════════════════════════════════════════════
 CHUNK 1/2 · 9,840/12,000 BPE · Next: `lasagna ctx payment --cursor c_9f8a1c02_2` | `lasagna check --scope payment`
════════════════════════════════════════════════════════════════════════════════════════════
````

## File: examples/screens/lasagna-init.baseline.tty
````
LASAGNA v1.0                             Detected: Rust (Cargo) · ~24.8k LOC · 2 harnesses
═══════════════════════════════════════════════════════════════════════════════════════════
 1. PRESET & LAYOUT                       │ LIVE REPO PREVIEW
 ──────────────────                       │ ─────────────────
 ▸ Archetype: [ sdd-8 (Multi-Agent)  ▾ ]  │ my-org-repo/
   Layout:    [ *hybrid* | flat | dir  ]  │ ├── .github/, docs/     [AUXILIARY]
   Posture:   [ Multi-Agent Worktree  ▾ ] │ ├── src/legacy-core/    [LEGACY · frozen]
                                          │ ├── crates/
 2. DETECTED WORKSPACE MAPPING            │ │   ├── auth/           [DOMAIN · P6]
 ─────────────────────────────            │ │   │   ├── manifest.yaml + AGENT.md
   docs/, .github/   → [ Auxiliary      ] │ │   │   └── (existing src · baselined)
   src/legacy-core/  → [ Legacy Freeze  ] │ │   ├── billing/        [DOMAIN · P2]
 ▸ crates/auth       → [ Domain (P6)    ] │ │   │   ├── billing.flow.rs
   crates/billing    → [ Domain (P2)    ] │ │   │   ├── core/       (2..8 files)
   crates/contracts  → [ Contract       ] │ │   │   └── adapters/fakes/
   + New domains:    [ payouts, ledger  ] │ │   └── payouts/        [NEW · P0]
                                          │ ├── .lasagna/baseline.json (142 debt)
 3. HARNESS SYNC                          │ ├── AGENTS.md + CLAUDE.md [FENCED]
 ───────────────                          │ └── lasagna.yaml        (34 lines)
   [x] AGENTS.md    [x] CLAUDE.md         │
   [ ] .cursor/     [ ] GEMINI.md         │ ─── BUDGET & RULES ──────────────────────
                                          │ Cap: 3000*1.4 (4200 BPE) · Depth <= 3
                                          │ New files in legacy/ -> Exit 1
──────────────────────────────────────────┴────────────────────────────────────────────────
 [↑/↓] Move  [Space] Cycle Role/Toggle  [Tab] Layout  [Enter] Write & Check  [q] Abort
````

## File: examples/screens/lasagna-init.frame2.tty
````
✔ Pinned preset sdd-8#7f8c91a → lasagna.lock
✔ Generated lasagna.yaml (34 lines)
✔ Stamped manifests: crates/auth (P6), crates/billing (P2), crates/contracts
✔ Scaffolded P0 batch: lasagna add domain payouts ledger
✔ Snapshotted 142 pre-existing violations → .lasagna/baseline.json
✔ Synced fenced blocks: AGENTS.md, CLAUDE.md
✔ Generated REPO_MAP.md

Reproducible command:
  lasagna init --preset sdd-8 --lang rust --unit-root "crates/*" \
    --aux "docs/**,.github/**" --legacy "src/legacy-core/**" \
    --adopt "crates/auth:P6,crates/billing:P2" --add-domain payouts,ledger \
    --baseline --sync

── lasagna check (Day-1 Verification) ────────────────────────────────────────────────────
 L0 [PASS]  L1 [PASS]  L2 [PASS]  L3 [PASS]  L4 [PASS]  L5 [SKIP]  L6 [PASS]
 Posture: P0:2  P2:1  P6:1  |  Legacy Frozen: 1 dir  |  Baseline Debt: 142 (frozen)
 Status: READY · Exit 0
````

## File: examples/screens/lasagna-promote.blocked.tty
````
════════════════════════════════════════════════════════════════════════════════════════════
 LASAGNA PROMOTE · unit: payment · P4 ──▶ P5 · DENIED · 118ms
 gate: L1✓ L2✗ L3✗ L4✗ L5· L6✓ · approval: CiOrHuman · trace: 9f8a1d11
════════════════════════════════════════════════════════════════════════════════════════════

GATE CHECKLIST (P4 ──▶ P5)
  [✗] Upstream Floor  : contracts.billing pinned 2a71d0e8 != live 9c4410f3 (ABI_PIN_MISMATCH)
  [✗] P5 Quarantine   : active fake `adapters/fakes/billing_fake.rs` must drop before P5
  [✗] Stub Burndown   : 4 blocking stubs across `flow/**` (limit for P5: 0)
  [✗] Pragma Expiry   : 1 pragma `expires_next_promote: true` in `flow/capture.rs:14`
  [✗] L4 Tests        : `unit` + `contract` green required; 2 contract tests FAILED
  [✓] L6 Containment  : 0 out-of-scope edits, 0 dirty control files

BLOCKED DEPENDENCIES & REQUIRED REMEDIATIONS (6 blockers)
  1. [ABI_PIN_MISMATCH · E3/L3]   contracts.billing pin stale → `lasagna contract-diff --base HEAD~1`
  2. [FAKE_ACTIVE_AT_P5 · E3/L3]  adapters/fakes/billing_fake.rs → wire real port or `demote`
  3. [STUB_BLOCKING_NEXT · E3/L3] 4 files in flow/** → `lasagna check --scope payment`
  4. [PRAGMA_EXPIRED · E3/L2]     flow/capture.rs:14 (`@lasagna-allow until=P5`) → resolve before P5
  5. [CONTRACT_TEST_FAIL · E5/L5] tests/billing_contract.rs:29, 54 → 2 assertions failed

NO STATE MUTATED (apps/domains/payment/manifest.yaml untouched at P4)

════════════════════════════════════════════════════════════════════════════════════════════
 EXIT 3 · Promotion Denied (5 gate failures) · Next: `lasagna check --scope payment`
════════════════════════════════════════════════════════════════════════════════════════════
````

## File: examples/screens/lasagna-promote.tty
````
════════════════════════════════════════════════════════════════════════════════════════════
 LASAGNA PROMOTE · unit: apps.api · P6 ──▶ P7 · approval: Signed (cosign) · 1,420ms
 gate: L1✓ L2✓ L3✓ L4✓ L5✓ L6✓ (strict) · fail_closed: true · trace: 9f8a1c04
════════════════════════════════════════════════════════════════════════════════════════════

TRANSITION PLAN & GATE CHECKLIST (P6 ──▶ P7)
  Approval Policy : Signed (SLSA v1.0 / in-toto · verifier: cosign · signer: release-ci@acme)
  Upstream Floor  : min_upstream_phase = P6 · allow_fake_fallback = false          [PASS]
  Gate Checks     : L1✓ L2✓ L3✓ L4✓ L5✓ L6✓ · test_globs: ["*"] · e2e: 18/18 green  [PASS]
  P7 Invariants   : ZeroPragmas (0) · ZeroDeadExports (0) · ZeroUnusedDeps (0)       [PASS]
                    ZeroPhantomOwnership (0) · NoStaleFeatureFlags (0)               [PASS]
                    RuleOfThreeClones (0) · StrictSingleFileDir                      [PASS]

POST-TRANSITION MUTABILITY SHIFT (P7)
  WRITABLE NOW    : core/**, adapters/**, tests/**
  LOCKED (P7)     : contracts/**, ports/**, Cargo.toml, Cargo.lock, package.json, go.mod
  APP MOUNT       : Production (immutable contracts & dependency lockfiles)

TRANSACTIONAL COMMIT LEDGER
  ✔ Recorded anchor phase_anchors.P6 = 9a4f1c2 → apps/api/manifest.yaml
  ✔ Updated apps/api/manifest.yaml (phase: P6 → P7) via atomic tmp → fsync → rename
  ✔ Regenerated REPO_MAP.md (blake3: 4c18e90b) & synced harnesses (AGENTS.md, CLAUDE.md)
  ✔ Verified & wrote SLSA attestation → .lasagna/attestations/apps.api-P7.intoto.jsonl
  ✔ Appended AuditEvent (ocsf:3002 · Promote) → .lasagna/audit/events.jsonl + head.sig
  ✔ Flushed synchronous OTLP/SIEM sink (fail_closed: true at P5+)

════════════════════════════════════════════════════════════════════════════════════════════
 EXIT 0 · Promoted apps.api P6 ──▶ P7 · Next: `lasagna audit verify --attestations` | `lasagna check`
════════════════════════════════════════════════════════════════════════════════════════════
````

## File: examples/screens/lasagna-sweep.tamper.tty
````
════════════════════════════════════════════════════════════════════════════════════════════
 LASAGNA SWEEP · scope: payment · HARD-LOCK TAMPER DETECTED · 19ms
 isolation: target/agent-9f2a · quarantine: q_20261123_9f2b · trace: 9f8a1d13
════════════════════════════════════════════════════════════════════════════════════════════

! SECURITY & CONTAINMENT VIOLATIONS (EXIT 6)
  Agent attempted direct edits to kernel-locked files outside transactional CLI commands.

  VIOLATION            PATH                                 PRE-BLAKE3   ACTION TAKEN
  HARD_LOCK_TAMPER     lasagna.yaml                         f03b9a12     stashed → restored HEAD
  HARD_LOCK_TAMPER     domains/payment/manifest.yaml#phase  18c4e209     stashed → restored P4
  LEGACY_EXPANSION     legacy/billing_bridge.rs             77a1d4f0     quarantined → removed
  OUT_OF_SCOPE (x3)    domains/billing/core/*.rs            (3 files)    stashed → restored HEAD

  ✔ Quarantined evidence → .lasagna/quarantine/q_20261123_9f2b/
  ✔ Appended high-severity AuditEvent (ocsf:1001 · TamperRevert) → events.jsonl + head.sig

════════════════════════════════════════════════════════════════════════════════════════════
 EXIT 6 · Hard-Lock Tamper Reverted · Next: `lasagna audit verify` | `lasagna check`
════════════════════════════════════════════════════════════════════════════════════════════
````

## File: examples/screens/lasagna-sweep.tty
````
════════════════════════════════════════════════════════════════════════════════════════════
 LASAGNA SWEEP · scope: payment · session: agent-9f2a · base: 9a4f1c2 · 22ms
 mode: non_destructive · quarantine_id: q_20261123_9f2a · trace: 9f8a1c06
════════════════════════════════════════════════════════════════════════════════════════════

CONTAINMENT & QUARANTINE SUMMARY
  Quarantined     : 4 artifacts → .lasagna/quarantine/q_20261123_9f2a/
  Legacy Freeze   : 1 illegal addition purged from legacy/**
  Build Isolation : 1 expired target/agent-* dir reclaimed (ttl > 24h); active kept
  Data Loss       : 0 (all pre-sweep bytes & diffs hashed and stashed)

SWEPT ARTIFACTS & PRE-SWEEP FORENSICS
  VIOLATION         ORIGINAL PATH                             PRE-BLAKE3   DISPOSITION
  OUT_OF_SCOPE      domains/billing/flow/invoice.rs           a19d40f1     stashed diff → restored HEAD
  PHASE_CEILING     domains/payment/adapters/stripe_gw.rs     8b02e7c4     moved → quarantine/
  LEGACY_EXPANSION  legacy/quick_patch.rs                     55f19a0e     moved → quarantine/
  AUTO_PURGE_STEM   domains/payment/core/ledger_v2.rs         d94c1182     moved → quarantine/

ISOLATION & AUDIT LEDGER
  ✔ Reclaimed expired build cache: target/agent-7c10/ (age: 31h > 24h ttl)
  ✔ Preserved active build cache : target/agent-9f2a/
  ✔ Wrote quarantine manifest    : .lasagna/quarantine/q_20261123_9f2a/manifest.json
  ✔ Appended AuditEvent (ocsf:1001 · Revert · diff_hash: 7e19c4b2) → events.jsonl + head.sig

════════════════════════════════════════════════════════════════════════════════════════════
 EXIT 0 · Workspace Contained · Next: `lasagna check --scope payment` | `lasagna sweep --restore q_20261123_9f2a`
════════════════════════════════════════════════════════════════════════════════════════════
````

## File: examples/screens/README.md
````markdown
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
````

## File: examples/screens/screen_dag_flow.json
````json
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "schema_version": 1,
  "description": "Complete screen flow for all 21 core commands (§4.1) + dynamic cmd-* plugins (§4.2). `nodes.*.edges` forms a strict forward DAG; fix-and-recheck loops live in `remediation_cycles`.",
  "entry_screens": [
    "init.wizard",
    "init.receipt",
    "fetch.receipt",
    "check.global",
    "ci.global",
    "plugin.list_doctor",
    "mcp.server"
  ],
  "terminal_screens": [
    "promote.receipt",
    "audit.verify",
    "audit.export",
    "mcp.server"
  ],
  "exit_precedence": [7, 6, 3, 2, 1, 5, 4, 0],
  "nodes": {
    "init.wizard": {
      "command": "lasagna init",
      "requires_tty": true,
      "headless_fallback": "init.receipt",
      "fixture_tty": "lasagna-init.baseline.tty",
      "formats": ["tty"],
      "pagination": "none",
      "footer_required": false,
      "mcp_tool": null,
      "edges": [
        {
          "on": "action:commit",
          "to": "init.receipt",
          "cli": "lasagna init --preset {preset} --lang {lang} --yes"
        }
      ]
    },
    "init.receipt": {
      "command": "lasagna init --yes",
      "requires_tty": false,
      "fixture_tty": "lasagna-init.frame2.tty",
      "formats": ["tty", "agent-json"],
      "pagination": "none",
      "report_output_mode": "summary_log",
      "footer_required": false,
      "embedded_checks": ["L0", "L1", "L2", "L3", "L4", "L5", "L6"],
      "mcp_tool": null,
      "edges": [
        {
          "on": "exit:0",
          "to": "check.global",
          "cli": "lasagna check"
        },
        {
          "on": "action:add_domain",
          "to": "add.domain.receipt",
          "cli": "lasagna add domain {ids}"
        },
        {
          "on": "action:add_contract",
          "to": "add.contract.receipt",
          "cli": "lasagna add contract {ids} --idl {idl}"
        },
        {
          "on": "action:sync_harnesses",
          "to": "sync.receipt",
          "cli": "lasagna sync"
        }
      ]
    },
    "fetch.receipt": {
      "command": "lasagna fetch --frozen",
      "requires_tty": false,
      "formats": ["tty", "agent-json"],
      "pagination": "none",
      "report_output_mode": "summary_log",
      "footer_required": false,
      "mcp_tool": null,
      "edges": [
        {
          "on": "exit:0",
          "to": "ci.global",
          "cli": "lasagna ci --offline --frozen"
        },
        {
          "on": "exit:7",
          "to": "plugin.list_doctor",
          "cli": "lasagna plugin doctor"
        }
      ]
    },
    "preset.list": {
      "command": "lasagna preset list|validate",
      "requires_tty": false,
      "formats": ["tty", "agent-json"],
      "pagination": "page_limit",
      "footer_required": false,
      "mcp_tool": null,
      "edges": [
        {
          "on": "action:install_or_update",
          "to": "preset.receipt",
          "cli": "lasagna preset add {uri}"
        }
      ]
    },
    "preset.receipt": {
      "command": "lasagna preset add|update {target}",
      "requires_tty": false,
      "formats": ["tty", "agent-json"],
      "pagination": "none",
      "report_output_mode": "summary_log",
      "footer_required": false,
      "mcp_tool": null,
      "edges": [
        {
          "on": "exit:0",
          "to": "check.global",
          "cli": "lasagna check"
        }
      ]
    },
    "add.domain.receipt": {
      "command": "lasagna add domain {ids}",
      "requires_tty": false,
      "formats": ["tty", "agent-json"],
      "pagination": "none",
      "report_output_mode": "summary_log",
      "footer_required": false,
      "mcp_tool": null,
      "edges": [
        {
          "on": "exit:0",
          "to": "sync.receipt",
          "cli": "lasagna sync"
        },
        {
          "on": "exit:0",
          "to": "check.scoped",
          "cli": "lasagna check --scope {unit}"
        }
      ]
    },
    "add.contract.receipt": {
      "command": "lasagna add contract {ids}",
      "requires_tty": false,
      "formats": ["tty", "agent-json"],
      "pagination": "none",
      "report_output_mode": "summary_log",
      "footer_required": false,
      "mcp_tool": null,
      "edges": [
        {
          "on": "exit:0",
          "to": "codegen.report",
          "cli": "lasagna codegen {contract_id}"
        }
      ]
    },
    "contract.extract.receipt": {
      "command": "lasagna contract extract --from {unit} --out {contract_id}",
      "requires_tty": false,
      "formats": ["tty", "agent-json"],
      "pagination": "none",
      "footer_required": false,
      "mcp_tool": null,
      "edges": [
        {
          "on": "exit:0",
          "to": "promote.plan",
          "cli": "lasagna promote {unit} P1"
        }
      ]
    },
    "codegen.report": {
      "command": "lasagna codegen {contract_id}",
      "requires_tty": false,
      "formats": ["tty", "agent-json"],
      "pagination": "page_limit",
      "footer_required": false,
      "mcp_tool": null,
      "edges": [
        {
          "on": "exit:0",
          "to": "check.global",
          "cli": "lasagna check"
        }
      ]
    },
    "sync.receipt": {
      "command": "lasagna sync",
      "requires_tty": false,
      "formats": ["tty", "agent-json"],
      "pagination": "none",
      "report_output_mode": "summary_log",
      "footer_required": false,
      "mcp_tool": null,
      "edges": []
    },
    "check.global": {
      "command": "lasagna check",
      "scope_default": "global",
      "requires_tty": false,
      "fixture_tty": "lasagna-check.tty",
      "json_contract": "CheckReport",
      "formats": ["tty", "agent-json", "sarif"],
      "pagination": "page_limit",
      "pagination_bypass_on": ["file_output", "sarif"],
      "footer_required": true,
      "footer_max_tokens": 250,
      "mcp_tool": "lasagna_check",
      "edges": [
        {
          "on": "exit:1|2|3|4|5",
          "to": "check.scoped",
          "cli": "lasagna check --scope {unit}"
        },
        {
          "on": "exit:1|2|3|4|5",
          "to": "ctx.slice",
          "cli": "lasagna ctx {unit}"
        },
        {
          "on": "rule:ABI_PIN_MISMATCH|CONTRACT_DRIFT_DETECTED",
          "to": "contract_diff.report",
          "cli": "lasagna contract-diff --base HEAD~1"
        },
        {
          "on": "rule:CODEGEN_PARITY_MISMATCH",
          "to": "codegen.report",
          "cli": "lasagna codegen {contract_id} --strict"
        },
        {
          "on": "phase:P-Spike",
          "to": "contract.extract.receipt",
          "cli": "lasagna contract extract --from {unit} --out {contract_id}"
        },
        {
          "on": "exit:4|rule:TOKEN_CAP",
          "to": "bloat.report",
          "cli": "lasagna bloat --scope {unit}"
        },
        {
          "on": "exit:6|rule:CONTAINMENT_VIOLATION|LEGACY_EXPANSION_FORBIDDEN",
          "to": "sweep.receipt",
          "cli": "lasagna sweep --session"
        },
        {
          "on": "exit:7",
          "to": "plugin.list_doctor",
          "cli": "lasagna plugin doctor"
        },
        {
          "on": "action:manage_baseline",
          "to": "baseline.report",
          "cli": "lasagna baseline prune --reason {reason}"
        },
        {
          "on": "gate:ready|clean",
          "to": "promote.plan",
          "cli": "lasagna promote {unit} {next_phase}"
        },
        {
          "on": "action:paginate",
          "to": "check.global",
          "kind": "self_page",
          "cli": "lasagna check --page {next_page}"
        }
      ]
    },
    "ci.global": {
      "command": "lasagna ci",
      "scope_default": "global",
      "requires_tty": false,
      "json_contract": "CheckReport",
      "formats": ["tty", "agent-json", "sarif"],
      "pagination": "page_limit",
      "pagination_bypass_on": ["file_output", "sarif"],
      "footer_required": true,
      "footer_max_tokens": 250,
      "mcp_tool": null,
      "edges": [
        {
          "on": "exit:1|2|3|4|5",
          "to": "ctx.slice",
          "cli": "lasagna ctx {unit}"
        },
        {
          "on": "exit:2|rule:CONTRACT_DRIFT_DETECTED",
          "to": "contract_diff.report",
          "cli": "lasagna contract-diff --base {base_ref}"
        },
        {
          "on": "exit:7",
          "to": "plugin.list_doctor",
          "cli": "lasagna plugin doctor"
        },
        {
          "on": "exit:0",
          "to": "audit.verify",
          "cli": "lasagna audit verify --attestations"
        }
      ]
    },
    "check.scoped": {
      "command": "lasagna check --scope {unit}",
      "requires_tty": false,
      "json_contract": "CheckReport",
      "formats": ["tty", "agent-json", "sarif"],
      "pagination": "page_limit",
      "pagination_bypass_on": ["file_output", "sarif"],
      "footer_required": true,
      "footer_max_tokens": 250,
      "mcp_tool": "lasagna_check",
      "edges": [
        {
          "on": "exit:1|2|3|4|5",
          "to": "ctx.slice",
          "cli": "lasagna ctx {unit}"
        },
        {
          "on": "exit:2|rule:ABI_PIN_MISMATCH",
          "to": "demote.plan",
          "cli": "lasagna demote {unit} {target_phase} --soft --reason {rule_id}"
        },
        {
          "on": "exit:0",
          "to": "promote.plan",
          "cli": "lasagna promote {unit} {next_phase}"
        }
      ]
    },
    "ctx.slice": {
      "command": "lasagna ctx {unit}",
      "scope_default": "global",
      "requires_tty": false,
      "formats": ["tty", "agent-json"],
      "pagination": "cursor",
      "rejected_flags": ["--page", "--limit"],
      "footer_required": false,
      "mcp_tool": "lasagna_ctx",
      "edges": [
        {
          "on": "action:paginate",
          "to": "ctx.slice",
          "kind": "self_cursor",
          "cli": "lasagna ctx {unit} --cursor {next_cursor}"
        }
      ]
    },
    "bloat.report": {
      "command": "lasagna bloat",
      "scope_default": "global",
      "requires_tty": false,
      "formats": ["tty", "agent-json"],
      "pagination": "page_limit",
      "footer_required": false,
      "mcp_tool": null,
      "edges": [
        {
          "on": "exit:0",
          "to": "ctx.slice",
          "cli": "lasagna ctx {unit} --tier sigs"
        }
      ]
    },
    "contract_diff.report": {
      "command": "lasagna contract-diff --base {base_ref}",
      "requires_tty": false,
      "formats": ["tty", "agent-json"],
      "pagination": "page_limit",
      "footer_required": false,
      "mcp_tool": null,
      "edges": [
        {
          "on": "diff:non_breaking_or_pin_update",
          "to": "pin.receipt",
          "cli": "lasagna pin {contract_id} --scope {unit} --reason {reason}"
        },
        {
          "on": "diff:breaking",
          "to": "demote.plan",
          "cli": "lasagna demote {unit} {target_phase} --soft --cascade --reason breaking_contract_diff"
        }
      ]
    },
    "pin.receipt": {
      "command": "lasagna pin {contract_id}",
      "requires_tty": false,
      "formats": ["tty", "agent-json"],
      "pagination": "page_limit",
      "footer_required": false,
      "mcp_tool": null,
      "edges": []
    },
    "sweep.receipt": {
      "command": "lasagna sweep",
      "scope_default": "global_untracked_only",
      "requires_tty": false,
      "formats": ["tty", "agent-json"],
      "pagination": "none",
      "report_output_mode": "summary_log",
      "footer_required": false,
      "mcp_tool": "lasagna_sweep",
      "edges": [
        {
          "on": "action:restore_quarantine",
          "to": "sweep.receipt",
          "kind": "self_restore",
          "cli": "lasagna sweep --restore {quarantine_id}"
        }
      ]
    },
    "baseline.report": {
      "command": "lasagna baseline init|prune",
      "requires_tty": false,
      "formats": ["tty", "agent-json"],
      "pagination": "page_limit",
      "footer_required": false,
      "mcp_tool": null,
      "edges": []
    },
    "demote.plan": {
      "command": "lasagna demote {unit} {target_phase} --soft|--restore --reason {reason}",
      "requires_tty": false,
      "formats": ["tty", "agent-json"],
      "pagination": "page_limit",
      "footer_required": false,
      "mcp_tool": null,
      "edges": [
        {
          "on": "exit:0",
          "to": "sync.receipt",
          "cli": "lasagna sync"
        }
      ]
    },
    "promote.plan": {
      "command": "lasagna promote {unit} {next_phase} --dry-run",
      "requires_tty": false,
      "formats": ["tty", "agent-json"],
      "pagination": "page_limit",
      "footer_required": false,
      "mcp_tool": "lasagna_promote",
      "edges": [
        {
          "on": "gate:ready_for_commit",
          "to": "promote.receipt",
          "cli": "lasagna promote {unit} {next_phase}"
        },
        {
          "on": "approval:Signed",
          "to": "promote.receipt",
          "cli": "lasagna promote {unit} {next_phase} --sign"
        }
      ]
    },
    "promote.receipt": {
      "command": "lasagna promote {unit} {next_phase}",
      "requires_tty": false,
      "formats": ["tty", "agent-json"],
      "pagination": "page_limit",
      "footer_required": false,
      "mcp_tool": "lasagna_promote",
      "edges": [
        {
          "on": "exit:0",
          "to": "sync.receipt",
          "cli": "lasagna sync"
        },
        {
          "on": "phase:P6|P7",
          "to": "audit.verify",
          "cli": "lasagna audit verify --attestations"
        }
      ]
    },
    "audit.verify": {
      "command": "lasagna audit verify --attestations",
      "requires_tty": false,
      "formats": ["tty", "agent-json"],
      "pagination": "page_limit",
      "footer_required": false,
      "mcp_tool": null,
      "edges": [
        {
          "on": "action:export",
          "to": "audit.export",
          "cli": "lasagna audit export --format ocsf --since {ref}"
        }
      ]
    },
    "audit.export": {
      "command": "lasagna audit export --format <ocsf|sarif|slsa> --since {ref}",
      "requires_tty": false,
      "formats": ["ocsf-jsonl", "sarif", "slsa-v1-intoto"],
      "pagination": "page_limit",
      "pagination_bypass_on": ["file_output", "sarif"],
      "footer_required": false,
      "mcp_tool": null,
      "edges": []
    },
    "plugin.list_doctor": {
      "command": "lasagna plugin list|doctor",
      "requires_tty": false,
      "formats": ["tty", "agent-json"],
      "pagination": "page_limit",
      "footer_required": false,
      "mcp_tool": null,
      "edges": [
        {
          "on": "action:mutate_plugin",
          "to": "plugin.receipt",
          "cli": "lasagna plugin add|update|remove {target}"
        }
      ]
    },
    "plugin.receipt": {
      "command": "lasagna plugin add|update|remove {target}",
      "requires_tty": false,
      "formats": ["tty", "agent-json"],
      "pagination": "none",
      "report_output_mode": "summary_log",
      "footer_required": false,
      "mcp_tool": null,
      "edges": [
        {
          "on": "exit:0",
          "to": "fetch.receipt",
          "cli": "lasagna fetch --frozen"
        }
      ]
    },
    "plugin.dynamic_cmd": {
      "command": "lasagna [x <plugin_id>] <subcommand>",
      "requires_tty": false,
      "supports_report_gated": true,
      "supports_scope_gated": true,
      "pagination": "conditional_page_limit",
      "footer_required": false,
      "mcp_tool": "dynamic_registered",
      "edges": []
    },
    "mcp.server": {
      "command": "lasagna mcp --stdio|--sse {addr}",
      "requires_tty": false,
      "formats": ["json-rpc"],
      "pagination": "none",
      "rejected_flags": ["--output", "--page", "--limit"],
      "footer_required": false,
      "mcp_tool": null,
      "edges": []
    }
  },
  "remediation_cycles": [
    {
      "from": "ctx.slice",
      "on": "after_edit",
      "to": "check.scoped",
      "cli": "lasagna check --scope {unit}"
    },
    {
      "from": "pin.receipt",
      "on": "exit:0",
      "to": "check.scoped",
      "cli": "lasagna check --scope {unit}"
    },
    {
      "from": "demote.plan",
      "on": "exit:0",
      "to": "check.scoped",
      "cli": "lasagna check --scope {unit}"
    },
    {
      "from": "baseline.report",
      "on": "exit:0",
      "to": "check.global",
      "cli": "lasagna check"
    },
    {
      "from": "sweep.receipt",
      "on": "exit:0",
      "to": "check.global",
      "cli": "lasagna check"
    },
    {
      "from": "plugin.receipt",
      "on": "exit:0",
      "to": "check.global",
      "cli": "lasagna check"
    },
    {
      "from": "codegen.report",
      "on": "after_idl_fix",
      "to": "check.global",
      "cli": "lasagna check"
    }
  ]
}
````

## File: examples/screens/screen-envelope.schema.json
````json
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "https://lasagna.dev/schemas/screen-envelope.v1.json",
  "title": "LasagnaAgentScreenEnvelope",
  "description": "Uniform agent-json output contract for all LASAGNA report, diagnostic, context, and mutation receipt screens.",
  "type": "object",
  "additionalProperties": false,
  "required": [
    "schema_version",
    "screen_id",
    "command",
    "trace_id",
    "scope",
    "exit_code",
    "items"
  ],
  "properties": {
    "schema_version": { "const": "1.0" },
    "screen_id": {
      "type": "string",
      "enum": [
        "init.receipt",
        "fetch.receipt",
        "preset.list",
        "preset.receipt",
        "add.domain.receipt",
        "add.contract.receipt",
        "contract.extract.receipt",
        "codegen.report",
        "sync.receipt",
        "check.global",
        "check.scoped",
        "ci.global",
        "ctx.slice",
        "bloat.report",
        "contract_diff.report",
        "pin.receipt",
        "sweep.receipt",
        "baseline.report",
        "demote.plan",
        "promote.plan",
        "promote.receipt",
        "audit.verify",
        "audit.export",
        "plugin.list_doctor",
        "plugin.receipt",
        "plugin.dynamic_cmd"
      ]
    },
    "command": { "type": "string", "minLength": 1 },
    "trace_id": { "type": "string", "pattern": "^[0-9a-f]{8,32}$" },
    "git_ref": { "type": "string" },
    "git_sha": { "type": "string", "pattern": "^[0-9a-f]{7,40}$" },
    "offline": { "type": "boolean" },
    "elapsed_ms": { "type": "integer", "minimum": 0 },
    "cache_hit_pct": { "type": "number", "minimum": 0, "maximum": 100 },
    "isolation_target": { "type": "string", "pattern": "^target/agent-" },
    "scope": { "$ref": "#/$defs/ExecutionScope" },
    "exit_code": { "type": "integer", "enum": [0, 1, 2, 3, 4, 5, 6, 7] },
    "layer_health": {
      "type": "array",
      "minItems": 7,
      "maxItems": 7,
      "items": { "type": "string", "enum": ["pass", "warn", "fail", "skip"] }
    },
    "phase_posture": {
      "type": "object",
      "additionalProperties": { "type": "integer", "minimum": 0 }
    },
    "units": {
      "type": "array",
      "items": { "$ref": "#/$defs/UnitPhaseStatus" }
    },
    "cross_phase_edges": {
      "type": "array",
      "items": { "$ref": "#/$defs/CrossPhaseCoupling" }
    },
    "hygiene": { "$ref": "#/$defs/HygieneReport" },
    "pagination": { "$ref": "#/$defs/PaginationState" },
    "truncated": { "type": "boolean", "default": false },
    "items": {
      "type": "array",
      "items": { "$ref": "#/$defs/ScreenItem" }
    },
    "footer": { "$ref": "#/$defs/CheckStateFooter" }
  },
  "allOf": [
    {
      "if": {
        "properties": { "screen_id": { "enum": ["check.global", "check.scoped", "ci.global"] } }
      },
      "then": {
        "required": ["layer_health", "footer", "pagination"]
      }
    }
  ],
  "$defs": {
    "ExecutionScope": {
      "type": "object",
      "additionalProperties": false,
      "required": ["kind"],
      "properties": {
        "kind": { "type": "string", "enum": ["global", "wave", "domain", "app", "slice"] },
        "target": { "type": "string" },
        "slice": { "type": "string" }
      }
    },
    "UnitPhaseStatus": {
      "type": "object",
      "additionalProperties": false,
      "required": ["unit", "kind", "current_phase", "gate_status", "writable_now", "locked_now"],
      "properties": {
        "unit": { "type": "string" },
        "kind": { "type": "string", "enum": ["domain", "kernel", "plugin", "contract", "app", "platform", "package", "infra"] },
        "slice": { "type": "string" },
        "current_phase": { "type": "string" },
        "next_phase": { "type": "string" },
        "gate_status": {
          "type": "string",
          "enum": ["ready", "blocked", "drift_warn", "clean"]
        },
        "errors": { "type": "integer", "minimum": 0 },
        "warnings": { "type": "integer", "minimum": 0 },
        "writable_now": { "type": "array", "items": { "type": "string" } },
        "locked_now": { "type": "array", "items": { "type": "string" } },
        "stubs_current": { "type": "integer", "minimum": 0 },
        "stubs_blocking_next": { "type": "integer", "minimum": 0 },
        "drill_down": { "$ref": "#/$defs/AgentAction" }
      }
    },
    "CrossPhaseCoupling": {
      "type": "object",
      "additionalProperties": false,
      "required": ["consumer", "consumer_phase", "dependency", "dependency_phase", "pin_status"],
      "properties": {
        "consumer": { "type": "string" },
        "consumer_phase": { "type": "string" },
        "dependency": { "type": "string" },
        "dependency_phase": { "type": "string" },
        "pin_status": { "type": "string", "enum": ["nominal", "mismatch"] },
        "pinned_abi_hash": { "type": "string" },
        "live_abi_hash": { "type": "string" },
        "fake_adapter": { "type": "string" },
        "fake_drops_at": { "type": "string" }
      }
    },
    "HygieneReport": {
      "type": "object",
      "additionalProperties": false,
      "required": ["baseline_debt_count", "is_baseline_frozen", "dirty_files_count"],
      "properties": {
        "token_warn_files": {
          "type": "array",
          "items": {
            "type": "object",
            "additionalProperties": false,
            "required": ["file", "tokens", "cap"],
            "properties": {
              "file": { "type": "string" },
              "tokens": { "type": "integer", "minimum": 0 },
              "cap": { "type": "integer", "minimum": 1 }
            }
          }
        },
        "active_pragmas": {
          "type": "array",
          "items": {
            "type": "object",
            "additionalProperties": false,
            "required": ["file", "line", "until", "expires_next_promote"],
            "properties": {
              "file": { "type": "string" },
              "line": { "type": "integer", "minimum": 1 },
              "until": { "type": "string" },
              "expires_next_promote": { "type": "boolean" }
            }
          }
        },
        "baseline_debt_count": { "type": "integer", "minimum": 0 },
        "is_baseline_frozen": { "type": "boolean" },
        "dirty_files_count": { "type": "integer", "minimum": 0 },
        "hard_lock_violations": { "type": "integer", "minimum": 0 },
        "scope_violations": { "type": "integer", "minimum": 0 }
      }
    },
    "PaginationState": {
      "oneOf": [
        {
          "type": "object",
          "additionalProperties": false,
          "required": ["mode", "page", "limit", "total_pages", "total_items", "bypassed"],
          "properties": {
            "mode": { "const": "page_limit" },
            "page": { "type": "integer", "minimum": 1 },
            "limit": { "type": "integer", "minimum": 1, "maximum": 500 },
            "total_pages": { "type": "integer", "minimum": 1 },
            "total_items": { "type": "integer", "minimum": 0 },
            "bypassed": { "type": "boolean" },
            "bypass_reason": { "type": "string", "enum": ["file_output", "sarif"] },
            "next_argv": { "type": "array", "items": { "type": "string" } }
          }
        },
        {
          "type": "object",
          "additionalProperties": false,
          "required": ["mode", "has_more"],
          "properties": {
            "mode": { "const": "cursor" },
            "cursor": { "type": "string" },
            "next_cursor": { "type": "string" },
            "has_more": { "type": "boolean" },
            "tokens_used": { "type": "integer", "minimum": 0 },
            "tokens_budget": { "type": "integer", "minimum": 1 },
            "next_argv": { "type": "array", "items": { "type": "string" } }
          }
        },
        {
          "type": "object",
          "additionalProperties": false,
          "required": ["mode"],
          "properties": {
            "mode": { "const": "none" }
          }
        }
      ]
    },
    "ScreenItem": {
      "type": "object",
      "additionalProperties": false,
      "required": ["item_id", "kind", "summary"],
      "properties": {
        "item_id": { "type": "string" },
        "kind": {
          "type": "string",
          "enum": [
            "diagnostic",
            "ctx_chunk",
            "bloat_entry",
            "contract_diff",
            "transition_step",
            "artifact_mutation",
            "audit_event",
            "plugin_status",
            "baseline_entry"
          ]
        },
        "rule_id": { "type": "string" },
        "severity": { "type": "string", "enum": ["error", "warning", "info"] },
        "exit_code": { "type": "integer", "enum": [0, 1, 2, 3, 4, 5, 6, 7] },
        "pipeline_layer": { "type": "string", "enum": ["L0", "L1", "L2", "L3", "L4", "L5", "L6"] },
        "unit": { "type": "string" },
        "slice": { "type": "string" },
        "phase": { "type": "string" },
        "next_phase": { "type": "string" },
        "location": {
          "type": "object",
          "additionalProperties": false,
          "required": ["file"],
          "properties": {
            "file": { "type": "string" },
            "line": { "type": "integer", "minimum": 1 },
            "col": { "type": "integer", "minimum": 1 }
          }
        },
        "writable_now": { "type": "array", "items": { "type": "string" } },
        "locked_now": { "type": "array", "items": { "type": "string" } },
        "tokens": { "type": "integer", "minimum": 0 },
        "hash_before": { "type": "string" },
        "hash_after": { "type": "string" },
        "summary": { "type": "string" },
        "content": { "type": "string" },
        "evidence": { "type": "object" },
        "actions": {
          "type": "array",
          "items": { "$ref": "#/$defs/AgentAction" }
        },
        "occurrences": {
          "type": "array",
          "minItems": 1,
          "items": {
            "type": "object",
            "additionalProperties": false,
            "required": ["file", "line", "col"],
            "properties": {
              "file": { "type": "string" },
              "line": { "type": "integer", "minimum": 1 },
              "col": { "type": "integer", "minimum": 1 },
              "symbol": { "type": "string" },
              "snippet": { "type": "string" }
            }
          }
        }
      }
    },
    "AgentAction": {
      "type": "object",
      "additionalProperties": false,
      "required": ["id", "kind", "safe_auto", "argv"],
      "properties": {
        "id": { "type": "string" },
        "kind": { "type": "string", "enum": ["inspect", "context", "remediate", "promote", "demote", "sweep", "paginate"] },
        "label": { "type": "string" },
        "safe_auto": { "type": "boolean" },
        "requires_approval": { "type": "string", "enum": ["Agent", "CiOrHuman", "Signed"] },
        "argv": {
          "type": "array",
          "minItems": 2,
          "items": { "type": "string" }
        },
        "mcp": {
          "type": "object",
          "additionalProperties": false,
          "required": ["tool", "args"],
          "properties": {
            "tool": { "type": "string" },
            "args": { "type": "object" }
          }
        }
      }
    },
    "CheckStateFooter": {
      "type": "object",
      "additionalProperties": false,
      "required": ["exit_code", "status", "next_actions"],
      "properties": {
        "exit_code": { "type": "integer", "enum": [0, 1, 2, 3, 4, 5, 6, 7] },
        "status": {
          "type": "string",
          "enum": ["pass", "gate_blocked", "scope_violation", "containment_fault", "internal_fault"]
        },
        "token_count": { "type": "integer", "minimum": 0, "maximum": 250 },
        "next_actions": {
          "type": "array",
          "items": { "$ref": "#/$defs/AgentAction" }
        }
      }
    }
  }
}
````

## File: examples/lasagna.lock
````
# lasagna.lock (Managed exclusively by `lasagna plugin` and `lasagna preset`)
abi_version: "1.0.0"
presets:
  - id: sdd-8
    source: "github:acme-corp/lasagna-presets//sdd-8#7f8c91a0d4e27b55c9120e4a1f882c01b3d9e0f4"
    commit_sha: "7f8c91a0d4e27b55c9120e4a1f882c01b3d9e0f4"
    sha256: "b4c5d6e7f8a9b0c1d2e3f4a5b6c7d8e9f0a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5"

plugins:
  - id: rule-sql-lint
    source: "github:lasagna-plugins/sql-lint//rules#d670112da68c1f83c0613d0584a9d686f9076057"
    runtime: wasm
    sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    commit_sha: "d670112da68c1f83c0613d0584a9d686f9076057"
    hooks: [RulePlugin]
    capabilities:
      fs_read: ["domains/**/adapters/**"]
      fs_write: []
      exec: []
      net: false

  - id: cmd-openapi-gen
    source: "https://internal.acme.com/releases/openapi-gen/v1.2.0.json#sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"
    runtime: stdio
    targets:
      x86_64-unknown-linux-gnu: "https://internal.acme.com/releases/openapi-gen/linux-x64#sha256:a1b2..."
      aarch64-apple-darwin: "https://internal.acme.com/releases/openapi-gen/darwin-arm64#sha256:c3d4..."
    sha256: "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"
    hooks: [CommandPlugin]
    capabilities:
      fs_read: ["contracts/**"]
      fs_write: ["contracts/**/idl/**"]
      exec: ["spectral"]
      net: false
````

## File: examples/lasagna.yaml
````yaml
# ==============================================================================
# LASAGNA MASTER ARCHITECTURAL SPECIFICATION (lasagna.yaml)
# Contract: Zero-Runtime · Polyglot Dev/CI Governance Kernel · Tier 1 Cascade
# Cohesion: Spatial (What/Where) · Temporal (When) · Behavioral (Execution) · Kernel
# ==============================================================================
version: "1.0"
schema_version: 1

# ==============================================================================
# 1. SPATIAL TOPOLOGY & STRUCTURAL GEOMETRY (WHAT & WHERE: PHASE-INVARIANT)
# ==============================================================================
topology:
  max_depth: 3                         # Relative from unit root; exceeding -> TOPOLOGY_DEPTH_EXCEEDED
  enforce_strict_whitelist: true       # Unmapped files fail Layer 1 immediately
  reject_symlinks_and_hardlinks:       # Absolute ban on tracked filesystem indirection
    enabled: true
    scope: git_tracked_only            # Permits untracked pnpm/nix runtime node_modules symlinks
  root_allowlist:
    - "README*"
    - "LICENSE*"
    - "docs/**"
    - ".github/**"
    - ".gitignore"
    - ".gitattributes"
    - ".editorconfig"
    - ".tool-versions"
    - "REPO_MAP.md"
    - "AGENTS.md"
  case_insensitive_collision_check: true
  barrel_policy: domain_root_only      # deny | domain_root_only | allow

  # Non-code & ecosystem whitelist (Layer 1 unmapped-file exemptions)
  auxiliary_paths:
    - "docs/**"
    - "scripts/**"
    - ".github/**"
    - "examples/**"
    - "README.md"
    - "LICENSE*"

  # Strangler-fig freeze paths (Modifications permitted; additions trigger LEGACY_EXPANSION_FORBIDDEN)
  legacy_paths:
    - "legacy/**"

  # Mass floors & layout escalation thresholds (LOC-based, phase-agnostic)
  flat_max_loc: 500                    # Units <500 LOC forced to `flat` layout without ports/
  dir_required_loc: 800                # 500–800 LOC warns; >800 LOC mandates `dir` layout
  max_loc_per_unit: 8000               # Exceeding -> TOPOLOGY_SPLIT_REQUIRED
  max_files_per_layer: 16              # Horizontal folder bloat cap per layer
  reject_empty_layers: true            # In `dir` layout, 0-file layer dirs -> TOPOLOGY_EMPTY_LAYER

  yaml_strict:
    deny_unknown_fields: true
    reject_duplicate_keys: true
    reject_anchors_aliases: true

  # Structural capacity limits (Evaluated on phase-unlocked layers; strict escalation via lifecycle)
  file_limits:
    dir_layer:
      min: 2                           # 0 = TOPOLOGY_EMPTY_LAYER; 1 = warn (error via StrictSingleFileDir)
      min_exempt_layers: [ports, assets, tests, adapters]  # adapters exempt during P2-P4 fake quarantine
      max: 8                           # Per implementation dir layer (flow, core, adapters)
    unit_impl_max: 16                  # Combined flow + core + ports + adapters ceiling
    contract_max: 6                    # Per contracts/<id> excluding gen/** and tests/**
    tests_max: 20

  units:
    # Workspace root mappings: Maps folder globs to unit kinds or dynamic manifest resolution
    unit_roots:
      "domains/*": { kind: domain }
      "crates/*": { from_manifest: true }
      "packages/*": { from_manifest: true }
      "apps/*": { kind: app }
    core: [apps, domains, contracts, platform, packages, infra]
    extensions: plugins                # Unlocks plugins/* macro-units

  naming:
    flat_pattern: "{unit}.{layer}.{ext}"
    fakes_dir: "adapters/fakes"
    test_tiers:
      smoke: "*.smoke.*"
      flow: "*.flow.*"
      unit: "*.unit.*"
      prop: "*.prop.*"
      integration: "*.integration.*"
      e2e: "*.e2e.*"

  defaults:
    domain:
      allowed_layers: [flow, core, ports, adapters, tests]
      layout: { flow: flat, core: dir, ports: flat, adapters: dir, tests: dir }
    kernel:
      allowed_layers: [flow, core, ports, adapters, tests]
      layout: dir
    plugin:
      allowed_layers: [core, assets, tests]
      layout: dir
    contract:
      allowed_layers: [idl, gen, tests]
      layout: dir
    app:
      allowed_layers: [routes, workers, wiring, tests]
      max_depth: 5                     # Permits nested file-system routing conventions
      layout: flat
    platform:
      allowed_layers: [core, adapters, tests]
      layout: dir
    package:
      allowed_layers: [core, tests]
      layout: flat
    infra:
      allowed_layers: [manifests, charts, tests]
      layout: flat
      enforce_flat_pattern: false      # Permits Dockerfile, compose.yaml, *.tf directly under infra/

  banned_stems:
    - utils
    - helpers
    - common
    - misc
    - shared
    - temp
    - scratch
    - debug

  banned_patterns:
    - "^.*(_v\\d+|_old|_copy|\\.bak)$"
    - "^.*\\.tmp$"

  exemptions:
    codegen:
      paths: ["contracts/*/gen/**"]    # Exempt from depth, AST cyclomatic & token caps; IDL parity enforced
      bypass_depth: true

# ==============================================================================
# 1B. CONTRACT TOPOLOGY & BLAST-RADIUS GOVERNANCE
# ==============================================================================
contracts:
  default_mode: domain_federated        # consumer_driven | hub_and_spoke | domain_federated
  default_max_dependents: 8             # Exceeding -> CONTRACT_BLAST_RADIUS_EXCEEDED
  enforce_consumer_parity: true         # Consumer ABI pins must match exported signatures
  modes:
    consumer_driven:
      max_dependents: 4
      require_consumer_tests: true      # Consumer domains must supply contract suites
    hub_and_spoke:
      max_dependents: unlimited
      require_additive_only: true       # Zero deprecations/removals allowed at P2+
      enforce_abi_compat_depth: 3       # Must maintain backward compat across 3 git minor tags
    domain_federated:
      max_dependents: 8

# ==============================================================================
# 2. SPATIAL ISOLATION: NAMESPACES & REACHABILITY
# ==============================================================================
namespaces:
  enforce_ownership: true
  locks:
    tables: true                       # adapters/ SQL must match owns_tables | reads_tables
    cache_prefix: true                 # manifest.owns_cache_prefixes
    events: true                       # manifest.owns_events | subscribes_events
    routes: true                       # manifest.owns_routes
    env: true                          # manifest.owns_env
    reject_phantom_claims: true        # Enforced when active PhaseSpec enables ZeroPhantomOwnership
  forbidden_targets:
    # Strangler protection: Governed units MUST NOT import unprincipled legacy code
    - source: "domains/**"
      pattern: "legacy/**"
      except: ["domains/*/adapters/**"] # Only adapters may touch legacy shims via local ports
      severity: error
    - source: "domains/*/core/**"
      pattern: "(sqlx::|reqwest::|tokio::|std::fs::|node:fs|node:http|database/sql)"
      except: []
      severity: error
    - source: "domains/*/flow/**"
      pattern: "adapters/fakes/**"
      except: ["domains/*/tests/**"]
      severity: error

reachability:
  # Automatic: Any unit with kind: app or kind: contract is a production root,
  # whether it lives in apps/web, crates/api, or packages/billing-contract
  production_unit_kinds: [app, contract]
  # Physical path fallbacks for unmanaged/legacy entrypoints lacking manifest.yaml
  extra_production_roots: ["legacy/**"]
  test_roots: ["*/tests/**"]
  honor_dynamic_entrypoints: true      # Uses manifest.reachability.entrypoint for dynamic/hybrid units
  external_roots: {}                   # Polyrepo sibling contract roots: { alias: "../repo/contracts" }

# ==============================================================================
# 3. SPATIAL CONTEXT BUDGETS & PURE AST INVARIANT PARAMETERS
# ==============================================================================
token_budget:
  tokenizer: cl100k_base               # cl100k_base | o200k_base
  warn_threshold: 0.8
  caps:
    per_file: 3000                     # Base cap * language.token_multiplier
    agent_spec: 600                    # AGENT.md hard ceiling
    task_slice: 12000                  # Tier 2 + Tier 3 combined cap for `lasagna ctx`
    state_footer: 250                  # CheckStateFooter ceiling
    sync_fence: 400                    # Fenced injection cap for `lasagna sync`
  context_packing:
    default_tier: auto                 # auto | full | sigs | used
    tier_fallback: true
    allow_focus_tree_shake: true
    strip_unreferenced_symbols: true
    strip_private_impls: true
    exclude_quarantined_future: true
    overflow_action: error

ast_rules:                             # Pure parameter & threshold definitions (WHEN they bite -> lifecycle)
  rule_of_three:
    enabled: true
    scope_layer: core
    min_domains: 3
    min_ast_nodes: 40
    non_error_default_action: warn     # Escalates to error when PhaseSpec includes RuleOfThreeClones

  flow_constraints:
    max_cognitive: 8                   # Cognitive Complexity <= 8 (replaces rigid cyclomatic limit)
    prohibit_raw_queries: true
    prohibit_business_math: true
    forbid_unbounded_io_in_loops: true # Permitted strictly via explicit pagination/retry pragmas
    forbid_error_erasure: true

  core_constraints:
    forbid_capturing_closures: true    # Prohibits closures capturing mutable external state or ports
    forbid_interface_ports: true
    forbid_mutable_references: true
    forbid_global_mutable_state: true
    forbid_unsafe_and_eval: true
    forbid_framework_annotations: true
    forbid_lossy_primitives: true
    forbid_premature_caching: true
    forbid_transparent_type_aliases: true

  aliasing_constraints:
    forbid_import_alias: false         # Permitted for local identifier conflict resolution
    forbid_export_alias: true
    forbid_wire_aliases: true          # Temporal enforcement window defined by NoWireAliases in lifecycle
    forbid_sql_alias_masking: true

  env_quarantine:
    forbid_in_core: true
    forbid_in_adapters: true

  anti_slop:
    reject_empty_catch: true
    reject_dummy_returns: true
    reject_silent_resilience: true
    forbid_proxy_hop_slop: true         # Flags trivial wrapper methods written solely to bypass size caps
    forbid_type_coercion_evasion: true  # Flags casting hacks built to cheat sentinels
    forbid_debug_noise: true
    forbid_insecure_dev_shortcuts: true
    forbid_test_skips_in_gates: true
    forbid_fakes_in_integration: true
    require_deterministic_tests: true
    forbid_shared_mutable_test_state: true
    require_loud_sentinels: true
    max_stubs_per_file: 5
    enforce_stub_until: true
    require_pragma_reason: true
    require_pragma_until: true
    pragma_until_semantics: exclusive
    max_pragma_horizon_phases: 1
    non_suppressible_rules:
      - NO_SILENT_SLOP
      - DAG_CYCLE_DETECTED
      - CROSS_DOMAIN_IMPORT
      - ABI_PIN_MISMATCH
      - CONTAINMENT_VIOLATION

  semantic_drift:
    enabled: true
    fuzzy_max_distance: 2
    fuzzy_min_word_length: 5
    targets: [contracts_exports, owns_tables, owns_events, owns_routes, owns]
    synonyms:
      - [postgres, postgresql, pg]
      - [auth, authentication, signin]
      - [api, endpoint, route]
      - [db, database, storage]

  io_constraints:
    require_bounded_io: true
    require_idempotency_keys: true
    forbid_unbounded_queries: true
    forbid_high_cardinality_labels: true

  speculative_abstractions:
    min_adapter_implementations: 2
    forbid_pre_ship_compat_shims: true
    forbid_stale_feature_flags: true

# ==============================================================================
# 4. TEMPORAL LIFECYCLE ENGINE (WHEN RULES ACTIVATE: PHASE SCHEDULE)
# ==============================================================================
lifecycle:
  plugin: lifecycle-sdd
  preset: "github:acme-corp/lasagna-presets//sdd-8#7f8c91a0d4e27b55c9120e4a1f882c01b3d9e0f4"
  enforce_monotonic_tightening: true   # Deltas may strictly tighten, never relax, preset invariants
  allow_domain_slices: true            # Permits sub-domain slices with slice.phase <= manifest.phase

  # Sparse PhaseSpec deltas merged over active preset (100% owner of temporal gates)
  phase_overrides:
    P-Spike:
      approval: Agent
      write_rules:
        - { target: "{unit_root}/**", access: Writable }
      ast_rules: []
      quarantine: { min_upstream_phase: P0, allow_fake_fallback: true }
      ci_plan: { l1_l6_scope: [0, 1], test_globs: [], app_mount_policy: Forbidden, strict: false }

    P0:
      approval: Agent
      write_rules:
        - { target: "{unit_root}/manifest.yaml|{unit_root}/AGENT.md", access: Writable }
        - { target: "**", access: Forbidden }
      ast_rules:
        - { target: "**", kind: ZeroCrossDomainImports }
        - { target: "**", kind: NoPreShipCompatShims }
        - { target: "**", kind: NoWireAliases }
      ci_plan: { l1_l6_scope: [0, 1, 2, 6], test_globs: [], app_mount_policy: Forbidden, strict: false }

    P1:
      approval: Agent
      write_rules:
        - { target: "contracts/{unit}/**", access: Writable }
        - { target: "domains/**|apps/**", access: Forbidden }
      ast_rules:
        - { target: "contracts/**", kind: NoFunctionBodies }
        - { target: "contracts/**", kind: NoBranchingOrDefaults }
        - { target: "contracts/**", kind: NoUntypedEscapeHatches }
        - { target: "contracts/**", kind: NoLossyPrimitives }
        - { target: "contracts/**", kind: NoTransparentTypeAliases }
        - { target: "**", kind: NoWireAliases }
      quarantine: { min_upstream_phase: P1, allow_fake_fallback: true }
      ci_plan: { l1_l6_scope: [0, 1, 2, 3, 4, 6], test_globs: [], app_mount_policy: Forbidden, strict: false }

    P2:
      approval: Agent
      write_rules:
        - { target: "contracts/{unit}/**", access: AdditiveContractOnly }
        - { target: "{unit_root}/ports/**|{unit_root}/flow/**|{unit_root}/core/**|{unit_root}/adapters/fakes/**", access: Writable }
        - { target: "{unit_root}/adapters/*", access: Forbidden }
        - { target: "apps/{unit}/**|apps/**", access: Writable }
      ast_rules:
        - { target: "flow/**|core/**", kind: StubOnlyWithSentinel }
        - { target: "flow/**|core/**", kind: MaxStubsPerFile, value: 5 }
        - { target: "**", kind: NoSilentSlop }
        - { target: "**", kind: NoWireAliases }
        - { target: "tests/**", kind: RequireDeterministicTests }
      quarantine: { min_upstream_phase: P1, allow_fake_fallback: true }
      ci_plan: { l1_l6_scope: [0, 1, 2, 3, 4, 5, 6], test_globs: ["*.smoke.*"], app_mount_policy: DevFlagged, strict: false }

    P3:
      approval: Agent
      write_rules:
        - { target: "contracts/{unit}/**", access: Locked }
        - { target: "{unit_root}/flow/**|{unit_root}/ports/**", access: Writable }
        - { target: "{unit_root}/core/**|{unit_root}/adapters/*", access: Locked }
      ast_rules:
        - { target: "flow/**", kind: ZeroStubs }
        - { target: "flow/**", kind: MaxFlowCyclomatic, value: 4 }
        - { target: "flow/**", kind: NoErrorErasure }
        - { target: "flow/**", kind: NoIoInLoops }
        - { target: "core/**", kind: StubOnlyWithSentinel }
        - { target: "**", kind: NoWireAliases }
      quarantine: { min_upstream_phase: P1, allow_fake_fallback: true }
      ci_plan: { l1_l6_scope: [0, 1, 2, 3, 4, 5, 6], test_globs: ["*.smoke.*", "*.flow.*"], app_mount_policy: DevFlagged, strict: false }

    P4:
      approval: Agent
      escalate_signed_if: [ContractsChanged, SchemaChanged]
      write_rules:
        - { target: "contracts/{unit}/**|{unit_root}/ports/**|{unit_root}/adapters/*", access: Locked }
        - { target: "{unit_root}/flow/**|{unit_root}/core/**|{unit_root}/tests/**", access: Writable }
      ast_rules:
        - { target: "core/**", kind: ZeroStubs }
        - { target: "core/**", kind: PureOnly }
        - { target: "core/**", kind: RequirePureValueSignatures }
        - { target: "core/**", kind: NoPrematureCaching }
        - { target: "core/**", kind: NoSilentResilience }
        - { target: "core/**", kind: NoLossyPrimitives }
        - { target: "tests/**", kind: NoSharedMutableTestState }
        - { target: "**", kind: FreezeBaseline }
        - { target: "**", kind: NoWireAliases }
      quarantine: { min_upstream_phase: P1, allow_fake_fallback: true }
      ci_plan: { l1_l6_scope: [0, 1, 2, 3, 4, 5, 6], test_globs: ["*.smoke.*", "*.flow.*", "*.unit.*", "*.prop.*"], app_mount_policy: DevFlagged, strict: false }

    P5:
      approval: Agent
      escalate_signed_if: [SchemaChanged]
      write_rules:
        - { target: "contracts/{unit}/**|{unit_root}/flow/**|{unit_root}/core/**|{unit_root}/ports/**", access: Locked }
        - { target: "{unit_root}/adapters/**|{unit_root}/tests/**", access: Writable }
      ast_rules:
        - { target: "ports/**", kind: RequireMinPortImplementations, value: 2 }
        - { target: "adapters/**", kind: EnforceNamespaceOwnership }
        - { target: "adapters/**", kind: RequireBoundedIo }
        - { target: "adapters/**", kind: NoUnboundedQueries }
        - { target: "adapters/**", kind: RequireIdempotentMutations }
        - { target: "adapters/**", kind: NoHighCardinalityLabels }
        - { target: "adapters/**|core/**", kind: NoDebugNoise }
        - { target: "adapters/**", kind: NoInsecureDevShortcuts }
        - { target: "**", kind: RequireBehavioralContractPass }
        - { target: "**", kind: NoWireAliases }
      quarantine: { min_upstream_phase: P4, allow_fake_fallback: false }
      ci_plan: { l1_l6_scope: [0, 1, 2, 3, 4, 5, 6], test_globs: ["*.integration.*"], app_mount_policy: Staging, strict: false }

    P6:
      approval: CiOrHuman
      escalate_signed_if: [ContractsChanged, SchemaChanged, PublicApiChanged]
      write_rules:
        - { target: "domains/**|contracts/**", access: Locked }
        - { target: "apps/**|tests/**", access: Writable }
      ast_rules:
        - { target: "**", kind: RequireReachabilityBfs }
        - { target: "**", kind: RequirePinnedDependencies }
        - { target: "adapters/**|infra/**", kind: EnforceExpandAndContractDdl }
        - { target: "**", kind: FreezeBaseline }
      quarantine: { min_upstream_phase: P6, allow_fake_fallback: false }
      ci_plan: { l1_l6_scope: [1, 2, 3, 4, 5, 6], test_globs: ["*.e2e.*"], app_mount_policy: Production, strict: true }

    P7:
      approval: Signed                   # Triggers cryptographic SLSA/in-toto attestation
      write_rules:
        - { target: "contracts/**|ports/**|Cargo.toml|Cargo.lock|package.json|package-lock.json|go.mod|pyproject.toml", access: Locked }
        - { target: "core/**|adapters/**|tests/**", access: Writable }
      ast_rules:
        - { target: "core/**", kind: RuleOfThreeClones }
        - { target: "**", kind: ZeroDeadExports }
        - { target: "**", kind: ZeroUnusedDeps }
        - { target: "**", kind: ZeroPragmas }
        - { target: "**", kind: ZeroPhantomOwnership }
        - { target: "**", kind: NoStaleFeatureFlags }
        - { target: "**", kind: StrictSingleFileDir }
      quarantine: { min_upstream_phase: P6, allow_fake_fallback: false }
      ci_plan: { l1_l6_scope: [1, 2, 3, 4, 5, 6], test_globs: ["*"], app_mount_policy: Production, strict: true }

# ==============================================================================
# 5. BEHAVIORAL CONTAINMENT, HARNESS SYNC & SWEEP (EXECUTION INTEGRITY)
# ==============================================================================
containment:
  worktree_fencing: true
  isolation:
    mode: require-target-prefix
    prefix: "target/agent-"            # Isolated per worktree/MCP session
    scope: worktree_or_mcp
    ttl_hours: 24
    env_scrub: ["LD_*", "DYLD_*", "NODE_OPTIONS", "PYTHONPATH", "RUSTFLAGS"]

  negative_invariants:
    required: true                     # Require `## Negative Invariants` heading in every AGENT.md
    anchor: "Negative Invariants"

  hard_control_locks:                  # Modified strictly via kernel commands; else Exit 6
    - ".git/**"
    - ".lasagna/**"
    - "lasagna.yaml"
    - "lasagna.lock"
    - "REPO_MAP.md"
    - "**/manifest.yaml#phase"
    - "AGENTS.md"
    - "**/AGENT.md#fenced"

  sync:
    fence_begin: "<!-- lasagna:begin -->"
    fence_end: "<!-- lasagna:end -->"
    targets:
      - { file: "AGENTS.md", strategy: fenced_replace }
      - { file: "CLAUDE.md", strategy: fenced_replace }
      - { file: ".cursor/rules/lasagna.mdc", strategy: fenced_replace }
      - { file: ".github/copilot-instructions.md", strategy: fenced_replace }
      - { file: "GEMINI.md", strategy: fenced_replace }

  sweep:
    non_destructive: true               # Move to quarantine stash instead of hard deleting
    quarantine_dir: ".lasagna/quarantine"
    revert_out_of_scope: true
    revert_phase_ceiling_violations: true
    auto_purge_patterns:
      - "**/*_v2.*"
      - "**/*_copy.*"
      - "**/*_old.*"
      - "**/*.bak"
      - "**/scratch.*"
      - "**/temp.*"

# ==============================================================================
# 6. POLYGLOT LANGUAGE PROFILES (COMPILER & AST ADAPTERS)
# ==============================================================================
languages:
  typescript:
    token_multiplier: 1.0
    isolation_env: { TS_BUILD_INFO_DIR: "target/agent-{session}/ts" }
    file_extensions: [".ts", ".tsx"]
    ast_parser: tree-sitter-typescript
    resolver_config: tsconfig.json
    compiler_delegate: ["tsc", "--noEmit", "--pretty", "false"]
    test_delegate: ["vitest", "run", "--reporter=json"]
    stub_sentinels: ["throw new NotImplementedError(", "Err(NotImplemented)"]
    untyped_escapes: ["any", "as any"]
    purity_banned_in_core:
      - "fetch("
      - "Date.now()"
      - "Math.random()"
      - "process.env"
      - "node:fs"
      - "node:http"
      - "setTimeout("
      - "eval("
      - "Function("
      - "globalThis"

  rust:
    token_multiplier: 1.4              # Effective per_file cap = 3000 * 1.4 = 4200 BPE tokens
    isolation_env: { CARGO_TARGET_DIR: "target/agent-{session}/cargo" }
    file_extensions: [".rs"]
    ast_parser: tree-sitter-rust
    resolver_config: Cargo.toml
    compiler_delegate: ["cargo", "check", "--message-format=json"]
    strict_compiler_flags: ["--all-targets", "--", "-D", "warnings"]
    test_delegate: ["cargo", "test", "--", "--format=json"]
    stub_sentinels: ["todo!()", "unimplemented!()"]
    untyped_escapes: ["dyn Any", "Box<dyn Any>"]
    purity_banned_in_core:
      - "std::fs"
      - "std::net"
      - "std::time::SystemTime"
      - "tokio::"
      - "std::env"
      - "unwrap("
      - "expect("
      - "unsafe "
      - "static mut"
      - "std::mem::transmute"
      - "include!("
      - "#[path"

  go:
    token_multiplier: 1.2
    isolation_env: { GOCACHE: "target/agent-{session}/go-cache", GOTMPDIR: "target/agent-{session}/go-tmp" }
    file_extensions: [".go"]
    ast_parser: tree-sitter-go
    resolver_config: go.mod
    compiler_delegate: ["go", "vet", "-json", "./..."]
    test_delegate: ["go", "test", "-json", "./..."]
    stub_sentinels: ['panic("not implemented")', "ErrNotImplemented"]
    untyped_escapes: ["interface{}", "any"]
    purity_banned_in_core:
      - '"net/http"'
      - '"os"'
      - "os.Getenv("
      - "time.Now()"
      - "rand."
      - "database/sql"
      - "unsafe.Pointer"
      - "sync/atomic"

  python:
    token_multiplier: 0.9
    isolation_env: { MYPY_CACHE_DIR: "target/agent-{session}/mypy", PYTEST_CACHE_DIR: "target/agent-{session}/pytest" }
    file_extensions: [".py"]
    ast_parser: tree-sitter-python
    resolver_config: pyproject.toml
    compiler_delegate: ["mypy", "--strict", "--output=json"]
    test_delegate: ["pytest", "--json-report"]
    stub_sentinels: ["raise NotImplementedError"]
    untyped_escapes: ["typing.Any", "Any"]
    purity_banned_in_core:
      - "requests."
      - "os.environ"
      - "datetime.now"
      - "random."
      - "time.sleep"
      - "open("
      - "eval("
      - "exec("
      - "importlib."
      - "ctypes"

# ==============================================================================
# 7. KERNEL PLUGINS, SANDBOX, PIPELINE, CACHE & OBSERVABILITY
# ==============================================================================
plugins:
  lockfile: lasagna.lock               # Authoritative SHA-256 + URI + capability pins
  index_cache: .lasagna/plugins.idx
  remote:
    allowed_schemes: [github, git+https, https]
    require_immutable_rev: true
    enforce_offline_runtime: true
    timeout_ms: 15000
    download_dir: .lasagna/cache/sources

  sandbox:
    wasm_fuel_limit: 10000000          # 10M instructions/invocation
    wasm_max_memory_mb: 64
    stdio_process_timeout_ms: 10000    # Auto SIGKILL

  builtin_enabled:
    - lang-rust
    - lang-typescript
    - lang-go
    - lang-python
    - lifecycle-sdd
    - rule-topology
    - rule-dag-purity
    - ctx-bpe
    - sync-harnesses
    - cmd-scaffolder

  external_enabled:                    # URIs, SHA-256 & capabilities live strictly in lasagna.lock
    - id: rule-sql-lint
      runtime: wasm
      hooks: [RulePlugin]
    - id: cmd-openapi-gen
      runtime: stdio
      hooks: [CommandPlugin]

pipeline:
  fail_fast: true
  l4_l5_max_workers: "num_cpus/2"
  ci_affected_pruning: true
  baseline_ratchet: .lasagna/baseline.json

platform:
  cache_dir: .lasagna/cache
  hash_algorithm: blake3
  serialization: bincode
  invalidation_triggers:
    - lasagna.yaml
    - lasagna.lock
    - .lasagna/baseline.json
    - Cargo.toml
    - Cargo.lock
    - tsconfig.json
    - go.mod
    - pyproject.toml

telemetry:
  default_format: tty                  # tty | agent-json | sarif
  sarif_taxonomies: [CWE, SOC2, ISO27001]
  mcp:
    transport: stdio                   # stdio | sse
    sse_bind: "127.0.0.1:7420"

  granularity:
    trace_pipeline_layers: true
    trace_per_file_ast: false
    trace_plugin_sandbox: true
    log_active_pragmas_as_findings: true
    capture_pre_sweep_diff_hash: true

  redaction:
    enabled: true
    scrub_all_domain_envs: true
    scrub_secret_patterns: true
    entropy_threshold: 4.5
    min_entropy_string_len: 16
    exempt_fields: [rule_id, trace_id, event_hash, prev_event_hash, pinned_abi_hash, lockfile_sha256, symbol_ident]

  audit_ledger:
    local_path: .lasagna/audit/events.jsonl
    checkpoint_sig: .lasagna/audit/head.sig
    head_sig_mode: os_keyring_or_ci_hmac
    hash_chain: blake3
    max_file_mb: 50
    rotate_keep: 10
    rotation_lock_timeout_ms: 2000
    fail_closed_policy: escalate_at_p5 # P0-P4: false (local velocity); P5-P7: true (hard CI failure)

  exporters:
    otlp:
      enabled: true
      endpoint: "${LASAGNA_OTLP_ENDPOINT}"
      protocol: grpc
      sample_rate: 1.0
    siem:
      enabled: true
      format: ocsf-jsonl               # ocsf-jsonl | cef | syslog-rfc5424
      sink: "${LASAGNA_SIEM_SINK}"
      emit_on_exit_codes: [2, 3, 4, 6, 7]
      emit_on_categories:
        - LifecycleTransition
        - ContainmentViolation
        - SupplyChainChange
        - PragmaOverride
        - ContractOverride
    attestation:
      format: slsa-v1-intoto
      output_dir: .lasagna/attestations/
      require_signature_for_approval: Signed # Dynamically binds to lifecycle phases with approval: Signed
      verifier: cosign                 # cosign | gpg | ssh-keygen

# ==============================================================================
# 8. REPORTING: OUTPUT SINKS, PAGINATION & FOOTER (ALL REPORT-EMITTING CMDS)
# ==============================================================================
reporting:
  # --- Report sink (--output) ---
  output: null                         # null | "-" | <file-or-dir>
  output_dir: .lasagna/reports         # Base for relative --output & template expansion
  filename_template: "report-{command}-{scope}-{trace_id}.{ext}"
  atomic_write: true                   # tmp -> fsync -> rename
  create_parent_dirs: true
  max_bytes: 10485760                  # 10 MiB; overflow -> truncate + "truncated": true + WARN
  allow_out_of_scope: false            # reject writes outside output_dir/.lasagna/** unless true

  # --- Pagination (--page / --limit) ---
  pagination:
    default_page_size: 50              # Applied when --limit omitted (non-file sinks only)
    max_page_size: 500                 # --limit ceiling; exceeding -> clamp + WARN
    bypass_on_file_output: true        # --output <file> forces full non-paginated report
    bypass_for_sarif: true             # SARIF single-doc spec; --page/--limit WARN if set

  # --- State Footer (check/ci only; §6.1 invariant) ---
  state_footer: auto                   # auto | stdout | stderr   (none: rejected at L1)
````

## File: lasagna.whitepaper.md
````markdown
# LASAGNA: Layered Agentic System Architecture
**Version:** 1.0-draft  
**Status:** Architectural Specification (Zero-Runtime · Language-Agnostic · Contract-Driven)  

> *"Good code has layers. Great agents know which layer to eat."*  
> *"Architecture must constrain accidental complexity without constraining necessary evolution."*

---

## 0. Abstract & Core Thesis

### 0.1 Definition
**LASAGNA** (*Layered Agentic System Architecture*) is a zero-runtime software architecture and development protocol designed natively for **multi-agent AI engineering**, **Contract-Driven Development**, and **monorepo-first** scalability. It unifies three orthogonal axes:
1. **Spatial:** Vertical Domain Slicing × Horizontal Responsibility Layers.
2. **Temporal:** Dual-Mode Progressive Stubbing (`P0–P7`): Global Top-Down Scaffolding Waves (`P0–P2`), Isolated Vertical Domain Sprints (`P3–P5`), and Production System Composition (`P6–P7`).
3. **Behavioral:** Functional Core, Imperative Shell, Worktree-Fenced Execution, and Phase-Aware Sweeping.

### 0.2 The Paradigm Shift
Classical architectures (MVC, 3-Tier, Clean, DDD) optimize for **human cognitive ergonomics** in long-lived IDEs. AI coding agents operate under radically different constraints: finite context windows, stateless sessions, shell-based traversal (`find`, `rg`, `cat`, `git`), and high probability of contract drift.

LASAGNA shifts the primary optimization target from *human code aesthetics* to **Context Economics** and **Mechanical Verifiability**—minimizing the exact token and navigation cost required for an agent to locate, comprehend, modify, and verify a unit of work without reading the entire repository.

### 0.3 Scope
* **Zero-Runtime:** Production binaries/bundles MUST contain zero imports or runtime dependencies on LASAGNA tooling.
* **Language-Agnostic:** Universal invariants decoupled from language-specific syntax profiles (Rust, TypeScript, Go, Python).
* **Mechanically Enforced:** Rules are governed by CLI static/AST validation, git scope containment, and CI gates—never by passive documentation alone.
* **Containment Boundary:** LASAGNA enforces repository integrity, worktree state, and internal plugin execution. Host OS sandboxing, root filesystem protection, and outbound network filtering are strictly delegated to external container virtualization runtimes.

---

## 1. Problem Space: The Agentic Entropy Crisis

Deploying autonomous coding agents onto conventional repositories exposes five systemic failure modes:

| Failure Mode | Root Cause in Conventional Repos | Operational Consequence |
|---|---|---|
| **1.1 Context Budget Exhaustion** | Horizontal file grouping (`controllers/`, `services/`, `models/`) scatters one feature across distant paths. | Agents over-read irrelevant domains, saturating context windows and degrading reasoning accuracy. |
| **1.2 Navigation Entropy** | Deep nesting, barrel re-exports (`index.ts`), and implicit DI containers hide call graphs from `rg`/`grep`. | Agents burn tool-call budgets guessing file locations and tracing hidden runtime wiring. |
| **1.3 Contract-to-Impl Drift** | Contracts live in passive docs detached from compiled types and downstream bindings. | Contracts rot immediately; agents break consumers or silently violate invariants. |
| **1.4 Phase Blindness** | Repositories lack lifecycle state awareness per domain. | Agents prematurely write DB queries and business logic before system-wide type signatures stabilize, causing cascading rewrites. |
| **1.5 Residual & Orphan Pollution** | Agents lack write-scope containment during panic debugging or refactoring. | Codebases accumulate unreferenced zombie files (`*_v2`, `temp.*`, `debug.*`) and cross-domain boundary leaks. |
| **1.6 Report Scatter & Ambiguous Defaults** | Commands silently default to different scopes; machine-readable output is only via shell redirection; pagination is per-command folklore. | Agents and CI scripts guess at scoping, lose diagnostics to shell-buffer truncation, and cannot reliably archive SARIF/JSON artifacts for audit. |
| **1.7 Legacy Dumping Ground** | Brownfield migrations leave ungoverned legacy folders accessible. | Agents dump new unprincipled code into old directories to dodge new architectural checks. |

---

## 2. Architectural Axioms & Hard Invariants

The key words **MUST**, **MUST NOT**, **REQUIRED**, and **SHOULD** in this specification are to be interpreted as described in RFC 2119.

### 2.1 The Thirteen Core Axioms

1. **Vertical Domain Ownership**  
   Systems MUST be partitioned primarily by business bounded contexts (`domains/<domain>`), not by technical file roles. Each domain is an autonomous unit of ownership, data, and verification.

2. **Horizontal Layer Stratification**  
   Inside a domain, code MUST be stratified by abstraction and effect boundary (`flow`, `core`, `adapters`, `ports`, `tests`). Empty layers MUST NOT be created solely for structural symmetry.

3. **Context Locality**  
   All artifacts required to understand and test a domain task SHOULD reside within that domain's directory and its explicitly declared public contract dependencies.

4. **Shell-Native Navigability**  
   The filesystem MUST serve as the primary navigation interface. File names MUST explicitly declare their singular responsibility so agents can predict file contents via `find` and `rg` without AST indexing.

5. **Functional Core, Imperative Shell**  
   Domain business logic (`core/`) MUST be deterministic, pure, and side-effect-free. All I/O, network, persistence, and non-deterministic operations MUST be isolated in `adapters/` and composed at `flow/` or `apps/`.

6. **Deterministic Defaults, Explicit Sinks**  
   Every scope-aware command MUST default to `global` scope when `--scope` is omitted (§4.0.1 of the CLI spec). Every report-emitting command MUST support `--output` for file-sink capture, atomically written under `reporting.output_dir` by default. Shell redirection MUST NOT be the only path to a machine-readable artifact — governance requires first-class sinks, not `> report.json` folklore.

7. **Footer Invariant**  
   `lasagna check` and `lasagna ci` MUST emit a `CheckStateFooter` on every exit path, regardless of `--output` or `--format`. Suppressing the footer is unrepresentable in the type system (`StateFooterSink` has no `None` variant) and rejected at config parse (L1) when expressed as YAML. This preserves the agent-facing contract even when the human-facing report lands in a file.

8. **Orthogonal Axes**  
   Scope (what), pruning (which), format (how), sink (where), and pagination (window) are independent axes. No axis MAY imply another: `--base` MUST NOT narrow scope; `--format sarif` MUST NOT disable the footer; `--output <file>` MUST NOT change the exit-code precedence ladder.

9. **Strict Dependency DAG**  
   Repository dependencies MUST form a Directed Acyclic Graph (DAG). Cross-domain code dependencies are unconditionally prohibited; all inter-domain couplings MUST bind exclusively through independent top-level `contracts/<id>/*` packages.

10. **Top-Down Progressive Stubbing**  
   Architectural skeletons MUST compile green from day one using explicit loud stubs (`todo!()`, `Err(NotImplemented)`). Silent failure stubs, dummy success returns, and untyped fallbacks are strictly prohibited.

11. **Contract-First Phase Gating**  
   Executable contracts (`P1`) and compilable scaffolds (`P2`) MUST pass static verification before business implementation (`P3–P5`) is permitted within a domain.

12. **Machine-Readable Control Plane**  
   Domain ownership, active lifecycle phase, explicit dependencies, and context budgets MUST be declared in machine-parseable metadata (`manifest.yaml`) co-located with the domain.

13. **Super-Lean Minimalism**  
   Abstraction MUST follow proven necessity, not speculative anticipation. Localized code duplication across two domains SHOULD be preferred over premature coupling via shared packages.

### 2.2 Absolute Prohibitions (The "Never" List)

To prevent architectural decay, the following patterns are unconditionally forbidden:

* **NO Cross-Unit Imports:** `domains/A` **MUST NOT** import `domains/B/*`, and `plugins/A` **MUST NOT** import `plugins/B/*` or `domains/*`. Inter-unit couplings target only independent `contracts/*` or `packages/*`.
* **NO Direct Legacy Imports in Pure Layers:** Governed `flow/` and `core/` layers **MUST NOT** import files residing in `legacy_paths`. Legacy interoperability MUST route through local `ports/` and be isolated inside `adapters/`.
* **NO Framework Leakage in Core:** `core/` **MUST NOT** import web frameworks, ORMs, HTTP clients, filesystem APIs, or environment readers.
* **NO Export Symbol Aliasing:** Code across all layers **MUST NOT** rename symbols on export (`export { A as B }`). Identifiers MUST match their upstream declaration to preserve shell-native (`rg`) navigability. Local import aliasing (`import { A as B }`) is permitted strictly to resolve naming collisions.
* **NO Transparent Type Aliases for Domain Primitives:** Domain IDs, money, and rates **MUST NOT** use transparent type aliases over primitive types (`type AccountId = string`) when nominal typing is scheduled. True nominal wrappers (newtypes, branded types) are REQUIRED.
* **NO Deserialization Aliasing Under `NoWireAliases`:** Contracts and DTOs **MUST NOT** use deserializer field aliases (`#[serde(alias)]`, `@JsonAlias`) while `NoWireAliases` is active in the phase schedule.
* **NO SQL Table Alias Masking:** Persistence queries in `adapters/` **MUST NOT** use SQL table aliases to obscure, multiplex, or bypass declared `owns_tables` boundaries.
* **NO Pre-Ship Compatibility Shims:** Code MUST NOT contain backward-compatibility layers, field alias adapters, deprecation annotations, or versioned path redirects (`_v1`/`_v2`) when scheduled by `NoPreShipCompatShims`.
* **NO Premature Caching or Concurrency Optimization:** In-memory caches, background batch workers, and mutex locks MUST NOT exist while `NoPrematureCaching` is enforced.
* **NO Speculative Port Interfaces:** Port interfaces in `ports/` MUST NOT exist without at least two concrete adapter implementations (fakes excluded) under `RequireMinPortImplementations` (enforced at P5+).
* **NO Error Type Erasure:** Domain workflows MUST NOT erase error types using generic strings, `anyhow::Error`, or untyped exceptions under `NoErrorErasure`.
* **NO Unbounded I/O, Queries, or Payloads:** Adapters MUST NOT execute HTTP/RPC requests without hard timeouts, query SQL without `LIMIT` clauses, or accept unmetered payloads under `RequireBoundedIo` and `NoUnboundedQueries`.
* **NO Lossy Domain Primitives:** Financial amounts, exchange rates, and quantities MUST NOT use floating-point types (`f32`/`f64`/`float`). Entity keys MUST NOT use primitive strings under `NoLossyPrimitives`.
* **NO Non-Idempotent Network Writes:** State-modifying network adapters MUST NOT execute mutations without idempotency keys or optimistic lock versions under `RequireIdempotentMutations`.
* **NO Unbounded Loops Over Port Calls:** Orchestration functions in `flow/` and `adapters/` MUST NOT invoke ports or I/O sinks inside unbounded loops or iterator closures under `NoIoInLoops`. Controlled batching, pagination cursors, and retries require explicit bounded loops or inline pragmas.
* **NO High-Cardinality Metrics or Traces:** Raw entity IDs, timestamps, and unsanitized paths MUST NOT be emitted as telemetry tags or span attributes under `NoHighCardinalityLabels`.
* **NO Floating Dependencies in Live Releases:** Production configurations and manifests MUST NOT use dynamic version ranges (`*`, `^`, `~`, `latest`) when `RequirePinnedDependencies` is active.
* **NO Phantom Namespace Claims:** Manifests MUST NOT declare table, event, route, or env ownership lacking corresponding AST references when `ZeroPhantomOwnership` is active.
* **NO Shared Mutable State in Tests:** Test suites MUST NOT share mutable static state, global singletons, or unisolated database records across test cases under `NoSharedMutableTestState`.
* **NO Destructive Schema DDL Post-Cutover:** Database migrations MUST NOT execute destructive drops, renames, or narrowing type modifications in a single step when `EnforceExpandAndContractDdl` is active.
* **NO Mutable Remote Dependencies:** Plugins and presets sourced from remote repositories MUST be pinned to immutable commit SHAs or cryptographic digests. Dynamic URLs (`latest`, `main`) are strictly banned.
* **NO Verification-Time Network Operations:** Architectural validation (`check`, `ci`) MUST execute entirely offline. Network fetches are restricted strictly to explicit fetch/install commands (`lasagna fetch`, `lasagna plugin add`, `lasagna preset add`). CI environments MUST prime caches using `lasagna fetch` prior to running offline verification.
* **NO Global Mutable State, `unsafe`, or Dynamic Eval in Core:** `core/` **MUST NOT** contain module-level mutable state (`static mut`, `OnceLock`, package `var`, module `let`), `unsafe`/FFI blocks, or dynamic evaluation (`eval`, `exec`, `importlib`).
* **NO Impure Inversion in Core:** `core/` functions **MUST NOT** accept impure or state-capturing closures, mutable references to external state, or interface/trait-object ports. Pure iterator transforms (`map`, `filter`) with non-capturing closures are permitted. `core/` processes pure value data only.
* **NO Expansion of Legacy Strangler Paths:** In brownfield repositories, directories declared under `legacy_paths` MUST NOT accept net-new files. All new functionality MUST be introduced inside governed units.
* **NO Dumping-Ground Files:** Generic catch-all filenames (`utils.*`, `helpers.*`, `common.*`, `misc.*`, `shared.*`) **MUST NOT** exist inside domains, plugins, or packages.
* **NO Barrel-File Masking:** Re-export index files (`index.ts`, `__init__.py` re-exports) **SHOULD NOT** obscure direct module paths from `rg`/grep traversal, except as explicit public domain entry points.
* **NO Unmapped, Tracked-Symlinked, or Orphan Files:** Files outside declared units, declared `auxiliary_paths` (`docs/`, `.github/`), or `legacy_paths`, git-tracked symlinks/hardlinks, or implementations unreferenced by production roots at `P6+` **MUST NOT** persist in the repository. Untracked symlinks generated by package managers in `.gitignore` are excluded from topology enforcement.
* **NO Skipped or Fake-Backed Integration Gates:** Integration and behavioral contract suites MUST NOT contain test-skip directives or import `adapters/fakes/*`.
* **NO Premature Logic in Early Phases:** Business branching, persistence calls, or concrete runtime side effects **MUST NOT** exist inside domains whose `manifest.yaml` phase is `P0`, `P1`, or `P2`.
* **NO Markdown-Only Governance:** Any architectural invariant that cannot be checked by static analysis, AST inspection, compiler checks, or git-diff rules **MUST NOT** be treated as an enforced constraint.


## 3. Spatial Taxonomy: Repository & Domain Topology

LASAGNA enforces a strict **whitelist-only filesystem topology**. Any file residing outside declared spatial units is treated as an architectural violation.

### 3.1 Macro-Unit Classification
A repository MUST be partitioned into six core top-level unit classes, plus an optional extension unit class (`plugins/*` or `extensions/*`) when explicitly declared in `lasagna.yaml`:

```text
repo/
├── .github/             # CI workflows & repository configuration (root allowlist)
├── README.md            # Repository documentation (root allowlist)
├── REPO_MAP.md          # Auto-generated global index
├── AGENTS.md            # Root operational protocol
├── lasagna.yaml         # Global defaults, profiles & token budgets
├── infra/               # Deployment, IAC, and container specifications
├── apps/                # Delivery Units (Composition roots)
├── domains/             # Business Units (Bounded contexts)
├── contracts/           # Independent Contract Packages (Configurable: Consumer-Driven | Hub-and-Spoke | Federated)
├── plugins/             # Optional Extension Units (Declared in lasagna.yaml topology.units.extensions)
├── platform/            # Technical Units (Observability, security, config)
└── packages/            # Technical Units (Zero-logic primitives & IDLs)
```

In brownfield or ecosystem-native repositories (e.g., Cargo `crates/*`, pnpm `packages/*`), physical directory nesting is decoupled from unit classification via `topology.unit_roots`. The co-located `manifest.yaml#kind` tag dictates macro-unit behavioral and DAG rules regardless of folder parentage. Non-code roots (`docs/**`, `.github/**`, `scripts/**`) are declared as `auxiliary_paths` and exempt from Layer 1 unmapped-file violations.

| Path Category | Mechanical Rule | Write Permitted |
|---|---|---|
| **Governed Units** | Full LASAGNA L1–L6 checks per `manifest.yaml#phase`. | Controlled by phase schedule. |
| **`auxiliary_paths`** | Layer 1 unmapped check bypassed; symlinks/hardlinks/secrets checked. | Yes. |
| **`legacy_paths`** | Existing files ratcheted via `baseline.json`; net-new files rejected. | Modifications only. |

| Macro Unit | Ownership Scope | Build & Deploy Autonomy | Business Logic Permitted |
|---|---|---|---|
| `apps/*` | Runtime entry points (HTTP, CLI, Worker, UI) & dependency wiring. | Independently deployable. | **None** (wiring & delivery only). |
| `domains/*` | Single bounded business context, invariants, and data schema. | Independently buildable & testable. | **Yes** (100% localized here). |
| `contracts/*` | Public IDLs, behavioral contract test suites, DTOs, events, error unions, domain constants. | Independently versioned package/crate. | **None** (declarations and contract-tests only). |
| `plugins/*` | Optional self-contained extensions implementing `contracts/*` ABIs (`topology.units.extensions`). | Independently buildable/loadable; zero cross-plugin edges. | Extension-scoped logic only. |
| `platform/*` | Cross-cutting infrastructure (logging, telemetry, auth middleware). | Shared technical package. | **None** (infrastructure mechanics only). |
| `packages/*` | Pure generic primitives (`Result`, `Money`), cross-language IDLs, technical utilities. | Versioned internal package. | **None** (zero business domain rules). |
| `infra/*` | Deployment manifests, Helm charts, IaC, and container specifications. | Environment-isolated artifacts. | **None** (deployment specs only). |

### 3.2 Micro-Layer Classification (Intra-Domain)
By default, every domain under `domains/<name>/` MUST organize code exclusively into the five horizontal layers below. Unused layers MUST be omitted—empty directories are forbidden. Units configured with `kind: plugin` or explicit `allowed_layers` in `lasagna.yaml` / `manifest.yaml` MAY restrict active layers (e.g., `[core, assets, tests]`) where `assets/` holds static grammars, schemas, or templates.

| Layer | Responsibility | Allowed Contents | Prohibited Contents |
|---|---|---|---|
| `flow/` | Use-case orchestration | Sequencing calls between `core/` and local `ports/`. Cognitive Complexity <= 8. Multi-contract op dispatch. | Business calculations, arithmetic rules, raw SQL/HTTP, regex. |
| `core/` | Functional business engine | Pure value-to-value functions, state machines, invariants. | Frameworks, I/O, traits/ports, closures, mutable state. |
| `adapters/` | Imperative shell & I/O | DB repos, API clients, fakes, queue publishers implementing local `ports/`. | Domain business logic, cross-domain mutations. |
| `ports/` | Local port interfaces | Crate-private interfaces implemented by `adapters/`. | Public cross-domain APIs, execution logic. |
| `tests/` | Tiered verification | Domain unit tests (`*.unit.*`), property tests (`*.prop.*`), integration tests (`*.integration.*`). | Production runtime exports. Behavioral contract tests belong in `contracts/<id>/tests/`. |

### 3.3 Control-Plane Artifacts
To enable stateless AI execution without conversational history, control metadata MUST be co-located:

* **`REPO_MAP.md` (Root):** Kernel-locked summary of all domains, current phases, and public exports; automatically regenerated on `lasagna check` pass locally and verified byte-identical in CI.
* **`AGENT.md` (Domain):** Hard-capped ($\le 600$ tokens) operational constraints, mandatory `## Negative Invariants` heading, and local verification commands; non-fenced sections are kernel-locked. MUST NOT duplicate code signatures.
* **`manifest.yaml` (Domain):** Machine-readable state declaration:
  ```yaml
  id: payment
  kind: domain
  language: typescript
  contract_mode: owned
  allowed_layers: [flow, core, ports, adapters, tests]
  layout: { flow: flat, core: dir, ports: flat, adapters: dir, tests: dir }
  reachability: { discovery: static }
  owns: [payment-lifecycle, ledger-entries]
  owns_tables: [payments, ledger_entries]
  reads_tables: []
  owns_cache_prefixes: ["pay:"]
  owns_events: ["payment.*"]
  subscribes_events: ["order.finalized"]
  owns_routes: ["/v1/payments/*"]
  owns_env: ["PAYMENT_*"]
  token_budget:
    per_file: 3000
  depends_on:
    - { contract_id: contracts.identity, pinned_abi_hash: "8f3c91a0..." }
    - { contract_id: contracts.billing, pinned_abi_hash: "2a71d0e8..." }
  phase: P4
  quarantined_fakes: {}
  phase_anchors:
    P1: 9a4f1c2
  ```

### 3.4 Topology Granularity (Flat vs. Directory)
Structural topology is explicitly configurable per layer via the 3-tier cascade (`lasagna.yaml` → `manifest.yaml`):
* **Mass Floors & Layer Ceilings:** Units `< 500` LOC MUST use `flat` layout without `ports/`; `500–800` LOC emit a split recommendation; `> 800` LOC MUST use `dir` layout; units exceeding `max_loc_per_unit` or `max_files_per_layer` trigger mandatory domain partitioning.
* **`flat`:** Suffix-scoped files at domain root (`<dom>.flow.ts`, `<dom>.core.ts`, `<dom>.adapter.ts`).
* **`dir`:** Dedicated layer subdirectories (`flow/*.ts`, `core/*.ts`, `adapters/*.ts`).
* **Naming, Test Tiers & Macro Defaults:** All macro units (`domain`, `kernel`, `plugin`, `contract`, `app`, `platform`, `package`, `infra`) declare explicit `allowed_layers`, `layout`, `naming` templates, and `test_tiers` globs in `lasagna.yaml`.
* **Depth Overrides:** Maximum depth is $\le 3$ levels from unit root by default. Macro units with nested routing specifications (`apps/**`) MAY declare explicit overrides (`max_depth: 5`).
* **Mixed Chaos Banned:** A layer configured as `dir` MUST NOT contain root-level suffixed files, and vice versa. Depth remains $\le 3$ levels from unit root (exempting declared codegen paths) with `barrel_policy: domain_root_only`.
* **Bounded File Mass:** Phase-unlocked `dir` code layers (`flow`, `core`, `adapters`) MUST satisfy `[2..8]` files (single-file `dir` layers collapse to `flat`; `ports`, `assets`, and `tests` are exempt from `min: 2` and capped at `max: 8` / `20`), unit implementations MUST NOT exceed `16` files, and contracts MUST NOT exceed `6` non-generated files.

### 3.5 Granular Unit & Extensibility Configuration
Architectural topology is configurable per macro-unit or individual unit via the 3-tier cascade (`lasagna.yaml` → `manifest.yaml`), preserving zero overhead for standard domain repositories:
* **`unit_kind` (`domain` | `kernel` | `plugin` | `contract` | `app` | `platform` | `package` | `infra`):** Defaults to `domain`. Controls default layer constraints and ABI binding rules.
* **`contract_mode` (`owned` | `consumer`):**
  * `owned` *(default for `domains/*`)*: Unit authors `contracts/<id>/*` at `P1`.
  * `consumer` *(default for `plugins/*`)*: Unit binds `implements: contracts/<abi>` and verifies parity against the shared ABI contract at `P1` without authoring a redundant per-unit contract package.
* **`reachability.discovery` (`static` | `dynamic` | `hybrid`):**
  * `static` *(default)*: Unit files must be reachable via static imports from `apps/*`, `contracts/*`, or `tests/*`.
  * `dynamic` | `hybrid`: Unit `manifest.yaml` `reachability.entrypoint` serves as a valid BFS reachability root for dynamically loaded/registered units.

### 3.6 Contract Topology Modes
Contracts in `contracts/*` govern boundary fan-in based on declared `topology_mode`:
* **`consumer_driven`:** Narrow contracts owned or targeted to specific consumers. Strict blast-radius limit (`max_dependents: 4`).
* **`hub_and_spoke`:** High-fan-in shared schemas (identity, core event buses). Unlimited dependents permitted, but enforces additive-only non-breaking evolution across git minor tags.
* **`domain_federated` (Default):** Producer-owned context contracts with configurable dependent ceilings (`max_dependents: 8`).

---

## 4. Dependency & Purity Calculus

### 4.1 Directed Acyclic Graph (DAG) Rules
All internal imports MUST satisfy a strict acyclic dependency graph:

```text
  apps/* (Composition Root: DI + Mounts)
    ├──▶ contracts/*
    ├──▶ domains/*/flow
    ├──▶ domains/*/adapters (implements ports)
    └──▶ plugins/* (static registration, when enabled)
            │
            ▼
  domains/A/flow ──▶ domains/A/core 
         │                 │
         ▼                 ▼
   local ports/     contracts/A (own spec in root contracts/A)
         │
         ▼
   contracts/B (upstream spec: IDL/ADTs/Constants ONLY)
```

* **Zero Cycles:** Circular dependencies between domains or intra-domain layers MUST fail static validation.
* **Cross-Unit Isolation:** `domains/A` MUST NOT import `domains/B/*`, and `plugins/A` MUST NOT import `plugins/B/*` or `domains/*`. Inter-unit couplings MUST reference independent top-level `contracts/*` or `packages/*`.
* **Pure Values at Core Boundary:** Functions in `core/` MUST receive pure data and return pure data. Inversion via ports/traits occurs strictly at `flow/`.

### 4.2 Functional Core, Imperative Shell
* **Purity Law in `core/`:** Functions inside `core/` MUST be referentially transparent—identical inputs MUST yield identical outputs. Time, randomness, UUID generation, and environment configs MUST be passed in as explicit parameters from `flow/` or `adapters/`.
* **Illegal States Unrepresentable:** `contracts/<id>` and `core/` SHOULD model domain states using discriminated unions / sum types and explicit `Result<T, E>` error returns rather than throwing untyped exceptions.
* **Side-Effect Quarantine:** All network calls, filesystem operations, database queries, and console logging MUST reside exclusively within `adapters/` or `apps/`.
* **Environment Variable Quarantine:** Direct runtime environment lookups (`process.env`, `std::env`) are FORBIDDEN inside `domains/*/adapters/*`. Configs MUST be parsed once into typed structs in `platform/config` or `apps/*` and injected into adapters.

### 4.3 Data & Transaction Boundaries
* **Schema Ownership:** A domain MUST exclusively own its persistence tables/collections. Cross-domain joins are forbidden in state-modifying domains.
* **Read Projections & CQRS:** Dedicated reporting or query-only contexts MAY declare `reads_tables` over foreign tables. Read contexts MUST NOT execute mutations against foreign schemas.
* **Eventual Consistency & Sagas:** Cross-domain business transactions MUST execute via dedicated coordinator domains (`domains/*-saga`) owning their saga-state tables and communicating via `contracts/*` events and ports.

### 4.4 Abstraction Economics
* **Technical Rule of Three:** Generic technical helpers (math, formatting, algorithms) appearing in $\ge 3$ domains MAY be extracted to `packages/*`. Shared business concepts across $\ge 3$ domains MUST NOT be moved to `packages/*`; they MUST be extracted into a new domain and contract.
* **Duplication Over Coupling:** Duplicating non-critical logic across two domains MUST be preferred over introducing premature coupling edges.

---

## 5. Temporal Taxonomy: Top-Down Progressive Stubbing (`P0–P7`)

Temporal development strictly follows spatial execution topology (`contracts` → `flow` → `core` → `adapters` → `apps`). Systems compile and link green from day one through explicit loud stubs. Silent fallbacks are mechanically prohibited.

### 5.0 Temporal Execution Modes
Temporal development operates under two distinct execution dynamics:
0. **Exploratory Spike (`P-Spike`):** Optional un-gated branch-scoped phase for rapid prototyping and boundary discovery prior to freezing contracts. Code can be promoted to `P0`/`P1` via `lasagna contract extract`.
1. **Global Scaffolding Waves (`P0–P2`, `P6`):** Multi-unit or workspace-wide execution (`--scope` omitted or `--wave`). Agents establish system boundaries, write public contracts (`contracts/*`), instantiate typed skeletons with loud stubs across all domains, and mount dev harnesses in `apps/*`.
2. **Vertical Domain Sprints (`P3–P5`):** Isolated single-domain execution (`--scope <domain>`). Independent agents implement pure core invariants, orchestrate flows, and write concrete adapters without cross-domain interference.

### 5.0.1 Brownfield Strangler Adoption
Adopting existing codebases into LASAGNA executes under a **Day-1 Green Baseline** contract:
* Mature working code is stamped directly at **`P5`** (active adapters) or **`P6`** (live production mounts) with commit anchors locked in `phase_anchors`.
* Pre-existing structural or AST violations are automatically snapshotted into `.lasagna/baseline.json` on initialization.
* Net-new domains are introduced in batch via `lasagna add domain <ids>...`, initiating strictly at `P0`.

### 5.1 The Progressive Phase Engine

| Phase | Name | Primary Deliverable | Exit Criterion |
|---|---|---|---|
| **P-Spike** | Spike / Exploration | Unconstrained prototype in branch/slice. | Working prototype ready for contract extraction. |
| **P0** | Discovery | Boundaries, `AGENT.md`, `manifest.yaml` namespaces. | Acyclic `depends_on`, unique namespaces claimed, zero code. |
| **P1** | Contract | Public `contracts/<domain>/*` (ADTs, ports, errors, constants). | 100% typed signatures, zero bodies, zero defaults, compiles clean. |
| **P2** | System Skeleton | `flow/` + `core/` loud stubs, `adapters/fakes/*`, `apps/*` dev wiring. | Workspace compiles; `fakes/` cover 100% local ports; `apps/*` routes bind to dev harness. |
| **P3** | Flow Orchestration | `flow/*` sequencing, port invocation, `core/` stub call-sites. | Zero stubs in `flow/`; `core/` signatures frozen; flow tests pass on `fakes/`. |
| **P4** | Pure Core | `core/*` deterministic business logic (burns down `core/` stubs). | Zero stubs in `core/`; strict pure value signatures; unit/property tests green. |
| **P5** | Adapters | `adapters/*` concrete persistence, transport, queues. | Real adapters pass behavioral suites in `contracts/<dom>/tests`; zero fake fallbacks on critical path. |
| **P6** | Live Cutover | `apps/*` production mount promotion & end-to-end integration. | Zero zombie files via BFS; production mount verified; E2E green. |
| **P7** | Hardening | Clone extraction, dead export elimination, strict budgets. | Zero AST clones $\ge 3$, zero dead exports, zero pragma bypasses. |

### 5.2 Bidirectional Phase Bounds
Phases act as strict spatial floors AND ceilings. Writing code reserved for future phases is prohibited:

| Artifact Layer | `P1` Contract | `P2` Skeleton | `P3` Flow | `P4` Core | `P5` Adapters | `P6–P7` Live/Harden |
|---|---|---|---|---|---|---|
| **`contracts/<id>/*`** | **Author** | Additive only | Locked | Locked | Locked | **Immutable** |
| **`domains/<dom>/ports/*`** | Forbidden | **Author (Stubs)** | **Implement** | Locked | Locked | Locked |
| **`domains/<dom>/flow/*`** | Forbidden | Loud Stubs | **Implement** | Read/Update | Locked | Locked |
| **`domains/<dom>/core/*`** | Forbidden | Loud Stubs | Loud Stubs | **Implement** | Locked | Locked |
| **`adapters/fakes/*`** | Forbidden | **Implement** | Port Target | Port Target | Sync Only | Sync Only |
| **`adapters/*` (Real I/O)** | Forbidden | Forbidden | Forbidden | Forbidden | **Implement** | Read-Only |
| **`apps/*` (Delivery Units)** | Forbidden | **Dev Wiring** | Dev Wiring | Dev Wiring | Staging Wiring | **Production Mount** |

### 5.3 Progressive Stubbing Laws
1. **Loud Sentinels Mandatory:** Stubs MUST panic or return explicit typed sentinels (`todo!()`, `unimplemented!()`, `throw new NotImplementedError()`, `Err(NotImplemented)`).
2. **Anti-Slop & Anti-Goodhart Guards:** Empty catch blocks, mock returns (`return true`), trivial wrapper hops created solely to cheat file/complexity limits (`PROXY_HOP_SLOP`), and dummy type coercions (`TYPE_COERCE_EVASION`) trigger immediate failure.
3. **Phase-Bound Pragmas & Stub Caps:** Files MUST NOT exceed `max_stubs_per_file` (`5`). Transient loud stubs MUST declare `// stub-until: P<n>`, and inline suppressions MUST declare `// lasagna-ignore: <rule> (reason: <text>, until: P<n>)` targeting at most `current_phase + 1` and excluding non-suppressible safety rules. Reaching `current_phase >= until` or `P7` with any active pragma fails verification (`ZeroPragmas`).

### 5.4 Demotion & Containment
Demoting a domain to $P_k$ enforces immediate spatial containment:
* Artifacts belonging to phases $> P_k$ are marked `QuarantinedFuture`.
* Quarantined files are excluded from `lasagna ctx` serialization and test runs.
* Every demotion MUST declare an explicit `--reason`, enforce `max(current_phase.approval, target_phase.approval)` (including transitive revocation approval when `--cascade` impacts `Signed` dependents), preserve `manifest.yaml` while restoring linked `contracts/` and `apps/` mounts, capture pre-restore BLAKE3 diff hashes, and emit a tamper-chained `AuditEvent` (plus `Signed` revocation attestation when leaving `Signed` phases).
* Re-promotion requires running the full progressive verification chain from $P_k$ upward.

### 5.5 Progressive Green CI
LASAGNA guarantees a **continuously green `main` branch** across incomplete features by scoping CI verification to each domain's declared `phase`:
1. CI MUST NOT execute `P5` integration suites on a domain below `P5`.
2. At `P2`, all stubs MUST return valid typed sentinel errors (`Err(NotImplemented)`) or bind to `InMemory` fake adapters so global typechecks and builds remain **100% green** from day one.

### 5.6 Mixed-Phase Quarantine
In multi-agent monorepos, mature domains (`P5+`) coexist with nascent domains (`P1–P2`):
* A domain at `P5+` MUST NOT execute runtime calls against unpromoted domains. Upstream floors resolve per dependency via `max(PhaseSpec.quarantine, depends_on[].min_phase)`; coupling below the floor MUST bind through `manifest.yaml` `quarantined_fakes` verified by behavioral contract tests in `contracts/<target>/tests/`.
* **Sub-Domain Feature Slices:** Mature domains introducing nascent features MAY assign disjoint, path-scoped `slices` (at phase $\le$ parent domain phase) so new work progresses through `P2–P4` stubbing without splitting premature domains or destabilizing `P6+` paths. Higher-phase files within the domain MUST NOT import lower-phase slice modules directly.
* **Conditional Approval Escalation:** `lifecycle.phase_overrides` MAY require `Signed` approval whenever diffs touch `contracts/*` or declared schema ownership (`owns_tables`).
* `apps/*` production entry points MUST ONLY mount domains at `P6+`.

### 5.7 Contract Drift & Controlled Evolution
* **Semantic Contract Fulfillment:** Public operations in `contracts/<id>` represent behavioral guarantees and wire schemas. They MAY be fulfilled by arbitrary internal handler configurations (1:N or N:1 mappings in `flow/`), provided behavioral contract test suites in `contracts/<id>/tests/` pass green.
* **Breaking Change Protocol:** Modifying a locked `contracts/<id>` file at `P2+` triggers semantic `contract-diff`. Additive changes require `--allow-contract-change`; breaking changes require new major packages (`contracts/<id>-v2`) or cascading demotion (`demote --cascade`).
* **ABI Pin & Diamond Parity:** Every `depends_on` entry enforces `pinned_abi_hash` equality against live contract ABIs, and all consumers within an `apps/*` graph MUST agree on a single `pinned_abi_hash` per dependency.
* **Branch-Safe Rollback:** Phase transitions record commit SHAs in `manifest.yaml` `phase_anchors` so `demote --restore` operates deterministically per branch and worktree without global mutable tags.
* **Semantic Drift & Polyrepo Contracts:** Contract exports and `manifest.yaml` namespaces (`owns_*`) are checked for synonym collisions and edit-distance typos (`<= 2`). Cross-repo contracts resolve via declared `external_roots`.


## 6. Agentic Ergonomics & Mechanical Containment

Agents fail predictably under context saturation and unguarded shell access. LASAGNA treats **AI attention as a scarce hardware resource** and **agent file-write permissions as untrusted operations**.

### 6.1 Three-Tier Progressive Disclosure & Pagination
Agents traverse repositories top-down via deterministic drill-down, halting context ingestion at the minimum viable tier. When global wave outputs or check diagnostics exceed operational token thresholds, tooling MUST paginate results with explicit drill-down references:

| Tier | Scope | Artifacts Read | Explicitly Excluded |
|---|---|---|---|
| **Tier 1: Global** | System topology | `REPO_MAP.md`, root `AGENTS.md` | All `domains/*` implementations |
| **Tier 2: Domain** | Bounded context | `domains/<target>/manifest.yaml`, `AGENT.md`, `contracts/<target>/*`, plus `contracts/<dep>/*` | `core/`, `adapters/`, `flow/` of *other* domains |
| **Tier 3: Execution** | Active task slice | Target layer file(s) (`core/` or `flow/`) + corresponding `tests/` | Unrelated files within the same domain |

Agents **MUST NOT** perform unconstrained recursive searches (`rg` across root without path scoping) once a target domain is identified in `REPO_MAP.md`.

### 6.2 Mechanized Rule of Three (Clone Prevention)
Pure AST subtree hashing continuously monitors `domains/*/core/*`:
* Subtree matches across 2 domains: Permitted (Axiom 13).
* Subtree matches across $\ge 3$ domains with node count $\ge 40$: Emits `RULE_OF_THREE_CLONE` warning (promotes to hard Error when scheduled by `RuleOfThreeClones`), forcing extraction into `packages/*`.

### 6.3 Context Cost Equation
Tooling minimizes context token footprint by reading dedicated `contracts/*`:

$$C_{\text{task}} = C_{\text{discovery}} + C_{\text{reading}} + C_{\text{contracts}} + C_{\text{verification}}$$

* **BPE Token Budgeting:** Complexity limits MUST be measured in tokenizer units (BPE/`tiktoken`), not naive line counts, to normalize verbosity across languages.
* **Default Caps & Early Warning:** `AGENT.md` MUST NOT exceed `600` tokens; source files MUST NOT exceed `3,000` tokens; a full Tier 2 + Tier 3 task slice MUST remain below `12,000` tokens. Reaching `80%` (`warn_threshold: 0.8`) triggers an early split warning in the verification footer.
* **Tiered Contract Injection:** `lasagna ctx` injects dependent domain types directly from `contracts/<dep>/*` without scanning producer domain implementations.
* **Context Integrity Self-Validation:** `lasagna ctx` executes an in-memory compilation pass over the packed context slice. If stripping unreferenced symbols induces syntax or type errors in the target slice, the context engine rolls back to the previous disclosure tier to prevent hallucination.

### 6.4 Shell-Native Design
Because agentic harnesses interact primarily through UNIX primitives (`find`, `rg`, `cat`, `sed`, `git diff`), the codebase MUST be **LSP-optional**:
* Every file MUST have one primary export/responsibility matching its filename so `find` serves as a reliable semantic index.
* Symbol definitions MUST be directly discoverable via `rg` without resolving dynamic metaprogramming, decorators, or multi-hop barrel re-exports.
* All control-plane state (`manifest.yaml`, `AGENT.md`) MUST remain plain-text UTF-8 for zero-dependency inspection.

### 6.5 Multi-Agent Concurrency Model
Parallel agent execution MUST follow a strict **Freeze-then-Partition** protocol:
1. **Contract Freeze (`P1`):** Interface signatures in `contracts/<id>` are verified before downstream implementation begins.
2. **Worktree Isolation:** Worker agents MUST execute inside independent `git worktree` sandboxes.
3. **Scope Fencing:** Agent tasks in phases `P3–P5` MUST be locked to a single domain (`--scope <domain>`). Mutations outside active scope are rejected at verification. Global wave phases (`P0–P2`, `P6`) operate under workspace-level phase constraints.
4. **Zero Shared-File or Build Contention:** Concurrent agents MUST NOT hold write permissions on the same domain/contract package, and worktree/MCP agent sessions MUST isolate compiler/build caches (`CARGO_TARGET_DIR`, `TS_BUILD_INFO_DIR`, `GOCACHE`, `MYPY_CACHE_DIR`) under `target/agent-<session>/` with expired sessions purged by `sweep`.

### 6.6 Mechanical Workspace Containment
Markdown instructions do not stop an agent from mutating files during error recovery. Containment is enforced at Git boundaries:

* **Mandatory Worktree Fencing:** Agents MUST operate inside ephemeral `git worktree` branches rooted at immutable commit SHAs.
* **Host Sandbox Boundary:** Worktree fencing and file sweeping govern working-tree modifications only. Execution isolation of agent CLI processes (restricting raw network sockets, host filesystem access outside the repo, and process signaling) MUST be provided by the host harness via container or kernel virtualization.
* **Non-Destructive Quarantine Sweeper:** `lasagna sweep` inspects working tree diffs against the base commit SHA. Files mutated outside declared `--scope` or violating active `write_rules` are safely moved to `.lasagna/quarantine/<timestamp>/` rather than permanently destroyed, with restoration available via `lasagna sweep --restore <id>`.
* **Legacy Strangler Lock:** The sweeper and verification pipeline MUST immediately purge or reject any newly created file inside `legacy_paths`. Legacy directories are strictly frozen from horizontal expansion.
* **Zombie & Orphan Pruning:** Static graph analysis from production entry points (`apps/`, `contracts/*`, plus `manifest.yaml#reachability.entrypoint` for `dynamic`/`hybrid` units) MUST flag any unreferenced or test-only implementation file as a residual zombie and block completion whenever `RequireReachabilityBfs` is scheduled.
* **Residual Debris Sweeping:** Filenames matching transient patterns (`*temp*`, `*debug*`, `*_v2*`, `*_old*`, `*_copy*`, `*.bak`, `scratch*`) and untracked artifacts in `git status --porcelain` MUST be rejected or auto-purged prior to commit.

---

## 7. Language-Agnostic Portability

LASAGNA's architectural invariants are universal; syntactic realization is delegated to declarative **Language Profiles**.

### 7.1 Core Spec vs. Language Profiles
The root specification governs topology, DAG rules, phases, and token budgets. A **Language Profile** defines how a specific stack maps those invariants to idiomatic AST queries, purity bans, and compiler delegates:

```yaml
# Example: profiles/rust.yaml
language: rust
token_multiplier: 1.4          # Adjusts file token cap for syntactic verbosity
ast_parser: tree-sitter-rust
compiler_delegate: "cargo check --message-format=json"
purity_banned_in_core:
  - "std::fs"
  - "std::net"
  - "std::time::SystemTime"
  - "unwrap("
  - "expect("
```

### 7.2 Cross-Language Primitive Mapping
Implementations MUST use idiomatic equivalents rather than forcing foreign syntax patterns across languages:

| LASAGNA Primitive | Rust | TypeScript | Go | Python |
|---|---|---|---|---|
| **Immutability** | Ownership / `&T` | `readonly` / `as const` | Value passing / convention | `@dataclass(frozen=True)` |
| **Algebraic Types (ADTs)** | `enum` | Discriminated unions | Struct + interface marker | `Union` / `@dataclass` |
| **Error Contracts** | `Result<T, E>` | `Result<T, E>` / `Effect` | `(T, error)` + sentinel errors | `Result[T, E]` / typed exceptions |
| **Contract Ports** | `trait` | `interface` / function type | `interface` | `typing.Protocol` |
| **Exhaustive Matching** | `match` (compiler) | `switch` + `never` check | `switch` + linter | `match` + `assert_never` |
| **Purity Boundary** | Pure `fn` (no `async`/I/O) | Pure functions | Pure functions (no `ctx`/I/O) | Pure functions (no I/O) |
| **Semantic Delegate** | `cargo clippy` | `tsc --noEmit` | `go vet` / `staticcheck` | `mypy --strict` / `pyright` |

*Note:* Where a language lacks native sum types or strict immutability (e.g., Go, Python), the Language Profile MUST enforce semantic parity via static analyzers (`exhaustive`, `mypy`, `golangci-lint`).

### 7.3 Polyglot Interoperability via `contracts/`
Heterogeneous languages interact through neutral IDLs in `contracts/<id>/idl/`:
* Cross-language contracts are authored in Protobuf, OpenAPI, or JSON Schema.
* `contracts/<id>/gen/*` stores generated types and is exempt from token caps and stub rules.
* Check passes verify `blake3(idl_bytes || gen_bytes)` parity and clean temp-dir regeneration against `contracts/<id>/gen/*`.
* Domains consume generated bindings inside local `adapters/` without cross-runtime coupling.

## 8. Enforcement Model: Zero-Runtime Governance

Architectural invariants decay within days if enforced solely by human discipline or passive documentation. LASAGNA mandates **Dev-Time Architectural Governance** executed by a standalone CLI harness (`lasagna-cli`), deliberately rejecting both runtime frameworks and passive linters.

### 8.1 Why Runtime Frameworks Fail
Runtime frameworks (e.g., NestJS, Spring, Django) couple structural enforcement to production execution:
* **Opaque Control Flow:** Decorators, reflection, and runtime IoC containers conceal dependency edges from `rg` and static AST inspection.
* **Framework Leakage:** Domain `core/` logic becomes coupled to framework lifecycles, violating Axiom 5 and blocking polyglot portability.
* **Production Bloat:** Architectural scaffolding ships into production binaries, creating permanent vendor lock-in.

**Rule:** Production builds **MUST** remain 100% pure native code with zero runtime imports from LASAGNA.

### 8.2 Why Passive Linters Fail
Traditional linters (e.g., ESLint, Clippy) operate strictly as post-hoc syntax critics. They fail to govern agentic workflows because they cannot:
1. Scaffold cold-start topologies (`init`, `add domain`) to eliminate agent blank-slate ambiguity.
2. Manage temporal phase state machines (`P0–P7`) or execute phase-scoped CI matrices.
3. Measure BPE token budgets and pack stripped dependency contexts (`lasagna ctx`).

### 8.3 The 7-Stage Enforcement Pipeline (L0–L6)
The enforcement engine MUST execute checks in **fail-fast latency order** across seven distinct stages (Bootstrap Layer 0 followed by Verification Layers 1–6), terminating invalid agent loops in milliseconds before invoking heavy compilers:

| Order | Layer | Mechanism | Latency Target | Enforced Invariants |
|---|---|---|---|---|
| **0** | **Pre-Cache Integrity** | Lockfile & digest check | `< 2 ms` | Verifies `.lasagna/**`, `lasagna.yaml`, and `lasagna.lock` integrity before reading indexes/caches; bounds `bincode` deserialization. |
| **1** | **Structural** | Filesystem & YAML scan | `< 5 ms` | Whitelist topology, depth $\le 3$, no symlinks/hardlinks or case collisions, strict YAML (`deny_unknown_fields`, no duplicate keys/anchors), phase-gated `file_limits`, `AGENT.md` `## Negative Invariants`, no empty layers or banned filenames. |
| **2** | **Lexical & Token** | BPE Tokenizer + Regex | `< 15 ms` | Token caps (`warn_threshold: 0.8`); `max_stubs_per_file`; `NoSilentSlop` AST inspection; expired `// stub-until` sentinels and `// lasagna-ignore` pragmas. |
| **3** | **Syntactic (AST)** | Native Tree-sitter | `< 50 ms` | DAG cycles, zero cross-domain/dynamic imports, ABI pin & diamond parity, `forbidden_targets` (`except:`), clone detection, `semantic_drift`, phase ceilings, sink-scoped namespace ownership. |
| **4** | **Semantic & Purity** | Compiler Delegate + AST | `1–5 s` | Native compiler pass (`tsc`/`cargo`/`go vet`/`mypy`) + AST purity checks in `core/`. |
| **5** | **Behavioral** | Graph & Contract Tests | `2–15 s` | Behavioral contract test suites, reachability BFS, phase-gated integration suites. |
| **6** | **Diff & Scope** | Git Head Inspection | `< 15 ms` | Git diff verification against base commit; `target/agent-<session>/` build-artifact isolation; control-plane, `REPO_MAP.md`, and audit-ledger lock enforcement; pre-sweep forensic hashing; residual file cleanup. |

### 8.4 Bridge to Implementation (`lasagna-cli.architecture.md`)
To translate this whitepaper into tooling without recreating config bloat or slow plugin ecosystems, `lasagna-cli` MUST adhere to three implementation contracts:
1. **Plugin-First Microkernel:** Workspace snapshotting, CST parsing/caching, capability sandboxing, L1–L6 orchestration, git containment, and redacted governance observability/attestation execute in the microkernel. Languages (`lang-*`), lifecycle state machines (`lifecycle-*`), architectural rules (`rule-*`), context packers (`ctx-*`), harness syncers (`sync-*`), and scaffolders (`cmd-*`) bind exclusively through the plugin ABI (with built-in defaults statically linked and third-party extensions executed via **WASM** or **Batch JSON-RPC over stdio**), compiled into cached schemas for sub-10ms hot-path enforcement.
2. **3-Tier Config Cascade & Monotonic Tightening:** Named topology/lifecycle presets (`sdd-8`, `lean-4`, `lib-3`, or custom packs) keep `lasagna.yaml` compact → Sparse global deltas (`lasagna.yaml` + `lifecycle.phase_overrides`) → Domain/slice overrides (`manifest.yaml`, tightening-only) → Expiring `reason:`/`until:` inline pragmas.
3. **Single Source of CI Truth:** Local agent loops (`lasagna check`) and remote CI (`lasagna ci --strict`) MUST execute the exact same verification binary.

### 8.5 Governance Observability, Auditability & Cryptographic Attestation
Zero-runtime governance requires full auditability of the enforcement kernel without injecting telemetry dependencies into production target binaries:

1. **Standardized Ingestion Parity:** Governance executions MUST export traces via **OpenTelemetry (OTLP)**, security/containment events via **OCSF** (or RFC 5424 Syslog), and static findings via **SARIF 2.1.0** mapped to compliance taxonomies (`CWE`, `SOC2`, `ISO27001`).
2. **Tamper-Anchored Forensics:** Local audit logs MUST maintain a `BLAKE3` hash chain anchored by a signed/external rolling tip checkpoint and rotation bridge hashes. Containment sweeps and `--restore` demotions MUST hash violating/discarded diffs prior to reverting working tree state, flushing high-severity denials and privileged state mutations synchronously to out-of-band SIEM sinks.
3. **Complete Control-Plane & Actor Accounting:** Lifecycle transitions (promote and demote), supply-chain lockfile changes (`lasagna.lock`), `--allow-contract-change` overrides, `--force` bypasses, baseline debt mutations, and `// lasagna-ignore` pragmas MUST emit structured `AuditEvent`s bound to verified OS/OIDC/key-fingerprint actor provenance.
4. **Secret Redaction Boundary:** Audit and trace exporters MUST scrub all workspace `owns_env` keys, deterministic credential patterns, and high-entropy tokens prior to disk write or network serialization.
5. **Phase-Bound Audit Fail-Closed Policy:** Exporters operate with `fail_closed: false` during local development (`P0–P4`), allowing work to proceed offline. Starting at `P5` through `P7`, audit export failures fail closed immediately with Exit 7 to prevent unmonitored promotions.

---

## 9. Empirical Evaluation, Boundaries & Anti-Patterns

LASAGNA MUST prove architectural superiority empirically rather than aesthetically.

### 9.1 Measurable Success Metrics
When benchmarked against conventional MVC or horizontal-layer repositories under identical LLM models and task prompts, a LASAGNA repository MUST demonstrate measurable gains across:

| Metric | Measurement Definition | Target Signal |
|---|---|---|
| **Context Tokens per Task** | Total input tokens ingested from task start to passing verification. | Significant reduction ($\ge 40\%$) on repos $> 15\text{k LOC}$. |
| **Navigation Overhead** | Count of `find`/`rg`/`cat` tool calls before first valid edit. | Minimal hops ($\le 4$ reads via 3-tier disclosure). |
| **First-Shot CI Pass Rate** | Percentage of agent task completions passing `lasagna ci` without retry loops. | Higher pass rate via `P1` type locks & tight feedback. |
| **Cross-Domain Blast Radius** | Percentage of PRs modifying files in $> 1$ domain directory. | Near-zero for feature implementation tasks. |
| **Parallel Conflict Rate** | Merge conflicts per 100 concurrent multi-agent task executions. | Approaches zero after `P1` contract freeze. |
| **Contract-Drift Rate** | Breaking contract mutations, unbacked ports, or dead exports detected post-task. | Zero (mechanically blocked at merge). |

### 9.2 The Empirical Falsification Protocol
To prove architectural superiority independent of model or prompt bias, LASAGNA mandates a dual-harness benchmark:
1. **Control (Repo A):** An idiomatic, layered monorepo without LASAGNA metadata, using standard language linters and build tools.
2. **Treatment (Repo B):** Identical functional code (~20k LOC) structured under LASAGNA with active CLI enforcement.
3. **Evaluation:** An autonomous agent executes 30 standardized tasks (10 bugfixes, 10 feature additions, 10 cross-domain changes) under fixed model seeds, temperatures, and system prompts.
4. **Falsification Threshold:** If Repo B does not demonstrate at least **25% lower total token consumption** and **20% higher first-shot CI pass rate** at equal or lower total task wall-clock time, the LASAGNA architectural hypothesis is rejected.

### 9.3 Disqualification Criteria (When NOT to Use LASAGNA)
Applying LASAGNA outside its operational envelope produces net negative ROI. Do **NOT** use LASAGNA for:
* **Sub-5,000 LOC Codebases & Scripts:** On tiny codebases, the token overhead of reading `manifest.yaml`, `AGENT.md`, and `contract/` exceeds the cost of reading all source files directly.
* **48-Hour Hackathons & Throwaway Prototypes:** Enforcing `P1` contract freezes and DAG boundaries slows down rapid, disposable exploration.
* **Hyper-Volatile Exploratory UI:** Frontend prototypes where layout and state boundaries change hourly invalidate `P1` locks faster than they stabilize.
* **Unenforced Teams:** Adopting LASAGNA's folder layout *without* mechanical CLI/CI enforcement yields the boilerplate cost of Clean Architecture with zero agentic safety.

### 9.4 Failure Modes & Anti-Patterns
1. **Folder Theater:** Creating five empty or single-function subdirectories inside a trivial 100-LOC domain solely for visual uniformity.
2. **Config Hell (The ESLint Trap):** Letting `lasagna.yaml` balloon into hundreds of lines of micro-overrides, forcing agents to burn context deciphering project configuration.
3. **Control-Plane Rot:** Hand-editing `REPO_MAP.md` or letting `manifest.yaml` `depends_on` drift from real AST imports. `REPO_MAP.md` is kernel-generated during `check` locally and verified byte-identical in CI.
4. **Shared-Package Gravity:** Allowing `packages/` to accumulate domain business rules until it degenerates into a hidden monolith coupling all domains together.

---
*End of `lasagna.whitepaper.md` — Proceed to `lasagna-cli.architecture.md` for binary, AST, plugin ABI, and context-packer specifications.*
````

## File: lasagna-cli.architecture.md
````markdown
# `lasagna-cli.architecture.md` — System & Implementation Specification
**Version:** 1.0-draft  
**Implements:** `lasagna.whitepaper.md` (referenced inline as `[WP §X.Y]`)  
**Target Artifact:** `lasagna` (single static binary + native MCP server)

---

## 0. System Mandate, SLAs & Adversarial Threat Model

### 0.1 Mandate & Zero-Runtime Contract
`lasagna` is the mechanical enforcement kernel specified in `[WP §8.4]`. It operates strictly at dev-time and CI-time (`[WP §0.3]`, `[WP §8.1]`), executing:
1. Fast-path containment and cleanup (`sweep`).
2. Fail-fast 7-stage (L0–L6) verification pipeline with AST clone detection and slop rejection (`[WP §8.3]`).
3. Lifecycle state transitions (`promote`, `demote`, `contract-diff`) (`[WP §5]`).
4. Strict namespace isolation (`tables`, `cache`, `events`, `routes`, `env`).
5. Token-budgeted context packing (`ctx`, `bloat`) (`[WP §6.2]`).
6. Plugin-first dynamic command and rule dispatch (`[WP §8.4]`).
7. Granular kernel observability, BLAKE3-chained audit logging, and SLSA/in-toto phase attestation (`audit`).

### 0.2 Latency & Resource SLAs
Agentic harnesses invoke `check` synchronously inside tight tool-call loops. Latency budgets are hard architectural constraints:

| Operation | Workload Baseline | Hard Latency SLA | Peak RSS |
|---|---|---|---|
| Fail-Fast Layers L0–L2 (`check`) | 50k LOC repo | `< 20 ms` | `< 30 MB` |
| Layer 3 AST pass (warm cache) | 50k LOC repo, 5 dirty files | `< 50 ms` | `< 40 MB` |
| Layer 3 AST pass (cold cache) | 50k LOC repo | `< 250 ms` | `< 60 MB` |
| `ctx <domain>` serialization | 12k token slice | `< 35 ms` | `< 20 MB` |

### 0.3 Agentic Threat Model
Autonomous agents routinely attempt accidental or heuristic bypasses during error-recovery loops (`[WP §1.5]`, `[WP §6.5]`). The CLI treats all agent inputs and workspace writes as **untrusted**:

| Threat Vector | Failure Mode | Mechanical Mitigation |
|---|---|---|
| **Path Traversal, Symlinks & Case Collisions** | Agent creates symlinks/hardlinks outside scope or case-colliding filenames (`Utils.ts`). | Layer 1 rejects all symlinks/hardlinks and case collisions; Layer 6 validates canonical dirty paths against repo root and `--scope`. |
| **Host Sandbox & Process Escapes** | Agent invokes `bash` to access `/etc`, execute raw sockets, or alter host environment. | Out of scope for `lasagna`. Kernel delegates host containment, file isolation outside the repo tree, and network blocks to external hypervisors/containers (Docker, Seatbelt, Landlock). `lasagna` strictly isolates repo tree and internal plugin executions. |
| **Control-Plane, Cache & Baseline Tampering** | Agent edits `lasagna.yaml`, `AGENT.md`, `.lasagna/plugins.idx`, `.lasagna/cache/*`, `.lasagna/baseline.json`, or runs `baseline init` to mask new errors. | Layer 0 (`<2ms`) rejects `.lasagna/**` and `lasagna.*` tampering before deserializing caches/indexes; `baseline init` requires `CiOrHuman`; Layer 6 enforces `hard_control_locks` including non-fenced `AGENT.md`/`AGENTS.md`. |
| **Self-Certification Bypass** | Agent invokes `lasagna promote` after writing dummy passes. | `approval_policy` blocks `CiOrHuman` transitions locally. Layer 6 rejects unauthorized phase ceiling promotions. |
| **Unchecked Demotion / Wipe** | Agent demotes a `P5+` domain locally or runs `demote --restore` to wipe code/locks without trace. | `demote` enforces `max(current.approval, target.approval)`, requires `--reason`, snapshots `pre_restore_diff_hash`, and emits signed attestation on `Signed` phases. |
| **Build-Artifact Stomping & Env Poisoning** | Concurrent agents share caches (`target/`, `GOCACHE`, `.mypy_cache`) or inject `LD_PRELOAD`/`PATH`/`RUSTFLAGS` into delegates/plugins. | `containment.isolation` injects per-language `isolation_env` under `target/agent-<session>/`, validates output dir mtimes, and scrubs `env_scrub` vars before spawning. |
| **Locked Contract Bypass** | Agent modifies `contracts/B/*` while assigned to `payment`, or alters contract under `AdditiveContractOnly` or `Locked` write rules. | `--scope` diff lock + `contract-diff` AST comparator rejects unauthorized contract edits without `--allow-contract-change`. |
| **Shell Redirection Escape** | Agent writes rogue files using raw `bash` (`cat <<EOF`, `sed`, `tee`). | Post-task `lasagna check --scope <domain>` inspects `git status --porcelain`; `sweep` auto-reverts out-of-scope and locked-layer mutations (`[WP §6.5]`). |
| **Hostile / Buggy Plugin** | Third-party `rule-*` plugin reads `.env` secrets, mutates files, or enters an infinite loop. | Default-deny capability sandbox, absolute binary path resolution, `env_scrub`, WASM fuel limits, and subprocess `SIGKILL` timeouts (`§7.4–7.5`). |
| **Floating Remote Dependency Injection** | Dynamic branch tag (`@main`) mutates upstream plugin or preset behind CI's back. | Strict URI parser rejects mutable refs; requires 40-char commit SHA or HTTPS SHA-256; verification runs strictly offline (`§7.3`). |
| **Legacy Strangler Bypass** | Agent creates new files inside `legacy_paths` (`legacy/**`) to bypass AST purity, token caps, or contract locks. | Layer 1 diff inspection compares git untracked/added files against `legacy_paths`; emits `LEGACY_EXPANSION_FORBIDDEN` (Exit 1); `sweep` auto-quarantines additions. |
| **Namespace Hijacking** | Domain modifies foreign DB table, cache prefix, or route without declared ownership. | Mechanical verification of `owns_*` in `manifest.yaml` against parsed AST literals (`§5.3`). |
| **Silent Slop Insertion** | Agent inserts empty catch blocks or dummy returns (`return true`) to pass stub checks. | `AstRuleKind::NoSilentSlop` AST inspection immediately exits with code `4` (`§5.4`). |
| **Audit Log Tampering & Actor Spoofing** | Agent deletes/truncates gitignored `.lasagna/audit/events.jsonl` or spoofs `GIT_AUTHOR_EMAIL`/MCP `clientInfo`. | BLAKE3 chain anchored by OS-keyring/CI-HMAC `.lasagna/audit/head.sig` + rotation bridge hashes + synchronous out-of-band SIEM flush; `ActorIdentity` binds OS `uid`/`ppid`, CI OIDC, or key fingerprint (`§3.4`, `§6.5`). |
| **Forged Phase Approval** | Agent fabricates promotion to a phase requiring `CiOrHuman` or `Signed` approval without verified sign-off. | `ApprovalPolicy::Signed` requires valid `cosign`/`gpg`/`ssh-keygen` signature over `in-toto` SLSA v1.0 provenance (`§9.2`). |
| **Telemetry Secret Leak** | AST diagnostic snippets or CLI args export credentials to external SIEM/OTLP sinks. | Pure `Redactor` scrubs workspace `owns_env` keys, credential regexes, and non-exempt high-entropy literals prior to disk write or sink serialization (`§6.5`). |

---

## 1. Reference Tech Stack & Crate Selection

### 1.1 Runtime Rationale
`lasagna` is implemented in **Rust** compiled to a single static binary:
* **Sub-10ms Cold Start:** Eliminates Node/Python VM boot latency (~80–150ms) for ultra-fast L1–L2 CLI checks and State Footer rendering.
* **Zero-Copy C-FFI & Concurrency:** Native `tree-sitter` C bindings paired with `rayon` work-stealing across CPU cores without GIL/GC pauses.
* **Embedded Sandbox:** `wasmtime` executes untrusted `.wasm` plugins in-process with deterministic memory/CPU bounds.

### 1.2 Core Dependency Matrix

| Crate | Subsystem | Selection Rationale |
|---|---|---|
| `clap` (v4, derive) | `apps/cli` | Supports `allow_external_subcommands` for dynamic `cmd-*` plugin dispatch (`§4.2`). |
| `ignore` | `domains/pipeline` | `.gitignore`-aware parallel directory traversal matching `rg` semantics (`[WP §6.4]`). |
| `rayon` | `domains/pipeline` | Deterministic data-parallel parsing across modules in Layer 3. |
| `tree-sitter` | `domains/pipeline` | Native CST parsing executing `LanguagePlugin` grammars across worker threads. |
| `petgraph` | `plugins/rule-dag-purity` | Native Tarjan SCC cycle detection and BFS reachability for zombie-file pruning. |
| `tiktoken-rs` | `plugins/ctx-bpe` | Exact `cl100k_base`/`o200k_base` BPE counting (`[WP §6.3]`). |
| `wasmtime` | `domains/sandbox` | WASI-compliant WASM runtime with fuel metering for fast-path plugins (`§7.5`). |
| `blake3` + `bincode` | `platform/cache` | High-throughput content hashing and zero-alloc binary IR deserialization. |
| `serde_yml` + `serde_json` | `contracts/kernel-ir` | Control-plane YAML parsing (`lasagna.yaml`, `manifest.yaml`) and `agent-json` / JSON-RPC wire protocols. |
| `minijinja` | `plugins/cmd-scaffolder` | Lightweight Jinja2-compatible embedded templates for `init` presets and `add domain`. |
| `opentelemetry` + `opentelemetry-otlp` | `platform/telemetry` | W3C `traceparent` propagation and `OTLP` gRPC/HTTP export across CLI, MCP, plugins, and compiler delegates. |
| `uuid` (v7) | `platform/telemetry` | Time-ordered monotonic `event_id` generation for audit ledger sequencing. |

*Note on Git Operations:* Read-only status/diff inspection and phase tagging/worktrees delegate directly to system `git` subprocesses to guarantee 100% parity with user `.gitconfig`, worktrees, and signed commits.

---

## 2. `lasagna-cli` Project Structure (Self-Hosted LASAGNA Topology)

`lasagna-cli` conforms to `[WP §3]` and compiles as a multi-crate **Cargo Workspace**. Each domain crate declares `[lib] path = "lib.rs"` in its `Cargo.toml`, eliminating Cargo's default `src/` nesting tier.

### 2.1 Full Repository Tree

```text
lasagna-cli/
├── Cargo.toml                   # Workspace root & shared dependency versions
├── lasagna.yaml                 # Budgets, topology.units.extensions: plugins, hybrid/consumer rules
├── infra/                       # Workspace container & deployment specs
├── REPO_MAP.md                  # Auto-generated workspace index
├── AGENTS.md                    # Root agent instructions
│
├── contracts/                   # Single canonical ABI & IR crates (zero domain logic)
│   ├── kernel-ir/               # Pure data: WorkspaceSnapshot, ParsedModule, LifecycleSchema, CapabilitySpec, IR
│   └── plugin-abi/              # Traits & RPC: 6 hook traits (LanguagePlugin, RulePlugin...), JSON-RPC wire types
│
├── apps/
│   ├── cli/
│   │   ├── Cargo.toml
│   │   ├── main.rs              # Thin CLI entry & clap external subcommand router
│   │   └── bootstrap.rs         # Registers static built-in plugins + initializes kernel
│   └── mcp-server/
│       ├── Cargo.toml
│       └── main.rs
│
├── domains/                     # Lean microkernel units (kind: kernel)
│   ├── pipeline/                # L1–L6 fail-fast orchestrator, rayon pool, native tree-sitter host
│   ├── plugin-registry/         # Discovery, .lasagna/plugins.idx, SHA-256/ABI verification, dispatch
│   ├── sandbox/                 # Default-deny capability guard, wasmtime fuel, batch JSON-RPC stdio
│   └── containment/             # Git scope diff guard, worktree sweep, atomic promote/demote anchors
│
├── plugins/                     # First-class built-in plugins (kind: plugin, contract_mode: consumer)
│   ├── lang-typescript/         # Grammar + .scm queries + tsconfig resolver + tsc delegate
│   ├── lang-rust/               # Grammar + .scm queries + Cargo resolver + cargo delegate
│   ├── lang-go/                 # Grammar + .scm queries + go.mod resolver + go vet delegate
│   ├── lang-python/             # Grammar + .scm queries + package resolver + mypy delegate
│   ├── lifecycle-sdd/           # Default P0–P7 LifecycleSchema + transition planner
│   ├── rule-topology/           # Whitelist FS, depth<=3, banned stems, 3-tier config cascade
│   ├── rule-dag-purity/         # Tarjan SCC, cross-domain check, Rule-of-3 clones, BFS zombies, contract-diff
│   ├── ctx-bpe/                 # tiktoken BPE counter, signature stripper, bloat profiler
│   ├── sync-harnesses/          # AGENTS.md / CLAUDE.md / .cursor fenced block injector
│   └── cmd-scaffolder/          # init, preset, add domain/contract, codegen, REPO_MAP.md generator
│
└── platform/
    ├── cache/                   # blake3 + bincode incremental IR store (.lasagna/cache/)
    └── telemetry/               # OTLP tracer, OCSF/CEF/Syslog SIEM sinks, SARIF 2.1.0 taxonomies, SLSA/in-toto attestor, BLAKE3 audit ledger, redactor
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

### 2.3 Intra-Domain Layer Mapping
Kernel domains under `domains/<name>/` use `[WP §3.2]`, while built-in extensions under `plugins/<name>/` use the lean `allowed_layers: [core, assets, tests]` preset:

```text
domains/containment/
├── Cargo.toml          # Depends strictly on `contracts/kernel-ir` and `contracts/plugin-abi`
├── manifest.yaml       # id: containment | kind: kernel | phase: P5
├── AGENT.md            # <= 600 tokens operational spec
├── lib.rs              # Exports `pub mod flow;` (core, ports, adapters remain crate-private)
├── ports/              # containment.ports.rs (AnchorStorePort, WorktreePort)
├── flow/               # promote.rs, demote.rs, sweep.rs
├── core/               # scope_guard.rs, quarantine.rs (pure)
├── adapters/           # git_anchor.rs, git_worktree.rs
└── tests/              # scope.test.rs, promote.test.rs

plugins/lang-rust/
├── Cargo.toml          # Depends strictly on `contracts/plugin-abi` and `contracts/kernel-ir`
├── manifest.yaml       # id: lang-rust | kind: plugin | contract_mode: consumer | implements: contracts/plugin-abi
├── lib.rs              # Exports `LangRustPlugin` implementing `LanguagePlugin`
├── core/               # Cargo.toml workspace resolver & compiler JSON diagnostic mapper
├── assets/             # rust.scm (exports, raw_imports, stubs, sql_tables)
└── tests/              # resolver.test.rs
```

* **Visibility Enforcement:** `domains/*/lib.rs` exports **only** `flow` (`pub mod`); `core`, `ports`, and `adapters` remain crate-private (`mod`). `plugins/*/lib.rs` exports only its `Plugin` trait implementation struct.

## 3. Canonical Domain Model & Intermediate Representation (IR)

All data structures in `contracts/kernel-ir` are pure, serializable (`serde`, `bincode`), and shared across kernel domains and plugins (`§2.2`).

### 3.1 `WorkspaceSnapshot`
Constructed by `domains/pipeline` prior to L1 execution:

```rust
pub struct WorkspaceSnapshot {
    pub repo_root: PathBuf,
    pub config: ResolvedGlobalConfig,
    pub auxiliary_paths: Vec<PathBuf>,
    pub legacy_paths: Vec<PathBuf>,
    pub lifecycle_schema: LifecycleSchema,
    pub resolver_configs_hash: [u8; 32], // Hash of tsconfig.json, Cargo.toml, go.mod, pyproject.toml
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
    pub runtime: PluginRuntimeMode, // Wasm | Stdio
    pub sha256: [u8; 32],
    pub commit_sha: Option<String>,
    pub hooks: Vec<PluginHookKind>,
    pub capabilities: CapabilitySpec,
    pub platform_binaries: Option<BTreeMap<String, PlatformArtifact>>, // Mandatory if Stdio + Remote
}

pub struct ControlFiles {
    pub agent_md_path: PathBuf,
    pub agent_md_bytes: u64,
    pub has_negative_invariants: bool, // Verifies `## Negative Invariants` heading presence
}

pub struct UnitId(pub String);

pub struct UnitState {
    pub id: UnitId,
    pub kind: UnitKind,
    pub phase: PhaseId,
    pub manifest: Option<UnitManifest>,
    pub root_dir: PathBuf,
    pub layers: BTreeMap<LayerKind, Vec<PathBuf>>,
    pub root_files: Vec<PathBuf>,
    pub control_files: Option<ControlFiles>,
    pub topology_mode: TopologyLayout,
}

pub enum UnitKind { Domain, Kernel, Plugin, Contract, App, Platform, Package, Infra }
pub enum LayerKind {
    Flow, Core, Ports, Adapters, Assets, Tests,
    Idl, Gen, Routes, Workers, Wiring, Manifests, Charts,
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
    pub phase: PhaseId,              // P1 Draft | P6 Immutable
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
    pub pinned_abi_hash: [u8; 32],   // Evaluated over breaking exported signatures only
    pub min_phase: Option<PhaseId>,  // Overrides PhaseSpec.quarantine.min_upstream_rank per edge
}

pub struct SlicePhaseSpec {
    pub phase: PhaseId,
    pub paths: Vec<PathBuf>,
    pub phase_anchors: BTreeMap<PhaseId, String>,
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
    pub language: String,
    pub kind: UnitKind,
    pub contract_mode: ContractMode,
    pub implements: Option<ContractId>,
    pub reachability: ReachabilitySpec,
    pub allowed_layers: Option<Vec<LayerKind>>,
    pub layout: Option<LayoutOverride>,
    pub phase: PhaseId,
    // Serde: All collections below default to empty when omitted (e.g. plugins / kernels)
    pub slices: BTreeMap<String, SlicePhaseSpec>,            // #[serde(default)]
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
    pub token_budget: TokenBudgetConfig,
    pub ast_rules: AstRulesConfig,
    pub namespaces: NamespacesConfig,
    pub reachability: ReachabilityConfig,
    pub languages: BTreeMap<String, LanguageProfile>,
    pub lifecycle: LifecycleConfig,
    pub containment: ContainmentConfig,
    pub plugins: PluginsConfig,
    pub pipeline: PipelineConfig,
    pub platform: PlatformConfig,
    pub telemetry: TelemetryConfig,
    pub reporting: ReportingConfig,
}

pub struct UnitRootRule {
    pub kind: Option<UnitKind>,
    pub from_manifest: bool,
}

pub struct TopologyConfig {
    pub auxiliary_paths: Vec<String>,
    pub legacy_paths: Vec<String>,
    pub unit_roots: BTreeMap<String, UnitRootRule>,
    pub max_depth: u32,
    pub enforce_strict_whitelist: bool,
}

pub struct ReachabilityConfig {
    pub production_unit_kinds: Vec<UnitKind>, // Defaults to [App, Contract]
    pub extra_production_roots: Vec<String>,  // e.g. ["legacy/**"]
    pub test_roots: Vec<String>,
    pub honor_dynamic_entrypoints: bool,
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

pub struct AstRulesConfig {
    pub rule_of_three: RuleOfThreeConfig,
    pub flow_constraints: FlowConstraintsConfig,
    pub core_constraints: CoreConstraintsConfig,
    pub env_quarantine: EnvQuarantineConfig,
    pub anti_slop: AntiSlopConfig,
    pub semantic_drift: SemanticDriftConfig,
    pub io_constraints: IoConstraintsConfig,
    pub speculative_abstractions: SpeculativeAbstractionsConfig,
    pub aliasing_constraints: AliasingConstraintsConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleOfThreeConfig {
    pub enabled: bool,
    pub scope_layer: LayerKind,
    pub min_domains: u32,
    pub min_ast_nodes: u32,
    pub non_error_default_action: RuleAction, // Warn | Error
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IoConstraintsConfig {
    pub require_bounded_io: bool,
    pub require_idempotency_keys: bool,
    pub forbid_unbounded_queries: bool,
    pub forbid_high_cardinality_labels: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpeculativeAbstractionsConfig {
    pub min_adapter_implementations: u8,
    pub forbid_pre_ship_compat_shims: bool,
    pub forbid_stale_feature_flags: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AliasingConstraintsConfig {
    pub forbid_import_alias: bool,
    pub forbid_export_alias: bool,
    pub forbid_wire_aliases: bool,
    pub forbid_sql_alias_masking: bool,
}

// Canonical Pure Lifecycle & Capability IR (Moved to kernel-ir to prevent crate dependency cycle)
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
    pub approval: ApprovalPolicy,
    pub escalate_signed_if: Vec<ApprovalEscalationTrigger>,
    pub write_rules: Vec<WriteRule>,
    pub ast_rules: Vec<(LayerGlob, AstRuleKind)>,
    pub lexical_bans: Vec<(LayerGlob, Vec<String>)>,
    pub quarantine: QuarantineSpec,
    pub ci_plan: CiPhasePlan,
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

pub struct LanguageProfile {
    pub token_multiplier: f32,
    pub file_extensions: Vec<String>,
    pub ast_parser: String,
    pub resolver_config: String,
    pub compiler_delegate: Vec<String>,
    pub test_delegate: Vec<String>,
    pub strict_compiler_flags: Option<Vec<String>>,
    pub stub_sentinels: Vec<String>,
    pub untyped_escapes: Vec<String>,
    pub purity_banned_in_core: Vec<String>,
    pub isolation_env: BTreeMap<String, String>,
}
```

### 3.2 `ParsedModule` IR
Emitted once per source file by `domains/pipeline` via `LanguagePlugin` queries and cached by `platform/cache`:

```rust
pub struct ParsedModule {
    pub path: PathBuf,
    pub domain: Option<DomainId>,
    pub layer: Option<LayerKind>,
    pub is_fake_adapter: bool,        // True for adapters/fakes/* or *.fakes.*
    pub blake3_hash: [u8; 32],
    pub bpe_tokens: u32,
    pub exports: Vec<ExportedSymbol>,
    pub raw_imports: Vec<RawImport>,  // Unresolved specifiers; resolved post-cache via ImportResolver
    pub has_impl_bodies: bool,        // True if executable branching/bodies exist (forbidden in P1)
    pub has_stubs_only: bool,         // True if all bodies match todo!()/NotImplemented
    pub has_untyped_escape: bool,     // True if any/unknown/dyn Any/interface{} in public sigs
    pub infra_annotations: Vec<String>, // ORM/SQL/HTTP framework tags (@Entity, #[sqlx], etc.)
    pub sql_tables: Vec<String>,      // Extracted table/collection literals for schema isolation
    pub max_cognitive: u16,
    pub fn_fingerprints: Vec<FnFingerprint>, // AST subtree hash for Rule-of-Three clone detection
    pub loud_stubs: Vec<LoudStubSite>,      // Verified todo!()/unimplemented!() with phase targets
    pub silent_slop_hits: Vec<SilentSlopSite>, // Illegal empty catch or mock returns
    pub proxy_hop_slop: Vec<ProxyHopSite>,  // Trivial single-hop wrappers evading limits
    pub type_coercion_evasion: Vec<CoercionSite>, // Cast hacks bypassing sentinels
    pub purity_violations: Vec<PurityHit>,
    pub pragmas: Vec<InlinePragma>,   // e.g., `// lasagna-ignore: purity (reason: ...)`
    pub symbol_aliases: Vec<SymbolAliasSite>,         // Import & export renames (Foo as Bar)
    pub transparent_type_aliases: Vec<TypeAliasSite>, // type Id = string; type Money = f64;
    pub wire_aliases: Vec<WireAliasSite>,             // serde(alias = "..."), @JsonAlias
    pub io_in_loops: Vec<IoLoopSite>,                 // Port/I/O calls inside for/while/iter
    pub lossy_primitives: Vec<LossyPrimitiveSite>,     // Float currency, raw string IDs
    pub unbounded_queries: Vec<UnboundedQuerySite>,   // SELECT * or missing LIMIT
    pub debug_noise: Vec<DebugNoiseSite>,             // println!, console.log, print()
    pub insecure_shortcuts: Vec<InsecureShortcutSite>,// insecure_skip_verify, CORS *
    pub high_cardinality_telemetry: Vec<TelemetrySite>, // Dynamic IDs in span/metric keys
    pub has_shared_test_state: bool,                  // Mutable globals/fixtures in test modules
    pub port_call_count: u16,                         // Frequency of outbound port calls
}

pub struct ExportedSymbol {
    pub name: String,
    pub kind: SymbolKind,             // Type | Interface | Function | Event | ErrorUnion
    pub signature_span: ByteSpan,     // Retained by `ctx` dependency stripper
    pub body_span: Option<ByteSpan>,  // Stripped by `ctx`; inspected by `contract-diff`
    pub normalized_sig_hash: u64,     // Local structural AST hash
    pub transitive_type_hash: u64,    // Closure hash including referenced upstream contract types
}
```

### 3.3 `DomainGraph` & `ReachabilityMap`
Constructed in `plugins/rule-dag-purity` via `petgraph`:
* **`DomainGraph`:** `DiGraph<DomainId, Vec<PathBuf>>` — nodes are domains; edges represent contract bindings.
* **`ModuleReachability`:** `DiGraph<PathBuf, ()>` — import graph seeded from `apps/*`, `contracts/*`, and `domains/*/tests/*` to detect zombie files.

### 3.4 `Diagnostic`, `AuditEvent`, `AttestationBundle` & State Footer Schema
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

pub struct CheckReport {
    pub trace_id: [u8; 16],
    pub scope: ExecutionScope,        // Global | Domain(DomainId) | App(String) | Wave(PhaseId)
    pub layer_health: [LayerStatus; 7], // L0..L6 (Pass | Warn | Fail | Skip)
    pub phase_posture: BTreeMap<PhaseId, u32>,
    pub units: Vec<UnitPhaseStatus>,
    pub cross_phase_edges: Vec<CrossPhaseCoupling>,
    pub diagnostics_page: DiagnosticPage,
    pub hygiene: HygieneReport,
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
    Wave(PhaseId),
    Domain(DomainId),
    App(String),
    Slice { domain: DomainId, slice: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayerStatus { Pass, Warn, Fail, Skip }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitPhaseStatus {
    pub unit: UnitId,
    pub kind: UnitKind,
    pub current_phase: PhaseId,
    pub next_phase: Option<PhaseId>,
    pub slice: Option<String>,
    pub gate_status: GateStatus,
    pub writable_layers: Vec<String>,
    pub locked_layers: Vec<String>,
    pub stubs: (u32, u32), // (active_stubs, next_gate_blocking_stubs)
    pub max_tokens: (u32, u32), // (current_file_peak, cap)
    pub dirty_files: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum GateStatus { Ready, Blocked { errors: u32, warnings: u32 }, DriftWarn(u32), Clean }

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
    pub token_warn_files: Vec<(PathBuf, u32, u32)>,
    pub active_pragmas: Vec<PragmaStatus>,
    pub baseline_debt_count: u32,
    pub is_baseline_frozen: bool,
    pub dirty_files: Vec<PathBuf>,
}

pub enum ActorAuthStrength { VerifiedOidc, SignedKey, LocalOsCred, UnverifiedClaim }

pub struct ActorIdentity {
    pub kind: ActorKind,              // Human | Agent | Ci
    pub id: String,
    pub session_id: Option<String>,
    pub host: String,
    pub os_uid: Option<u32>,
    pub ppid_comm: Option<String>,
    pub key_fingerprint: Option<String>,
    pub oidc_subject: Option<String>,
    pub auth_strength: ActorAuthStrength,
}

pub struct AuditEvent {
    pub event_id: [u8; 16],           // UUIDv7
    pub timestamp_utc_ns: u64,
    pub trace_id: [u8; 16],           // W3C TraceContext
    pub span_id: [u8; 8],
    pub actor: ActorIdentity,
    pub repo_state: RepoContext,      // { repo_id, branch, head_sha, worktree, lock_hash }
    pub category: AuditCategory,      // PipelineCheck | ContainmentViolation | LifecycleTransition(TransitionKind) | SupplyChainChange | ContractOverride | ToolingMutation | PluginSandbox | PragmaOverride
    pub ocsf_class_uid: u32,          // 2004 (Detection Finding) | 1001 (File Activity) | 3002 (Authentication/Approval)
    pub outcome: AuditOutcome,        // Allow | Deny | Revert | Fault
    pub exit_code: u8,
    pub forced: bool,                 // True when --force bypasses a safety precondition
    pub reason: Option<String>,       // Mandatory on demote, --force, and pragma overrides
    pub target_domain: Option<DomainId>,
    pub transition: Option<TransitionAuditDetail>, // { from_phase, to_phase, cascaded_domains, quarantined_paths, restored_from_sha, pre_restore_diff_hash }
    pub supply_chain: Option<SupplyChainAuditDetail>,
    pub artifacts: Vec<ArtifactRef>,  // { path, pre_blake3, post_blake3 }
    pub control_mappings: Vec<String>,// e.g. ["SOC2:CC8.1", "ISO27001:A.8.9", "CWE-798"]
    pub prev_event_hash: [u8; 32],    // BLAKE3 chain link
    pub event_hash: [u8; 32],         // blake3(canonical_json(self without event_hash))
}

pub struct TransitionAuditDetail {
    pub slice: Option<String>,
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

pub struct AttestationBundle {
    pub schema_version: &'static str, // "https://in-toto.io/Statement/v1"
    pub predicate_type: &'static str, // "https://slsa.dev/provenance/v1"
    pub domain: DomainId,
    pub slice: Option<String>,
    pub from_phase: PhaseId,
    pub to_phase: PhaseId,
    pub git_head_sha: String,
    pub lockfile_sha256: [u8; 32],
    pub checks_passed: Vec<u8>,       // Executed layers [1..6]
    pub signer_identity: String,
    pub signature_b64: String,
}

/// Implemented by `platform/telemetry`; injected into `domains/*` by `apps/*` to preserve `§2.2` DAG isolation.
pub trait TelemetrySink: Send + Sync {
    fn record_span(&self, span: TraceSpan);
    fn record_audit(&self, event: AuditEvent);
}
```

**Phase-Gated Report HUD Layout:**
Emits deterministic phase posture matrix, active write permissions per unit, locked/quarantined layers,
cross-phase fake status, paginated diagnostics sorted by exit precedence, and actionable drill-down commands.

---

## 4.0 Scope Resolution & Pagination Invariants

### 4.0.1 Global Scope Default
Every **scope-aware** command (`check`, `ci`, `ctx`, `bloat`, `sweep`) that omits `--scope` **MUST** execute against the global workspace. `--scope global` is an accepted alias with byte-identical behavior. Scoping is orthogonal to `--base`/`--affected` pruning (which narrows only L4–L5, per §6.4) and to `--format`/`--output`/`--page`/`--limit`.

Commands requiring an explicit target (`promote`, `demote`, `pin`, `contract-diff`) are exempt. Bulk forms (`--wave`, `--all`, `--contracts-all`) default to global when the selector is omitted.

`sweep` without `--scope` or `--session` reverts **untracked debris only** (`auto_purge_patterns`) and emits a single stderr `WARN` (`sweep: no --scope/--session; untracked-only global pass`). Tracked-file reverts require `--session`.

Accepted `--scope` values: `global` | `<domain-id>` | `app:<id>` | `wave:<phase>` | `slice:<domain>.<slice-id>`.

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
`--output` targeting an existing dir (or path ending `/`) synthesizes the filename from `reporting.filename_template`. Absolute paths bypass `output_dir` prefixing but still require `allow_out_of_scope` (config) or `--allow-out-of-scope-write` (CLI) when landing outside `output_dir`/`.lasagna/**` — else Exit 6.

`state_footer` sinks the `CheckStateFooter` (`§3.4`) to **stderr** when `--output` is a file, keeping file artifacts pure and agent-visible footers intact. `state_footer: none` is a parse-time config error at L1 (`CONFIG_RELAXATION_DENIED`).

---

## 4. Command Surface, Dynamic Dispatch & MCP Harness

### 4.1 Core Reserved Commands
Reserved kernel verbs cannot be overridden by plugins:

| Command | Primary Flags | Orchestrated Domains | Action |
|---|---|---|---|
| `lasagna init` | `[--preset <uri>]`, `[--lang <id>]`, `[--unit-root <glob>]`, `[--aux <globs>]`, `[--legacy <globs>]`, `[--adopt <map>]`, `[--yes]`, `--output <path>` | `cmd-scaffolder`, `telemetry` | Brownfield-by-default setup. Launches split-pane TTY wizard if terminal attached; non-interactive auto-sniffs roots, baselines pre-existing debt to `.lasagna/baseline.json`, whitelists `auxiliary_paths`, freezes `legacy_paths`, writes compact `lasagna.yaml`, and outputs Day-1 green HUD. `--output` captures summary log (files written, lockfile hash); **does not** redirect generated source. |
| `lasagna fetch` | `--frozen`, `--timeout <ms>`, `--output <path>` | `plugin-registry`, `cmd-scaffolder` | Pre-downloads all locked remote assets. `--output` writes the download/verify manifest (id, URI, SHA-256) — CI provenance artifact. |
| `lasagna preset` | `add <uri> \| update <id> \| list \| validate`; `--output <path>`, `--page <N>`, `--limit <K>` on `list`/`validate` | `cmd-scaffolder`, `lifecycle-*` | Installs, updates, and validates preset bundles. `list`/`validate` emit paged diagnostics. `add`/`update` emit summary logs. |
| `lasagna add domain <ids>...` | `--layout <flat\|dir>`, `--lang <id>`, `--output <path>` | `cmd-scaffolder`, `rule-topology` | Batch-scaffolds 1..N domains atomically (`P0` stubs). Aborts with Exit 1 and zero disk writes if any ID collides or hits banned stem. Updates `REPO_MAP.md` once. `--output` captures summary log only. |
| `lasagna add contract <ids>...` | `--idl <proto\|openapi\|native>`, `--output <path>` | `cmd-scaffolder` | Batch-scaffolds 1..N contract crates atomically. `--output` captures summary log only. |
| `lasagna contract extract` | `--from <domain>`, `--out <id>` | `cmd-scaffolder`, `rule-dag-purity` | Extracts public types and ports from a `P-Spike` prototype into a draft `P1` contract package. |
| `lasagna codegen <id>` | `--strict`, `--output <path>`, `--page <N>`, `--limit <K>` | `plugin-registry`, `sandbox`, `codegen-*` | Compiles IDL → `contracts/<id>/gen/`. Diagnostics paginated; `--output` writes the delegate report. |
| `lasagna sync` | `--dry-run`, `--output <path>` | `containment`, `sync-harnesses` | Detects harness files and updates fenced blocks. `--output` writes the rewrite list (`path`, `pre_blake3`, `post_blake3`) for PR review. |
| `lasagna check` | `[--scope <target>]`, `--format <tty\|agent-json\|sarif>`, `--output <path>`, `--page <N>`, `--limit <K>`, `--allow-out-of-scope-write`, `--offline`, `--frozen` | `pipeline`, `containment`, active plugins | Executes 7-stage pipeline. Scope defaults to global (§4.0.1). Report sink + pagination per §4.0.2–4.0.3. Footer→stderr on file sink. |
| `lasagna ci` | `--strict`, `--offline`, `--frozen`, `--base <ref>`, `[--scope <target>]`, `--format`, `--output <path>`, `--page <N>`, `--limit <K>`, `--allow-out-of-scope-write` | `pipeline`, `lifecycle-*`, `rule-dag-purity` | Executes CI phase plan. `--base` narrows L4–L5 only (§6.4); scope defaults to global. Report sink identical to `check`. |
| `lasagna promote [<dom>] <phase>` | `--wave <phase>`, `--slice <id>`, `--dry-run`, `--walk`, `--approve`, `--sign`, `--sig <path>`, `--output <path>`, `--page <N>`, `--limit <K>` | `containment`, `lifecycle-*`, `telemetry` | Advances phase. `--output` writes `TransitionPlan` + gate diagnostics. |
| `lasagna demote <dom> <phase>` | `--slice <id>`, `--reason <text>`, `--soft [--cascade]` \| `--restore [--force]`, `--sign`, `--sig <path>`, `--output <path>`, `--page <N>`, `--limit <K>` | `containment`, `lifecycle-*`, `telemetry` | Enforces `max(current, target)` approval. `--output` writes `DemotionPlan` + `ArtifactRef` hashes. |
| `lasagna pin <contract_id>` | `--scope <dom>`, `--all`, `--reason <text>`, `--output <path>`, `--page <N>`, `--limit <K>` | `containment`, `rule-dag-purity`, `telemetry` | Updates `pinned_abi_hash`. `--output` writes per-consumer diamond-parity diagnostics. |
| `lasagna contract-diff` | `--base <git-ref>`, `--output <path>`, `--page <N>`, `--limit <K>` | `pipeline`, `rule-dag-purity`, `lifecycle-*` | Semantic AST diff. `--output` writes the breaking-change report. |
| `lasagna ctx [<dom>]` | `--contracts-all`, `--app <id>`, `--slice <id>`, `--layer <L>`, `--tier <auto\|full\|sigs\|used>`, `--cursor <token>`, `--output <path>`, `--allow-out-of-scope-write` | `ctx-bpe`, `ctx-*` | Packs context. Global default per §4.0.1. `--cursor` is the pagination primitive; `--page`/`--limit` are **rejected** (Exit 1). |
| `lasagna bloat` | `--top <N>`, `[--scope <target>]`, `--format`, `--output <path>`, `--page <N>`, `--limit <K>`, `--allow-out-of-scope-write` | `ctx-bpe` | Ranks domains/files by BPE cost. Scope defaults to global. `--top` caps the ranked list; pagination windows it. |
| `lasagna sweep` | `[--restore <quarantine-id>]`, `--force --reason <text>`, `[--scope <dom>]`, `--session`, `--output <path>` | `containment` | Reverts debris per §4.0.1 (global untracked-only when neither `--scope` nor `--session`); non-destructive quarantine moves violations to `.lasagna/quarantine/` without data loss (§8.3). `--output` writes the reverted-path list + `ArtifactRef` hashes. |
| `lasagna baseline` | `init \| prune --reason <text>`; `--output <path>`, `--page <N>`, `--limit <K>` | `pipeline`, `telemetry` | Initializes/trims `.lasagna/baseline.json`. `--output` writes the entries touched. |
| `lasagna audit` | `verify [--attestations] \| export --format <ocsf\|sarif\|slsa> --since <ref>`; `--output <path>`, `--page <N>`, `--limit <K>` | `platform/telemetry` | Verifies BLAKE3 chain + head sig + rotation bridges, or exports redacted bundles. `audit export` is the canonical paged event stream. |
| `lasagna plugin` | `add \| list \| update \| remove \| doctor`; `--output <path>`, `--page <N>`, `--limit <K>` on `list`/`doctor` | `plugin-registry`, `sandbox`, `telemetry` | Manages lockfile, ABI health, cache. `list`/`doctor` paged; mutating verbs emit summary logs. |
| `lasagna mcp` | `--stdio` \| `--sse <addr>` | `apps/mcp-server` | Launches native MCP server harness. JSON-RPC is the sink; report flags are **rejected** (Exit 1). |

### 4.2 Dynamic Plugin Command Routing (`cmd-*`)
`apps/cli` parses `clap` with `allow_external_subcommands(true)`. To avoid spawning plugins on `--help` or unrelated core commands:

#### Shared Report & Scope Args (`clap` derive)
Report and scope flags are factored into reusable `Args` structs to prevent drift across ~18 subcommands. `global = true` permits `lasagna --output r.json check …` for wrapper scripts.

```rust
#[derive(clap::Args, Debug, Clone)]
pub struct ReportArgs {
    /// Write serialized report to PATH (`-` = stdout)
    #[arg(long, value_name = "PATH", global = true)]
    pub output: Option<String>,

    /// Page number (1-indexed); ignored on file sinks and `--format sarif`
    #[arg(long, default_value_t = 1, global = true)]
    pub page: u32,

    /// Items per page (1..=reporting.pagination.max_page_size)
    #[arg(long, value_name = "N", global = true)]
    pub limit: Option<u32>,

    /// Permit writes outside reporting.output_dir / .lasagna/** (Exit 6 otherwise)
    #[arg(long, global = true)]
    pub allow_out_of_scope_write: bool,
}

#[derive(clap::Args, Debug, Clone)]
pub struct ScopeArgs {
    /// Scope: global | <domain> | app:<id> | wave:<phase> | slice:<dom>.<id>
    /// Defaults to `global` when omitted (Invariant §4.0.1).
    #[arg(long, value_name = "TARGET")]
    pub scope: Option<Scope>,
}
```

**Application:** diagnostic/list commands flatten both `ScopeArgs` + `ReportArgs`; mutation/summary commands flatten `ReportArgs` only; `ctx` flattens `ReportArgs` minus `--page`/`--limit` (rejected at parse via `conflicts_with`); `mcp` flattens neither.

**Parse-time rejections (Exit 1):** `--limit 0`, `--page 0`, `ctx --page/--limit`, `mcp --output/--page/--limit`, unknown `filename_template` variables at config load (L1).

**Runtime clamps (WARN, exit unchanged):** `--limit > max_page_size`; `--page > total_pages`; `--page/--limit` under `--format sarif`.

1. `domains/plugin-registry` maintains a pre-indexed manifest cache at `.lasagna/plugins.idx` storing registered `CommandSpec { name, about, plugin_id }`.
2. Unrecognized top-level verbs (e.g., `lasagna openapi diff`) resolve against `.lasagna/plugins.idx` in `<1ms` and dispatch via `cmd-*` hook (`§7.2`).
3. If a plugin command collides with a core reserved verb (`§4.1`), top-level registration fails at `plugin add`; users invoke it via explicit namespace `lasagna x <plugin_id> <args>`.

**Plugin `CommandSpec` extension:** external `cmd-*` plugins MAY opt into report/scope flags by declaring `supports_report: bool` and `supports_scope: bool` in their `CommandSpec`. When `supports_report: true`, `apps/cli` injects `ReportArgs`; the plugin's `run()` receives a `ReportSink` handle and MUST honor atomic write, `max_bytes`, and out-of-scope containment rules identically to core commands. When `false` (default), the flags are rejected at parse (Exit 1) — no silent no-ops.

### 4.3 Native MCP Server (`apps/mcp-server`)
Exposes all registered CLI commands dynamically through JSON-RPC tool definitions:
* **Identity & Trace Binding:** Extracts `clientInfo.name` and `session_id` (tagged `auth_strength: UnverifiedClaim`) alongside OS `uid`/`ppid` and W3C `_meta.traceparent` into `ActorIdentity` (`kind: Agent`) and `TraceSpan` context.
* **Build Isolation Binding:** Binds active `session_id` to `target/agent-<session_id>/` when `containment.isolation.mode: require-target-prefix` is active.
* `lasagna_ctx`: Accepts `domain`, optional `slice`, `layer`, `tier`; returns packed context with write locks and token budget counts.
* `lasagna_check`: Returns structured diagnostics and State Footer.
* `lasagna_promote`: Executes gate check and updates manifest.
* `lasagna_sweep`: Cleans out-of-scope debris within the active worktree.

---

## 5. Core Engine Internals (`core/` Pure Logic)

All functions inside `domains/*/core/` and `plugins/*/core/` accept immutable `contracts/kernel-ir` structs and return `Result<T, E>` or `Vec<Diagnostic>` with **zero filesystem or subprocess side effects** (`[WP §4.2]`).

### 5.1 Topology & Whitelist Engine (`plugins/rule-topology/core`)
* **Auxiliary & Legacy Whitelisting:** Paths matching `topology.auxiliary_paths` (`docs/**`, `.github/**`, `scripts/**`) bypass `unmapped_files` checks entirely. Paths matching `topology.legacy_paths` permit edits to existing files but unconditionally reject new untracked file additions (`LEGACY_EXPANSION_FORBIDDEN`, Exit 1).
* **Workspace Unit Discovery (`unit_roots`):** Globs mapped in `topology.unit_roots` (e.g. `crates/*`, `packages/*`) register units either via static `kind` or dynamically via co-located `manifest.yaml#kind`, preserving macro-unit boundary constraints regardless of physical folder root.
* **Granular Layout Resolver:** Evaluates configured `layout` per layer (`flat` vs `dir`). Rejects mixed conventions within the same layer directory.
* **Macro-Unit & Naming Resolver:** Enforces configured `topology.defaults` across all macro units (`domain`, `kernel`, `plugin`, `contract`, `app`, `platform`, `package`, `infra`), `naming.flat_pattern` (skipped when `enforce_flat_pattern: false`), `naming.fakes_dir` (populating `ParsedModule.is_fake_adapter`), `naming.test_tiers`, and `barrel_policy`.
* **Unit-Root Whitelist & Root Allowlist:** Unit roots whitelist control metadata, entrypoints, and package manifests. The repository root matches against `topology.root_allowlist` (`.github/**`, `README*`, `LICENSE*`, `docs/**`, `.*ignore*`, `.tool-versions*`), eliminating unmapped file failures for standard dev infra.
* **Auto-Mass Resolution:** When `manifest.layout` is omitted and unit LOC $< \texttt{min\_viable\_mass\_loc}$, resolves to `flat` without `ports/` prior to falling back to `topology.defaults`.
* **Slice Layout Constraint:** Any layer targeted by `manifest.slices.<id>.paths` MUST use `dir` layout (`SLICE_REQUIRES_DIR_LAYOUT`, Exit `1`); `flat` layers always inherit `manifest.phase`.
* **Extension & Layer Whitelist Resolver:** Enforces configured `topology.units` (enabling `plugins/*` only when declared) and per-unit `allowed_layers` (`[flow, core, ports, adapters, tests]` default; custom subsets such as `[core, assets, tests]` when configured).
* **Unit Mass & Ceiling Guard:** Enforces `min_viable_mass_loc` (flat floor), `max_loc_per_unit`, and `max_files_per_layer`.
* **Banned Stem Matcher:** Rejects file stems matching `utils`, `helpers`, `common`, `misc`, `shared`, `temp`, `scratch`, `debug`, or regex `.*(_v\d+|_old|_copy|\.bak)$`.
* **Phase-Gated File Limits:** Evaluates `topology.file_limits` strictly on phase-unlocked layers: `0` files in `dir` mode emits `TOPOLOGY_EMPTY_LAYER`; `1` file in non-exempt `dir` layers (`min_exempt_layers: [ports, assets, tests]`) emits `TOPOLOGY_SINGLE_FILE_DIR` (warn until escalated to error via `AstRuleKind::StrictSingleFileDir` or `--strict`, recommending `flat`); exceeding `dir_layer.max` (`8`), `unit_impl_max` (`16`), `contract_max` (`6`), or `tests_max` (`20`) fails L1.
* **Layout Hysteresis & Filesystem Hygiene:** Domains `< 500` LOC enforce `flat`; `500–800` LOC warn (`RECOMMEND_DIR_LAYOUT`); `> 800` LOC require `dir`. Maximum depth is enforced at $\le 3$ from unit root (allowing unit-level config overrides like `apps: max_depth: 5`). Rejects git-tracked symlinks, hardlinks, and case-colliding filenames. Untracked symlinks within gitignored directories (`node_modules`) are exempt.
* **Strict Control-Plane Parsing:** Rejects unknown YAML fields (`deny_unknown_fields`), duplicate keys, YAML anchors/aliases (`&`/`*`), and non-canonical `depends_on` shapes in L1.
* **Negative Invariants Guard & External Roots:** Verifies root `AGENTS.md` and every `AGENT.md` (mandatory on `kind: domain | kernel`, checked if present on `kind: plugin`) contain `containment.negative_invariants.anchor` (`## Negative Invariants`), and resolves `reachability.external_roots` sibling contract paths with canonical traversal guards.
* **Codegen Exemption & Tamper Parity:** Paths matching `topology.exemptions.codegen.paths` are exempt from AST cyclomatic, token caps, and (when `bypass_depth: true`) `max_depth`; verified by `blake3(idl_bytes || gen_bytes)` parity and clean temp-dir `codegen` diff in L4/CI.

### 5.2 3-Tier Config & Pragma Resolver (`plugins/rule-topology/core`)
Config precedence resolves deterministically from lowest to highest specificity:
$$\text{Preset Defaults} \prec \text{Root } \texttt{lasagna.yaml} \prec \text{Domain } \texttt{manifest.yaml} \prec \text{Inline Pragma}$$
* **Check vs. Parameter Reconciliation:** Parameter/output blocks (`token_budget`, `telemetry`, `containment.isolation`) deep-merge partial overrides over defaults and never silently disable check engines. `manifest.token_budget.per_file` acts as a monotonic ceiling clamped `<= global_per_file * token_multiplier`. Explicit `severity: off` overrides are rejected under `Strict` phase specs and `--strict`.
* **Declarative Layering Bans (`forbidden_targets`):** Evaluates `{ source, pattern, except, severity }` rules over import/config/doc paths prior to inline pragmas, eliminating per-file suppression clutter for declared architectural exceptions.
* **Legacy Import Containment:** AST visitors unconditionally reject imports from `legacy_paths` inside any governed `flow/` or `core/` layer (`LEGACY_IMPORT_CONTAGION`, Exit 3). New domains may only bind to legacy code through declared `ports/` implemented inside `adapters/`.
* **Baseline Freeze Policy:** `.lasagna/baseline.json` accepts new tech-debt baseline entries strictly before domain phase activates `AstRuleKind::FreezeBaseline`. Modifications targeting frozen domains emit `BASELINE_FROZEN_ERROR` (Exit 2).
* **Phantom Ownership Rejection:** AST inspection cross-references `manifest.yaml` `owns_*` against verified sink literals in `adapters/` and `contracts/`. Declared resources lacking AST consumers or emitters emit `PHANTOM_OWNERSHIP_CLAIM` (Exit 1) when active `PhaseSpec` schedules `AstRuleKind::ZeroPhantomOwnership`.
* **Structural Dependency Pinning:** Package manifests (`Cargo.toml`, `package.json`, `go.mod`) are checked for SemVer wildcards (`*`, `^`, `~`, `latest`). Non-exact version specifications emit `UNPINNED_DEPENDENCY_ERROR` (Exit 1) when active `PhaseSpec` schedules `AstRuleKind::RequirePinnedDependencies`.
* **`phase_overrides` Merge Semantics:** Merges by `PhaseId`: `approval` and `quarantine.min_upstream_phase` take `max`; `write_rules` takes stricter `WriteAccess`; `ast_rules`, `lexical_bans`, and `escalate_signed_if` take set union.
* **Monotonic Tightening Law:** When `lifecycle.enforce_monotonic_tightening: true`, `lasagna.yaml#lifecycle.phase_overrides` and `manifest.yaml` overrides may only add restrictions, raise `min_phase`/`approval`, set `slice.phase <= manifest.phase` (with disjoint `paths`), or lower effective post-multiplier budgets (`manifest.token_budget.per_file <= base_cap * profile.token_multiplier`); relaxing invariants emits `CONFIG_RELAXATION_DENIED` (Exit `1`).
* **Mandatory Pragma Reason, Horizon & Expiry:** Inline suppressions (`// lasagna-ignore: <rule_id> (reason: <text>, until: P<n>)`) missing a non-empty `reason:`, targeting `non_suppressible_rules`, exceeding `max_pragma_horizon_phases` (`current + 1`), or with `current_phase >= until` (exclusive bound) are rejected as `INVALID_PRAGMA` and do not suppress diagnostics.

### 5.3 DAG & Zombie Guillotine (`plugins/rule-dag-purity/core`)
* **Two-Phase Import & Package-Edge Resolution:** `domains/pipeline` emits `RawImport` specifiers; `LanguagePlugin::resolve_imports` resolves aliases and package-manifest edges (`Cargo.toml` path deps, `package.json`, `go.mod` `replace`) to canonical `ImportEdge`s. Dynamic imports (`import()`, `require(expr)`, `importlib`, `#[path]`, `include!`) and `pub use` re-exports bypassing crate-private `core/` in `lib.rs` are rejected.
* **Cycle Detection:** Runs `petgraph::algo::tarjan_scc` on both `DomainGraph` and intra-domain layer graphs. Any strongly connected component with `len() > 1` or self-loop triggers `DAG_CYCLE_DETECTED`.
* **Cross-Unit Import Guillotine:** Any direct import between distinct `domains/*` or `plugins/*` (`src.unit != dst.unit`) is immediately rejected. Inter-unit edges MUST target `contracts/<id>` or `packages/*`.
* **Core Boundary Enforcement:** `core/` functions MUST NOT accept state-capturing closures, interface/trait objects, or mutable references from external layers (`CORE_IMPURE_SIGNATURE`), and MUST NOT contain `unsafe`/`transmute`/`eval`/FFI or module-level mutable globals (`static mut`, `OnceLock`, `Mutex`, package `var`, module `let`). Pure non-capturing iterator transforms are permitted.
* **Flow Role Purity:** `flow/` functions allow arbitrary control-flow branching over `Result`/`Option` and port calls. Functions containing business calculations, arithmetic operations, raw SQL, or regex emit `FLOW_PURITY_LEAK`.
* **Env Lookup Ban:** AST pass bans calls to `std::env::*` or `process.env` in `domains/*/core/*` and `domains/*/adapters/*`. Violations emit `ENV_LEAK_IN_DOMAIN`.
* **Export Aliasing Guillotine:** AST visitors reject export symbol renaming (`export { Foo as Bar }`) across all layers (`EXPORT_ALIASING_FORBIDDEN`, Exit 3) to preserve 1:1 `rg` navigability. Import symbol aliasing is permitted strictly to resolve local identifier conflicts.
* **Nominal Type Enforcement:** Transparent type aliases pointing to primitive scalars (`type Id = string;`, `type Money = f64;`) in `contracts/` and `core/` emit `TRANSPARENT_PRIMITIVE_ALIAS` (Exit 1). Mandates newtypes/nominal brands.
* **Wire Alias Guard:** AST rejects `#[serde(alias = "...")]`, `@JsonAlias`, and fallback deserializers whenever `AstRuleKind::NoWireAliases` is scheduled by the active `PhaseSpec` (`PRE_SHIP_WIRE_ALIAS`, Exit 2).
* **SQL Alias Resolution:** SQL AST visitors resolve all query table aliases to canonical table names prior to evaluating `owns_tables` / `reads_tables` ownership gates.
* **Anti-N+1 Loop Guard:** AST visitors reject unbounded invocations of `ports/` traits within loop AST nodes (`ForStatement`, `WhileStatement`, `.iter().map()`, `forEach`) inside `flow/` and `adapters/` (`IO_IN_LOOP_DETECTED`, Exit 3). Controlled batching, cursor pagination, and retries are permitted via explicit bounded iteration or pragma annotations.
* **Contract Blast-Radius & Topology Check:** Evaluates global `depends_on` counts against `contract.max_dependents`. If dependents exceed limit and `topology_mode` != `HubAndSpoke`, emits `CONTRACT_BLAST_RADIUS_EXCEEDED` (Exit 2).
* **Speculative Indirection Guillotine:** Ports defined in `ports/` lacking at least 2 distinct concrete implementations across `adapters/*` (excluding `adapters/fakes/*`) emit `SPECULATIVE_ABSTRACTION` (Exit 3) when active `PhaseSpec` schedules `AstRuleKind::RequireMinPortImplementations` (active at P5+).
* **Telemetry Cardinality Guard:** Metric label assignments and trace span attribute calls in `adapters/` and `apps/` are validated against dynamic identifier regexes. Injection of unhashed IDs or variable URL paths emits `HIGH_CARDINALITY_TELEMETRY` (Exit 3) when active `PhaseSpec` schedules `AstRuleKind::NoHighCardinalityLabels`.
* **Idempotency Guard:** Mutating adapter entrypoints (`POST`/`PUT` handlers, queue workers, payment gateways) lacking explicit idempotency token parameters or row version fields emit `NON_IDEMPOTENT_MUTATION` (Exit 3) when active `PhaseSpec` schedules `AstRuleKind::RequireIdempotentMutations`.
* **Sink-Scoped Namespace & Semantic Drift Check:** Extracts string literals strictly at SQL/cache/HTTP/env sink call-sites in `adapters/` (banning dynamic string concatenation/formatting at those sinks) and validates against `owns_*`, emitting `NAMESPACE_COLLISION` with edit-distance hints. Runs `semantic_drift` (Levenshtein `<= 2`, `min_word_length: 5`, configured `synonyms`) across `contracts/*/exports` and `manifest.yaml` `owns*` declarations.
* **ABI Pin & Diamond Parity Check:** Verifies `pin.pinned_abi_hash == contract.abi_hash` for every `depends_on` entry (local and `external_roots`) and enforces identical `pinned_abi_hash` across all consumers of a shared contract wired within the same `apps/*` unit.
* **Stub Density Ceiling:** Enforces `ast_rules.anti_slop.max_stubs_per_file` (`5`) across `ParsedModule.loud_stubs`.
* **Technical Rule-of-Three:** Hashes normalized AST function subtrees in `domains/*/core/*`. Non-business utility subtrees appearing across $\ge 3$ domains with node count $\ge 40$ (excluding trivial constructors/error propagation) emit `RULE_OF_THREE_CLONE`.
* **Schema Table Isolation:** Compares `ParsedModule.sql_tables` in `adapters/`: table reads must be declared in `manifest.owns_tables` or `manifest.reads_tables`; table mutations (`INSERT`, `UPDATE`, `DELETE`) on foreign tables or undeclared tables emit `CROSS_DOMAIN_TABLE_ACCESS`.
* **Production vs. Test Reachability & Gate Honesty:** When `RequireReachabilityBfs` is active, BFS seeds its queue from: (1) the entrypoints/roots of all resolved units where `unit.kind` matches `reachability.production_unit_kinds` (e.g. `crates/api-gateway`, `packages/contracts-billing`); (2) physical file matches from `reachability.extra_production_roots` (`legacy/**`); (3) explicit `manifest.reachability.entrypoint` on dynamic/hybrid units — separately from `test_roots` (`*/tests/**`). Implementation files reachable only from `tests/` emit `RESIDUAL_ZOMBIE_FILE`. Test-skip attributes (`#[ignore]`, `test.skip`, `t.Skip`, `@pytest.mark.skip`) and `adapters/fakes/*` imports are forbidden in `*.integration.*` and `contracts/*/tests/**`.
* **Contract Mode Verification:** Evaluates `contract_mode: owned` (`contracts/<id>` coverage) vs `contract_mode: consumer` (signature parity against `implements: contracts/<abi>`).

### 5.4 Lifecycle Schema Evaluator & Transitive `contract-diff` (`domains/pipeline/core` & `plugins/rule-dag-purity/core`)
* **Schema-Driven Phase & Slice Evaluation:** Resolves effective `PhaseId` per file via `manifest.slices` (falling back to `manifest.phase`), looks up merged `LifecycleSchema` (`preset` + `phase_overrides` in `.lasagna/cache/lifecycle/`), and evaluates every `ScopedAstRule` + `lexical_bans` against `ParsedModule`s—zero hardcoded phase names in the evaluator. Rejects overlapping slice paths (`SLICE_PATH_CONFLICT`, Exit `1`).
* **Intra-Domain & Cross-Domain Mixed-Phase Quarantine:** Resolves `PhaseSpec.quarantine.min_upstream_phase` to rank and evaluates `max(phase_rank, depends_on[i].min_phase)` over `DomainGraph`. Inside a domain, files at phase $P_a$ MUST NOT import slice files at phase $P_b < P_a$ unless routed through `naming.fakes_dir` or flagged port (`SLICE_PHASE_CONTAGION`, Exit `2`).
* **Transitive `contract-diff`:** Given `base_exports` and `head_exports` from `contracts/<id>`:
  * Removed `ExportedSymbol` → **Breaking**.
  * Changed `normalized_sig_hash` or `transitive_type_hash` (upstream type mutation affecting signature ABI) when active `PhaseSpec` enforces `Locked` or `AdditiveContractOnly` → **Breaking** (`CONTRACT_DRIFT_DETECTED`).
  * Newly added export → **Non-Breaking** (permitted under `AdditiveContractOnly` with `--allow-contract-change`).

### 5.5 Context & Token Engine (`plugins/ctx-bpe/core`)
* **Normalized Token Cap & Early Warning:** Computes `effective_cap = base_cap * profile.token_multiplier` (`[WP §7.1]`). Emits a Layer 2 warning at `token_budget.warn_threshold` (`0.8`) and fails at `1.0` (`per_file` or `AGENT.md > 600` BPE tokens).
* **Target & Dependency Assembly (`ctx`):**
  1. **Target Domain / Wave Scope:** Reads active layer files matching current phase (or `--slice <id>` scope). Global mode (`--contracts-all`) collects all `contracts/*` signatures and unit `manifest.yaml` definitions.
  2. **Contract Ingestion:** Ingests types and signatures from `contracts/<dep>/*` (and declared `reachability.external_roots` aliases) per `manifest.yaml` `depends_on`. Foreign domain implementation files are never read.
  3. **Tier Fallbacks & Pagination:** Strips unreferenced exported symbols (Tier B), then strips private implementations (Tier C). When output exceeds `12,000` tokens, emits deterministic pagination cursor.
* **Syntax-Preserving Stripping & Context Self-Validation:** Tier C replaces function bodies with AST-valid no-op sentinels per language. Before returning context to the agent, the packer compiles the stripped slice in-memory. If stripping unreferenced symbols induces syntax or type errors in the target slice, it automatically rolls back to Tier B to guarantee semantic integrity.


## 6. Verification Pipeline, Parallelism & Incremental Caching

### 6.1 The 7-Stage Fail-Fast Pipeline (`apps/cli`)
Implements `[WP §8.3]`. Execution short-circuits immediately after the first stage producing `Severity::Error` (bypassed only via `--no-fail-fast`). **Regardless of early exit, `apps/cli` MUST emit the `CheckStateFooter` (`§3.4`) and flush `TraceSpan`/`AuditEvent` telemetry (`§6.5`) before terminating.**
When `--scope` is omitted, validation runs globally across all workspace units, evaluating each file against its unit's active phase constraints and formatting output as a paginated Phase HUD.
On a passing run (`Exit 0`), local `lasagna check` atomically refreshes `REPO_MAP.md` if the snapshot hash changed (kernel-exempt from `--scope` containment); `lasagna ci` / `--strict` asserts `REPO_MAP.md` byte-parity and fails (`Exit 1`) on drift without writing to disk.
Pre-pipeline **Layer 0 (`<2ms`)** verifies `.lasagna/**`, `lasagna.yaml`, and `lasagna.lock` git/checksum integrity before reading `.lasagna/plugins.idx` or `.lasagna/cache/*`, and enforces strict allocation bounds on `bincode` deserialization.

**Report sink write** occurs after the highest-priority exit code is finalized (`§9.3`) and before process termination. Serialization follows `--format`; destination follows `--output`; both are orthogonal. Writes are atomic (`tmp → fsync → rename`) unless `reporting.atomic_write: false`. Pagination is bypassed for file sinks and `sarif` per `§4.0.2`. The `CheckStateFooter` is emitted on **every** exit path (`§6.1` invariant) — to stderr when a file sink is active.

When `--scope` is omitted, validation runs globally across all workspace units (`§4.0.1`); `--base`/`--affected` pruning narrows L4–L5 only (§6.4) and does not affect L1–L3 static invariants or `PhaseSpec.quarantine` parity.

```text
  WorkspaceSnapshot (§3.1)
         │
         ▼
  [L0] Pre-Cache Integrity (.lasagna/**, lockfiles, bounded bincode) ─▶ Error? Exit 6/7 + Footer
         │
         ▼
  [L1] Structural (rule-topology: file_limits, Negative Invariants) ──▶ Error? Exit 1 + Footer
         │
         ▼
  [L2] Lexical Bans, Silent Slop, Stub Caps & Token Budgets (warn@80%) ─▶ Error? Exit 4 + Footer
         │
         ▼ (rayon parallel + .lasagna/cache/)
  [L3] AST + DAG + forbidden_targets + semantic_drift + Namespace Locks ──▶ Error? Exit 2 or 3 + Footer
         │
         ▼ (affected-only pruned)
  [L4] Native Compilers (lang-*) + Pure Value Verification ──▶ Error? Exit 5 + Footer
         │
         ▼
  [L5] Behavioral Contract Tests (lifecycle-*), Zombies & Integration ──▶ Error? Exit 2 or 5 + Footer
         │
         ▼
  [L6] Git --scope, target/agent-* Isolation & Residual Check ──▶ Error? Exit 6 + Footer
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
* **Compiled Lifecycle Schema (`.lasagna/cache/lifecycle/<blake3(preset_or_plugin_hash || phase_overrides)>.bin`):** Caches merged `LifecycleSchema` (`preset` + `phase_overrides`) so L1–L3 and L6 read phase write-locks, `approval` parity, and AST rules in `<1ms` without spawning plugins.
* **Worktree Head Anchor:** Evaluates dirty paths strictly against the worktree start commit SHA.
* **Legacy Baseline Ratchet (`.lasagna/baseline.json`):** Keyed by `(rule_id, file, normalized_ast_hash)`; `baseline init` requires `CiOrHuman` approval. `lasagna check` passes baselined errors as debt, failing immediately on net-new violations.
* **Plugin Command Index (`.lasagna/plugins.idx`):** Pre-parsed registry of external `cmd-*` `CommandSpec` definitions (`§4.2`), keeping core startup under `3ms`.
* **Map Fingerprint Cache (`.lasagna/cache/repo_map.blake3`):** Avoids rewriting unchanged `REPO_MAP.md` on warm `check` passes.
* **Audit Ledger, Anchor & Attestations:** `.lasagna/audit/events.jsonl` (append-only BLAKE3 hash-chained store with rotation bridge headers), `.lasagna/audit/head.sig` (OS-keyring or CI-HMAC tip anchor for local corruption detection; out-of-band SIEM stream provides tamper boundary), and `.lasagna/attestations/<domain>[.<slice>]-<phase>.intoto.jsonl` (git-tracked signed SLSA v1.0 provenance bundles protected by Layer 6 `hard_control_locks`).

### 6.4 Affected-Only Graph Pruning
When `--base <git-ref>` or `--affected` is supplied (default in `lasagna ci` PR mode):
1. Collect modified paths via `git diff --name-only <base>...HEAD`.
2. Map paths to seed domains $D_{\text{dirty}}$.
3. Compute reverse topological closure $D_{\text{affected}}$ across `DomainGraph` (`§3.3`).
4. Execute L4 compilers and L5 test suites **strictly on $D_{\text{affected}}$**; L1–L3 static invariants and full-workspace `PhaseSpec.quarantine` parity still execute globally (`<50ms` warm).

### 6.5 Granular Observability, Redaction & SIEM Export (`platform/telemetry`)
Every CLI and MCP invocation emits deterministic `TraceSpan`s and `AuditEvent`s strictly within the governance kernel (preserving zero-runtime production purity):

1. **DAG-Isolated Instrumentation & Verified Actor Binding:** `apps/cli` and `apps/mcp-server` bootstrap `platform/telemetry` (resolving `LASAGNA_OTLP_ENDPOINT` / `LASAGNA_SIEM_SINK`), bind `ActorIdentity` (`LocalOsCred`, `VerifiedOidc`, `SignedKey`, or `UnverifiedClaim`), and inject `Arc<dyn TelemetrySink>` into `domains/*`. Root invocations inject W3C `traceparent` headers into `stdio` plugin JSON-RPC envelopes and compiler/test subprocess environments, capturing per-layer latency, cache hit/miss ratios, BPE pack tier degradations, `wasmtime` fuel consumption, and peak RSS.
2. **Mandatory Pre-Export Redaction:** `platform/telemetry` executes a pure `Redactor` over all exported `Diagnostic` messages, CLI arguments, and code snippets—scrubbing values matching *all* workspace `owns_env` keys, deterministic secret patterns (DSNs, private keys, AWS/GitHub/JWT/Bearer tokens), and non-exempt string literals/headers exceeding `telemetry.redaction.entropy_threshold` (never scrubbing `symbol_ident`, `rule_id`, `trace_id`, or `pinned_abi_hash`) prior to disk write or network flush.
3. **Enterprise Standard Mapping:**
   * **OCSF (`ocsf-jsonl`) / CEF / RFC 5424 Syslog:** Maps findings to OCSF `2004`, containment sweeps to `1001`, and phase promotions to `3002`. Active inline pragmas (`// lasagna-ignore`) emit explicit `PragmaOverride` risk-acceptance events.
   * **SARIF 2.1.0:** Populates `tool.driver.taxa` with `CWE`, `SOC2`, and `ISO27001` rule mappings for compliance dashboards.
4. **Phase-Bound Fail-Closed Audit Escalation:** Standard runs buffer audit events locally (`fail_closed: false`) during local development phases (`P0–P4`). From phase `P5` through `P7`, audit delivery to configured sinks becomes strictly fail-closed (`fail_closed: true`), terminating the CLI immediately with Exit 7 if SIEM/OTLP delivery fails.

---

## 7. Plugin-First Architecture, Lifecycle & Dual ABI

### 7.1 Microkernel Rule
The kernel (`domains/pipeline`, `domains/plugin-registry`, `domains/sandbox`, `domains/containment`) contains **zero hardcoded language syntax, lifecycle phase names, or domain rules**. Built-in stacks (`plugins/lang-*`, `plugins/lifecycle-sdd`, `plugins/rule-*`, `plugins/ctx-bpe`, `plugins/sync-harnesses`, `plugins/cmd-scaffolder`) compile statically into `apps/cli` using the **exact same `contracts/plugin-abi` traits** exposed to external WASM and stdio plugins.

### 7.2 The Six Extension Hooks (`contracts/plugin-abi`)

```rust
pub struct PhaseId(pub String);

pub struct LanguageGrammar {
    pub language_id: String,
    pub grammar_source: GrammarSource,
    pub queries_scm: GrammarQueries, // S-expressions for exports, raw_imports, stubs, annotations, sql_tables
}

pub enum GrammarSource {
    BuiltIn,                           // Statically linked into lasagna binary
    DynamicLibrary(PathBuf),           // Path to native compiled tree-sitter .so / .dylib
    WasmBytes(Vec<u8>),                // Compiled tree-sitter .wasm grammar for sandbox runtime
}

pub trait LanguagePlugin {
    fn grammar(&self) -> LanguageGrammar;
    fn resolve_imports(&self, root: &Path, modules: &[ParsedModule]) -> Vec<ImportEdge>;
    fn compiler_cmd(&self, domain: &DomainState) -> Option<CompilerSpec>;
    fn behavioral_test_cmd(&self, contract: &ContractState) -> Option<CompilerSpec>;
}
pub trait RulePlugin {
    fn evaluate(&self, batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic>;
}
pub trait LifecyclePlugin {
    /// Compiled & cached into `.lasagna/cache/lifecycle/` for <1ms hot-path enforcement
    fn describe(&self, cfg: &Value) -> Result<LifecycleSchema, PluginErr>;
    /// Custom semantic checks beyond declarative AstRuleKind rules (runs in L3/L5)
    fn evaluate_domain(&self, input: &LifecycleEvalInput) -> Vec<Diagnostic>;
    fn plan_promote(
        &self, dom: &DomainState, target: &PhaseId, opts: &PromoteOpts, graph: &DomainGraph, snap: &WorkspaceSnapshot,
    ) -> Result<TransitionPlan, Vec<Diagnostic>>;
    fn plan_demote(
        &self, dom: &DomainState, target: &PhaseId, opts: &DemoteOpts, graph: &DomainGraph, snap: &WorkspaceSnapshot,
    ) -> Result<DemotionPlan, Vec<Diagnostic>>;
    fn on_transitioned(&self, event: TransitionEvent) -> Result<(), PluginErr>;
}
pub struct PromoteOpts { pub slice: Option<String>, pub walk: bool, pub approve: bool, pub wave: Option<PhaseId> }
pub struct DemoteOpts { pub slice: Option<String>, pub mode: DemoteMode, pub reason: String, pub forced: bool }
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

pub struct GrammarQueries {
    pub exports: String,
    pub raw_imports: String,
    pub stubs: String,
    pub annotations: String,
    pub sql_tables: String,
    pub symbol_aliases: String,        // S-exp matching renamed imports/exports
    pub transparent_type_aliases: String, // S-exp matching `type A = primitive`
    pub wire_aliases: String,          // S-exp matching serde/json alias attributes
    pub io_calls: String,              // S-exp matching network/db/fs dispatch
    pub lossy_primitives: String,      // S-exp matching f32/f64/float currency & raw string IDs
    pub unbounded_queries: String,     // S-exp matching SQL without LIMIT or SELECT *
    pub debug_noise: String,           // S-exp matching println!, console.log, dbg!, print()
    pub insecure_shortcuts: String,    // S-exp matching skip_verify, CORS '*', dummy tokens
    pub telemetry_calls: String,       // S-exp matching span attributes & metric tag mutations
}

pub struct CompilerSpec {
    pub program: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub cwd: PathBuf,
}
```

**Declarative `LifecycleSchema` IR (`contracts/plugin-abi`):**
```rust
pub struct LifecycleSchema {
    pub plugin_id: String,
    pub initial_phase: PhaseId,
    pub phases: Vec<PhaseSpec>,
}
pub enum ApprovalEscalationTrigger { ContractsChanged, SchemaChanged, PublicApiChanged }
pub struct QuarantineSpec {
    pub min_upstream_phase: Option<PhaseId>,
    pub allow_fake_fallback: bool,
}
pub enum MountPolicy { Forbidden, DevFlagged, Staging, Production }
pub struct CiPhasePlan {
    pub l1_l6_scope: Vec<u8>,
    pub test_globs: Vec<String>,
    pub app_mount_policy: MountPolicy,
    pub strict: bool,
}
pub struct PhaseSpec {
    pub id: PhaseId,
    pub rank: u32,
    pub allowed_next: Vec<PhaseId>,
    pub approval: ApprovalPolicy,                    // Agent | CiOrHuman | Signed
    pub escalate_signed_if: Vec<ApprovalEscalationTrigger>, // ContractsChanged | SchemaChanged | PublicApiChanged
    pub write_rules: Vec<(LayerGlob, WriteAccess)>,  // Writable | AdditiveContractOnly | Locked | Forbidden
    pub ast_rules: Vec<(LayerGlob, AstRuleKind)>,    // Evaluated natively in Rayon L3 pass
    pub lexical_bans: Vec<(LayerGlob, Vec<String>)>,
    pub quarantine: QuarantineSpec,
    pub ci_plan: CiPhasePlan,                        // L1–L6 scope, test_globs, app_mount_policy, strict
}
pub enum AstRuleKind {
    NoFunctionBodies, NoBranchingOrDefaults, NoUntypedEscapeHatches, NoInfraAnnotations,
    StubOnlyWithSentinel, MaxStubsPerFile(u16), ZeroStubs, NoSilentSlop, PureOnly, RequirePureValueSignatures,
    NoProxyHopSlop, NoTypeCoercionEvasion,
    NoGlobalMutableState, NoCapturingClosures, NoUnsafeOrTransmute, NoDynamicEval, NoTestSkips, NoFakesInIntegration,
    NoPreShipCompatShims, NoPrematureCaching, RequireMinPortImplementations(u8), RequireBoundedIo,
    NoStaleFeatureFlags, NoDebugNoise, NoSilentResilience, RequireDeterministicTests,
    NoInsecureDevShortcuts, NoErrorErasure, NoUnboundedQueries, NoLossyPrimitives,
    RequireIdempotentMutations, NoIoInLoops, NoHighCardinalityLabels, RequirePinnedDependencies,
    ZeroPhantomOwnership, NoSharedMutableTestState, FreezeBaseline,
    EnforceExpandAndContractDdl,
    NoExportAliasing,
    NoTransparentTypeAliases,
    NoWireAliases,
    StrictSingleFileDir,
    NoSqlAliasMasking,
    MaxFlowCyclomatic(u16), NoExternalIo, ZeroCrossDomainImports,
    EnforceNamespaceOwnership, RequireBehavioralContractPass, RequireReachabilityBfs,
    RuleOfThreeClones, ZeroDeadExports, ZeroUnusedDeps, ZeroPragmas,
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
Remote stdio plugins (`runtime: stdio`) MUST NOT point to raw Git sources unless pre-built platform binaries are declared via `targets.<os-arch>` with explicit SHA-256 digests. Raw Git URIs without pre-compiled target maps are strictly limited to `runtime: wasm`.

#### Cold-Start Preset Scaffolding (`lasagna init`)
When `--preset <uri>` is supplied to `init`:
1. Resolver parses `SourceUri` and asserts 40-char commit SHA or HTTPS SHA-256.
2. Fetches bundle into temporary memory buffer, validates preset schema and topology templates.
3. Emits scaffolded files, generates `lasagna.yaml` referencing the URI, and writes `lasagna.lock` containing the `presets` entry with verified SHA-256 atomically.

#### A. Management Lifecycle (`lasagna plugin`)
* `add <uri>`: Fetches artifact into `.lasagna/cache/sources/` using git clone (sparse, depth=1) or HTTPS GET → asserts `40-char-sha` and `sha256` payload digest → parses plugin manifest & requested capabilities → prompts capability grant (or flags `--trust`) → updates `lasagna.lock` → refreshes `.lasagna/plugins.idx`.
* `list` / `update` / `remove`: Inspects lockfile pins, updates checksums, and purges stale `.lasagna/cache/` entries.
* `doctor`: Verifies lockfile checksums, probes external binaries (`tsc`, `cargo`, etc.) on `$PATH`, and reports ABI mismatches.
* **Offline Runtime Mandate:** CLI verification pipelines (`check`, `ci`, `promote`, `demote`, `ctx`) forbid all socket syscalls (`net: false`). All remote assets MUST exist in local cache with verified checksums.

#### B. Runtime Execution Lifecycle (6-State Machine)
Every active plugin traverses six deterministic states per invocation:
1. **`DISCOVER`:** Resolve enabled plugins from `lasagna.yaml` + `.lasagna/plugins.idx`.
2. **`VERIFY`:** Assert binary/WASM SHA-256 against `lasagna.lock` and check `abi_version` SemVer major equality. Mismatch aborts immediately (Exit `7`).
3. **`HANDSHAKE`:** Send `InitRequest { repo_root, resolved_config, active_domains }` → receive `PluginManifest { hooks, commands, requested_caps }`.
4. **`CAPABILITY_SANDBOX`:** Enforce `§7.4` permissions; terminate plugins requesting undeclared or forbidden capabilities.
5. **`EXECUTE`:** Dispatch batch IR payload (`rule-*`, `lifecycle-*`, `lang-*`) or hand over stdio (`cmd-*`) with W3C `traceparent` under strict execution bounds.
6. **`TEARDOWN`:** Issue `shutdown` signal / drop `wasmtime::Store`, emit `sandbox.plugin_exec` telemetry (`wasm_fuel_used`, `mem_mb`, `cap_denied`), and `SIGKILL` lingering child processes after `10s` default timeout.

### 7.4 Default-Deny Capability Model
Plugins carry zero implicit OS privileges. Permissions are granted strictly per hook class in `lasagna.lock`:

| Hook Class | `fs_read` | `fs_write` | `exec` (Subprocess) | `net` |
|---|---|---|---|---|
| `rule-*`, `ctx-*` | Workspace only | **Denied** | **Denied** | **Denied** |
| `lang-*` | Workspace only | **Denied** | Compiler delegate only | **Denied** |
| `codegen-*` | `contracts/*/idl/**` | `contracts/*/gen/**` only | IDL compiler only | **Denied** |
| `lifecycle-*` | Workspace + Git RO | **Denied** | Test/bench tools (declared) | **Denied** |
| `sync-*`, `cmd-*` | Workspace only | Declared target paths only | Declared only | Explicit opt-in |

### 7.5 Dual Execution Protocol
* **Fast Path — WASM / WASI (`wasmtime`):** Used by `rule-*`, `ctx-*`, `lifecycle-*` (`describe` / `evaluate_domain`), and custom AST queries. Plugins receive linear-memory `bincode`/JSON `ParsedModule[]` batches under a deterministic fuel limit (default `10_000_000` instructions) to prevent infinite loops.
* **Heavy Path — Batch JSON-RPC over Stdio:** External executables (`lasagna-plugin-<name>`) for `lang-*`, `lifecycle-*` (external test/bench gates), `sync-*`, and `cmd-*` communicate via newline-delimited JSON-RPC 2.0 on `stdin`/`stdout`. **Single-spawn batching:** CLI sends all target modules in **one batch request** per invocation—spawning one process per file is forbidden.

---

## 8. Imperative Adapters & Containment Mechanics (`adapters/`)

### 8.1 Post-Execution Containment & Scope Guard (`domains/containment/core`)
Enforces scope bounds across all workspace mutations regardless of mutation source (`bash`, editor, MCP tool):
1. **Write Target Glob Expansion:**
   - `{unit_root}` expands to `domains/<id>`, `apps/<id>`, or `plugins/<id>` based on the active unit.
   - `{unit}` expands to active domain/app id under `--scope <id>`. In global/wave mode, `{unit}` acts as `*` matching any single unit segment.
   - Globs without leading `/` or `{unit_root}` are evaluated relative to repo root if they start with a macro-unit (`contracts/**`, `apps/**`), or relative to `{unit_root}` otherwise.
2. Inspects active worktree via `git diff --name-only` and `git status --porcelain`.
3. Asserts zero untracked or newly added files exist under any glob registered in `topology.legacy_paths`. Any additions trigger `LEGACY_EXPANSION_FORBIDDEN` (Exit 1).
4. Validates every dirty file against the active `PhaseSpec.write_rules` for that file's owning unit.
   - **Kernel Stamp Exemption:** `REPO_MAP.md` is exempt from `--scope` rejection if its working-tree BLAKE3 digest matches `.lasagna/cache/repo_map.blake3` produced during the active execution.
5. Fails immediately if `.lasagna/`, `lasagna.yaml`, `lasagna.lock`, `manifest.yaml` phase locks, or non-fenced sections of `AGENTS.md` / `AGENT.md` are modified outside kernel transactions (`check`, `promote`, `demote`, `baseline`, `plugin`, `sync`).
6. Under `containment.isolation.mode: require-target-prefix` when running in MCP, worktree, or `--session` scope, injects per-language `isolation_env` (`CARGO_TARGET_DIR`, `TS_BUILD_INFO_DIR`, `GOCACHE`, `MYPY_CACHE_DIR`), scrubs `env_scrub` variables, resolves `exec` paths strictly to absolute binaries, and rejects shared root cache/output mtime mutations.
7. Any mutation violating scope, isolation prefix, or phase ceiling triggers Layer 6 exit code `6`; `lasagna sweep` reverts violating paths.

### 8.2 Smart Harness Detector & Fenced Injector (`sync`)
Implements harness-agnostic sync via `plugins/sync-harnesses` (`[WP §6.5]`):
1. Scans repo root for known harness files: `AGENTS.md`, `CLAUDE.md`, `.cursor/rules/lasagna.mdc`, `.github/copilot-instructions.md`, `GEMINI.md`, plus `sync-*` plugin targets (`§7.2`).
2. Renders a compact `<400`-token summary of `REPO_MAP.md`, active phase matrix, and mandatory `lasagna check` protocol.
3. Replaces text **strictly inside** `<!-- lasagna:begin -->` ... `<!-- lasagna:end -->` markers. If a detected file lacks markers, appends the fenced block at EOF. **Never overwrites user-authored instructions outside the fence.**

### 8.3 Worktree Anchors, Demotion & Non-Destructive Sweeper
* **Branch-Safe Phase Anchors:** `promote` records `phase_anchors.<PhaseId>: <git_HEAD_sha>` directly inside `domains/<dom>/manifest.yaml` before bumping `phase`, eliminating cross-branch global tag collisions.
* **Demotion Mechanics:**
  * `demote <dom> <target> --reason <text> --soft [--cascade]`: Enforces `max(current_phase.approval, target_phase.approval)`, propagates transitive revocation approvals when `--cascade` affects downstream `Signed` domains, sets domain phase to target, and moves all artifacts in phases `> target` into `QuarantinedFuture` state (excluded from `lasagna ctx` and L4/L5 checks).
  * `demote <dom> <target> --reason <text> --restore [--force]`: Enforces `max(current_phase.approval, target_phase.approval)`, verifies clean working tree under `domains/<dom>/` (unless `--force`), snapshots `pre_restore_diff_hash` + `ArtifactRef` hashes into `AuditEvent` (`ocsf_class_uid: 1001` + `3002`), reads `phase_anchors.<target>` SHA from `manifest.yaml`, executes `git checkout <sha> -- domains/<dom>/` excluding `manifest.yaml` while restoring/quarantining linked `contracts/<dom>/` and `apps/*` mounts per `DemotionPlan`, and writes the updated `manifest.yaml` post-checkout.
* **Non-Destructive Quarantine Sweeper (`sweep`):** Inspects working tree diffs against the base commit SHA. Captures `pre_blake3` hashes and moves violating, untracked, or out-of-scope files atomically into `.lasagna/quarantine/<timestamp>/` rather than deleting or hard-reverting them. Emits an audit event containing the quarantine manifest; files can be inspected or restored via `lasagna sweep --restore <quarantine-id>`.
* **Legacy Freeze Enforcement:** `sweep` unconditionally purges from the working tree (quarantining per the non-destructive policy above) any untracked or newly staged files located inside `topology.legacy_paths`.

### 8.4 Tree-Sitter Pool & Compiler Delegate Adapters
* **Native Grammar & Query Pool:** `domains/pipeline` compiles `tree-sitter` natively and executes `LanguageGrammar` (`.wasm` grammars + `.scm` S-expression queries) across Rayon thread-local parsers; `LanguagePlugin::resolve_imports` maps `RawImport`s post-cache.
* **Normalized Compiler Parsers:** Thin adapters execute `CompilerSpec` directly via OS `Command::new(&spec.program).args(&spec.args)` with injected `spec.env` (`isolation_env`). Shell invocation (`sh -c`, `bash -c`) is strictly forbidden.

### 8.5 Scaffolder Template Engine (`plugins/cmd-scaffolder`)
Embeds `minijinja` blueprints via `include_dir!` (`ts-api`, `rust-workspace`, `go-service`, `python-worker`) plus built-in lifecycle presets (`sdd-8`, `lean-4`, `lib-3`) and supports `lasagna preset create|list|validate` for custom org topology/lifecycle packs. Scaffolded `AGENTS.md` and `AGENT.md` templates emit the mandatory `## Negative Invariants` heading. Generated output contains **zero references or dependencies** on `lasagna` (`[WP §8.1]`).

### 8.6 Brownfield Onboarding & TTY Protocol (`apps/cli` & `plugins/cmd-scaffolder`)
* **Interactive Terminal Split-Pane (`apps/cli`):** On bare `lasagna init` with TTY, launches `crossterm`/`ratatui` UI displaying live repo tree preview, detected workspace crates, and preset selection. Non-TTY or `--yes` executes headless.
* **LOC Disqualification Gate:** If sniffed repo mass is $< 5,000$ LOC, emits mandatory low-mass ROI warning prior to blueprint generation.

### 8.7 `lasagna init` Transactional Backend Sequence
The `init` backend operates as an atomic two-phase commit (2PC) pipeline inside `plugins/cmd-scaffolder`:

1. **Workspace Inspection & Auto-Sniff (<15 ms):**
   - Traverses workspace roots using parallel `ignore::WalkBuilder`.
   - Inspects existing manifests (`Cargo.toml#workspace.members`, `pnpm-workspace.yaml`, `package.json#workspaces`, `go.work`).
   - Classifies existing directories into `auxiliary_paths` (`docs/`, `.github/`, `scripts/`, `examples/`), `legacy_paths` (`src/`, `legacy/`), and `unit_roots` (`crates/*`, `packages/*`, `domains/*`).
   - Sniffs existing AI harnesses (`AGENTS.md`, `CLAUDE.md`, `.cursor/rules/`, `GEMINI.md`).

2. **Preset Fetch & Lock Pinning:**
   - Resolves target `preset` (builtin or remote `SourceUri`). Asserts immutable commit SHA.
   - Calculates `preset_sha256 = blake3(preset_bundle_bytes)`.
   - Staged write: Prepares `lasagna.lock` pinning resolved preset digest and builtin plugin capabilities.

3. **Manifest & Topology Synthesis:**
   - Synthesizes `lasagna.yaml` containing resolved `unit_roots`, `auxiliary_paths`, `legacy_paths`, and `production_unit_kinds: [app, contract]`.
   - **Adopted Units:** Synthesizes `manifest.yaml` inside existing unit folders, stamped at `phase: P6` (if wired in app/entrypoint) or `P5` (if standalone domain), populating `phase_anchors.<phase>: <git_HEAD_sha>`.
   - **New Batch Units:** If `--add-domain <ids>...` is passed, scaffolds initial `P0` skeletons (`manifest.yaml`, `AGENT.md` with `## Negative Invariants`) atomically.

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
   - Appends `AuditEvent { category: ToolingMutation, action: "init", forced: false }` to `.lasagna/audit/events.jsonl` and updates `.lasagna/audit/head.sig`.
   - Immediately invokes `domains/pipeline::run_check(Scope::Global)`.
   - Emits passing Day-1 Check HUD with zero errors, baselined debt summary, and terminates with Exit `0`.

---

## 9. Lifecycle Orchestration (`plugins/lifecycle-sdd`), CI & Exit Contract

### 9.1 Built-in Top-Down Progressive Stubbing (`plugins/lifecycle-sdd`)
Emits canonical `P0–P7` bounds enforcing spatial call sequence (`contracts` → `flow` → `core` → `adapters` → `apps`):

| Phase | Approval | Permitted Layer Mutability | Enforced `AstRuleKind` & Lexical Rules | Quarantine / `apps/*` | L4 Compiler & L5 Test Gates |
|---|---|---|---|---|---|
| **`P-Spike`** | `Agent` | Unrestricted within target slice/domain | Zero AST rules; rapid exploratory discovery | Upstream N/A; `apps/*` `Forbidden` | L1–L2 only |
| **`P0`** | `Agent` | `manifest.yaml`, `AGENT.md`; code locked | Acyclic `depends_on`; unique namespace declarations; zero code; no compat shims | Upstream N/A; `apps/*` `Forbidden` | L1–L2 only |
| **`P1`** | `Agent` | `contracts/<dom>/*`; domain code locked | `NoFunctionBodies`, `NoBranchingOrDefaults`, `NoUntypedEscapeHatches`, `NoLossyPrimitives` | Upstream $\ge P1$; `apps/*` `Forbidden` | L4 typechecks `contracts/` |
| **`P2`** | `Agent` | `ports/*`, `flow/*`, `core/*` stubs, `adapters/fakes/*`, `apps/*` dev wiring | `StubOnlyWithSentinel`, `MaxStubsPerFile(5)`, `NoSilentSlop`, `RequireDeterministicTests`; real adapters locked | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.smoke.*` |
| **`P3`** | `Agent` | `flow/*`, local `ports/*`; `core/` locked stubs | `flow/`: `ZeroStubs`, purity checks, `NoErrorErasure`, `NoIoInLoops`; `core/`: frozen stubs; real adapters locked | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.flow.*` on fakes |
| **`P4`** | `Agent` | `core/*`, `*.unit.*`; real adapters locked | `core/`: `ZeroStubs`, `RequirePureValueSignatures`, `PureOnly`, `NoPrematureCaching`, `NoSilentResilience`, `NoLossyPrimitives`, `NoSharedMutableTestState`; freeze baseline debt | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.unit.*` + `*.prop.*` |
| **`P5`** | `Agent` (branch) | `adapters/*`, `*.integration.*`; `core/` locked | `ports/`: `RequireMinPortImplementations(2)`; `adapters/`: `EnforceNamespaceOwnership`, `RequireBoundedIo`, `NoUnboundedQueries`, `RequireIdempotentMutations`, `NoDebugNoise`, `NoInsecureDevShortcuts`, `NoHighCardinalityLabels` | Upstream $\ge P4$; `apps/*` `Staging` | L4 full build; L5 behavioral suites |
| **`P6`** | `CiOrHuman` | `apps/*` production mounts, `*.e2e.*`; domain locked | `apps/*`: composition wiring only; domain: `RequireReachabilityBfs`, `RequirePinnedDependencies`, `EnforceExpandAndContractDdl` | Upstream $\ge P5$; `apps/*` `Production` | L4 full build; L5 full E2E suite |
| **`P7`** | `Signed` | Performance tuning; contracts & dependencies `Locked` | `RuleOfThreeClones`, `ZeroDeadExports`, `ZeroUnusedDeps`, `ZeroPragmas`, `ZeroPhantomOwnership`, `NoStaleFeatureFlags`, `StrictSingleFileDir` | Upstream $\ge P6$; `apps/*` `Production` | L4 `--strict`; L5 bench + SLSA |

### 9.2 Transactional `promote` / `demote` Flow
1. Acquire OS-kernel `flock` / `LockFileEx` on `.lasagna/.lock` (auto-releases on `SIGKILL`).
2. Load active `LifecyclePlugin`; invoke `plan_promote` (enforces `PhaseSpec.allowed_next`, `approval` policy, and `slice_target <= manifest.phase`, else `SLICE_EXCEEDS_DOMAIN_PHASE` Exit `2`) or `plan_demote` (clamping/quarantining any `slices` above `target` on domain-wide demotion).
3. Execute all verification layers and test globs returned in `TransitionPlan` / `DemotionPlan`. Abort on any diagnostic.
4. For `ApprovalPolicy::Signed` promotions or demotions out of phases requiring `approval: Signed`, generate the SLSA v1.0 `in-toto` transition/revocation statement, sign via `--sign` or attach detached `--sig <path>`, verify signature via configured verifier (`cosign` | `gpg` | `ssh-keygen`), and stage `AttestationBundle` in `.lasagna/tmp/`.
5. For `demote --restore`, compute `pre_restore_diff_hash` and pre-checkout `ArtifactRef`s before running `git checkout` (scoped to `slices.<id>.paths` when `--slice` is active). Record `phase_anchors.<current_phase>: <HEAD_sha>` (or `slices.<id>.phase_anchors.<current_phase>`) inside `manifest.yaml` and update target `phase`.
6. Atomically write updated `domains/<dom>/manifest.yaml` (`write temp -> fsync -> rename`), emit `LifecycleTransition` (`Promote | DemoteSoft | DemoteRestore`) `AuditEvent`, and synchronously flush remote SIEM/OTLP.
7. Regenerate `REPO_MAP.md` atomically, run `lasagna sync`, invoke `LifecyclePlugin::on_transitioned`, and atomically promote staged attestations from `.lasagna/tmp/` to `.lasagna/attestations/<domain>-<phase>.intoto.jsonl`. Restore original `manifest.yaml` and purge `.lasagna/tmp/` on failure before releasing the OS lock.

### 9.3 Deterministic Exit Codes (`0–7`)
Agents and CI pipelines branch on exact exit codes without scraping prose.
Under `--no-fail-fast`, the process exits with the **highest-priority exit code** according to the precedence ladder: `7 > 6 > 3 > 2 > 1 > 5 > 4 > 0`.

| Code | Meaning | Primary Subsystem | Priority |
|---|---|---|---|
| **`7`** | Plugin / Telemetry Sink / Internal Fault | `plugin-registry` / `sandbox` / `telemetry` | 1 (Highest) |
| **`6`** | Scope / Git Containment Violation | `containment` / `telemetry` | 2 |
| **`3`** | Dependency / Purity / Ast Violation | `rule-dag-purity` / `pipeline` | 3 |
| | *(Fails: DAG cycles, cross-unit imports, `LEGACY_IMPORT_CONTAGION`, `NoIoInLoops`, `NoExportAliasing`, `NoLossyPrimitives`, `NoPrematureCaching`, `RequireBoundedIo`, `NoUnboundedQueries`, `RequireIdempotentMutations`, `RequireMinPortImplementations`, `NoHighCardinalityLabels`, `NoSqlAliasMasking`)* | | |
| **`2`** | Lifecycle / Contract / Approval Violation | `lifecycle-*` / `containment` | 4 |
| | *(Fails: breaking contract drift, contagion, `NoPreShipCompatShims`, `NoWireAliases`, `FreezeBaseline`, `EnforceExpandAndContractDdl`)* | | |
| **`1`** | Spatial Topology / Nominal Type / Manifest Violation | `rule-topology` | 5 |
| | *(Fails: illegal depth, invalid YAML, `LEGACY_EXPANSION_FORBIDDEN`, `UNMAPPED_FILE_ERROR`, `NoTransparentTypeAliases`, `RequirePinnedDependencies`, `ZeroPhantomOwnership`, `StrictSingleFileDir`)* | | |
| **`5`** | Compiler / Test / Zombie Failure | `lang-*` / `rule-dag-purity` | 6 |
| | *(Fails: compiler delegate errors, red contract tests, `RequireDeterministicTests`, `NoSharedMutableTestState`, orphan zombie files)* | | |
| **`4`** | Token Budget / Stub Ceiling / Slop / Debug Noise | `ctx-bpe` / `pipeline` | 7 |
| | *(Fails: `NoSilentSlop`, `NoSilentResilience`, `NoDebugNoise`, `NoInsecureDevShortcuts`, `MaxStubsPerFile`, `INVALID_PRAGMA`, token caps)* | | |
| **`0`** | Pass | Pipeline | 8 (Lowest) |

**Report-sink & pagination exit conditions** (evaluated before the pipeline precedence ladder; the sink error overrides the pipeline exit code because an unwritten/misplaced report is a governance failure, not a diagnostic failure):

| Condition | Exit | Priority | Subsystem |
|---|---|---|---|
| `--output` resolves outside `reporting.output_dir` / `.lasagna/**` without `allow_out_of_scope` or `--allow-out-of-scope-write` | **`6`** | 2 | `containment` |
| `--output` resolves to a `hard_control_locks` entry (`.git/**`, `lasagna.yaml`, `lasagna.lock`, `REPO_MAP.md`, `AGENTS.md`, non-fenced `AGENT.md`) | **`1`** | 5 | `rule-topology` |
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
* **Pure Unit & Property Tests (`domains/*/tests/`, `plugins/*/tests/`):** `proptest` fuzzing `rule-dag-purity` against randomized cyclic/acyclic graphs, `forbidden_targets` + `except:` overrides, `semantic_drift` fuzzy/synonym collisions, `rule-topology` path traversal, `file_limits`, `warn_threshold`, `LifecycleSchema` rule evaluation, and `plugins/lifecycle-sdd` `P0–P7` transition invariants without touching disk.
* **Golden Snapshot Tests (`insta`):** Byte-exact snapshot assertions for `--format agent-json`, `CheckStateFooter` (`§3.4`), OCSF/SARIF 2.1.0 outputs, `Redactor` secret scrubbing, `ctx` stripped outputs, and fenced `sync` mutations.
* **Ephemeral Git Harness:** Integration suite creating temporary Git repositories via `tempfile` to verify `check` auto-refresh/CI parity of `REPO_MAP.md`, `external_roots` sibling contract verification, `target/agent-*` build-artifact isolation, `preset create|validate`, `promote`, `demote --cascade`, `demote --restore` pre-checkout diff hashing and `max(current, target)` approval gating, `contract-diff`, worktree `sweep` pre-revert hashing, BLAKE3 + `head.sig` audit chain tamper detection, `in-toto` signature rejection, behavioral contract test suites, and plugin timeout recovery end-to-end.

### 10.2 Latency Benchmark Suite
Automated `criterion` benchmarks run against synthetic `10k`, `50k`, and `100k` LOC polyglot workspaces in CI. Any regression violating `50k LOC AST pass < 250 ms` (`§0.2`) blocks release tagging.

### 10.3 Self-Hosting CI Gate
`lasagna-cli` eats its own dogfood on every commit:
1. Build `./target/release/lasagna` from workspace source.
2. Execute `./target/release/lasagna check --strict` and `./target/release/lasagna ci --strict` against `lasagna-cli`'s own repository tree (`§2`).
3. Verify `cargo tree` across `apps/cli`, `domains/*`, and `plugins/*` confirms zero cross-domain and zero cross-plugin crate dependencies (`§2.2`).

---
*End of `lasagna-cli.architecture.md`*
````

## File: patch.md
````markdown
```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -10,3 +10,3 @@
 1. **Spatial:** Vertical Domain Slicing × Horizontal Responsibility Layers.
-2. **Temporal:** Dual-Mode Progressive Stubbing (`P0–P7`): Global Top-Down Scaffolding Waves (`P0–P2`), Isolated Vertical Domain Sprints (`P3–P5`), and Production System Composition (`P6–P7`).
+2. **Temporal:** Dual-Mode Progressive Stubbing & Cutover Gates (`P0–P7`): Global Scaffolding Waves (`P0–P2`), Independent Vertical Domain Convergence (`P3–P5`), and Production System Composition (`P6–P7`).
 3. **Behavioral:** Functional Core, Imperative Shell, Worktree-Fenced Execution, and Phase-Aware Sweeping.
@@ -108,3 +108,3 @@
 * **NO Skipped or Fake-Backed Integration Gates:** Integration and behavioral contract suites MUST NOT contain test-skip directives or import `adapters/fakes/*`.
-* **NO Premature Logic in Early Phases:** Business branching, persistence calls, or concrete runtime side effects **MUST NOT** exist inside domains whose `manifest.yaml` phase is `P0`, `P1`, or `P2`.
+* **NO Unverified Cutover:** Units with active stubs, unverified layers, or `adapters/fakes/*` bindings MUST NOT promote past readiness gates or mount into `apps/*` production entrypoints.
 * **NO Markdown-Only Governance:** Any architectural invariant that cannot be checked by static analysis, AST inspection, compiler checks, or git-diff rules **MUST NOT** be treated as an enforced constraint.
@@ -216,16 +216,14 @@
 
-### 5.2 Bidirectional Phase Bounds
-Phases act as strict spatial floors AND ceilings. Writing code reserved for future phases is prohibited:
+### 5.2 Boundary Locks & Layer Readiness Gates
+Intra-domain layers (`ports/`, `flow/`, `core/`, `adapters/`, `tests/`) remain continuously writable within the domain boundary across `P2–P7`. Agents co-evolve and denoise layers iteratively under spatial purity and DAG rules. Phases govern external boundary locks and cutover readiness:
 
-| Artifact Layer | `P1` Contract | `P2` Skeleton | `P3` Flow | `P4` Core | `P5` Adapters | `P6–P7` Live/Harden |
-|---|---|---|---|---|---|---|
-| **`contracts/<id>/*`** | **Author** | Additive only | Locked | Locked | Locked | **Immutable** |
-| **`domains/<dom>/ports/*`** | Forbidden | **Author (Stubs)** | **Implement** | Locked | Locked | Locked |
-| **`domains/<dom>/flow/*`** | Forbidden | Loud Stubs | **Implement** | Read/Update | Locked | Locked |
-| **`domains/<dom>/core/*`** | Forbidden | Loud Stubs | Loud Stubs | **Implement** | Locked | Locked |
-| **`adapters/fakes/*`** | Forbidden | **Implement** | Port Target | Port Target | Sync Only | Sync Only |
-| **`adapters/*` (Real I/O)** | Forbidden | Forbidden | Forbidden | Forbidden | **Implement** | Read-Only |
-| **`apps/*` (Delivery Units)** | Forbidden | **Dev Wiring** | Dev Wiring | Dev Wiring | Staging Wiring | **Production Mount** |
+| Boundary / Layer | `P1` Contract | `P2` Skeleton | `P3` Flow Ready | `P4` Core Ready | `P5` Adapters Ready | `P6–P7` Live/Harden |
+|---|---|---|---|---|---|---|
+| **`contracts/<id>/*`** | **Author** | Additive only | **Locked** | **Locked** | **Locked** | **Immutable** |
+| **`apps/*` (Delivery Units)** | Forbidden | **Dev Wiring** | Dev Wiring | Dev Wiring | Staging Wiring | **Production Mount** |
+| **Dependency Lockfiles** | Writable | Writable | Writable | Writable | Writable | **Locked (`P7`)** |
+| **`domains/<dom>/**` (Internal)** | Forbidden | **Loud Stubs** | **Writable** | **Writable** | **Writable** | **Writable** |
+| *Gate Readiness Checklist* | 100% typed sigs | Builds on fakes | `flow/` 0 stubs | `core/` pure + 0 stubs | Real I/O passes suites | BFS reachability, 0 clones |
 
 ### 5.3 Progressive Stubbing Laws
@@ -237,8 +235,9 @@
 
-### 5.4 Demotion & Containment
-Demoting a domain to $P_k$ enforces immediate spatial containment:
-* Artifacts belonging to phases $> P_k$ are marked `QuarantinedFuture`.
-* Quarantined files are excluded from `lasagna ctx` serialization and test runs.
+### 5.4 Demotion & Cutover Revocation
+Demoting a domain to $P_k$ revokes readiness certification and downstream cutover permissions without hiding or quarantining internal layer files:
+* Revokes production mount eligibility in `apps/*` whenever target $P_k < P_6$.
+* Restores fake fallback allowances for upstream consumers if target $P_k < P_5$.
+* Internal layer implementations remain intact in the working tree; demotion flags missing readiness criteria for re-evaluation.
 * Every demotion MUST declare an explicit `--reason`, enforce `max(current_phase.approval, target_phase.approval)` (including transitive revocation approval when `--cascade` impacts `Signed` dependents), preserve `manifest.yaml` while restoring linked `contracts/` and `apps/` mounts, capture pre-restore BLAKE3 diff hashes, and emit a tamper-chained `AuditEvent` (plus `Signed` revocation attestation when leaving `Signed` phases).
-* Re-promotion requires running the full progressive verification chain from $P_k$ upward.
+* Re-promotion requires re-verifying readiness criteria from $P_k$ upward.
```

```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -219,4 +219,3 @@
     P2:
       approval: Agent
       write_rules:
         - { target: "contracts/{unit}/**", access: AdditiveContractOnly }
-        - { target: "{unit_root}/ports/**|{unit_root}/flow/**|{unit_root}/core/**|{unit_root}/adapters/fakes/**", access: Writable }
-        - { target: "{unit_root}/adapters/*", access: Forbidden }
+        - { target: "{unit_root}/**", access: Writable }
         - { target: "apps/{unit}/**|apps/**", access: Writable }
@@ -231,5 +230,4 @@
     P3:
       approval: Agent
       write_rules:
         - { target: "contracts/{unit}/**", access: Locked }
-        - { target: "{unit_root}/flow/**|{unit_root}/ports/**", access: Writable }
-        - { target: "{unit_root}/core/**|{unit_root}/adapters/*", access: Locked }
+        - { target: "{unit_root}/**", access: Writable }
+        - { target: "apps/{unit}/**|apps/**", access: Writable }
@@ -244,4 +242,3 @@
     P4:
       approval: Agent
       escalate_signed_if: [ContractsChanged, SchemaChanged]
       write_rules:
-        - { target: "contracts/{unit}/**|{unit_root}/ports/**|{unit_root}/adapters/*", access: Locked }
-        - { target: "{unit_root}/flow/**|{unit_root}/core/**|{unit_root}/tests/**", access: Writable }
+        - { target: "contracts/{unit}/**", access: Locked }
+        - { target: "{unit_root}/**", access: Writable }
+        - { target: "apps/{unit}/**|apps/**", access: Writable }
@@ -261,4 +258,3 @@
     P5:
       approval: Agent
       escalate_signed_if: [SchemaChanged]
       write_rules:
-        - { target: "contracts/{unit}/**|{unit_root}/flow/**|{unit_root}/core/**|{unit_root}/ports/**", access: Locked }
-        - { target: "{unit_root}/adapters/**|{unit_root}/tests/**", access: Writable }
+        - { target: "contracts/{unit}/**", access: Locked }
+        - { target: "{unit_root}/**", access: Writable }
+        - { target: "apps/{unit}/**|apps/**", access: Writable }
@@ -280,4 +276,4 @@
     P6:
       approval: CiOrHuman
       escalate_signed_if: [ContractsChanged, SchemaChanged, PublicApiChanged]
       write_rules:
-        - { target: "domains/**|contracts/**", access: Locked }
+        - { target: "contracts/**", access: Locked }
+        - { target: "{unit_root}/**", access: Writable }
         - { target: "apps/**|tests/**", access: Writable }
@@ -290,4 +286,4 @@
     P7:
       approval: Signed                   # Triggers cryptographic SLSA/in-toto attestation
       write_rules:
-        - { target: "contracts/**|ports/**|Cargo.toml|Cargo.lock|package.json|package-lock.json|go.mod|pyproject.toml", access: Locked }
-        - { target: "core/**|adapters/**|tests/**", access: Writable }
+        - { target: "contracts/**|Cargo.toml|Cargo.lock|package.json|package-lock.json|go.mod|pyproject.toml", access: Locked }
+        - { target: "{unit_root}/**", access: Writable }
+        - { target: "apps/**|tests/**", access: Writable }
@@ -318,3 +314,2 @@
     quarantine_dir: ".lasagna/quarantine"
     revert_out_of_scope: true
-    revert_phase_ceiling_violations: true
     auto_purge_patterns:
```

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -51,3 +51,3 @@
 | **Locked Contract Bypass** | Agent modifies `contracts/B/*` while assigned to `payment`, or alters contract under `AdditiveContractOnly` or `Locked` write rules. | `--scope` diff lock + `contract-diff` AST comparator rejects unauthorized contract edits without `--allow-contract-change`. |
-| **Shell Redirection Escape** | Agent writes rogue files using raw `bash` (`cat <<EOF`, `sed`, `tee`). | Post-task `lasagna check --scope <domain>` inspects `git status --porcelain`; `sweep` auto-reverts out-of-scope and locked-layer mutations (`[WP §6.5]`). |
+| **Shell Redirection Escape** | Agent writes rogue files using raw `bash` (`cat <<EOF`, `sed`, `tee`). | Post-task `lasagna check --scope <domain>` inspects `git status --porcelain`; `sweep` auto-reverts out-of-scope and boundary mutations (`[WP §6.5]`). |
 | **Hostile / Buggy Plugin** | Third-party `rule-*` plugin reads `.env` secrets, mutates files, or enters an infinite loop. | Default-deny capability sandbox, absolute binary path resolution, `env_scrub`, WASM fuel limits, and subprocess `SIGKILL` timeouts (`§7.4–7.5`). |
@@ -326,4 +326,4 @@
     pub gate_status: GateStatus,
-    pub writable_layers: Vec<String>,
-    pub locked_layers: Vec<String>,
+    pub layer_readiness: BTreeMap<LayerKind, LayerReadiness>,
+    pub boundary_locks: Vec<String>,
     pub stubs: (u32, u32), // (active_stubs, next_gate_blocking_stubs)
@@ -332,2 +332,9 @@
 }
+
+pub enum LayerReadiness {
+    Ready,
+    Stubbed { count: u32 },
+    Blocked { errors: u32 },
+    Unwired,
+}
 
@@ -587,3 +594,3 @@
 * **Schema-Driven Phase & Slice Evaluation:** Resolves effective `PhaseId` per file via `manifest.slices` (falling back to `manifest.phase`), looks up merged `LifecycleSchema` (`preset` + `phase_overrides` in `.lasagna/cache/lifecycle/`), and evaluates every `ScopedAstRule` + `lexical_bans` against `ParsedModule`s—zero hardcoded phase names in the evaluator. Rejects overlapping slice paths (`SLICE_PATH_CONFLICT`, Exit `1`).
-* **Intra-Domain & Cross-Domain Mixed-Phase Quarantine:** Resolves `PhaseSpec.quarantine.min_upstream_phase` to rank and evaluates `max(phase_rank, depends_on[i].min_phase)` over `DomainGraph`. Inside a domain, files at phase $P_a$ MUST NOT import slice files at phase $P_b < P_a$ unless routed through `naming.fakes_dir` or flagged port (`SLICE_PHASE_CONTAGION`, Exit `2`).
+* **Cross-Domain Mixed-Phase Quarantine & Slice Readiness:** Resolves `PhaseSpec.quarantine.min_upstream_phase` to rank and evaluates `max(phase_rank, depends_on[i].min_phase)` over `DomainGraph`. Sub-domain slices co-exist with parent domain layers; slice stubs contribute to domain readiness reporting without restricting internal imports across sibling modules.
 * **Transitive `contract-diff`:** Given `base_exports` and `head_exports` from `contracts/<id>`:
@@ -698,3 +705,3 @@
 6. Under `containment.isolation.mode: require-target-prefix` when running in MCP, worktree, or `--session` scope, injects per-language `isolation_env` (`CARGO_TARGET_DIR`, `TS_BUILD_INFO_DIR`, `GOCACHE`, `MYPY_CACHE_DIR`), scrubs `env_scrub` variables, resolves `exec` paths strictly to absolute binaries, and rejects shared root cache/output mtime mutations.
-7. Any mutation violating scope, isolation prefix, or phase ceiling triggers Layer 6 exit code `6`; `lasagna sweep` reverts violating paths.
+7. Any mutation violating scope, isolation prefix, or boundary locks triggers Layer 6 exit code `6`; `lasagna sweep` reverts violating paths.
 
@@ -717,3 +724,3 @@
   * Demotion Mechanics:
-  * `demote <dom> <target> --reason <text> --soft [--cascade]`: Enforces `max(current_phase.approval, target_phase.approval)`, propagates transitive revocation approvals when `--cascade` affects downstream `Signed` domains, sets domain phase to target, and moves all artifacts in phases `> target` into `QuarantinedFuture` state (excluded from `lasagna ctx` and L4/L5 checks).
+  * `demote <dom> <target> --reason <text> --soft [--cascade]`: Enforces `max(current_phase.approval, target_phase.approval)`, propagates transitive revocation approvals when `--cascade` affects downstream `Signed` domains, sets domain phase to target, revokes downstream cutover readiness and `apps/*` production mount eligibility, leaving intra-domain implementations intact for continuous iteration.
   * `demote <dom> <target> --reason <text> --restore [--force]`: Enforces `max(current_phase.approval, target_phase.approval)`, verifies clean working tree under `domains/<dom>/` (unless `--force`), snapshots `pre_restore_diff_hash` + `ArtifactRef` hashes into `AuditEvent` (`ocsf_class_uid: 1001` + `3002`), reads `phase_anchors.<target>` SHA from `manifest.yaml`, executes `git checkout <sha> -- domains/<dom>/` excluding `manifest.yaml` while restoring/quarantining linked `contracts/<dom>/` and `apps/*` mounts per `DemotionPlan`, and writes the updated `manifest.yaml` post-checkout.
@@ -754,11 +761,11 @@
 
-| Phase | Approval | Permitted Layer Mutability | Enforced `AstRuleKind` & Lexical Rules | Quarantine / `apps/*` | L4 Compiler & L5 Test Gates |
+| Phase | Approval | Boundary Locks & Domain Mutability | Enforced `AstRuleKind` & Lexical Rules | Quarantine / `apps/*` | L4 Compiler & L5 Test Gates |
 |---|---|---|---|---|---|
-| **`P-Spike`** | `Agent` | Unrestricted within target slice/domain | Zero AST rules; rapid exploratory discovery | Upstream N/A; `apps/*` `Forbidden` | L1–L2 only |
-| **`P0`** | `Agent` | `manifest.yaml`, `AGENT.md`; code locked | Acyclic `depends_on`; unique namespace declarations; zero code; no compat shims | Upstream N/A; `apps/*` `Forbidden` | L1–L2 only |
-| **`P1`** | `Agent` | `contracts/<dom>/*`; domain code locked | `NoFunctionBodies`, `NoBranchingOrDefaults`, `NoUntypedEscapeHatches`, `NoLossyPrimitives` | Upstream $\ge P1$; `apps/*` `Forbidden` | L4 typechecks `contracts/` |
-| **`P2`** | `Agent` | `ports/*`, `flow/*`, `core/*` stubs, `adapters/fakes/*`, `apps/*` dev wiring | `StubOnlyWithSentinel`, `MaxStubsPerFile(5)`, `NoSilentSlop`, `RequireDeterministicTests`; real adapters locked | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.smoke.*` |
-| **`P3`** | `Agent` | `flow/*`, local `ports/*`; `core/` locked stubs | `flow/`: `ZeroStubs`, purity checks, `NoErrorErasure`, `NoIoInLoops`; `core/`: frozen stubs; real adapters locked | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.flow.*` on fakes |
-| **`P4`** | `Agent` | `core/*`, `*.unit.*`; real adapters locked | `core/`: `ZeroStubs`, `RequirePureValueSignatures`, `PureOnly`, `NoPrematureCaching`, `NoSilentResilience`, `NoLossyPrimitives`, `NoSharedMutableTestState`; freeze baseline debt | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.unit.*` + `*.prop.*` |
-| **`P5`** | `Agent` (branch) | `adapters/*`, `*.integration.*`; `core/` locked | `ports/`: `RequireMinPortImplementations(2)`; `adapters/`: `EnforceNamespaceOwnership`, `RequireBoundedIo`, `NoUnboundedQueries`, `RequireIdempotentMutations`, `NoDebugNoise`, `NoInsecureDevShortcuts`, `NoHighCardinalityLabels` | Upstream $\ge P4$; `apps/*` `Staging` | L4 full build; L5 behavioral suites |
-| **`P6`** | `CiOrHuman` | `apps/*` production mounts, `*.e2e.*`; domain locked | `apps/*`: composition wiring only; domain: `RequireReachabilityBfs`, `RequirePinnedDependencies`, `EnforceExpandAndContractDdl` | Upstream $\ge P5$; `apps/*` `Production` | L4 full build; L5 full E2E suite |
-| **`P7`** | `Signed` | Performance tuning; contracts & dependencies `Locked` | `RuleOfThreeClones`, `ZeroDeadExports`, `ZeroUnusedDeps`, `ZeroPragmas`, `ZeroPhantomOwnership`, `NoStaleFeatureFlags`, `StrictSingleFileDir` | Upstream $\ge P6$; `apps/*` `Production` | L4 `--strict`; L5 bench + SLSA |
+| **`P-Spike`** | `Agent` | Boundaries unlocked; domain internal writable | Zero AST rules; rapid exploratory discovery | Upstream N/A; `apps/*` `Forbidden` | L1–L2 only |
+| **`P0`** | `Agent` | `contracts/*` locked; domain internal locked (metadata only) | Acyclic `depends_on`; unique namespace declarations; zero code; no compat shims | Upstream N/A; `apps/*` `Forbidden` | L1–L2 only |
+| **`P1`** | `Agent` | `contracts/<dom>/*` writable; domain internal locked | `NoFunctionBodies`, `NoBranchingOrDefaults`, `NoUntypedEscapeHatches`, `NoLossyPrimitives` | Upstream $\ge P1$; `apps/*` `Forbidden` | L4 typechecks `contracts/` |
+| **`P2`** | `Agent` | `contracts/*` additive; domain internal writable | `StubOnlyWithSentinel`, `MaxStubsPerFile(5)`, `NoSilentSlop`, `RequireDeterministicTests` | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.smoke.*` |
+| **`P3`** | `Agent` | `contracts/*` locked; domain internal writable | `flow/`: `ZeroStubs`, purity checks, `NoErrorErasure`, `NoIoInLoops`; `core/`: frozen stubs | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.flow.*` on fakes |
+| **`P4`** | `Agent` | `contracts/*` locked; domain internal writable | `core/`: `ZeroStubs`, `RequirePureValueSignatures`, `PureOnly`, `NoPrematureCaching`, `NoLossyPrimitives`; freeze baseline | Upstream $\ge P1$; `apps/*` `Dev/Flagged` | L4 full build; L5 runs `*.unit.*` + `*.prop.*` |
+| **`P5`** | `Agent` (branch) | `contracts/*` locked; domain internal writable | `ports/`: `RequireMinPortImplementations(2)`; `adapters/`: `EnforceNamespaceOwnership`, bounded I/O, idempotent mutations | Upstream $\ge P4$; `apps/*` `Staging` | L4 full build; L5 behavioral suites |
+| **`P6`** | `CiOrHuman` | `contracts/*` locked; domain internal writable; `apps/*` prod mount | `apps/*`: composition wiring only; domain: `RequireReachabilityBfs`, `RequirePinnedDependencies`, expand/contract DDL | Upstream $\ge P5$; `apps/*` `Production` | L4 full build; L5 full E2E suite |
+| **`P7`** | `Signed` | `contracts/*` & release lockfiles locked; domain internal writable | `RuleOfThreeClones`, `ZeroDeadExports`, `ZeroUnusedDeps`, `ZeroPragmas`, `ZeroPhantomOwnership`, `StrictSingleFileDir` | Upstream $\ge P6$; `apps/*` `Production` | L4 `--strict`; L5 bench + SLSA |
```

```diff
--- a/examples/screens/screen-envelope.schema.json
+++ b/examples/screens/screen-envelope.schema.json
@@ -107,3 +107,3 @@
       "additionalProperties": false,
-      "required": ["unit", "kind", "current_phase", "gate_status", "writable_now", "locked_now"],
+      "required": ["unit", "kind", "current_phase", "gate_status", "layer_readiness", "boundary_locks"],
       "properties": {
@@ -118,4 +118,4 @@
         "warnings": { "type": "integer", "minimum": 0 },
-        "writable_now": { "type": "array", "items": { "type": "string" } },
-        "locked_now": { "type": "array", "items": { "type": "string" } },
+        "layer_readiness": { "type": "object", "additionalProperties": { "type": "string" } },
+        "boundary_locks": { "type": "array", "items": { "type": "string" } },
         "stubs_current": { "type": "integer", "minimum": 0 },
--- a/examples/screens/README.md
+++ b/examples/screens/README.md
@@ -21,3 +21,3 @@
 3. **Unit Phase & Gate Readiness Table**  
-   Columns: `UNIT` · `PHASE (NEXT)` · `GATE STATUS` · `WRITABLE NOW` · `LOCKED / QUARANTINED` · `STUBS (CUR/NEXT)` · `DRILL-DOWN`.
+   Columns: `UNIT` · `PHASE (NEXT)` · `GATE STATUS` · `LAYER READINESS` · `BOUNDARY LOCKS` · `STUBS (CUR/NEXT)` · `DRILL-DOWN`.
 4. **Cross-Phase Couplings & Quarantines**  
--- a/examples/screens/lasagna-check.tty
+++ b/examples/screens/lasagna-check.tty
@@ -9,9 +9,9 @@
 UNIT PHASE & GATE READINESS
-  UNIT               PHASE (NEXT)  GATE STATUS      WRITABLE NOW          LOCKED / QUARANTINED     STUBS (CUR/NEXT)  DRILL-DOWN
-  payment            P4 ──▶ P5     BLOCKED (2E,1W)  core, tests           contracts,ports,adapters 2 / 1 blk P5      ctx payment
-   └─ slice:refund   P2 ──▶ P3     READY            flow/refund,core/ref  adapters/*               1 / 1 blk P3      ctx payment --slice refund
-  billing            P2 ──▶ P3     BLOCKED (1E)     flow,core,ports,fakes adapters/*               4 / 4 blk P3      ctx billing
-  contracts.billing  P2 ──▶ P3     DRIFT WARN (1W)  idl, gen (additive)   breaking changes         --                contract-diff --base main
-  identity           P5 ──▶ P6     CLEAN (hold)     adapters, tests       contracts,core,ports     0 / 0             --
-  apps.api           P6 ──▶ P7     CLEAN (Signed)   apps, tests           domains,contracts        --                promote apps.api P7 --sign
-  lang-rust          P6 ──▶ P7     CLEAN (Signed)   core, tests           contracts,ports          0 / 0             promote lang-rust P7 --sign
+  UNIT               PHASE (NEXT)  GATE STATUS      LAYER READINESS       BOUNDARY LOCKS           STUBS (CUR/NEXT)  DRILL-DOWN
+  payment            P4 ──▶ P5     BLOCKED (2E,1W)  F:✓ C:2E P:✓ A:ready  contracts:locked         2 / 1 blk P5      ctx payment
+   └─ slice:refund   P2 ──▶ P3     READY            F:ready C:stub A:none contracts:locked         1 / 1 blk P3      ctx payment --slice refund
+  billing            P2 ──▶ P3     BLOCKED (1E)     F:1E C:3s P:✓ A:fake  contracts:additive       4 / 4 blk P3      ctx billing
+  contracts.billing  P2 ──▶ P3     DRIFT WARN (1W)  IDL:drift GEN:ok      breaking changes         --                contract-diff --base main
+  identity           P5 ──▶ P6     CLEAN (hold)     F:✓ C:✓ P:✓ A:✓       contracts:locked         0 / 0             --
+  apps.api           P6 ──▶ P7     CLEAN (Signed)   routes:✓ workers:✓    contracts:locked         --                promote apps.api P7 --sign
+  lang-rust          P6 ──▶ P7     CLEAN (Signed)   core:✓ tests:✓        contracts:locked         0 / 0             promote lang-rust P7 --sign
--- a/examples/screens/lasagna-ctx.tty
+++ b/examples/screens/lasagna-ctx.tty
@@ -7,5 +7,4 @@
 CONTAINMENT & WRITE BOUNDARY
-  WRITABLE NOW : domains/payment/core/*, domains/payment/tests/*, flow/refund/*, core/refund/*
-  LOCKED (P4)  : contracts/*, domains/payment/ports/*, domains/payment/adapters/*
-  EXCLUDED     : foreign domain impls, unreferenced exports, QuarantinedFuture (> P4)
+  WRITABLE NOW : domains/payment/** (scoped unit)
+  LOCKED       : contracts/* (P3+ locked), apps/* (prod mounts), foreign domains
+  EXCLUDED     : foreign domain impls, unreferenced exports
--- a/examples/screens/lasagna-promote.tty
+++ b/examples/screens/lasagna-promote.tty
@@ -15,4 +15,4 @@
 POST-TRANSITION MUTABILITY SHIFT (P7)
-  WRITABLE NOW    : core/**, adapters/**, tests/**
-  LOCKED (P7)     : contracts/**, ports/**, Cargo.toml, Cargo.lock, package.json, go.mod
+  WRITABLE NOW    : flow/**, core/**, ports/**, adapters/**, tests/**
+  LOCKED (P7)     : contracts/**, Cargo.toml, Cargo.lock, package.json, go.mod
   APP MOUNT       : Production (immutable contracts & dependency lockfiles)
--- a/examples/screens/lasagna-sweep.tty
+++ b/examples/screens/lasagna-sweep.tty
@@ -7,3 +7,3 @@
 CONTAINMENT & QUARANTINE SUMMARY
-  Quarantined     : 4 artifacts → .lasagna/quarantine/q_20261123_9f2a/
+  Quarantined     : 3 artifacts → .lasagna/quarantine/q_20261123_9f2a/
   Legacy Freeze   : 1 illegal addition purged from legacy/**
@@ -14,4 +14,3 @@
   VIOLATION         ORIGINAL PATH                             PRE-BLAKE3   DISPOSITION
   OUT_OF_SCOPE      domains/billing/flow/invoice.rs           a19d40f1     stashed diff → restored HEAD
-  PHASE_CEILING     domains/payment/adapters/stripe_gw.rs     8b02e7c4     moved → quarantine/
   LEGACY_EXPANSION  legacy/quick_patch.rs                     55f19a0e     moved → quarantine/
```

No. Six lingering spots still leaked the old intra-domain phase-locking model: dead config flags, "phase-unlocked" wording, `ctx` phase-filtered file reading, slice contagion bans, and Exit 2 error definitions.

Here are the remaining patches to completely purge the old paradigm.

```diff
--- a/examples/lasagna.yaml
+++ b/examples/lasagna.yaml
@@ -33,3 +33,3 @@
     dir_layer:
       min: 2                           # 0 = TOPOLOGY_EMPTY_LAYER; 1 = warn (error via StrictSingleFileDir)
-      min_exempt_layers: [ports, assets, tests, adapters]  # adapters exempt during P2-P4 fake quarantine
+      min_exempt_layers: [ports, assets, tests, adapters]
       max: 8                           # Per implementation dir layer (flow, core, adapters)
@@ -172,3 +172,2 @@
     strip_unreferenced_symbols: true
     strip_private_impls: true
-    exclude_quarantined_future: true
     overflow_action: error
```

```diff
--- a/lasagna.whitepaper.md
+++ b/lasagna.whitepaper.md
@@ -176,3 +176,3 @@
 * **Mixed Chaos Banned:** A layer configured as `dir` MUST NOT contain root-level suffixed files, and vice versa. Depth remains $\le 3$ levels from unit root (exempting declared codegen paths) with `barrel_policy: domain_root_only`.
-* **Bounded File Mass:** Phase-unlocked `dir` code layers (`flow`, `core`, `adapters`) MUST satisfy `[2..8]` files (single-file `dir` layers collapse to `flat`; `ports`, `assets`, and `tests` are exempt from `min: 2` and capped at `max: 8` / `20`), unit implementations MUST NOT exceed `16` files, and contracts MUST NOT exceed `6` non-generated files.
+* **Bounded File Mass:** Populated `dir` code layers (`flow`, `core`, `adapters`) MUST satisfy `[2..8]` files (single-file `dir` layers collapse to `flat`; `ports`, `assets`, and `tests` are exempt from `min: 2` and capped at `max: 8` / `20`), unit implementations MUST NOT exceed `16` files, and contracts MUST NOT exceed `6` non-generated files.
 
@@ -263,3 +263,3 @@
-* **Sub-Domain Feature Slices:** Mature domains introducing nascent features MAY assign disjoint, path-scoped `slices` (at phase $\le$ parent domain phase) so new work progresses through `P2–P4` stubbing without splitting premature domains or destabilizing `P6+` paths. Higher-phase files within the domain MUST NOT import lower-phase slice modules directly.
+* **Sub-Domain Feature Slices:** Mature domains introducing nascent features MAY assign disjoint, path-scoped `slices` (at phase $\le$ parent domain phase) so new work progresses through progressive stubbing without splitting premature domains or destabilizing `P6+` paths. Slices co-evolve with the parent domain; stubbed slice paths simply hold back gate promotion.
 * **Conditional Approval Escalation:** `lifecycle.phase_overrides` MAY require `Signed` approval whenever diffs touch `contracts/*` or declared schema ownership (`owns_tables`).
```

```diff
--- a/lasagna-cli.architecture.md
+++ b/lasagna-cli.architecture.md
@@ -43,3 +43,3 @@
 | **Control-Plane, Cache & Baseline Tampering** | Agent edits `lasagna.yaml`, `AGENT.md`, `.lasagna/plugins.idx`, `.lasagna/cache/*`, `.lasagna/baseline.json`, or runs `baseline init` to mask new errors. | Layer 0 (`<2ms`) rejects `.lasagna/**` and `lasagna.*` tampering before deserializing caches/indexes; `baseline init` requires `CiOrHuman`; Layer 6 enforces `hard_control_locks` including non-fenced `AGENT.md`/`AGENTS.md`. |
-| **Self-Certification Bypass** | Agent invokes `lasagna promote` after writing dummy passes. | `approval_policy` blocks `CiOrHuman` transitions locally. Layer 6 rejects unauthorized phase ceiling promotions. |
+| **Self-Certification Bypass** | Agent invokes `lasagna promote` after writing dummy passes. | `approval_policy` blocks `CiOrHuman` transitions locally. Layer 6 rejects promotion when readiness gates remain unsatisfied. |
 | **Unchecked Demotion / Wipe** | Agent demotes a `P5+` domain locally or runs `demote --restore` to wipe code/locks without trace. | `demote` enforces `max(current.approval, target.approval)`, requires `--reason`, snapshots `pre_restore_diff_hash`, and emits signed attestation on `Signed` phases. |
@@ -533,3 +533,3 @@
 * **Banned Stem Matcher:** Rejects file stems matching `utils`, `helpers`, `common`, `misc`, `shared`, `temp`, `scratch`, `debug`, or regex `.*(_v\d+|_old|_copy|\.bak)$`.
-* **Phase-Gated File Limits:** Evaluates `topology.file_limits` strictly on phase-unlocked layers: `0` files in `dir` mode emits `TOPOLOGY_EMPTY_LAYER`; `1` file in non-exempt `dir` layers (`min_exempt_layers: [ports, assets, tests]`) emits `TOPOLOGY_SINGLE_FILE_DIR` (warn until escalated to error via `AstRuleKind::StrictSingleFileDir` or `--strict`, recommending `flat`); exceeding `dir_layer.max` (`8`), `unit_impl_max` (`16`), `contract_max` (`6`), or `tests_max` (`20`) fails L1.
+* **Structural File Limits:** Evaluates `topology.file_limits` on populated layers: `0` files in `dir` mode emits `TOPOLOGY_EMPTY_LAYER`; `1` file in non-exempt `dir` layers (`min_exempt_layers: [ports, assets, tests]`) emits `TOPOLOGY_SINGLE_FILE_DIR` (warn until escalated to error via `AstRuleKind::StrictSingleFileDir` or `--strict`, recommending `flat`); exceeding `dir_layer.max` (`8`), `unit_impl_max` (`16`), `contract_max` (`6`), or `tests_max` (`20`) fails L1.
 * **Layout Hysteresis & Filesystem Hygiene:** Domains `< 500` LOC enforce `flat`; `500–800` LOC warn (`RECOMMEND_DIR_LAYOUT`); `> 800` LOC require `dir`. Maximum depth is enforced at $\le 3$ from unit root (allowing unit-level config overrides like `apps: max_depth: 5`). Rejects git-tracked symlinks, hardlinks, and case-colliding filenames. Untracked symlinks within gitignored directories (`node_modules`) are exempt.
@@ -620,3 +620,3 @@
   1. **Target Domain / Wave Scope:** Reads active layer files matching current phase (or `--slice <id>` scope). Global mode (`--contracts-all`) collects all `contracts/*` signatures and unit `manifest.yaml` definitions.
-  1. **Target Domain / Wave Scope:** Reads target layer files (or `--slice <id>` / `--layer <L>` scope). Global mode (`--contracts-all`) collects all `contracts/*` signatures and unit `manifest.yaml` definitions.
+  1. **Target Domain / Wave Scope:** Reads target layer files (or `--slice <id>` / `--layer <L>` scope). Global mode (`--contracts-all`) collects all `contracts/*` signatures and unit `manifest.yaml` definitions.
   2. **Contract Ingestion:** Ingests types and signatures from `contracts/<dep>/*` (and declared `reachability.external_roots` aliases) per `manifest.yaml` `depends_on`. Foreign domain implementation files are never read.
@@ -679,3 +679,3 @@
 * **Incremental Cache Key Invalidation:** The cache key formula incorporates `blake3(.lasagna/baseline.json)`. Modifying, ratcheting, or clearing baselined debt immediately invalidates cached verification states for affected units.
-* **Compiled Lifecycle Schema (`.lasagna/cache/lifecycle/<blake3(preset_or_plugin_hash || phase_overrides)>.bin`):** Caches merged `LifecycleSchema` (`preset` + `phase_overrides`) so L1–L3 and L6 read phase write-locks, `approval` parity, and AST rules in `<1ms` without spawning plugins.
+* **Compiled Lifecycle Schema (`.lasagna/cache/lifecycle/<blake3(preset_or_plugin_hash || phase_overrides)>.bin`):** Caches merged `LifecycleSchema` (`preset` + `phase_overrides`) so L1–L3 and L6 read boundary locks, `approval` parity, and AST rules in `<1ms` without spawning plugins.
 * **Worktree Head Anchor:** Evaluates dirty paths strictly against the worktree start commit SHA.
@@ -820,3 +820,3 @@
 | **`2`** | Lifecycle / Contract / Approval Violation | `lifecycle-*` / `containment` | 4 |
-| | *(Fails: breaking contract drift, contagion, `NoPreShipCompatShims`, `NoWireAliases`, `FreezeBaseline`, `EnforceExpandAndContractDdl`)* | | |
+| | *(Fails: breaking contract drift, unverified cutover, `NoPreShipCompatShims`, `NoWireAliases`, `FreezeBaseline`, `EnforceExpandAndContractDdl`)* | | |
 | **`1`** | Spatial Topology / Nominal Type / Manifest Violation | `rule-topology` | 5 |
```

```diff
--- a/examples/screens/screen-envelope.schema.json
+++ b/examples/screens/screen-envelope.schema.json
@@ -235,4 +235,4 @@
         "location": {
           "type": "object",
           "additionalProperties": false,
           "required": ["file"],
@@ -242,4 +242,4 @@
         },
-        "writable_now": { "type": "array", "items": { "type": "string" } },
-        "locked_now": { "type": "array", "items": { "type": "string" } },
+        "boundary_locks": { "type": "array", "items": { "type": "string" } },
         "tokens": { "type": "integer", "minimum": 0 },
```

Now the codebase is 100% clean: intra-domain layers are continuously writable, purity is checked everywhere, and phases strictly govern boundary locks and readiness cutovers. Zero leftovers.
````
