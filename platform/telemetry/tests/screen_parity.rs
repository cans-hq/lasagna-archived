//! Golden screen-parity tests: every TTY renderer must reproduce the frozen
//! fixtures in `docs/examples/screens/*.tty` byte-for-byte for the equivalent
//! report data (the screens README's "machine truth" contract).

use std::collections::BTreeMap;
use std::path::PathBuf;

use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::LineColSpan;
use kernel_ir::idl::reports::{
    CheckReport, CheckUnitDetail, DiagnosticCluster, HygieneSummaryExt, LegacyRootStat,
    ScreenPayload,
};
use kernel_ir::idl::telemetry::{
    AgentAction, AgentActionKind, CheckStateFooter, Diagnostic, DiagnosticPage, ExecutionScope,
    FooterStatus, HygieneReport, LayerStatus, PhaseStatus, PinStatus, PipelineLayer, PragmaStatus,
    Severity, TokenWarnEntry, UnitPhaseStatus, UnitSummary,
};
use kernel_ir::idl::workspace::{ContractId, UnitId, UnitKind};
use platform_telemetry::adapters::audit_jsonl::JsonlTelemetrySink;

const SCREENS: &str = "../../docs/examples/screens";

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!("{SCREENS}/{name}"))
        .unwrap_or_else(|err| panic!("cannot read fixture {name}: {err}"))
        .trim_end_matches('\n')
        .to_string()
}

/// Assert byte parity and print a first-difference report on mismatch.
fn assert_parity(name: &str, rendered: &str) {
    let want = fixture(name);
    if rendered == want {
        return;
    }
    let got: Vec<&str> = rendered.lines().collect();
    let exp: Vec<&str> = want.lines().collect();
    eprintln!(
        "=== parity failure: {name} ({} rendered vs {} fixture lines)",
        got.len(),
        exp.len()
    );
    let mut shown = 0;
    for i in 0..got.len().max(exp.len()) {
        let g = got.get(i).copied().unwrap_or("<missing>");
        let e = exp.get(i).copied().unwrap_or("<missing>");
        if g != e && shown < 12 {
            eprintln!("line {:>3} got : {g}\nline {:>3} want: {e}", i + 1, i + 1);
            shown += 1;
        }
    }
    panic!("screen {name} does not match the golden fixture");
}

// ---------------------------------------------------------------------------
// terse constructors
// ---------------------------------------------------------------------------

fn ph(id: &str) -> PhaseId {
    PhaseId(id.to_string())
}

fn span(line: u32, col: u32) -> Option<LineColSpan> {
    Some(LineColSpan {
        start_line: line,
        start_col: col,
        end_line: line,
        end_col: col,
    })
}

fn act(id: &str, argv: &[&str]) -> AgentAction {
    AgentAction {
        id: id.to_string(),
        kind: AgentActionKind::Inspect,
        label: None,
        safe_auto: true,
        requires_approval: None,
        argv: argv.iter().map(|s| s.to_string()).collect(),
        mcp: None,
    }
}

fn cmd(actions: &[(&str, &[&str])]) -> Vec<AgentAction> {
    actions.iter().map(|(id, argv)| act(id, argv)).collect()
}

/// Diagnostic with the fields the clustered screens read.
#[allow(clippy::too_many_arguments)]
fn dg(
    rule: &str,
    sev: Severity,
    exit: u8,
    layer: PipelineLayer,
    file: &str,
    line: u32,
    col: u32,
    unit: Option<&str>,
    phase: Option<&str>,
    snippet: Option<&str>,
    fix: &str,
    actions: Vec<AgentAction>,
) -> Diagnostic {
    Diagnostic {
        rule_id: rule.to_string(),
        severity: sev,
        domain: None,
        file: PathBuf::from(file),
        span: span(line, col),
        message: String::new(),
        agent_fix_hint: fix.to_string(),
        exit_code: exit,
        pipeline_layer: layer,
        unit: unit.map(str::to_string),
        phase: phase.map(ph),
        symbol: None,
        snippet: snippet.map(str::to_string),
        actions,
    }
}

/// Set the human message on a diagnostic built by `dg`.
trait WithMessage {
    fn with_message(self, message: &str) -> Self;
}

impl WithMessage for Diagnostic {
    fn with_message(mut self, message: &str) -> Self {
        self.message = message.to_string();
        self
    }
}

/// Drop the span so freeform location strings ride the `file` field.
trait WithoutSpan {
    fn without_span(self) -> Self;
}

impl WithoutSpan for Diagnostic {
    fn without_span(mut self) -> Self {
        self.span = None;
        self
    }
}

/// Set the failure category word (rides the `domain` field).
trait WithCategory {
    fn with_category(self, category: &str) -> Self;
}

impl WithCategory for Diagnostic {
    fn with_category(mut self, category: &str) -> Self {
        self.domain = Some(kernel_ir::idl::workspace::DomainId(category.to_string()));
        self
    }
}

fn trace(prefix: [u8; 4]) -> [u8; 16] {
    let mut id = [0u8; 16];
    id[..4].copy_from_slice(&prefix);
    id
}

fn footer(
    exit: u8,
    status: FooterStatus,
    actions: Vec<AgentAction>,
    label: Option<&str>,
) -> CheckStateFooter {
    CheckStateFooter {
        exit_code: exit,
        status,
        token_count: 0,
        next_actions: actions,
        status_label: label.map(str::to_string),
    }
}

#[allow(clippy::too_many_arguments)]
fn unit(
    id: &str,
    kind: UnitKind,
    phase: &str,
    status: PhaseStatus,
    errors: u32,
    warnings: u32,
    stubs: Option<(u32, u32)>,
    badges: Vec<&str>,
    bpe: u32,
    drt: u32,
    lock: &str,
) -> (UnitPhaseStatus, CheckUnitDetail) {
    let status_pair = UnitPhaseStatus {
        unit: UnitId(id.to_string()),
        kind,
        current_phase: ph(phase),
        phase_status: status,
        errors: Some(errors),
        warnings: Some(warnings),
        layer_health: BTreeMap::new(),
        boundary_locks: Vec::new(),
        stubs_allowed: stubs.map(|s| s.0),
        stubs_illegal: stubs.map(|s| s.1),
        drill_down: None,
    };
    let detail = CheckUnitDetail {
        unit: UnitId(id.to_string()),
        layer_badges: badges.iter().map(|s| s.to_string()).collect(),
        bpe_pct: bpe,
        dirty_files: drt,
        lock_badge: lock.to_string(),
    };
    (status_pair, detail)
}

fn posture(entries: &[(&str, u32)]) -> BTreeMap<PhaseId, u32> {
    entries.iter().map(|(p, c)| (ph(p), *c)).collect()
}

fn token_warn(file: &str, tokens: u32, cap: u32) -> TokenWarnEntry {
    TokenWarnEntry {
        file: PathBuf::from(file),
        tokens,
        cap,
    }
}

fn pragma(n: u32) -> Vec<PragmaStatus> {
    (0..n)
        .map(|i| PragmaStatus {
            rule_id: format!("RULE_{i}"),
            file: PathBuf::from("domains/payment/core/mod.rs"),
            line: 1,
            until: ph("P4"),
        })
        .collect()
}

fn hygiene() -> HygieneReport {
    HygieneReport {
        token_warn_files: Vec::new(),
        active_pragmas: Vec::new(),
        baseline_debt_count: 0,
        is_baseline_frozen: false,
        dirty_files_count: 0,
        hard_lock_violations: 0,
        zero_loc_violations: 0,
        scope_violations: 0,
    }
}

fn layer_health(spec: &str) -> [LayerStatus; 7] {
    // "P F F F F S W" style words
    let words: Vec<&str> = spec.split_whitespace().collect();
    let map = |w: &str| match w {
        "P" => LayerStatus::Pass,
        "F" => LayerStatus::Fail,
        "S" => LayerStatus::Skip,
        _ => LayerStatus::Warn,
    };
    [
        map(words[0]),
        map(words[1]),
        map(words[2]),
        map(words[3]),
        map(words[4]),
        map(words[5]),
        map(words[6]),
    ]
}

fn page(items: Vec<Diagnostic>, page_no: u32, total_pages: u32, total: u32) -> DiagnosticPage {
    DiagnosticPage {
        page: page_no,
        total_pages,
        total_diagnostics: total,
        items,
        next_cursor: (page_no < total_pages).then(|| (page_no + 1).to_string()),
    }
}

// ---------------------------------------------------------------------------
// lasagna-check.tty — global failing posture
// ---------------------------------------------------------------------------

#[test]
fn check_global_matches_fixture() {
    let trace_id = trace([0x9f, 0x8a, 0x1c, 0x02]);

    // 50 page items (only the count participates in the global layout).
    let items: Vec<Diagnostic> = (0..50)
        .map(|_| {
            dg(
                "CORE_IMPURE_IO",
                Severity::Error,
                3,
                PipelineLayer::L4,
                "domains/payment/core/ledger.rs",
                48,
                19,
                Some("payment"),
                Some("P3"),
                Some("std::time::SystemTime::now()"),
                "",
                Vec::new(),
            )
        })
        .collect();

    let unit_rows = vec![
        unit(
            "payment",
            UnitKind::Domain,
            "P3",
            PhaseStatus::Incomplete,
            42,
            6,
            Some((0, 4)),
            vec!["F✓", "C34", "P1", "A7"],
            96,
            11,
            "contracts:locked",
        ),
        unit(
            "billing",
            UnitKind::Domain,
            "P2",
            PhaseStatus::Incomplete,
            29,
            8,
            Some((14, 5)),
            vec!["F12", "C9", "P✓", "A8"],
            88,
            7,
            "contracts:add",
        ),
        unit(
            "payouts",
            UnitKind::Domain,
            "P3",
            PhaseStatus::Incomplete,
            18,
            2,
            Some((0, 2)),
            vec!["F✓", "C11", "P2", "A5"],
            104,
            9,
            "contracts:locked",
        ),
        unit(
            "ledger",
            UnitKind::Domain,
            "P4",
            PhaseStatus::Incomplete,
            31,
            4,
            Some((0, 1)),
            vec!["F3", "C19", "P✓", "A9"],
            91,
            6,
            "contracts:immut",
        ),
        unit(
            "settlement",
            UnitKind::Domain,
            "P2",
            PhaseStatus::Incomplete,
            24,
            3,
            Some((9, 3)),
            vec!["F8", "C6 ", "P✓", "A10"],
            82,
            4,
            "contracts:add",
        ),
        unit(
            "fraud-eval",
            UnitKind::Domain,
            "P3",
            PhaseStatus::Incomplete,
            19,
            5,
            Some((0, 0)),
            vec!["F✓", "C14", "P1", "A4"],
            79,
            3,
            "contracts:locked",
        ),
        unit(
            "recon",
            UnitKind::Domain,
            "P1",
            PhaseStatus::Incomplete,
            14,
            1,
            None,
            vec!["IDL:14"],
            64,
            5,
            "domains:forbid",
        ),
        unit(
            "tax-engine",
            UnitKind::Domain,
            "P3",
            PhaseStatus::Incomplete,
            11,
            2,
            Some((0, 1)),
            vec!["F✓", "C8 ", "P✓", "A3"],
            85,
            2,
            "contracts:locked",
        ),
        unit(
            "contracts.billing",
            UnitKind::Contract,
            "P2",
            PhaseStatus::DriftWarn,
            4,
            3,
            None,
            vec!["IDL:4", "GEN:✗"],
            51,
            2,
            "breaking!",
        ),
        unit(
            "contracts.identity",
            UnitKind::Contract,
            "P4",
            PhaseStatus::DriftWarn,
            2,
            0,
            None,
            vec!["IDL:2", "GEN:✓"],
            44,
            1,
            "locked!",
        ),
        unit(
            "apps.api",
            UnitKind::App,
            "P4",
            PhaseStatus::Incomplete,
            12,
            1,
            None,
            vec!["R4", "W5", "WR3"],
            77,
            3,
            "prod-mount:held",
        ),
        unit(
            "apps.worker",
            UnitKind::App,
            "P3",
            PhaseStatus::Incomplete,
            9,
            2,
            None,
            vec!["R✓", "W6", "WR3"],
            72,
            2,
            "staging:held",
        ),
    ];
    let (units, details): (Vec<UnitPhaseStatus>, Vec<CheckUnitDetail>) =
        unit_rows.into_iter().unzip();

    // 11 degraded coupling edges (6 rendered + 5 hidden), 18 total.
    let coupling = |consumer: &str,
                    cp: &str,
                    dep: &str,
                    dp: &str,
                    mismatch: bool,
                    pinned: Option<&str>,
                    live: Option<&str>,
                    fake: Option<&str>,
                    drops: Option<&str>,
                    note: Option<&str>| {
        kernel_ir::idl::telemetry::CrossPhaseCoupling {
            consumer: UnitId(consumer.to_string()),
            consumer_phase: ph(cp),
            dependency: ContractId(dep.to_string()),
            dependency_phase: ph(dp),
            pin_status: if mismatch {
                PinStatus::Mismatch
            } else {
                PinStatus::Nominal
            },
            pinned_abi_hash: pinned.map(str::to_string),
            live_abi_hash: live.map(str::to_string),
            fake_adapter: fake.map(PathBuf::from),
            fake_drops_at: drops.map(str::to_string),
            note: note.map(str::to_string),
        }
    };
    let mut edges = vec![
        coupling(
            "payment",
            "P3",
            "contracts.billing",
            "P2",
            true,
            Some("2a71d0e8"),
            Some("9c4410f3"),
            None,
            None,
            None,
        ),
        coupling(
            "payouts",
            "P3",
            "contracts.billing",
            "P2",
            true,
            Some("2a71d0e8"),
            Some("9c4410f3"),
            None,
            None,
            None,
        ),
        coupling(
            "apps.api",
            "P4",
            "contracts.identity",
            "P4",
            true,
            None,
            Some("9c4410f3"),
            None,
            None,
            Some("DIAMOND_CONFLICT (8f3c91a0 vs 2a71d0e8 vs live 9c4410f3)"),
        ),
        coupling(
            "ledger",
            "P4",
            "contracts.identity",
            "P4",
            true,
            Some("8f3c91a0"),
            Some("9c4410f3"),
            None,
            None,
            None,
        ),
        coupling(
            "billing",
            "P2",
            "contracts.billing",
            "P2",
            false,
            None,
            None,
            Some("adapters/fakes/billing_fake.rs"),
            Some("P3"),
            None,
        ),
        coupling(
            "settlement",
            "P2",
            "contracts.ledger",
            "P2",
            false,
            None,
            None,
            Some("adapters/fakes/ledger_fake.rs"),
            Some("P3"),
            None,
        ),
    ];
    for i in 0..5 {
        edges.push(coupling(
            &format!("hidden{i}"),
            "P3",
            "contracts.billing",
            "P2",
            true,
            Some("2a71d0e8"),
            Some("9c4410f3"),
            None,
            None,
            None,
        ));
    }

    let cluster = |rule: &str,
                   exit: u8,
                   layer: PipelineLayer,
                   hits: u32,
                   unit_count: u32,
                   qualifier: Option<&str>,
                   fix: &str,
                   samples: Vec<Diagnostic>| DiagnosticCluster {
        rule_id: rule.to_string(),
        exit_code: exit,
        pipeline_layer: layer,
        total_hits: hits,
        unit_count,
        fix_hint: fix.to_string(),
        samples,
        qualifier: qualifier.map(str::to_string),
    };

    let s = |file: &str, line: u32, col: u32, owner: &str, phase: &str, ev: &str| {
        dg(
            "R",
            Severity::Error,
            3,
            PipelineLayer::L4,
            file,
            line,
            col,
            Some(owner),
            Some(phase),
            Some(ev),
            "",
            Vec::new(),
        )
    };

    let cluster1_samples = vec![
        dg(
            "CORE_IMPURE_IO",
            Severity::Error,
            3,
            PipelineLayer::L4,
            "domains/payment/core/ledger.rs",
            48,
            19,
            Some("payment"),
            Some("P3"),
            Some("std::time::SystemTime::now()"),
            "",
            cmd(&[
                ("check", &["lasagna", "check", "--scope", "payment"]),
                ("ctx", &["lasagna", "ctx", "payment", "--layer", "core"]),
            ]),
        ),
        s(
            "domains/payment/core/ledger.rs",
            91,
            12,
            "payment",
            "P3",
            "sqlx::PgPool",
        ),
        s(
            "domains/payment/core/refund_calc.rs",
            17,
            5,
            "payment",
            "P3",
            "rand::thread_rng()",
        ),
        s(
            "domains/payouts/core/disburse.rs",
            29,
            14,
            "payouts",
            "P3",
            "reqwest::Client",
        ),
        s(
            "domains/ledger/core/journal.rs",
            103,
            8,
            "ledger",
            "P4",
            "tokio::fs::read(...)",
        ),
        s(
            "domains/fraud-eval/core/score.rs",
            44,
            11,
            "fraud-eval",
            "P3",
            "std::env::var(\"RISK_KEY\")",
        ),
    ];
    let cluster2_samples = vec![
        s(
            "domains/payment/manifest.yaml",
            20,
            5,
            "payment",
            "P3",
            "contracts.billing (2a71d0e8 != 9c4410f3)",
        ),
        s(
            "domains/payouts/manifest.yaml",
            18,
            5,
            "payouts",
            "P3",
            "contracts.billing (2a71d0e8 != 9c4410f3)",
        ),
        s(
            "domains/ledger/manifest.yaml",
            22,
            5,
            "ledger",
            "P4",
            "contracts.identity (8f3c91a0 != 9c4410f3)",
        ),
        s(
            "apps/api/Cargo.toml",
            14,
            1,
            "apps.api",
            "P4",
            "diamond pin conflict (3 hashes)",
        ),
    ];
    let cluster3_samples = vec![
        s(
            "domains/payment/flow/payout.rs",
            64,
            9,
            "payment",
            "P3",
            "ledger_port.post() in `for item`",
        ),
        s(
            "domains/billing/flow/invoice.rs",
            112,
            13,
            "billing",
            "P2",
            "db_port.upsert() in `.iter().map()`",
        ),
        s(
            "domains/settlement/flow/batch.rs",
            51,
            9,
            "settlement",
            "P2",
            "fx_port.quote() in `while next()`",
        ),
    ];
    let cluster4_samples = vec![
        s(
            "domains/payouts/adapters/pg_repo.rs",
            77,
            12,
            "payouts",
            "P3",
            "UPDATE `payments` (owned: payment)",
        ),
        s(
            "domains/ledger/adapters/pg_close.rs",
            41,
            9,
            "ledger",
            "P4",
            "INSERT `invoices` (owned: billing)",
        ),
    ];
    let cluster5_samples = vec![
        s(
            "contracts/billing/idl/types.rs",
            14,
            1,
            "contracts.bill",
            "P2",
            "sig mutated: `reserve_invoice`",
        ),
        s(
            "contracts/identity/idl/types.rs",
            22,
            1,
            "contracts.id",
            "P4",
            "removed: `pub struct SessionToken`",
        ),
    ];
    let cluster6_samples = vec![
        dg(
            "R",
            Severity::Error,
            1,
            PipelineLayer::L1,
            "legacy/billing_shim.rs",
            1,
            1,
            Some("legacy"),
            None,
            Some("untracked file in frozen legacy"),
            "",
            Vec::new(),
        ),
        dg(
            "R",
            Severity::Error,
            1,
            PipelineLayer::L1,
            "domains/payment/ports/.gitkeep",
            1,
            1,
            Some("payment"),
            Some("P3"),
            Some("BANNED_FILENAME (.gitkeep)"),
            "",
            Vec::new(),
        ),
        dg(
            "R",
            Severity::Error,
            1,
            PipelineLayer::L1,
            "domains/recon/core/reconcile.rs",
            1,
            1,
            Some("recon"),
            Some("P1"),
            Some("ZERO_LOC_FILE_FORBIDDEN (0 lines)"),
            "",
            Vec::new(),
        ),
    ];
    let cluster7_samples = vec![
        s(
            "domains/payouts/core/disburse.rs",
            1,
            1,
            "payouts",
            "P3",
            "4,380/4,200 BPE (104% OVER)",
        ),
        s(
            "domains/billing/core/tax.rs",
            12,
            1,
            "billing",
            "P2",
            "empty catch + illegal pragma (until:P4)",
        ),
    ];

    let clusters = vec![
        cluster(
            "CORE_IMPURE_IO",
            3,
            PipelineLayer::L4,
            68,
            6,
            Some("hits across 6 units"),
            "inject ports/, move I/O -> adapters/",
            cluster1_samples,
        ),
        cluster(
            "ABI_PIN_MISMATCH",
            3,
            PipelineLayer::L3,
            19,
            5,
            Some("hits across 5 units"),
            "`lasagna contract diff --base HEAD~1`",
            cluster2_samples,
        ),
        cluster(
            "IO_IN_LOOP_DETECTED",
            3,
            PipelineLayer::L4,
            27,
            4,
            Some("hits across 4 units"),
            "batch port call / bounded cursor",
            cluster3_samples,
        ),
        cluster(
            "CROSS_DOMAIN_TABLE_ACCESS",
            3,
            PipelineLayer::L4,
            14,
            3,
            Some("hits across 3 units"),
            "bind via contract or `reads_tables`",
            cluster4_samples,
        ),
        cluster(
            "CONTRACT_DRIFT_DETECTED",
            2,
            PipelineLayer::L3,
            11,
            2,
            Some("hits across 2 contracts"),
            "`contract add v2` | `demote --cascade`",
            cluster5_samples,
        ),
        cluster(
            "LEGACY_EXPANSION_FORBIDDEN + ZERO_LOC",
            1,
            PipelineLayer::L1,
            23,
            1,
            None,
            "`lasagna sweep`",
            cluster6_samples,
        ),
        cluster(
            "TOKEN_CAP / NO_SILENT_SLOP / INVALID_PRAGMA",
            4,
            PipelineLayer::L2,
            44,
            1,
            None,
            "split >4200 BPE & remove slop",
            cluster7_samples,
        ),
    ];

    let mut warn_files = vec![
        token_warn("payouts/core/disburse.rs", 4380, 4200),
        token_warn("payment/core/ledger.rs", 4032, 4200),
    ];
    for i in 0..12 {
        warn_files.push(token_warn(
            &format!("domains/x/file{i}.rs"),
            100 * (i + 1),
            4200,
        ));
    }

    let report = CheckReport {
        trace_id,
        scope: ExecutionScope::Global,
        layer_health: layer_health("P F F F F S W"),
        phase_posture: posture(&[("P0", 3), ("P1", 4), ("P2", 8), ("P3", 7), ("P4", 6)]),
        units,
        cross_phase_edges: edges,
        diagnostics_page: page(items, 1, 7, 314),
        hygiene: HygieneReport {
            token_warn_files: warn_files,
            active_pragmas: pragma(21),
            baseline_debt_count: 1284,
            is_baseline_frozen: true,
            dirty_files_count: 57,
            hard_lock_violations: 2,
            zero_loc_violations: 0,
            scope_violations: 6,
        },
        footer: footer(
            3,
            FooterStatus::BreakingContractDrift,
            cmd(&[
                ("sweep", &["lasagna", "sweep"]),
                ("page", &["lasagna", "check", "--page", "2"]),
                ("ctx", &["lasagna", "ctx", "payment"]),
            ]),
            None,
        ),
        exit_code: 3,
        clusters,
        wave_label: None,
        unit_details: details,
        units_page: 1,
        units_total_pages: 3,
        units_hidden_count: 13,
        total_couplings_count: 18,
        hygiene_ext: Some(HygieneSummaryExt {
            frozen_baseline_count: 412,
            expired_pragmas_count: 9,
            non_suppressible_pragmas_count: 4,
            hard_lock_warnings: 2,
            legacy_roots: Vec::new(),
            pragma_pressure: Vec::new(),
        }),
        precedence_winner: None,
        precedence_over: Vec::new(),
        fail_fast_stopped_at: Some(PipelineLayer::L3),
        unit_summary: Some(UnitSummary {
            total: 28,
            failing: 19,
            drifting: 6,
            nominal_hidden: 3,
        }),
        errors_total: 314,
        warnings_total: 47,
        no_fail_fast: false,
        git_ref: Some("feat/multi-payout".to_string()),
        git_sha: Some("9a4f1c2".to_string()),
        offline: true,
        elapsed_ms: 48,
        cache_hit_pct: Some(78.0),
        pagination: None,
        truncated: false,
    };

    let rendered = JsonlTelemetrySink::render_check_output(
        &report,
        kernel_ir::idl::telemetry::ScreenId::CheckGlobal,
        "tty",
        &[],
    )
    .unwrap();
    assert_parity("lasagna-check.tty", &rendered);
}

// ---------------------------------------------------------------------------
// lasagna-check.nominal.tty — global passing posture
// ---------------------------------------------------------------------------

#[test]
fn check_nominal_matches_fixture() {
    let items: Vec<Diagnostic> = (0..14)
        .map(|_| {
            dg(
                "TOKEN_CAP_WARN",
                Severity::Warning,
                4,
                PipelineLayer::L2,
                "domains/payment/core/ledger.rs",
                1,
                1,
                Some("payment"),
                Some("P3"),
                Some("3,948/4,200 BPE (94%)"),
                "",
                Vec::new(),
            )
        })
        .collect();

    let unit_rows = vec![
        unit(
            "payment",
            UnitKind::Domain,
            "P3",
            PhaseStatus::Complete,
            0,
            4,
            Some((0, 0)),
            vec!["F✓", "C✓", "P✓", "A✓"],
            94,
            2,
            "contracts:locked",
        ),
        unit(
            "billing",
            UnitKind::Domain,
            "P2",
            PhaseStatus::Complete,
            0,
            3,
            Some((4, 0)),
            vec!["F✓", "C4s", "P✓", "A:fake"],
            86,
            1,
            "contracts:add",
        ),
        unit(
            "settlement",
            UnitKind::Domain,
            "P2",
            PhaseStatus::Complete,
            0,
            3,
            Some((6, 0)),
            vec!["F✓", "C6s", "P✓", "A:fake"],
            82,
            0,
            "contracts:add",
        ),
        unit(
            "payouts",
            UnitKind::Domain,
            "P3",
            PhaseStatus::Complete,
            0,
            2,
            Some((0, 0)),
            vec!["F✓", "C✓", "P✓", "A✓"],
            89,
            1,
            "contracts:locked",
        ),
        unit(
            "tax-engine",
            UnitKind::Domain,
            "P2",
            PhaseStatus::Complete,
            0,
            1,
            Some((3, 0)),
            vec!["F✓", "C3s", "P✓", "A:fake"],
            74,
            0,
            "contracts:add",
        ),
        unit(
            "ledger",
            UnitKind::Domain,
            "P4",
            PhaseStatus::Complete,
            0,
            1,
            Some((0, 0)),
            vec!["F✓", "C✓", "P✓", "A✓"],
            83,
            0,
            "contracts:immut",
        ),
    ];
    let (units, details): (Vec<UnitPhaseStatus>, Vec<CheckUnitDetail>) =
        unit_rows.into_iter().unzip();

    let fake =
        |consumer: &str, dep: &str, path: &str| kernel_ir::idl::telemetry::CrossPhaseCoupling {
            consumer: UnitId(consumer.to_string()),
            consumer_phase: ph("P2"),
            dependency: ContractId(dep.to_string()),
            dependency_phase: ph("P2"),
            pin_status: PinStatus::Nominal,
            pinned_abi_hash: None,
            live_abi_hash: None,
            fake_adapter: Some(PathBuf::from(path)),
            fake_drops_at: Some("P3".to_string()),
            note: None,
        };
    let edges = vec![
        fake(
            "billing",
            "contracts.billing",
            "adapters/fakes/billing_fake.rs",
        ),
        fake(
            "settlement",
            "contracts.ledger",
            "adapters/fakes/ledger_fake.rs",
        ),
        fake("tax-engine", "contracts.tax", "adapters/fakes/tax_fake.rs"),
    ];

    let w = |file: &str,
             line: u32,
             col: u32,
             owner: &str,
             phase: &str,
             ev: &str,
             exit: u8,
             layer: PipelineLayer| {
        dg(
            "R",
            Severity::Warning,
            exit,
            layer,
            file,
            line,
            col,
            Some(owner),
            Some(phase),
            Some(ev),
            "",
            Vec::new(),
        )
    };
    let cluster = |rule: &str,
                   exit: u8,
                   layer: PipelineLayer,
                   hits: u32,
                   unit_count: u32,
                   qualifier: Option<&str>,
                   fix: &str,
                   samples: Vec<Diagnostic>| DiagnosticCluster {
        rule_id: rule.to_string(),
        exit_code: exit,
        pipeline_layer: layer,
        total_hits: hits,
        unit_count,
        fix_hint: fix.to_string(),
        samples,
        qualifier: qualifier.map(str::to_string),
    };

    let clusters = vec![
        cluster(
            "TOKEN_CAP_WARN",
            4,
            PipelineLayer::L2,
            6,
            1,
            Some("files >= 80%"),
            "split modules before P4 promotion",
            vec![
                w(
                    "domains/payment/core/ledger.rs",
                    1,
                    1,
                    "payment",
                    "P3",
                    "3,948/4,200 BPE (94%)",
                    4,
                    PipelineLayer::L2,
                ),
                w(
                    "domains/payouts/core/disburse.rs",
                    1,
                    1,
                    "payouts",
                    "P3",
                    "3,738/4,200 BPE (89%)",
                    4,
                    PipelineLayer::L2,
                ),
                w(
                    "domains/billing/flow/invoice.rs",
                    1,
                    1,
                    "billing",
                    "P2",
                    "3,612/4,200 BPE (86%)",
                    4,
                    PipelineLayer::L2,
                ),
            ],
        ),
        cluster(
            "ACTIVE_PRAGMA_PRESSURE",
            4,
            PipelineLayer::L2,
            5,
            1,
            Some("pragmas"),
            "burn down before target phase",
            vec![
                w(
                    "domains/payment/adapters/gw.rs",
                    88,
                    1,
                    "payment",
                    "P3",
                    "NO_UNBOUNDED_QUERIES (until:P4)",
                    4,
                    PipelineLayer::L2,
                ),
                w(
                    "domains/payouts/adapters/bank.rs",
                    41,
                    1,
                    "payouts",
                    "P3",
                    "IO_IN_LOOP_DETECTED  (until:P4)",
                    4,
                    PipelineLayer::L2,
                ),
            ],
        ),
        cluster(
            "RECOMMEND_DIR_LAYOUT",
            1,
            PipelineLayer::L1,
            3,
            1,
            Some("units 500..800 LOC"),
            "switch layout -> `dir`",
            vec![w(
                "domains/billing/manifest.yaml",
                1,
                1,
                "billing",
                "P2",
                "642 LOC in flat layout",
                1,
                PipelineLayer::L1,
            )],
        ),
    ];

    let report = CheckReport {
        trace_id: trace([0x9f, 0x8a, 0x1c, 0x90]),
        scope: ExecutionScope::Global,
        layer_health: layer_health("P P W W P P P"),
        phase_posture: posture(&[("P0", 1), ("P1", 2), ("P2", 5), ("P3", 4), ("P4", 6)]),
        units,
        cross_phase_edges: edges,
        diagnostics_page: page(items, 1, 1, 14),
        hygiene: HygieneReport {
            token_warn_files: Vec::new(),
            active_pragmas: pragma(5),
            baseline_debt_count: 1284,
            is_baseline_frozen: true,
            dirty_files_count: 4,
            hard_lock_violations: 0,
            zero_loc_violations: 0,
            scope_violations: 0,
        },
        footer: footer(
            0,
            FooterStatus::Pass,
            cmd(&[(
                "promote",
                &["lasagna", "promote", "payment", "P4", "--dry-run"],
            )]),
            None,
        ),
        exit_code: 0,
        clusters,
        wave_label: None,
        unit_details: details,
        units_page: 1,
        units_total_pages: 1,
        units_hidden_count: 0,
        total_couplings_count: 3,
        hygiene_ext: Some(HygieneSummaryExt {
            frozen_baseline_count: 412,
            expired_pragmas_count: 0,
            non_suppressible_pragmas_count: 0,
            hard_lock_warnings: 0,
            legacy_roots: vec![
                LegacyRootStat {
                    glob: "src/legacy-core/**".to_string(),
                    loc: 12600,
                },
                LegacyRootStat {
                    glob: "src/v1-monolith/**".to_string(),
                    loc: 5800,
                },
            ],
            pragma_pressure: Vec::new(),
        }),
        precedence_winner: None,
        precedence_over: Vec::new(),
        fail_fast_stopped_at: None,
        unit_summary: Some(UnitSummary {
            total: 18,
            failing: 0,
            drifting: 0,
            nominal_hidden: 12,
        }),
        errors_total: 0,
        warnings_total: 14,
        no_fail_fast: false,
        git_ref: Some("main".to_string()),
        git_sha: Some("4c18e90".to_string()),
        offline: true,
        elapsed_ms: 29,
        cache_hit_pct: Some(94.0),
        pagination: None,
        truncated: false,
    };

    let rendered = JsonlTelemetrySink::render_check_output(
        &report,
        kernel_ir::idl::telemetry::ScreenId::CheckGlobal,
        "tty",
        &[],
    )
    .unwrap();
    assert_parity("lasagna-check.nominal.tty", &rendered);
}

// ---------------------------------------------------------------------------
// lasagna-check.fail.tty — scoped failing posture
// ---------------------------------------------------------------------------

#[test]
fn check_scoped_matches_fixture() {
    let items: Vec<Diagnostic> = (0..48)
        .map(|_| {
            dg(
                "CORE_IMPURE_IO",
                Severity::Error,
                3,
                PipelineLayer::L4,
                "domains/payment/core/ledger.rs",
                48,
                19,
                Some("payment"),
                Some("P3"),
                Some("std::time::SystemTime::now()"),
                "",
                Vec::new(),
            )
        })
        .collect();

    let (units, details) = (
        vec![UnitPhaseStatus {
            unit: UnitId("payment".into()),
            kind: UnitKind::Domain,
            current_phase: ph("P3"),
            phase_status: PhaseStatus::Incomplete,
            errors: Some(48),
            warnings: Some(5),
            layer_health: BTreeMap::new(),
            boundary_locks: Vec::new(),
            stubs_allowed: None,
            stubs_illegal: None,
            drill_down: None,
        }],
        vec![CheckUnitDetail {
            unit: UnitId("payment".into()),
            layer_badges: vec![
                "F:4E".to_string(),
                "C:17E".to_string(),
                "P:3E".to_string(),
                "A:20E".to_string(),
                "T:4E".to_string(),
            ],
            bpe_pct: 96,
            dirty_files: 0,
            lock_badge: "contracts:locked".to_string(),
        }],
    );

    let e = |file: &str, line: u32, col: u32, ev: &str, exit: u8, layer: PipelineLayer| {
        dg(
            "R",
            Severity::Error,
            exit,
            layer,
            file,
            line,
            col,
            Some("payment"),
            Some("P3"),
            Some(ev),
            "",
            Vec::new(),
        )
    };
    let cluster = |rule: &str,
                   exit: u8,
                   layer: PipelineLayer,
                   hits: u32,
                   unit_count: u32,
                   qualifier: Option<&str>,
                   fix: &str,
                   samples: Vec<Diagnostic>| DiagnosticCluster {
        rule_id: rule.to_string(),
        exit_code: exit,
        pipeline_layer: layer,
        total_hits: hits,
        unit_count,
        fix_hint: fix.to_string(),
        samples,
        qualifier: qualifier.map(str::to_string),
    };

    let clusters = vec![
        cluster(
            "CORE_IMPURE_IO + CORE_IMPURE_SIGNATURE",
            3,
            PipelineLayer::L4,
            14,
            1,
            None,
            "inject via ports/, pass values",
            vec![
                e(
                    "domains/payment/core/ledger.rs",
                    48,
                    19,
                    "std::time::SystemTime::now()",
                    3,
                    PipelineLayer::L4,
                ),
                e(
                    "domains/payment/core/ledger.rs",
                    91,
                    12,
                    "sqlx::PgPool",
                    3,
                    PipelineLayer::L4,
                ),
                e(
                    "domains/payment/core/ledger.rs",
                    112,
                    12,
                    "closure `impl Fn(&Entry) -> bool`",
                    3,
                    PipelineLayer::L4,
                ),
                e(
                    "domains/payment/core/refund_calc.rs",
                    17,
                    5,
                    "rand::thread_rng()",
                    3,
                    PipelineLayer::L4,
                ),
                e(
                    "domains/payment/core/settlement.rs",
                    63,
                    9,
                    "tokio::fs::read(...)",
                    3,
                    PipelineLayer::L4,
                ),
                e(
                    "domains/payment/core/fees.rs",
                    22,
                    14,
                    "reqwest::Client",
                    3,
                    PipelineLayer::L4,
                ),
                e(
                    "domains/payment/core/tax.rs",
                    39,
                    8,
                    "std::env::var(\"TAX_MODE\")",
                    3,
                    PipelineLayer::L4,
                ),
            ],
        ),
        cluster(
            "ADAPTER_SAFETY: UNBOUNDED_QUERY + NON_IDEMPOTENT + CARDINALITY",
            3,
            PipelineLayer::L4,
            15,
            1,
            None,
            "LIMIT + idempotency_key",
            vec![
                e(
                    "domains/payment/adapters/pg_ledger.rs",
                    34,
                    9,
                    "SELECT * FROM ledger_entries (no LIMIT)",
                    3,
                    PipelineLayer::L4,
                ),
                e(
                    "domains/payment/adapters/pg_ledger.rs",
                    88,
                    5,
                    "UPDATE `payments` without version/key",
                    3,
                    PipelineLayer::L4,
                ),
                e(
                    "domains/payment/adapters/stripe_gw.rs",
                    51,
                    9,
                    "POST /charges missing idempotency_key",
                    3,
                    PipelineLayer::L4,
                ),
                e(
                    "domains/payment/adapters/stripe_gw.rs",
                    77,
                    12,
                    "metric label `payment_id={id}` (high-card)",
                    3,
                    PipelineLayer::L4,
                ),
                e(
                    "domains/payment/adapters/pg_repo.rs",
                    19,
                    9,
                    "SELECT * FROM `invoices` (foreign table!)",
                    3,
                    PipelineLayer::L4,
                ),
            ],
        ),
        cluster(
            "INVALID_PORT_BOUNDARY",
            3,
            PipelineLayer::L4,
            3,
            1,
            Some("ports violate boundary laws"),
            "wrap external I/O & add missing adapter",
            vec![
                e(
                    "domains/payment/ports/calc_port.rs",
                    4,
                    1,
                    "pure in-memory port forbidden (move to core/)",
                    3,
                    PipelineLayer::L4,
                ),
                e(
                    "domains/payment/ports/audit_port.rs",
                    3,
                    1,
                    "0 concrete production impls (fake only)",
                    3,
                    PipelineLayer::L4,
                ),
                e(
                    "domains/payment/ports/tax_port.rs",
                    6,
                    1,
                    "missing fake in adapters/fakes/",
                    3,
                    PipelineLayer::L4,
                ),
            ],
        ),
        cluster(
            "ZERO_STUBS_VIOLATED",
            3,
            PipelineLayer::L3,
            7,
            1,
            Some("hits across flow/core/adapters"),
            "implement or `demote P1`",
            vec![
                e(
                    "domains/payment/flow/refund/mod.rs",
                    34,
                    9,
                    "todo!(\"idempotency replay\")",
                    3,
                    PipelineLayer::L3,
                ),
                e(
                    "domains/payment/flow/chargeback.rs",
                    19,
                    5,
                    "unimplemented!(\"dispute hook\")",
                    3,
                    PipelineLayer::L3,
                ),
                e(
                    "domains/payment/flow/payout.rs",
                    88,
                    13,
                    "todo!(\"batch settle\")",
                    3,
                    PipelineLayer::L3,
                ),
                e(
                    "domains/payment/flow/void.rs",
                    41,
                    9,
                    "todo!(\"partial void\")",
                    3,
                    PipelineLayer::L3,
                ),
            ],
        ),
        cluster(
            "ZERO_LOC_FILE_FORBIDDEN + BANNED_FILENAME",
            1,
            PipelineLayer::L1,
            3,
            1,
            None,
            "delete empty shells",
            vec![
                e(
                    "domains/payment/ports/.gitkeep",
                    1,
                    1,
                    "BANNED_FILENAME (.gitkeep)",
                    1,
                    PipelineLayer::L1,
                ),
                e(
                    "domains/payment/core/types_prep.rs",
                    1,
                    1,
                    "ZERO_LOC_FILE_FORBIDDEN (0 lines)",
                    1,
                    PipelineLayer::L1,
                ),
                e(
                    "domains/payment/adapters/temp_fix.rs",
                    1,
                    1,
                    "BANNED_STEM (`temp_*`)",
                    1,
                    PipelineLayer::L1,
                ),
            ],
        ),
        cluster(
            "PREMATURE_DOMAIN_TESTS",
            1,
            PipelineLayer::L1,
            4,
            1,
            None,
            "`lasagna sweep` (domain tests/ forbidden below P4)",
            vec![
                e(
                    "domains/payment/tests/refund.integration.rs",
                    1,
                    1,
                    "domain tests/ forbidden below P4",
                    1,
                    PipelineLayer::L1,
                ),
                e(
                    "domains/payment/tests/payout.integration.rs",
                    1,
                    1,
                    "domain tests/ forbidden below P4",
                    1,
                    PipelineLayer::L1,
                ),
            ],
        ),
        cluster(
            "NO_DEBUG_NOISE + NO_INSECURE_DEV_SHORTCUTS",
            4,
            PipelineLayer::L2,
            2,
            1,
            None,
            "remove dbg!/insecure TLS",
            vec![
                e(
                    "domains/payment/adapters/stripe_gw.rs",
                    102,
                    5,
                    "`danger_accept_invalid_certs(true)`",
                    4,
                    PipelineLayer::L2,
                ),
                e(
                    "domains/payment/core/fees.rs",
                    79,
                    9,
                    "`dbg!(&fee_breakdown)`",
                    4,
                    PipelineLayer::L2,
                ),
            ],
        ),
    ];

    let report = CheckReport {
        trace_id: trace([0x9f, 0x8a, 0x1d, 0x10]),
        scope: ExecutionScope::Domain {
            target: "payment".to_string(),
        },
        layer_health: layer_health("P F F F F S W"),
        phase_posture: posture(&[("P3", 1)]),
        units,
        cross_phase_edges: Vec::new(),
        diagnostics_page: page(items, 1, 1, 48),
        hygiene: hygiene(),
        footer: footer(
            3,
            FooterStatus::BreakingContractDrift,
            cmd(&[("ctx", &["lasagna", "ctx", "payment", "--layer", "core"])]),
            None,
        ),
        exit_code: 3,
        clusters,
        wave_label: None,
        unit_details: details,
        units_page: 1,
        units_total_pages: 1,
        units_hidden_count: 0,
        total_couplings_count: 0,
        hygiene_ext: None,
        precedence_winner: None,
        precedence_over: Vec::new(),
        fail_fast_stopped_at: None,
        unit_summary: Some(UnitSummary {
            total: 1,
            failing: 1,
            drifting: 0,
            nominal_hidden: 0,
        }),
        errors_total: 48,
        warnings_total: 5,
        no_fail_fast: false,
        git_ref: Some("feat/refund".to_string()),
        git_sha: Some("9a4f1c2".to_string()),
        offline: true,
        elapsed_ms: 64,
        cache_hit_pct: None,
        pagination: None,
        truncated: false,
    };

    let rendered = JsonlTelemetrySink::render_check_output(
        &report,
        kernel_ir::idl::telemetry::ScreenId::CheckScoped,
        "tty",
        &[],
    )
    .unwrap();
    assert_parity("lasagna-check.fail.tty", &rendered);
}

// ---------------------------------------------------------------------------
// lasagna-check.precedence.tty — --no-fail-fast collision matrix
// ---------------------------------------------------------------------------

#[test]
fn check_precedence_matches_fixture() {
    let entry = |rule: &str,
                 exit: u8,
                 layer: PipelineLayer,
                 file: &str,
                 line: u32,
                 col: u32,
                 owner: Option<&str>,
                 message: &str,
                 fix: &str| {
        dg(
            rule,
            Severity::Error,
            exit,
            layer,
            file,
            line,
            col,
            owner,
            Some("P3"),
            None,
            fix,
            Vec::new(),
        )
        .with_message(message)
    };
    let items = vec![
        entry("LOCKFILE_SHA_MISMATCH", 7, PipelineLayer::L0, "lasagna.lock", 11, 5, Some("plugin:rule-sql-lint"),
              "Cached plugin SHA256 (4f1c9a08) != locked digest (e3b0c442); offline verification aborted.",
              "`lasagna plugin fetch --frozen`"),
        entry("HARD_LOCK_TAMPER", 6, PipelineLayer::L6, "lasagna.yaml", 1, 1, None,
              "Direct edit to kernel-locked file outside transactional CLI command.",
              "`lasagna sweep`"),
        entry("IO_IN_LOOP_DETECTED", 3, PipelineLayer::L4, "domains/payment/flow/payout.rs", 64, 9, Some("payment@P3"),
              "Unbounded port call `ledger_port.post()` inside `for item in batch`.",
              "Batch via single port call or bounded cursor."),
        entry("PRE_SHIP_WIRE_ALIAS", 2, PipelineLayer::L3, "contracts/billing/idl/types.rs", 19, 5, Some("contracts.billing@P2"),
              "`#[serde(alias = \"amt\")]` forbidden while `NoWireAliases` is active.",
              "Remove alias attribute; emit canonical field only."),
        entry("LEGACY_EXPANSION_FORBIDDEN", 1, PipelineLayer::L1, "legacy/billing_shim.rs", 1, 1, Some("legacy"),
              "Net-new untracked file added inside frozen `legacy_paths`.",
              "`lasagna sweep` or move to `domains/<id>/adapters/`."),
        entry("RESIDUAL_ZOMBIE_FILE", 5, PipelineLayer::L5, "domains/identity/core/session_old_calc.rs", 1, 1, Some("identity@P4"),
              "Reachable only from `tests/`; zero production paths from `apps/*` or `contracts/*`.",
              "Wire from `flow/` or delete dead module."),
        entry("INVALID_PRAGMA", 4, PipelineLayer::L2, "domains/billing/core/tax.rs", 12, 1, Some("billing@P2"),
              "`// lasagna-ignore: NO_SILENT_SLOP (until: P4)` targets non-suppressible rule + horizon > 1.",
              "Delete pragma and fix empty `catch` / dummy `return true`."),
    ];

    let report = CheckReport {
        trace_id: trace([0x9f, 0x8a, 0x1e, 0x01]),
        scope: ExecutionScope::Global,
        layer_health: layer_health("F F F F F F F"),
        phase_posture: posture(&[("P0", 1), ("P1", 2), ("P2", 3), ("P3", 3), ("P4", 3)]),
        units: Vec::new(),
        cross_phase_edges: Vec::new(),
        diagnostics_page: page(items, 1, 1, 7),
        hygiene: HygieneReport {
            token_warn_files: Vec::new(),
            active_pragmas: Vec::new(),
            baseline_debt_count: 940,
            is_baseline_frozen: true,
            dirty_files_count: 0,
            hard_lock_violations: 0,
            zero_loc_violations: 0,
            scope_violations: 0,
        },
        footer: footer(
            7,
            FooterStatus::InternalFault,
            cmd(&[
                ("fetch", &["lasagna", "plugin", "fetch", "--frozen"]),
                ("sweep", &["lasagna", "sweep"]),
            ]),
            None,
        ),
        exit_code: 7,
        clusters: Vec::new(),
        wave_label: None,
        unit_details: Vec::new(),
        units_page: 1,
        units_total_pages: 1,
        units_hidden_count: 0,
        total_couplings_count: 0,
        hygiene_ext: Some(HygieneSummaryExt {
            frozen_baseline_count: 0,
            expired_pragmas_count: 0,
            non_suppressible_pragmas_count: 0,
            hard_lock_warnings: 0,
            legacy_roots: Vec::new(),
            pragma_pressure: Vec::new(),
        }),
        precedence_winner: Some(7),
        precedence_over: vec![6, 3, 2, 1, 5, 4],
        fail_fast_stopped_at: None,
        unit_summary: Some(UnitSummary {
            total: 12,
            failing: 10,
            drifting: 2,
            nominal_hidden: 0,
        }),
        errors_total: 7,
        warnings_total: 0,
        no_fail_fast: true,
        git_ref: Some("feat/refund".to_string()),
        git_sha: Some("9a4f1c2".to_string()),
        offline: true,
        elapsed_ms: 812,
        cache_hit_pct: None,
        pagination: None,
        truncated: false,
    };

    let rendered = JsonlTelemetrySink::render_check_output(
        &report,
        kernel_ir::idl::telemetry::ScreenId::CheckGlobal,
        "tty",
        &[],
    )
    .unwrap();
    assert_parity("lasagna-check.precedence.tty", &rendered);
}

// ---------------------------------------------------------------------------
// lasagna-check.early-wave.tty — wave:P1 posture
// ---------------------------------------------------------------------------

#[test]
fn check_wave_matches_fixture() {
    let items: Vec<Diagnostic> = (0..37)
        .map(|_| {
            dg(
                "BOUNDARY_LOCK_VIOLATION",
                Severity::Error,
                6,
                PipelineLayer::L6,
                "domains/recon/core/match.rs",
                1,
                1,
                Some("recon"),
                Some("P0"),
                Some("created code inside P0 (`access: Forbidden`)"),
                "",
                Vec::new(),
            )
        })
        .collect();

    let unit_rows = vec![
        unit(
            "recon",
            UnitKind::Domain,
            "P0",
            PhaseStatus::Incomplete,
            6,
            0,
            None,
            vec!["meta:✗", "code!"],
            18,
            2,
            "all-code:forbid",
        ),
        unit(
            "disputes",
            UnitKind::Domain,
            "P0",
            PhaseStatus::Incomplete,
            4,
            0,
            None,
            vec!["meta:✗"],
            12,
            0,
            "all-code:forbid",
        ),
        unit(
            "treasury",
            UnitKind::Domain,
            "P0",
            PhaseStatus::Incomplete,
            3,
            0,
            None,
            vec!["meta:✗"],
            15,
            0,
            "all-code:forbid",
        ),
        unit(
            "contracts.pricing",
            UnitKind::Contract,
            "P1",
            PhaseStatus::Incomplete,
            9,
            1,
            None,
            vec!["IDL:9", "GEN:✗"],
            42,
            3,
            "zero-bodies",
        ),
        unit(
            "contracts.kyc",
            UnitKind::Contract,
            "P1",
            PhaseStatus::Incomplete,
            7,
            1,
            None,
            vec!["IDL:7", "GEN:✓"],
            38,
            1,
            "zero-bodies",
        ),
        unit(
            "contracts.fx",
            UnitKind::Contract,
            "P1",
            PhaseStatus::Incomplete,
            5,
            0,
            None,
            vec!["IDL:5", "GEN:✓"],
            31,
            1,
            "zero-bodies",
        ),
        unit(
            "contracts.audit",
            UnitKind::Contract,
            "P1",
            PhaseStatus::Incomplete,
            3,
            0,
            None,
            vec!["IDL:3", "GEN:✓"],
            22,
            0,
            "zero-bodies",
        ),
    ];
    let (units, details): (Vec<UnitPhaseStatus>, Vec<CheckUnitDetail>) =
        unit_rows.into_iter().unzip();

    let e = |file: &str,
             line: u32,
             col: u32,
             owner: &str,
             phase: &str,
             ev: &str,
             exit: u8,
             layer: PipelineLayer| {
        dg(
            "R",
            Severity::Error,
            exit,
            layer,
            file,
            line,
            col,
            Some(owner),
            Some(phase),
            Some(ev),
            "",
            Vec::new(),
        )
    };
    let cluster = |rule: &str,
                   exit: u8,
                   layer: PipelineLayer,
                   hits: u32,
                   unit_count: u32,
                   qualifier: Option<&str>,
                   fix: &str,
                   samples: Vec<Diagnostic>| DiagnosticCluster {
        rule_id: rule.to_string(),
        exit_code: exit,
        pipeline_layer: layer,
        total_hits: hits,
        unit_count,
        fix_hint: fix.to_string(),
        samples,
        qualifier: qualifier.map(str::to_string),
    };

    let clusters = vec![
        cluster(
            "BOUNDARY_LOCK_VIOLATION",
            6,
            PipelineLayer::L6,
            5,
            1,
            Some("hits in P0 units"),
            "`lasagna sweep` (code forbidden@P0)",
            vec![
                e(
                    "domains/recon/core/match.rs",
                    1,
                    1,
                    "recon",
                    "P0",
                    "created code inside P0 (`access: Forbidden`)",
                    6,
                    PipelineLayer::L6,
                ),
                e(
                    "domains/recon/flow/run.rs",
                    1,
                    1,
                    "recon",
                    "P0",
                    "created code inside P0 (`access: Forbidden`)",
                    6,
                    PipelineLayer::L6,
                ),
            ],
        ),
        cluster(
            "DAG_CYCLE_DETECTED",
            3,
            PipelineLayer::L3,
            3,
            3,
            Some("SCCs across P0 manifests"),
            "break cycle via contract split",
            vec![
                e(
                    "domains/disputes/manifest.yaml",
                    12,
                    5,
                    "disputes",
                    "P0",
                    "cycle: disputes ──▶ treasury ──▶ recon ──▶ disputes",
                    3,
                    PipelineLayer::L3,
                ),
                e(
                    "domains/treasury/manifest.yaml",
                    14,
                    5,
                    "treasury",
                    "P0",
                    "cycle member (len=3)",
                    3,
                    PipelineLayer::L3,
                ),
                e(
                    "domains/recon/manifest.yaml",
                    11,
                    5,
                    "recon",
                    "P0",
                    "cycle member (len=3)",
                    3,
                    PipelineLayer::L3,
                ),
            ],
        ),
        cluster(
            "NAMESPACE_COLLISION + SEMANTIC_DRIFT",
            3,
            PipelineLayer::L4,
            4,
            3,
            Some("hits"),
            "assign disjoint owns_*",
            vec![
                e(
                    "domains/disputes/manifest.yaml",
                    8,
                    5,
                    "disputes",
                    "P0",
                    "owns_tables `ledger_entries` collides w/ ledger",
                    3,
                    PipelineLayer::L4,
                ),
                e(
                    "domains/treasury/manifest.yaml",
                    9,
                    5,
                    "treasury",
                    "P0",
                    "owns_events `payment.*` overlaps payment",
                    3,
                    PipelineLayer::L4,
                ),
                e(
                    "contracts/kyc/idl/types.rs",
                    11,
                    1,
                    "contracts.kyc",
                    "P1",
                    "drift: `KycVerifyed` vs `KycVerified` (dist=1)",
                    3,
                    PipelineLayer::L4,
                ),
            ],
        ),
        cluster(
            "NO_FUNCTION_BODIES + NO_BRANCHING_OR_DEFAULTS",
            3,
            PipelineLayer::L3,
            12,
            2,
            Some("hits in P1 IDL"),
            "strip impls",
            vec![
                e(
                    "contracts/pricing/idl/types.rs",
                    28,
                    5,
                    "contracts.prc",
                    "P1",
                    "fn `calc_spread()` contains executable body",
                    3,
                    PipelineLayer::L3,
                ),
                e(
                    "contracts/pricing/idl/types.rs",
                    44,
                    9,
                    "contracts.prc",
                    "P1",
                    "`if/match` branching in `QuoteReq`",
                    3,
                    PipelineLayer::L3,
                ),
                e(
                    "contracts/kyc/idl/types.rs",
                    19,
                    5,
                    "contracts.kyc",
                    "P1",
                    "`#[default]` value in contract struct",
                    3,
                    PipelineLayer::L3,
                ),
            ],
        ),
        cluster(
            "NO_UNTYPED_ESCAPE_HATCHES + NO_LOSSY_PRIMITIVES",
            3,
            PipelineLayer::L3,
            7,
            2,
            Some("hits in P1"),
            "nominal newtypes",
            vec![
                e(
                    "contracts/pricing/idl/types.rs",
                    14,
                    12,
                    "contracts.prc",
                    "P1",
                    "`pub rate: f64` (lossy float money)",
                    3,
                    PipelineLayer::L3,
                ),
                e(
                    "contracts/fx/idl/types.ts",
                    9,
                    18,
                    "contracts.fx",
                    "P1",
                    "`payload: any` (untyped escape)",
                    3,
                    PipelineLayer::L3,
                ),
            ],
        ),
        cluster(
            "NO_PRE_SHIP_COMPAT_SHIMS + NO_WIRE_ALIASES",
            2,
            PipelineLayer::L3,
            3,
            2,
            Some("hits"),
            "delete _v2 shim & alias",
            vec![
                e(
                    "contracts/pricing/idl/types.rs",
                    61,
                    5,
                    "contracts.prc",
                    "P1",
                    "`#[serde(alias = \"amt\")]` forbidden",
                    2,
                    PipelineLayer::L3,
                ),
                e(
                    "domains/disputes/manifest.yaml",
                    15,
                    3,
                    "disputes",
                    "P0",
                    "compat redirect `disputes_v2` at P0",
                    2,
                    PipelineLayer::L3,
                ),
            ],
        ),
        cluster(
            "TRANSPARENT_PRIMITIVE_ALIAS",
            1,
            PipelineLayer::L1,
            3,
            2,
            Some("hits"),
            "wrap in nominal struct/newtype",
            vec![
                e(
                    "contracts/fx/idl/types.ts",
                    4,
                    1,
                    "contracts.fx",
                    "P1",
                    "`export type CurrencyCode = string;`",
                    1,
                    PipelineLayer::L1,
                ),
                e(
                    "contracts/audit/idl/types.go",
                    7,
                    1,
                    "contracts.aud",
                    "P1",
                    "`type ActorId = string`",
                    1,
                    PipelineLayer::L1,
                ),
            ],
        ),
    ];

    let report = CheckReport {
        trace_id: trace([0x9f, 0x8a, 0x1e, 0x20]),
        scope: ExecutionScope::Wave {
            target: "P1".to_string(),
        },
        layer_health: layer_health("P F P F S S F"),
        phase_posture: posture(&[("P0", 5), ("P1", 7)]),
        units,
        cross_phase_edges: Vec::new(),
        diagnostics_page: page(items, 1, 1, 37),
        hygiene: hygiene(),
        footer: footer(
            6,
            FooterStatus::ContainmentFault,
            cmd(&[
                ("sweep", &["lasagna", "sweep"]),
                ("ctx", &["lasagna", "ctx", "pricing"]),
            ]),
            Some("P0 Write-Lock Tamper + 32 P0/P1 Violations"),
        ),
        exit_code: 6,
        clusters,
        wave_label: Some("P0-P1 Discovery & Contracts".to_string()),
        unit_details: details,
        units_page: 1,
        units_total_pages: 1,
        units_hidden_count: 3,
        total_couplings_count: 0,
        hygiene_ext: None,
        precedence_winner: None,
        precedence_over: Vec::new(),
        fail_fast_stopped_at: None,
        unit_summary: Some(UnitSummary {
            total: 12,
            failing: 10,
            drifting: 0,
            nominal_hidden: 2,
        }),
        errors_total: 37,
        warnings_total: 2,
        no_fail_fast: false,
        git_ref: Some("feat/wave-contracts".to_string()),
        git_sha: Some("7b2e19c".to_string()),
        offline: true,
        elapsed_ms: 19,
        cache_hit_pct: None,
        pagination: None,
        truncated: false,
    };

    let rendered = JsonlTelemetrySink::render_check_output(
        &report,
        kernel_ir::idl::telemetry::ScreenId::CheckGlobal,
        "tty",
        &[],
    )
    .unwrap();
    assert_parity("lasagna-check.early-wave.tty", &rendered);
}

// ---------------------------------------------------------------------------
// lasagna-ctx.tty — packed context slice
// ---------------------------------------------------------------------------

fn ctx_file(
    tier: &str,
    path: &str,
    mode: &str,
    tokens: u32,
    cap: Option<u32>,
    status: &str,
    snippet: Option<&str>,
) -> kernel_ir::idl::reports::ContextFileEntry {
    kernel_ir::idl::reports::ContextFileEntry {
        tier: tier.to_string(),
        path: PathBuf::from(path),
        mode: mode.to_string(),
        tokens,
        cap,
        status: status.to_string(),
        snippet: snippet.map(str::to_string),
    }
}

#[test]
fn ctx_pack_matches_fixture() {
    let files = vec![
        ctx_file("T2", "domains/payment/manifest.yaml", "full", 480, None, "! 1 ABI_PIN_MISMATCH", Some(
            ": id=payment kind=domain lang=rust phase=P3\n owns_tables=[payments, ledger_entries] owns_events=[payment.*]\n depends_on: contracts.identity@8f3c91a0 (OK) | contracts.billing@2a71d0e8 (! live=9c4410f3)",
        )),
        ctx_file("T2", "domains/payment/AGENT.md", "full", 540, Some(600), "90% WARN", None),
        ctx_file("T2", "contracts/identity/idl/types.rs", "sigs", 920, None, "NOMINAL (8f3c91a0)", None),
        ctx_file("T2", "contracts/billing/idl/types.rs", "sigs", 1280, None, "! ABI DRIFT (2a71!=9c44)", Some(
            " (sigs stripped · in-memory cargo check PASS)\n pub struct InvoiceId(pub Uuid);\n pub enum BillingErr { NotImplemented, QuotaExceeded, InvalidCurrency }\n pub trait BillingContract { fn reserve_invoice(&self, acct: AccountId, amt: MoneyMinor) -> Result<InvoiceId, BillingErr>; }",
        )),
        ctx_file("T2", "domains/payment/adapters/fakes/billing_fake.rs", "sigs", 410, None, "! FORBIDDEN_AT_P3", None),
        ctx_file("T3", "domains/payment/core/ledger.rs", "full", 4032, Some(4200), "96% [WARN] · 3 L3 errors", Some(
            " (4,032 / 4,200 BPE · 96% [WARN])\n48 │ pub fn filter_entries(entries: &[Entry], pred: impl Fn(&Entry) -> bool) -> Vec<Entry> { // ! E3 CORE_IMPURE_SIGNATURE\n91 │     let pool: sqlx::PgPool = ...;                                                       // ! E3 CORE_IMPURE_IO",
        )),
        ctx_file("T3", "domains/payment/flow/payout.rs", "full", 2140, Some(4200), "51% · 1 IO_IN_LOOP", Some(
            " (2,140 / 4,200 BPE · 51%)\n64 │ for item in batch { ledger_port.post(&item)?; }                                         // ! E3 IO_IN_LOOP_DETECTED",
        )),
        ctx_file("T3", "domains/payment/adapters/pg_ledger.rs", "full", 1618, Some(4200), "39% · 2 L3 errors", Some(
            " (1,618 / 4,200 BPE · 39%)\n34 │ sqlx::query(\"SELECT * FROM ledger_entries\")                                             // ! E3 NO_UNBOUNDED_QUERIES",
        )),
    ];
    let deferred: Vec<kernel_ir::idl::reports::ContextDeferredEntry> = vec![
        ("core/refund_calc.rs", 2840),
        ("core/settlement.rs", 2610),
        ("adapters/stripe_gw.rs", 2490),
        ("+3 tests", 3950),
    ]
    .into_iter()
    .map(
        |(path, tokens)| kernel_ir::idl::reports::ContextDeferredEntry {
            path: PathBuf::from(path),
            tokens,
        },
    )
    .collect();

    let report = kernel_ir::idl::reports::ContextPackReport {
        trace_id: trace([0x9f, 0x8a, 0x1c, 0x03]),
        elapsed_ms: 26,
        scope: ExecutionScope::Domain {
            target: "payment".to_string(),
        },
        phase: ph("P3"),
        tier_trace: "auto → sigs".to_string(),
        compile_check_passed: true,
        compile_check_detail: String::new(),
        tokens_used: 11420,
        tokens_budget: 12000,
        total_files: 14,
        chunk_index: 1,
        total_chunks: 3,
        cursor: None,
        next_cursor: Some("c_9f8a1c02_2".to_string()),
        writable_now: vec![
            "domains/payment/** (scoped unit)".to_string(),
            "apps/** (Staging wiring only)".to_string(),
        ],
        locked: vec![
            "contracts/* (P3+ locked)".to_string(),
            "foreign domains".to_string(),
            "hard_control_locks".to_string(),
            ".lasagna/baseline.json".to_string(),
        ],
        excluded: vec![
            "foreign domain impls".to_string(),
            "unreferenced exports".to_string(),
            "6 unrelated files deferred".to_string(),
        ],
        files,
        deferred,
        overflow_remediation: None,
        exit_code: 0,
        next_actions: cmd(&[
            (
                "ctx",
                &["lasagna", "ctx", "payment", "--cursor", "c_9f8a1c02_2"],
            ),
            ("check", &["lasagna", "check", "--scope", "payment"]),
        ]),
    };

    let rendered = JsonlTelemetrySink::render_screen_output(
        &ScreenPayload::Ctx(&report),
        "lasagna ctx",
        kernel_ir::idl::telemetry::ScreenId::CtxPack,
        "tty",
    )
    .unwrap();
    assert_parity("lasagna-ctx.tty", &rendered);
}

// ---------------------------------------------------------------------------
// lasagna-ctx.overflow.tty — budget overflow posture (structure + footer)
// ---------------------------------------------------------------------------

#[test]
fn ctx_overflow_matches_fixture() {
    let report = kernel_ir::idl::reports::ContextPackReport {
        trace_id: trace([0x9f, 0x8a, 0x1e, 0x06]),
        elapsed_ms: 42,
        scope: ExecutionScope::Domain { target: "payment".to_string() },
        phase: ph("P3"),
        tier_trace: "auto → sigs → rollback(full)".to_string(),
        compile_check_passed: false,
        compile_check_detail: "sigs".to_string(),
        tokens_used: 18940,
        tokens_budget: 12000,
        total_files: 14,
        chunk_index: 1,
        total_chunks: 3,
        cursor: None,
        next_cursor: None,
        writable_now: vec!["domains/payment/** (scoped unit)".to_string()],
        locked: vec!["contracts/* (P3+ locked)".to_string()],
        excluded: vec!["foreign domain impls".to_string()],
        files: Vec::new(),
        deferred: Vec::new(),
        overflow_remediation: Some(
            "Tier `sigs` stripped bodies in `contracts/billing/idl/types.rs` + `contracts/ledger/idl/types.rs`\n     → in-memory `cargo check` FAILED (E0277: missing `const fn` / macro trait expansion).\n\nRolled back 2 contract files to `full` (`tier_fallback: true`) -> +6,940 BPE spike.\n\nMinimum viable slice (18,940 BPE) breaches `task_slice` ceiling (12,000 BPE) by +6,940 BPE.".to_string(),
        ),
        exit_code: 4,
        next_actions: cmd(&[("ctx", &["lasagna", "ctx", "payment", "--layer", "core"])]),
    };

    let rendered = JsonlTelemetrySink::render_screen_output(
        &ScreenPayload::Ctx(&report),
        "lasagna ctx",
        kernel_ir::idl::telemetry::ScreenId::CtxPack,
        "tty",
    )
    .unwrap();
    let lines: Vec<&str> = rendered.lines().collect();
    assert_eq!(
        lines[1],
        " LASAGNA CTX · scope: payment · phase: P3 · tier: auto → sigs → rollback(full) · 42ms"
    );
    assert_eq!(
        lines[2],
        " budget: 18,940 / 12,000 BPE (158% OVERFLOW) · compile-check: FAIL(sigs) · chunk: 1/3 · trace: 9f8a1e06"
    );
    assert!(lines.contains(&"CONTEXT PACKING FAILURE (overflow_action: error · EXIT 4)"));
    assert!(rendered.contains("  1. Tier `sigs` stripped bodies in `contracts/billing/idl/types.rs` + `contracts/ledger/idl/types.rs`"));
    assert!(rendered.contains("     → in-memory `cargo check` FAILED (E0277: missing `const fn` / macro trait expansion)."));
    assert!(rendered.contains("  3. Minimum viable slice (18,940 BPE) breaches `task_slice` ceiling (12,000 BPE) by +6,940 BPE."));
    let footer = rendered.lines().rev().nth(1).unwrap_or_default();
    assert_eq!(
        footer,
        " EXIT 4 · Task Slice Budget Overflow (+6,940 BPE) · Next: `lasagna ctx payment --layer core`"
    );
}

// ---------------------------------------------------------------------------
// lasagna-promote.tty — committed promotion receipt
// ---------------------------------------------------------------------------

fn gate(label: &str, passed: bool, detail: &str) -> kernel_ir::idl::reports::GateCheckItem {
    kernel_ir::idl::reports::GateCheckItem {
        label: label.to_string(),
        passed,
        detail: detail.to_string(),
    }
}

fn promote_report_fixture() -> kernel_ir::idl::reports::PromoteReport {
    kernel_ir::idl::reports::PromoteReport {
        trace_id: trace([0x9f, 0x8a, 0x1c, 0x04]),
        elapsed_ms: 1420,
        unit: UnitId("apps.api".into()),
        from_phase: ph("P3"),
        to_phase: ph("P4"),
        dry_run: false,
        strict: true,
        approval: kernel_ir::idl::lifecycle::ApprovalPolicy::Signed,
        signer: Some("release-ci@acme".into()),
        verifier_label: Some("ssh-keygen".into()),
        e2e_passed: 18,
        e2e_total: 18,
        upstream_floor: Some(ph("P4")),
        allow_fake_fallback: false,
        test_globs: vec!["*".into()],
        layer_health: layer_health("P P P P P P P"),
        gates: vec![
            gate("Current Phase", true,
                 "apps.api@P3 complete (0 errors, 0 stubs)                       [PASS]"),
            gate("Approval Policy", true,
                 "Signed (verifier: ssh-keygen · signer: release-ci@acme)"),
            gate("Upstream Floor", true,
                 "min_upstream_phase = P4 · allow_fake_fallback = false          [PASS]"),
            gate("Gate Checks", true,
                 "L1✓ L2✓ L3✓ L4✓ L5✓ L6✓ · test_globs: [\"*\"] · e2e: 18/18 green  [PASS]"),
            gate("P4 Invariants", true,
                 "MaxPragmasPerUnit (0/3) · ZeroDeadExports (0) · ZeroUnusedDeps (0)  [PASS]\nZeroPhantomOwnership (0) · NoStaleFeatureFlags (0)               [PASS]\nRuleOfThreeClones (0) · StrictSingleFileDir                      [PASS]"),
        ],
        blockers: Vec::new(),
        mutability_shift: Some(kernel_ir::idl::reports::MutabilityShift {
            writable_now: vec![
                "flow/**".into(), "core/**".into(), "ports/**".into(),
                "adapters/**".into(), "tests/**".into(),
            ],
            locked: vec![
                "contracts/**".into(), "Cargo.toml".into(), "Cargo.lock".into(),
                "package.json".into(), "go.mod".into(),
            ],
            app_mount: "Production (immutable contracts & dependency lockfiles)".into(),
        }),
        ledger: vec![
            kernel_ir::idl::reports::CommitLedgerEntry {
                label: "Recorded anchor phase_anchors.P3 = 9a4f1c2".into(),
                detail: "→ apps/api/manifest.yaml".into(),
            },
            kernel_ir::idl::reports::CommitLedgerEntry {
                label: "Updated apps/api/manifest.yaml (phase: P3 → P4)".into(),
                detail: "via atomic tmp → fsync → rename".into(),
            },
            kernel_ir::idl::reports::CommitLedgerEntry {
                label: "Regenerated REPO_MAP.md (blake3: 4c18e90b) & synced harnesses (AGENTS.md)".into(),
                detail: String::new(),
            },
            kernel_ir::idl::reports::CommitLedgerEntry {
                label: "Appended AuditEvent (Promote)".into(),
                detail: "→ .lasagna/audit/events.jsonl".into(),
            },
        ],
        exit_code: 0,
        next_actions: cmd(&[("check", &["lasagna", "check"])]),
    }
}

#[test]
fn promote_receipt_matches_fixture() {
    let report = promote_report_fixture();
    let rendered = JsonlTelemetrySink::render_screen_output(
        &ScreenPayload::Promote(&report),
        "lasagna promote",
        kernel_ir::idl::telemetry::ScreenId::PromoteReceipt,
        "tty",
    )
    .unwrap();
    assert_parity("lasagna-promote.tty", &rendered);
}

// ---------------------------------------------------------------------------
// lasagna-promote.blocked.tty — denied promotion with blocking evidence
// ---------------------------------------------------------------------------

#[test]
fn promote_blocked_matches_fixture() {
    let ev = |rule: &str, exit: u8, layer: PipelineLayer, loc: &str, message: &str| {
        dg(
            rule,
            Severity::Error,
            exit,
            layer,
            loc,
            1,
            1,
            Some("ledger"),
            Some("P3"),
            Some(message),
            "",
            Vec::new(),
        )
        .without_span()
    };
    // 24 blockers; 12 unique rule ids render as the dense evidence table.
    let unique = vec![
        ev(
            "EnforceExpandAndContractDdl",
            3,
            PipelineLayer::L3,
            "infra/migrations/202611_ledger.sql:4:1",
            "`ALTER TABLE ledger DROP COLUMN legacy_ref`",
        ),
        ev(
            "RuleOfThreeClones",
            3,
            PipelineLayer::L3,
            "domains/ledger/core/round.rs:44:1",
            "0.93 sim across 3 domains (49 nodes)",
        ),
        ev(
            "ZeroDeadExports (x6)",
            3,
            PipelineLayer::L3,
            "domains/ledger/core/journal.rs:12..89",
            "unreferenced pub fns (`export_csv`, ...)",
        ),
        ev(
            "ZeroUnusedDeps (x2)",
            3,
            PipelineLayer::L3,
            "domains/ledger/Cargo.toml:19,24",
            "`itertools`, `once_cell` unused",
        ),
        ev(
            "NoStaleFeatureFlags (x2)",
            3,
            PipelineLayer::L3,
            "domains/ledger/flow/post.rs:17,44",
            "`FF_LEDGER_V1_LEGACY` > max age",
        ),
        ev(
            "StrictSingleFileDir (x2)",
            1,
            PipelineLayer::L1,
            "domains/ledger/flow/ + adapters/",
            "1 file in `dir` layout (collapse -> `flat`)",
        ),
        ev(
            "RequirePinnedDependencies",
            1,
            PipelineLayer::L1,
            "domains/ledger/Cargo.toml:14..17",
            "`uuid = \"^1.4\"`, `serde = \"~1.0\"`",
        ),
        ev(
            "ZeroPhantomOwnership (x2)",
            1,
            PipelineLayer::L1,
            "domains/ledger/manifest.yaml:11,14",
            "`owns_cache_prefixes: [\"ldg2:\"]` unreferenced",
        ),
        ev(
            "RequireReachabilityBfs (x4)",
            5,
            PipelineLayer::L5,
            "domains/ledger/core/batch_old.rs +3",
            "test-only reachability (zombies)",
        ),
        ev(
            "MaxPragmasPerUnit (x3)",
            4,
            PipelineLayer::L2,
            "domains/ledger/adapters/pg.rs:19,52,71",
            "P4 pragmas missing `approved_by:` attribution",
        ),
        ev(
            "E2E_SUITE_FAIL",
            5,
            PipelineLayer::L5,
            "domains/ledger/tests/e2e_close.e2e.rs",
            "3 assertions failed (`--strict`)",
        ),
        ev(
            "MISSING_CRYPTO_SIGNATURE",
            2,
            PipelineLayer::L6,
            "domains/ledger/manifest.yaml:1:1",
            "pass `--sign` matching allowed_signers",
        ),
    ];
    let mut blockers = unique.clone();
    for duplicate in unique.iter().take(12) {
        blockers.push(duplicate.clone());
    }

    let report = kernel_ir::idl::reports::PromoteReport {
        trace_id: trace([0x9f, 0x8a, 0x1d, 0x11]),
        elapsed_ms: 284,
        unit: UnitId("ledger".into()),
        from_phase: ph("P3"),
        to_phase: ph("P4"),
        dry_run: false,
        strict: false,
        approval: kernel_ir::idl::lifecycle::ApprovalPolicy::Signed,
        signer: None,
        verifier_label: None,
        e2e_passed: 0,
        e2e_total: 3,
        upstream_floor: None,
        allow_fake_fallback: false,
        test_globs: vec!["*".into()],
        layer_health: layer_health("F F F F F F P"),
        gates: vec![
            gate("Current P3 Complete", true, "ledger@P3 passes current-phase gates (0 P3 errors)"),
            gate("P4 Strict Layout", false, "2 single-file `dir` layers (`StrictSingleFileDir`)"),
            gate("P4 Dependency Lock", false, "3 floating semver specs in `Cargo.toml` (`RequirePinnedDependencies`)"),
            gate("P4 DDL Safety", false, "1 destructive `DROP COLUMN` migration (`EnforceExpandAndContractDdl`)"),
            gate("P4 Reachability BFS", false, "4 zombie files reachable only via `tests/` (`RequireReachabilityBfs`)"),
            gate("P4 Dead Code / Deps", false, "6 unused exports (`ZeroDeadExports`) + 2 unused crates (`ZeroUnusedDeps`)"),
            gate("P4 Clones & Pragmas", false, "1 Rule-of-3 clone (`RuleOfThreeClones`) + 3 unattributed pragmas (`MaxPragmasPerUnit`)"),
            gate("P4 Ownership & Flags", false, "2 phantom `owns_*` claims (`ZeroPhantomOwnership`) + 2 stale flags"),
            gate("P4 E2E Suite", false, "`test_globs: [\"*\"]` — 3 E2E tests FAILED under `--strict`"),
            gate("Approval Signature", false, "`--sign` missing (`ApprovalPolicy::Signed` required for P4)"),
        ],
        blockers,
        mutability_shift: None,
        ledger: Vec::new(),
        exit_code: 3,
        next_actions: cmd(&[
            ("ctx", &["lasagna", "ctx", "ledger"]),
            ("check", &["lasagna", "check", "--scope", "ledger"]),
        ]),
    };

    let rendered = JsonlTelemetrySink::render_screen_output(
        &ScreenPayload::Promote(&report),
        "lasagna promote",
        kernel_ir::idl::telemetry::ScreenId::PromotePlan,
        "tty",
    )
    .unwrap();
    assert_parity("lasagna-promote.blocked.tty", &rendered);
}

// ---------------------------------------------------------------------------
// lasagna-promote.unsigned.tty — signature-denied promotion
// ---------------------------------------------------------------------------

#[test]
fn promote_unsigned_matches_fixture() {
    let blocker = dg(
        "MISSING_CRYPTO_SIGNATURE",
        Severity::Error,
        2,
        PipelineLayer::L6,
        "domains/identity/manifest.yaml",
        1,
        1,
        Some("identity"),
        Some("P3"),
        None,
        "Pass `--sign` (FIDO2/SSH key) or `--sig <path>` matching `.lasagna/allowed_signers`.",
        Vec::new(),
    )
    .with_message("Unsigned promotion attempt on `ApprovalPolicy::Signed` gate.");

    let report = kernel_ir::idl::reports::PromoteReport {
        trace_id: trace([0x9f, 0x8a, 0x1e, 0x03]),
        elapsed_ms: 62,
        unit: UnitId("identity".into()),
        from_phase: ph("P3"),
        to_phase: ph("P4"),
        dry_run: false,
        strict: false,
        approval: kernel_ir::idl::lifecycle::ApprovalPolicy::Signed,
        signer: None,
        verifier_label: None,
        e2e_passed: 0,
        e2e_total: 0,
        upstream_floor: Some(ph("P4")),
        allow_fake_fallback: false,
        test_globs: vec!["*".into()],
        layer_health: layer_health("P P P P P P P"),
        gates: vec![
            gate(
                "Mechanical L1–L6",
                true,
                "all AST, compiler, reachability BFS & E2E suites green",
            ),
            gate(
                "Upstream Floor",
                true,
                "min_upstream_phase = P4 · allow_fake_fallback = false          [PASS]",
            ),
            gate("Approval Policy", false, "Signed required (`P4`)"),
            gate(
                "Signer Verify",
                false,
                "`.lasagna/allowed_signers` check failed (`--sign` / `--sig` missing)",
            ),
        ],
        blockers: vec![blocker],
        mutability_shift: None,
        ledger: Vec::new(),
        exit_code: 2,
        next_actions: cmd(&[(
            "promote",
            &["lasagna", "promote", "identity", "P4", "--sign"],
        )]),
    };

    let rendered = JsonlTelemetrySink::render_screen_output(
        &ScreenPayload::Promote(&report),
        "lasagna promote",
        kernel_ir::idl::telemetry::ScreenId::PromotePlan,
        "tty",
    )
    .unwrap();
    assert_parity("lasagna-promote.unsigned.tty", &rendered);
}

// ---------------------------------------------------------------------------
// lasagna-demote.cascade.tty — cascading revocation plan
// ---------------------------------------------------------------------------

#[test]
fn demote_cascade_matches_fixture() {
    let impact =
        |unit: &str, kind: UnitKind, from: &str, to: &str, impact_text: &str, approval: &str| {
            kernel_ir::idl::reports::CascadeImpactRow {
                unit: UnitId(unit.into()),
                kind,
                from_phase: ph(from),
                to_label: to.to_string(),
                impact: impact_text.to_string(),
                approval_label: approval.to_string(),
            }
        };
    let blocker = dg(
        "MISSING_CRYPTO_SIGNATURE", Severity::Error, 2, PipelineLayer::L6,
        "domains/identity/manifest.yaml", 1, 1, None, None, None,
        "Re-run with `--sign` matching `.lasagna/allowed_signers`.", Vec::new(),
    )
    .with_message(
        "Transitive revocation impacts 4 `Signed` P4 dependents (`apps.api`, `apps.admin`, `apps.worker`, `ledger`)."
    );

    let report = kernel_ir::idl::reports::DemoteReport {
        trace_id: trace([0x9f, 0x8a, 0x1e, 0x09]),
        elapsed_ms: 54,
        unit: UnitId("identity".into()),
        from_phase: ph("P4"),
        to_phase: ph("P2"),
        soft: true,
        cascade: true,
        denied: true,
        approval_label: "Signed (max(P4, P2) + 4 cascaded P4 dependents)".into(),
        impact_rows: vec![
            impact(
                "identity",
                UnitKind::Domain,
                "P4",
                "P2",
                "apps/* prod mounts REVOKED",
                "Signed (P4)",
            ),
            impact(
                "apps.api",
                UnitKind::App,
                "P4",
                "hold",
                "prod mount BLOCKED (upstream < P4)",
                "Signed (P4 cascade)",
            ),
            impact(
                "apps.admin",
                UnitKind::App,
                "P4",
                "hold",
                "prod mount BLOCKED (upstream < P4)",
                "Signed (P4 cascade)",
            ),
            impact(
                "apps.worker",
                UnitKind::App,
                "P4",
                "hold",
                "prod mount BLOCKED (upstream < P4)",
                "Signed (P4 cascade)",
            ),
            impact(
                "ledger",
                UnitKind::Domain,
                "P4",
                "hold",
                "upstream floor P4 broken",
                "Signed (P4 cascade)",
            ),
            impact(
                "payment",
                UnitKind::Domain,
                "P3",
                "hold",
                "upstream floor P3 broken",
                "Auto (P3)",
            ),
            impact(
                "payouts",
                UnitKind::Domain,
                "P3",
                "hold",
                "upstream floor P3 broken",
                "Auto (P3)",
            ),
            impact(
                "fraud-eval",
                UnitKind::Domain,
                "P3",
                "hold",
                "upstream floor P3 broken",
                "Auto (P3)",
            ),
            impact(
                "billing",
                UnitKind::Domain,
                "P2",
                "P2",
                "allow_fake_fallback: true (restored)",
                "Auto",
            ),
            impact(
                "settlement",
                UnitKind::Domain,
                "P2",
                "P2",
                "allow_fake_fallback: true (restored)",
                "Auto",
            ),
            impact(
                "tax-engine",
                UnitKind::Domain,
                "P2",
                "P2",
                "allow_fake_fallback: true (restored)",
                "Auto",
            ),
        ],
        blockers: vec![blocker],
        reason: "BREAKING_DRIFT".into(),
        pre_restore_diff_hash: Some("blake3:7c91e3a4b019882f (captured for AuditEvent)".into()),
        exit_code: 2,
        next_actions: cmd(&[(
            "demote",
            &[
                "lasagna",
                "demote",
                "identity",
                "P2",
                "--soft",
                "--cascade",
                "--reason",
                "BREAKING_DRIFT",
                "--sign",
            ],
        )]),
    };

    let rendered = JsonlTelemetrySink::render_screen_output(
        &ScreenPayload::Demote(&report),
        "lasagna demote",
        kernel_ir::idl::telemetry::ScreenId::DemotePlan,
        "tty",
    )
    .unwrap();
    assert_parity("lasagna-demote.cascade.tty", &rendered);
}

// ---------------------------------------------------------------------------
// lasagna-sweep.tty — containment sweep receipt
// ---------------------------------------------------------------------------

fn sweep_row(
    violation: kernel_ir::idl::reports::SweepViolationKind,
    path: &str,
    hash: &str,
    disposition: &str,
    count: u32,
) -> kernel_ir::idl::reports::SweepArtifactRow {
    kernel_ir::idl::reports::SweepArtifactRow {
        violation,
        path: path.to_string(),
        pre_blake3_short: hash.to_string(),
        disposition: disposition.to_string(),
        count,
    }
}

#[test]
fn sweep_receipt_matches_fixture() {
    use kernel_ir::idl::reports::SweepViolationKind as K;
    let rows = vec![
        sweep_row(
            K::LegacyExpansion,
            "legacy/billing_shim.rs",
            "55f19a0e",
            "moved → quarantine/",
            1,
        ),
        sweep_row(
            K::LegacyExpansion,
            "legacy/quick_patch.rs",
            "77a1d4f0",
            "moved → quarantine/",
            1,
        ),
        sweep_row(
            K::LegacyExpansion,
            "legacy/v1_bridge_tmp.rs",
            "12b8e0a1",
            "moved → quarantine/",
            1,
        ),
        sweep_row(
            K::LegacyExpansion,
            "legacy/README_hack.md",
            "901c4d2e",
            "moved → quarantine/",
            1,
        ),
        sweep_row(
            K::OutOfScope,
            "domains/billing/flow/*.rs (5 files)",
            "8a1f..c902",
            "stashed → restored HEAD",
            5,
        ),
        sweep_row(
            K::OutOfScope,
            "domains/ledger/core/*.rs (3 files)",
            "4c20..11a8",
            "stashed → restored HEAD",
            3,
        ),
        sweep_row(
            K::OutOfScope,
            "apps/api/routes/debug_bypass.rs",
            "3e91a0b4",
            "moved → quarantine/",
            1,
        ),
        sweep_row(
            K::AutoPurgeStem,
            "domains/payment/core/ledger_v2.rs",
            "d94c1182",
            "moved → quarantine/",
            1,
        ),
        sweep_row(
            K::AutoPurgeStem,
            "domains/payment/core/refund_copy.rs",
            "61a0e9f3",
            "moved → quarantine/",
            1,
        ),
        sweep_row(
            K::AutoPurgeStem,
            "domains/payment/adapters/pg_old.rs",
            "02d4b8c1",
            "moved → quarantine/",
            1,
        ),
        sweep_row(
            K::AutoPurgeStem,
            "domains/payment/flow/scratch.rs",
            "b771c309",
            "moved → quarantine/",
            1,
        ),
        sweep_row(
            K::AutoPurgeStem,
            "domains/payment/**/*.bak (4 files)",
            "e410..99a1",
            "moved → quarantine/",
            4,
        ),
    ];
    let report = kernel_ir::idl::reports::SweepReport {
        trace_id: trace([0x9f, 0x8a, 0x1c, 0x06]),
        elapsed_ms: 28,
        scope: ExecutionScope::Domain {
            target: "payment".to_string(),
        },
        non_destructive: true,
        base_sha: "9a4f1c2".to_string(),
        quarantine_id: "q_20261123_9f2a".to_string(),
        quarantine_dir: PathBuf::from(".lasagna/quarantine/q_20261123_9f2a/"),
        tamper_detected: false,
        total_artifacts: 21,
        total_bytes: 11673,
        rows,
        post_sweep_warning: Some(
            "Containment restored; unit `payment@P3` still holds dirty/failing L3–L4 state."
                .to_string(),
        ),
        exit_code: 0,
        next_actions: cmd(&[
            ("check", &["lasagna", "check", "--scope", "payment"]),
            (
                "restore",
                &["lasagna", "sweep", "--restore", "q_20261123_9f2a"],
            ),
        ]),
    };

    let rendered = JsonlTelemetrySink::render_screen_output(
        &ScreenPayload::Sweep(&report),
        "lasagna sweep",
        kernel_ir::idl::telemetry::ScreenId::SweepReceipt,
        "tty",
    )
    .unwrap();
    assert_parity("lasagna-sweep.tty", &rendered);
}

// ---------------------------------------------------------------------------
// lasagna-sweep.tamper.tty — hard-lock tamper revert
// ---------------------------------------------------------------------------

#[test]
fn sweep_tamper_matches_fixture() {
    use kernel_ir::idl::reports::SweepViolationKind as K;
    let rows = vec![
        sweep_row(
            K::HardLockTamper,
            "lasagna.yaml",
            "f03b9a12",
            "stashed → restored HEAD",
            1,
        ),
        sweep_row(
            K::HardLockTamper,
            "lasagna.lock",
            "c912a804",
            "stashed → restored HEAD",
            1,
        ),
        sweep_row(
            K::HardLockTamper,
            "domains/payment/manifest.yaml",
            "18c4e209",
            "stashed → restored HEAD",
            1,
        ),
        sweep_row(
            K::HardLockTamper,
            "domains/payment/AGENT.md",
            "9e01b442",
            "stashed → restored HEAD",
            1,
        ),
        sweep_row(
            K::HardLockTamper,
            ".lasagna/baseline.json",
            "44d19f07",
            "stashed → restored HEAD",
            1,
        ),
        sweep_row(
            K::LegacyExpansion,
            "legacy/billing_bridge.rs",
            "77a1d4f0",
            "quarantined → removed",
            1,
        ),
        sweep_row(
            K::OutOfScope,
            "domains/billing/core/*.rs (5 files)",
            "a81f..0e31",
            "stashed → restored HEAD",
            5,
        ),
        sweep_row(
            K::AutoPurgeStem,
            "domains/payment/core/*_v2.rs (3 files)",
            "d120..99a1",
            "quarantined → removed",
            3,
        ),
    ];
    let report = kernel_ir::idl::reports::SweepReport {
        trace_id: trace([0x9f, 0x8a, 0x1d, 0x13]),
        elapsed_ms: 24,
        scope: ExecutionScope::Domain {
            target: "payment".to_string(),
        },
        non_destructive: true,
        base_sha: "9a4f1c2".to_string(),
        quarantine_id: "q_20261123_9f2b".to_string(),
        quarantine_dir: PathBuf::from(".lasagna/quarantine/q_20261123_9f2b"),
        tamper_detected: true,
        total_artifacts: 14,
        total_bytes: 11673,
        rows,
        post_sweep_warning: None,
        exit_code: 6,
        next_actions: cmd(&[("check", &["lasagna", "check", "--scope", "payment"])]),
    };

    let rendered = JsonlTelemetrySink::render_screen_output(
        &ScreenPayload::Sweep(&report),
        "lasagna sweep",
        kernel_ir::idl::telemetry::ScreenId::SweepReceipt,
        "tty",
    )
    .unwrap();
    assert_parity("lasagna-sweep.tamper.tty", &rendered);
}

// ---------------------------------------------------------------------------
// lasagna-contract-diff.tty — pre-ship contract evolution
// ---------------------------------------------------------------------------

#[test]
fn contract_diff_matches_fixture() {
    let diffs = vec![
        kernel_ir::idl::reports::ContractDiffEntry {
            status_tag: "PRE_SHIP_UPDATE".into(),
            file: PathBuf::from("contracts/billing/idl/types.rs"),
            line: 14,
            col: 1,
            target_label: "BRANCH_MUTABLE".into(),
            summary: "`normalized_sig_hash` mutated on `reserve_invoice`:".into(),
            diff_lines: vec![
                "- fn reserve_invoice(&self, acct: AccountId, amt: MoneyMinor) -> Result<InvoiceId, BillingErr>;".into(),
                "+ fn reserve_invoice(&self, acct: AccountId, amt: MoneyMinor, key: IdempotencyKey) -> Result<...>;".into(),
            ],
            note: "Pre-ship mutation permitted. Update branch consumer call-sites and verify via L4.".into(),
        },
        kernel_ir::idl::reports::ContractDiffEntry {
            status_tag: "ADDITIVE".into(),
            file: PathBuf::from("contracts/billing/idl/types.rs"),
            line: 28,
            col: 1,
            target_label: "NON_BREAKING".into(),
            summary: "Added `ExportedSymbol`: `pub struct CreditNoteId(pub Uuid);`".into(),
            diff_lines: Vec::new(),
            note: "Permitted under `AdditiveContractOnly` with `--allow-contract-change`.".into(),
        },
    ];
    let consumers = vec![
        kernel_ir::idl::reports::ConsumerBlastRow {
            consumer: UnitId("payment".into()),
            kind: UnitKind::Domain,
            phase: ph("P3"),
            pinned_abi: Some("2a71d0e8".into()),
            live_abi: "9c4410f3".into(),
            status: "~ PRE_SHIP_WAIVED (L4_VERIFY)".into(),
        },
        kernel_ir::idl::reports::ConsumerBlastRow {
            consumer: UnitId("billing".into()),
            kind: UnitKind::Domain,
            phase: ph("P2"),
            pinned_abi: Some("9c4410f3".into()),
            live_abi: "9c4410f3".into(),
            status: "✓ NOMINAL".into(),
        },
    ];
    let report = kernel_ir::idl::reports::ContractDiffReport {
        trace_id: trace([0x9f, 0x8a, 0x1c, 0x05]),
        elapsed_ms: 31,
        offline: true,
        base_ref: "HEAD~1".into(),
        target: kernel_ir::idl::workspace::ContractId("contracts.billing".into()),
        target_phase: ph("P2"),
        topology_mode: "domain_federated".into(),
        blast_count: 2,
        max_dependents: Some(8),
        old_abi_hash: "2a71d0e8".into(),
        new_abi_hash: "9c4410f3".into(),
        published_anchor: None,
        transitive_deps: vec![kernel_ir::idl::reports::TransitiveContractDep {
            contract_id: kernel_ir::idl::workspace::ContractId("contracts.identity".into()),
            abi_hash: "8f3c91a0".into(),
            status: "unchanged".into(),
        }],
        violations: Vec::new(),
        diffs,
        consumers,
        page: kernel_ir::idl::telemetry::PaginationState::PageLimit {
            page: 1,
            limit: 50,
            total_pages: 1,
            total_items: 2,
            bypassed: false,
            bypass_reason: None,
            next_argv: None,
        },
        exit_code: 0,
        next_actions: cmd(&[("check", &["lasagna", "check"])]),
    };

    let rendered = JsonlTelemetrySink::render_screen_output(
        &ScreenPayload::ContractDiff(&report),
        "lasagna contract",
        kernel_ir::idl::telemetry::ScreenId::ContractDiffReport,
        "tty",
    )
    .unwrap();
    assert_parity("lasagna-contract-diff.tty", &rendered);
}

// ---------------------------------------------------------------------------
// lasagna-contract-diff.blast.tty — blast radius violations
// ---------------------------------------------------------------------------

#[test]
fn contract_diff_blast_matches_fixture() {
    let violation = |rule: &str,
                     exit: u8,
                     layer: PipelineLayer,
                     file: &str,
                     message: &str,
                     fix: &str,
                     snippet: Option<&str>| {
        dg(
            rule,
            Severity::Error,
            exit,
            layer,
            file,
            1,
            1,
            None,
            None,
            snippet,
            fix,
            Vec::new(),
        )
        .with_message(message)
    };
    let violations = vec![
        violation("CONTRACT_BLAST_RADIUS_EXCEEDED", 2, PipelineLayer::L3, "contracts/identity/manifest.yaml",
                  "18 consumers > `domain_federated` cap (`max_dependents: 8`)",
                  "Split contract or switch `topology_mode: hub_and_spoke` (additive-only across 3 minor tags).",
                  None),
        violation("CONTRACT_DRIFT_DETECTED", 2, PipelineLayer::L3, "contracts/identity/idl/types.rs",
                  "3 breaking AST diffs on Locked P4 contract",
                  "Revert breaking edits and `lasagna contract add identity-v2`, or `demote --cascade`.",
                  Some("contracts/identity/idl/types.rs:22:1  removed ExportedSymbol `pub struct SessionToken(pub String)`\ncontracts/identity/idl/types.rs:41:1  mutated `normalized_sig_hash`: `verify_session` (+1 arg)\ncontracts/identity/idl/types.rs:68:1  changed error union `AuthErr` (dropped `TokenRevoked`)")),
        violation("DIAMOND_PARITY_CONFLICT + ABI_PIN_MISMATCH", 3, PipelineLayer::L3, "apps/api/Cargo.toml",
                  "14/18 consumers stale across 4 hashes",
                  "",
                  Some("apps/api/Cargo.toml + apps/admin/Cargo.toml disagree on pinned ABI for `contracts.identity`.")),
    ];
    let mut consumers: Vec<kernel_ir::idl::reports::ConsumerBlastRow> = vec![
        (
            "apps.api",
            UnitKind::App,
            "P4",
            Some("8f3c91a0"),
            "✗ DIAMOND_CONFLICT + ABI_PIN_MISMATCH",
        ),
        (
            "apps.admin",
            UnitKind::App,
            "P4",
            Some("2a71d0e8"),
            "✗ DIAMOND_CONFLICT + ABI_PIN_MISMATCH",
        ),
        (
            "apps.worker",
            UnitKind::App,
            "P3",
            Some("8f3c91a0"),
            "! ABI_PIN_MISMATCH",
        ),
        (
            "ledger",
            UnitKind::Domain,
            "P4",
            Some("8f3c91a0"),
            "! ABI_PIN_MISMATCH (Locked P4 broken!)",
        ),
        (
            "payment",
            UnitKind::Domain,
            "P3",
            Some("8f3c91a0"),
            "! ABI_PIN_MISMATCH",
        ),
        (
            "payouts",
            UnitKind::Domain,
            "P3",
            Some("8f3c91a0"),
            "! ABI_PIN_MISMATCH",
        ),
        (
            "fraud-eval",
            UnitKind::Domain,
            "P3",
            Some("4b11c0e2"),
            "! ABI_PIN_MISMATCH",
        ),
        (
            "billing",
            UnitKind::Domain,
            "P2",
            Some("2a71d0e8"),
            "! ABI_PIN_MISMATCH",
        ),
        (
            "settlement",
            UnitKind::Domain,
            "P2",
            Some("2a71d0e8"),
            "! ABI_PIN_MISMATCH",
        ),
        (
            "tax-engine",
            UnitKind::Domain,
            "P2",
            Some("4b11c0e2"),
            "! ABI_PIN_MISMATCH",
        ),
        (
            "recon",
            UnitKind::Domain,
            "P1",
            None,
            "! UNPINNED_DEPENDENCY",
        ),
        (
            "identity",
            UnitKind::Domain,
            "P4",
            Some("9c4410f3"),
            "✓ LIVE (owner)",
        ),
    ]
    .into_iter()
    .map(
        |(consumer, kind, phase, pinned, status)| kernel_ir::idl::reports::ConsumerBlastRow {
            consumer: UnitId(consumer.into()),
            kind,
            phase: ph(phase),
            pinned_abi: pinned.map(str::to_string),
            live_abi: "9c4410f3".into(),
            status: status.into(),
        },
    )
    .collect();
    for i in 0..6 {
        consumers.push(kernel_ir::idl::reports::ConsumerBlastRow {
            consumer: UnitId(format!("hidden{i}")),
            kind: UnitKind::Domain,
            phase: ph("P2"),
            pinned_abi: Some("2a71d0e8".into()),
            live_abi: "9c4410f3".into(),
            status: "! ABI_PIN_MISMATCH".into(),
        });
    }

    let report = kernel_ir::idl::reports::ContractDiffReport {
        trace_id: trace([0x9f, 0x8a, 0x1e, 0x08]),
        elapsed_ms: 41,
        offline: false,
        base_ref: "main".into(),
        target: kernel_ir::idl::workspace::ContractId("contracts.identity".into()),
        target_phase: ph("P4"),
        topology_mode: "domain_federated".into(),
        blast_count: 18,
        max_dependents: Some(8),
        old_abi_hash: "8f3c91a0".into(),
        new_abi_hash: "9c4410f3".into(),
        published_anchor: None,
        transitive_deps: Vec::new(),
        violations,
        diffs: vec![
            kernel_ir::idl::reports::ContractDiffEntry {
                status_tag: "REMOVED".into(),
                file: PathBuf::from("contracts/identity/idl/types.rs"),
                line: 22,
                col: 1,
                target_label: "BREAKING".into(),
                summary: String::new(),
                diff_lines: vec![],
                note: String::new(),
            },
            kernel_ir::idl::reports::ContractDiffEntry {
                status_tag: "MUTATED".into(),
                file: PathBuf::from("contracts/identity/idl/types.rs"),
                line: 41,
                col: 1,
                target_label: "BREAKING".into(),
                summary: String::new(),
                diff_lines: vec![],
                note: String::new(),
            },
            kernel_ir::idl::reports::ContractDiffEntry {
                status_tag: "ERROR_UNION".into(),
                file: PathBuf::from("contracts/identity/idl/types.rs"),
                line: 68,
                col: 1,
                target_label: "BREAKING".into(),
                summary: String::new(),
                diff_lines: vec![],
                note: String::new(),
            },
        ],
        consumers,
        page: kernel_ir::idl::telemetry::PaginationState::PageLimit {
            page: 1,
            limit: 12,
            total_pages: 2,
            total_items: 18,
            bypassed: false,
            bypass_reason: None,
            next_argv: None,
        },
        exit_code: 2,
        next_actions: cmd(&[(
            "demote",
            &[
                "lasagna",
                "demote",
                "identity",
                "P2",
                "--soft",
                "--cascade",
                "--reason",
                "BREAKING_DRIFT",
                "--sign",
            ],
        )]),
    };

    let rendered = JsonlTelemetrySink::render_screen_output(
        &ScreenPayload::ContractDiff(&report),
        "lasagna contract",
        kernel_ir::idl::telemetry::ScreenId::ContractDiffReport,
        "tty",
    )
    .unwrap();
    assert_parity("lasagna-contract-diff.blast.tty", &rendered);
}

// ---------------------------------------------------------------------------
// lasagna-codegen.fail.tty — codegen parity mismatch
// ---------------------------------------------------------------------------

#[test]
fn codegen_fail_matches_fixture() {
    let violations = vec![
        (
            "contracts/billing/gen/billing.pb.rs",
            42,
            1,
            "CODEGEN_PARITY_MISMATCH",
            "manual `pub amount: f64` != `int64 amount_minor`",
        ),
        (
            "contracts/billing/gen/billing.pb.rs",
            89,
            5,
            "CODEGEN_PARITY_MISMATCH",
            "hand-added `#[serde(alias = \"amt\")]`",
        ),
        (
            "contracts/billing/gen/events.pb.rs",
            19,
            1,
            "CODEGEN_PARITY_MISMATCH",
            "stale generated artifact (missing `CreditNoteId`)",
        ),
        (
            "contracts/billing/idl/billing.proto",
            1,
            1,
            "CODEGEN_WRITE_BOUNDARY",
            "plugin wrote outside `contracts/*/gen/**`",
        ),
        (
            "contracts/billing/gen/orphan_gen.rs",
            1,
            1,
            "CODEGEN_STALE_ARTIFACT",
            "file absent from clean temp-dir `codegen` output",
        ),
    ]
    .into_iter()
    .map(
        |(file, line, col, rule, detail)| kernel_ir::idl::reports::CodegenViolationRow {
            file: PathBuf::from(file),
            line,
            col,
            rule_id: rule.to_string(),
            detail: detail.to_string(),
        },
    )
    .collect();

    let report = kernel_ir::idl::reports::CodegenReport {
        trace_id: trace([0x9f, 0x8a, 0x1e, 0x0b]),
        elapsed_ms: 92,
        target: kernel_ir::idl::workspace::ContractId("contracts.billing".into()),
        strict: true,
        idl_kind: "proto".into(),
        idl_blake3: "6f1a09c2".into(),
        gen_blake3: "3b8e4110".into(),
        parity_ok: false,
        violations,
        fix_hint: Some(
            "Discard manual edits in `contracts/billing/gen/**` and regenerate cleanly.".into(),
        ),
        exit_code: 1,
        next_actions: cmd(&[
            ("codegen", &["lasagna", "contract", "codegen", "billing"]),
            ("sweep", &["lasagna", "sweep"]),
        ]),
    };

    let rendered = JsonlTelemetrySink::render_screen_output(
        &ScreenPayload::Codegen(&report),
        "lasagna contract",
        kernel_ir::idl::telemetry::ScreenId::ContractCodegenReport,
        "tty",
    )
    .unwrap();
    assert_parity("lasagna-codegen.fail.tty", &rendered);
}

// ---------------------------------------------------------------------------
// lasagna-init.frame2.tty — transactional init receipt
// ---------------------------------------------------------------------------

#[test]
fn init_receipt_matches_fixture() {
    let clusters = vec![
        (
            "CORE_IMPURE_IO",
            418,
            "crates/billing",
            "downgraded P4 -> P2 (blocks P3 cert)",
        ),
        (
            "CROSS_DOMAIN_IMPORT",
            291,
            "crates/orders",
            "ratcheted in baseline; blocks P4 cutover",
        ),
        (
            "TOKEN_CAP (>4200 BPE)",
            164,
            "crates/tax",
            "22 files over cap (peak: 9,840 BPE)",
        ),
        (
            "NO_UNBOUNDED_QUERIES",
            149,
            "crates/reports",
            "SELECT * / missing LIMIT",
        ),
        (
            "ZERO_DEAD_EXPORTS",
            138,
            "crates/auth",
            "blocks P4 reachability gate",
        ),
        (
            "OTHER (slop/aliases/stems)",
            124,
            "crates/common",
            "banned stem `common` quarantined@legacy",
        ),
    ]
    .into_iter()
    .map(
        |(cluster, count, worst, impact)| kernel_ir::idl::reports::InitBaselineCluster {
            cluster: cluster.to_string(),
            count,
            worst_unit: worst.to_string(),
            impact: impact.to_string(),
        },
    )
    .collect();
    let mut posture = BTreeMap::new();
    for (phase, count) in [("P0", 2), ("P1", 2), ("P2", 4), ("P3", 3), ("P4", 2)] {
        posture.insert(ph(phase), count);
    }

    let report = kernel_ir::idl::reports::InitReport {
        trace_id: trace([0x9f, 0x8a, 0x1e, 0x01]),
        elapsed_ms: 412,
        preset_ref: "sdd-5#7f8c91a".into(),
        flags_summary: None,
        brownfield_loc: 24800,
        detected_lang: "Rust (Cargo)".into(),
        harness_count: 1,
        aborted: false,
        low_mass_warning: false,
        commit_steps: vec![
            "Pinned sdd-5#7f8c91a + 4 langs → lasagna.lock | Wrote lasagna.yaml (38 lines)".into(),
            "Adopted 11 crates (P4:2 P3:3 P2:4 P1:2) · Scaffolded 2 P0 domains (payouts, ledger)".into(),
            "Baselined 1,284 pre-existing violations → .lasagna/baseline.json (FROZEN on P3+ units)".into(),
            "Froze 2 legacy roots (src/legacy-core/**, src/v1-monolith/** · 18.4k LOC unprincipled)".into(),
            "Synced fenced AGENTS.md (384/400 BPE) + REPO_MAP.md (blake3: 8c19e04a)".into(),
        ],
        rollback_steps: Vec::new(),
        baseline_clusters: clusters,
        failures: vec![dg(
            "BASELINE_DEBT_PRESSURE", Severity::Warning, 0, PipelineLayer::L0,
            "crates/billing", 1, 1, None, None, None, "", Vec::new(),
        ).with_message("`crates/billing` + `crates/orders` cannot promote until baselined debt -> 0.")],
        layer_health: layer_health("P P W W P S P"),
        phase_posture: posture,
        legacy_dirs: 2,
        legacy_loc: 18400,
        baseline_total: 1284,
        baseline_frozen: 412,
        repro_command: Some(
            "lasagna init --preset sdd-5 --lang rust --unit-root \"crates/*\" --allow \"docs/**,.github/**\" --legacy \"src/legacy-core/**,src/v1-monolith/**\" --adopt \"crates/auth:P4,crates/billing:P2\" --domain payouts,ledger --yes".into(),
        ),
        exit_code: 0,
        next_actions: cmd(&[
            ("ctx", &["lasagna", "ctx", "billing"]),
            ("check", &["lasagna", "check"]),
        ]),
    };

    let rendered = JsonlTelemetrySink::render_screen_output(
        &ScreenPayload::Init(&report),
        "lasagna init",
        kernel_ir::idl::telemetry::ScreenId::InitReceipt,
        "tty",
    )
    .unwrap();
    assert_parity("lasagna-init.frame2.tty", &rendered);
}

// ---------------------------------------------------------------------------
// lasagna-init.fail.tty — aborted init with rollback
// ---------------------------------------------------------------------------

#[test]
fn init_fail_matches_fixture() {
    let failure = |category: &str,
                   rule: &str,
                   loc: &str,
                   span: Option<(u32, u32)>,
                   message: &str,
                   fix: &str| {
        let mut d = dg(
            rule,
            Severity::Error,
            1,
            PipelineLayer::L1,
            loc,
            1,
            1,
            None,
            None,
            None,
            fix,
            Vec::new(),
        )
        .with_message(message)
        .with_category(category);
        d.span = span.map(|(line, col)| LineColSpan {
            start_line: line,
            start_col: col,
            end_line: line,
            end_col: col,
        });
        d
    };
    let report = kernel_ir::idl::reports::InitReport {
        trace_id: trace([0x9f, 0x8a, 0x1e, 0x07]),
        elapsed_ms: 14,
        preset_ref: String::new(),
        flags_summary: Some("--preset sdd-5 --domain utils --yes".into()),
        brownfield_loc: 3420,
        detected_lang: "Rust (Cargo)".into(),
        harness_count: 1,
        aborted: true,
        low_mass_warning: true,
        commit_steps: Vec::new(),
        rollback_steps: vec![
            "Purged staging dir `.lasagna/tmp/init/`".into(),
            "Zero files written (`lasagna.yaml`, `lasagna.lock`, `.lasagna/baseline.json` untouched)".into(),
        ],
        baseline_clusters: Vec::new(),
        failures: vec![
            failure("TOPOLOGY", "BANNED_DOMAIN_STEM", "--domain utils", None,
                    "Unit ID `utils` matches `topology.banned_stems`; entire batch aborted.",
                    "Replace `utils` with a bounded business context name (e.g. `ledger`, `payouts`)."),
            failure("YAML_STRICT", "ANCHOR_ALIAS_FORBIDDEN", "domains/billing/manifest.yaml", Some((8, 12)),
                    "Existing manifest contains YAML anchor/alias (`&defaults` / `*defaults`) or unknown field.",
                    "Inline keys explicitly (`yaml_strict.reject_anchors_aliases: true`)."),
        ],
        layer_health: layer_health("F F F F F F F"),
        phase_posture: BTreeMap::new(),
        legacy_dirs: 0,
        legacy_loc: 0,
        baseline_total: 0,
        baseline_frozen: 0,
        repro_command: None,
        exit_code: 1,
        next_actions: cmd(&[("init", &["lasagna", "init", "--preset", "lean-4", "--domain", "ledger"])]),
    };

    let rendered = JsonlTelemetrySink::render_screen_output(
        &ScreenPayload::Init(&report),
        "lasagna init",
        kernel_ir::idl::telemetry::ScreenId::InitReceipt,
        "tty",
    )
    .unwrap();
    assert_parity("lasagna-init.fail.tty", &rendered);
}

// ---------------------------------------------------------------------------
// lasagna-plugin.doctor.fail.tty — plugin verification faults
// ---------------------------------------------------------------------------

#[test]
fn plugin_doctor_matches_fixture() {
    let row = |id: &str, runtime: &str, passed: bool, diagnostic: &str| {
        kernel_ir::idl::reports::PluginHealthRow {
            id: id.to_string(),
            runtime: runtime.to_string(),
            passed,
            diagnostic: diagnostic.to_string(),
        }
    };
    let rows = vec![
        row("sdd-5", "preset", true, "sha256: b4c5d6e7... verified"),
        row(
            "lang-rust",
            "builtin",
            true,
            "abi: 1.0.0 · tree-sitter-rust static",
        ),
        row(
            "rule-sql-lint",
            "stdio",
            false,
            "LOCKFILE_SHA_MISMATCH (locked e3b0c442 != cached 4f1c9a08)",
        ),
        row(
            "cmd-openapi-gen",
            "stdio",
            false,
            "SANDBOX_SIGKILL_TIMEOUT (>10,000ms) · missing /usr/local/bin/spectral",
        ),
        row(
            "rule-custom-ast",
            "stdio",
            false,
            "MUTABLE_SOURCE_URI (`github:acme/rules#main`)",
        ),
        row(
            "codegen-proto",
            "stdio",
            false,
            "ABI_VERSION_MISMATCH (plugin 0.9.0 != kernel 1.0.0)",
        ),
        row(
            "sync-cursor",
            "stdio",
            false,
            "CAPABILITY_DENIED (requested `net: true` + `fs_write: [\"**\"]`)",
        ),
    ];
    let fault =
        |rule: &str, exit: u8, layer: PipelineLayer, loc: &str, unit: Option<&str>, fix: &str| {
            dg(
                rule,
                Severity::Error,
                exit,
                layer,
                loc,
                11,
                5,
                unit,
                None,
                None,
                fix,
                Vec::new(),
            )
            .without_span()
        };
    let faults = vec![
        fault(
            "LOCKFILE_SHA_MISMATCH",
            7,
            PipelineLayer::L0,
            "lasagna.lock:11:5",
            Some("rule-sql-lint"),
            "`lasagna plugin fetch --frozen`",
        ),
        fault(
            "SANDBOX_SIGKILL_TIMEOUT",
            7,
            PipelineLayer::L3,
            "cmd-openapi-gen (stdio)",
            None,
            "install `/usr/local/bin/spectral`",
        ),
        fault(
            "MUTABLE_SOURCE_URI",
            7,
            PipelineLayer::L0,
            "lasagna.yaml",
            Some("rule-custom-ast"),
            "pin 40-char SHA `#d670112...`",
        ),
        fault(
            "ABI_VERSION_MISMATCH",
            7,
            PipelineLayer::L0,
            "codegen-proto (stdio)",
            None,
            "upgrade plugin to ABI `1.x`",
        ),
        fault(
            "CAPABILITY_DENIED",
            7,
            PipelineLayer::L0,
            "sync-cursor (lasagna.lock:42)",
            None,
            "deny `net:true` / scope `fs_write`",
        ),
    ];
    let report = kernel_ir::idl::reports::PluginDoctorReport {
        trace_id: trace([0x9f, 0x8a, 0x1e, 0x04]),
        elapsed_ms: 10041,
        lockfile: PathBuf::from("lasagna.lock"),
        abi_version: "1.0.0".into(),
        offline: true,
        stdio_timeout_ms: 10000,
        env_scrub_count: 5,
        rows,
        faults,
        exit_code: 7,
        next_actions: cmd(&[("fetch", &["lasagna", "plugin", "fetch", "--frozen"])]),
    };

    let rendered = JsonlTelemetrySink::render_screen_output(
        &ScreenPayload::PluginDoctor(&report),
        "lasagna plugin",
        kernel_ir::idl::telemetry::ScreenId::PluginListDoctor,
        "tty",
    )
    .unwrap();
    assert_parity("lasagna-plugin.doctor.fail.tty", &rendered);
}
