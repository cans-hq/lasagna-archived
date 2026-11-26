//! Fixture-parity TTY screen renderers (`docs/examples/screens/*.tty`).
//!
//! Every renderer here reproduces the screen registry's frozen grammar:
//! 92-column `═` rules, the six-zone `check` anatomy, the glyph table
//! (`✓ ✗ · ! ✔ ~ ──▶`), aligned table columns, cluster drill-downs, and the
//! boxed `EXIT` state footer with executable next actions.
//!
//! Purity contract: no fs/net/env/clock access, no panics, byte-deterministic
//! output for a given report value.

use kernel_ir::idl::reports::{
    ActionReceiptReport, CheckReport, CheckUnitDetail, CodegenReport, ContextPackReport,
    ContractDiffEntry, ContractDiffReport, DemoteReport, DiagnosticCluster, InitReport,
    PluginDoctorReport, PromoteReport, ScreenPayload, SweepReport,
};
use kernel_ir::idl::telemetry::{
    AgentAction, Diagnostic, ExecutionScope, FooterStatus, LayerStatus, PaginationState, PinStatus,
    PipelineLayer, Severity, UnitPhaseStatus, UnitSummary,
};
use kernel_ir::idl::workspace::UnitKind;

use super::footer::status_for_exit_code;

/// Frozen screen width: the `═` rules in every golden fixture are 92 columns.
pub(crate) const SCREEN_WIDTH: usize = 92;

/// Dense-screen row cap for the cross-phase coupling table.
const COUPLING_ROWS: usize = 6;

// ---------------------------------------------------------------------------
// Shared screen primitives
// ---------------------------------------------------------------------------

/// The full-width horizontal rule (`═` × 92).
pub(crate) fn rule_line() -> String {
    "═".repeat(SCREEN_WIDTH)
}

/// Frozen layer glyph grammar: `✓` pass · `✗` fail · `·` skip · `!` warn.
fn layer_glyph(status: LayerStatus) -> char {
    match status {
        LayerStatus::Pass => '✓',
        LayerStatus::Fail => '✗',
        LayerStatus::Skip => '·',
        LayerStatus::Warn => '!',
    }
}

/// `L1✓ … L6✓` transition-gate strip (the check screens own the L0 stage).
fn layer_strip_l1(health: &[LayerStatus; 7]) -> String {
    let mut s = String::new();
    for (i, status) in health.iter().enumerate().skip(1) {
        if !s.is_empty() {
            s.push(' ');
        }
        s.push_str(&format!("L{i}{}", layer_glyph(*status)));
    }
    s
}

/// `L0✓ L1✗ … L6!` engine strip.
fn layer_strip(health: &[LayerStatus; 7]) -> String {
    let mut s = String::new();
    for (i, status) in health.iter().enumerate() {
        if i > 0 {
            s.push(' ');
        }
        s.push_str(&format!("L{i}{}", layer_glyph(*status)));
    }
    s
}

/// Thousands grouping: `1284` → `1,284`.
fn group_thousands(value: u64) -> String {
    let raw = value.to_string();
    let mut out = String::with_capacity(raw.len() + raw.len() / 3);
    let len = raw.len();
    for (i, ch) in raw.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Rounded percentage share (used/budget) for the ctx budget header.
fn pct_of(used: u32, budget: u32) -> u32 {
    match budget {
        0 => 0,
        budget => (u64::from(used) * 100 + u64::from(budget) / 2) as u32 / budget,
    }
}

/// Compact mass label: `24_800` → `24.8k`.
fn k_label(value: u64) -> String {
    if value < 1000 {
        return value.to_string();
    }
    format!("{:.1}k", value as f64 / 1000.0)
}

fn scope_label(scope: &ExecutionScope) -> String {
    match scope {
        ExecutionScope::Global => "global".to_string(),
        ExecutionScope::Wave { target } => format!("wave:{target}"),
        ExecutionScope::Domain { target } => format!("scope: {target}"),
        ExecutionScope::App { target } => format!("app:{target}"),
    }
}

fn unit_kind_label(kind: UnitKind) -> &'static str {
    match kind {
        UnitKind::Domain => "domain",
        UnitKind::Kernel => "kernel",
        UnitKind::Plugin => "plugin",
        UnitKind::Contract => "contract",
        UnitKind::App => "app",
        UnitKind::Frontend => "frontend",
        UnitKind::Platform => "platform",
        UnitKind::Package => "package",
        UnitKind::Infra => "infra",
    }
}

fn phase_status_word(status: kernel_ir::idl::telemetry::PhaseStatus) -> &'static str {
    match status {
        kernel_ir::idl::telemetry::PhaseStatus::Complete => "COMPLETE",
        kernel_ir::idl::telemetry::PhaseStatus::Incomplete => "BLOCKED",
        kernel_ir::idl::telemetry::PhaseStatus::DriftWarn => "DRIFT!",
    }
}

fn footer_status_word(status: FooterStatus) -> &'static str {
    match status {
        FooterStatus::Pass => "pass",
        FooterStatus::PhaseIncomplete => "phase_incomplete",
        FooterStatus::GateBlocked => "gate_blocked",
        FooterStatus::ScopeViolation => "scope_violation",
        FooterStatus::ContainmentFault => "containment_fault",
        FooterStatus::InternalFault => "internal_fault",
        FooterStatus::TokenCapBreached => "token_cap_breached",
        FooterStatus::CompilerFault => "compiler_fault",
        FooterStatus::BreakingContractDrift => "breaking_contract_drift",
    }
}

/// Format a backticked next-action argv (`lasagna check --page 2`).
fn action_cmd(action: &AgentAction) -> String {
    format!("`{}`", action.argv.join(" "))
}

/// `Next: `a` | `b`` from a footer's next actions.
fn next_actions_clause(actions: &[AgentAction]) -> String {
    if actions.is_empty() {
        return String::new();
    }
    let cmds: Vec<String> = actions.iter().map(action_cmd).collect();
    format!(" · Next: {}", cmds.join(" | "))
}

/// The boxed EXIT state footer: rule, ` EXIT <code> · <reason> · Next: …`, rule.
fn exit_box(exit_code: u8, reason: &str, actions: &[AgentAction]) -> Vec<String> {
    vec![
        rule_line(),
        format!(
            " EXIT {exit_code} · {reason}{}",
            next_actions_clause(actions)
        ),
        rule_line(),
    ]
}

/// Hex helpers shared with the envelope renderers.
const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

pub(crate) fn hex_id(bytes: &[u8; 16]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(HEX_DIGITS[(b >> 4) as usize] as char);
        s.push(HEX_DIGITS[(b & 0x0f) as usize] as char);
    }
    s
}

/// Dense-screen hash form: full hashes collapse to their first 8 hex digits
/// (`2a71d0e8`), short/absent hashes pass through (`--`).
fn short_hash(hash: Option<&str>) -> String {
    match hash {
        None => "--".to_string(),
        Some(h) if h.len() > 12 => h[..8].to_string(),
        Some(h) => h.to_string(),
    }
}

pub(crate) fn trace_short(bytes: &[u8; 16]) -> String {
    let mut s = String::with_capacity(8);
    for b in &bytes[..4] {
        s.push(HEX_DIGITS[(b >> 4) as usize] as char);
        s.push(HEX_DIGITS[(b & 0x0f) as usize] as char);
    }
    s
}

fn severity_char(severity: Severity) -> char {
    match severity {
        Severity::Error => 'E',
        Severity::Warning => 'W',
        Severity::Info => 'I',
    }
}

fn layer_name(layer: PipelineLayer) -> &'static str {
    match layer {
        PipelineLayer::L0 => "L0",
        PipelineLayer::L1 => "L1",
        PipelineLayer::L2 => "L2",
        PipelineLayer::L3 => "L3",
        PipelineLayer::L4 => "L4",
        PipelineLayer::L5 => "L5",
        PipelineLayer::L6 => "L6",
    }
}

/// Exit-precedence rank: lower rank wins (`7 > 6 > 3 > 2 > 1 > 5 > 4 > 0`).
fn exit_precedence_rank(exit_code: u8) -> u8 {
    match exit_code {
        7 => 0,
        6 => 1,
        3 => 2,
        2 => 3,
        1 => 4,
        5 => 5,
        4 => 6,
        0 => 7,
        _ => 8,
    }
}

fn phase_rank_of(phase: &str) -> u8 {
    phase.trim_start_matches('P').parse::<u8>().unwrap_or(0)
}

/// `file:line:col` from a diagnostic (span when present).
fn diagnostic_location(diag: &Diagnostic) -> String {
    let mut loc = diag.file.display().to_string();
    if let Some(span) = &diag.span {
        loc.push_str(&format!(":{}:{}", span.start_line, span.start_col));
    }
    loc
}

/// `unit@P3` / `unit` / `P3` / `-` from a diagnostic's owner fields.
fn unit_phase_of(diag: &Diagnostic) -> String {
    match (&diag.unit, &diag.phase) {
        (Some(unit), Some(phase)) => format!("{unit}@{}", phase.0),
        (Some(unit), None) => unit.clone(),
        (None, Some(phase)) => phase.0.clone(),
        (None, None) => "-".to_string(),
    }
}

// ---------------------------------------------------------------------------
// check.global / check.scoped — the six-zone anatomy (screens README §2)
// ---------------------------------------------------------------------------

/// Distinct exit classes among the page's diagnostics.
fn exit_classes(items: &[Diagnostic]) -> Vec<u8> {
    let mut classes: Vec<u8> = items.iter().map(|d| d.exit_code).collect();
    classes.sort_unstable();
    classes.dedup();
    classes
}

/// Collision-matrix posture: `--no-fail-fast` run with ≥ 2 colliding exit
/// classes renders the precedence matrix instead of clustered violations.
fn collision_mode(report: &CheckReport) -> bool {
    report.no_fail_fast && exit_classes(&report.diagnostics_page.items).len() >= 2
}

fn errors_total(report: &CheckReport) -> u32 {
    if report.errors_total == 0 && report.warnings_total == 0 {
        // Legacy reports without totals: fall back to the visible page.
        report
            .diagnostics_page
            .items
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .count() as u32
    } else {
        report.errors_total
    }
}

fn warnings_total(report: &CheckReport) -> u32 {
    if report.errors_total == 0 && report.warnings_total == 0 {
        report
            .diagnostics_page
            .items
            .iter()
            .filter(|d| d.severity == Severity::Warning)
            .count() as u32
    } else {
        report.warnings_total
    }
}

fn summary_or(report: &CheckReport) -> UnitSummary {
    report.unit_summary.clone().unwrap_or(UnitSummary {
        total: report.units.len() as u32,
        failing: report
            .units
            .iter()
            .filter(|u| u.errors.unwrap_or(0) > 0)
            .count() as u32,
        drifting: report
            .units
            .iter()
            .filter(|u| u.errors.unwrap_or(0) == 0 && u.warnings.unwrap_or(0) > 0)
            .count() as u32,
        nominal_hidden: 0,
    })
}

/// Render the `check` TTY screen (global, wave, and scoped postures).
pub fn render_check_screen(report: &CheckReport) -> String {
    let scoped = matches!(report.scope, ExecutionScope::Domain { .. });
    let collision = collision_mode(report);
    let mut lines: Vec<String> = Vec::new();

    // Zone 1 — telemetry header box.
    let total_pages = report.diagnostics_page.total_pages.max(1);
    let scope_word = if report.no_fail_fast && matches!(report.scope, ExecutionScope::Global) {
        "scope: global".to_string()
    } else {
        scope_label(&report.scope)
    };
    let mut header = format!("LASAGNA CHECK · {scope_word}");
    if let (Some(git_ref), Some(git_sha)) = (&report.git_ref, &report.git_sha) {
        header.push_str(&format!(" · {git_ref} @ {git_sha}"));
    }
    if report.offline {
        header.push_str(" · offline");
    }
    if report.no_fail_fast {
        header.push_str(" · --no-fail-fast");
    }
    header.push_str(&format!(" · {}ms", report.elapsed_ms));
    if let Some(pct) = report.cache_hit_pct {
        header.push_str(&format!(" ({pct:.0}% cache)"));
    }
    if !collision {
        header.push_str(&format!(
            " · p{}/{}",
            report.diagnostics_page.page.max(1),
            total_pages
        ));
    }
    let engine = if collision {
        format!(
            "engine: {} · {}/7 exit classes triggered · trace: {}",
            layer_strip(&report.layer_health),
            exit_classes(&report.diagnostics_page.items).len(),
            trace_short(&report.trace_id)
        )
    } else {
        format!(
            "engine: {} · {}E {}W ({}/{} shown) · trace: {}",
            layer_strip(&report.layer_health),
            errors_total(report),
            warnings_total(report),
            report.diagnostics_page.items.len(),
            report.diagnostics_page.total_diagnostics,
            trace_short(&report.trace_id)
        )
    };
    lines.push(rule_line());
    lines.push(format!(" {header}"));
    lines.push(format!(" {engine}"));
    lines.push(rule_line());
    lines.push(String::new());

    // Zone 2 — phase posture strip.
    if scoped {
        lines.push(scoped_posture_line(report));
    } else {
        lines.push(posture_line(report));
    }
    lines.push(String::new());

    // Zone 3 — non-nominal unit table (global/wave only).
    if !scoped {
        let section = unit_table_lines(report);
        if !section.is_empty() {
            lines.extend(section);
            lines.push(String::new());
        }
    }

    // Zone 4 — cross-phase couplings & quarantines (global/wave only).
    if !scoped {
        let section = coupling_lines(report);
        if !section.is_empty() {
            lines.extend(section);
            lines.push(String::new());
        }
    }

    // Zone 5 — clustered diagnostics or the precedence collision matrix.
    let diagnostics = if collision {
        precedence_matrix_lines(report)
    } else {
        cluster_lines(report)
    };
    if !diagnostics.is_empty() {
        lines.extend(diagnostics);
        lines.push(String::new());
    }

    // Zone 6 — hygiene, budgets & debt pressure (global scope only: wave,
    // scoped, and collision postures stay dense per the screen registry).
    if !collision && matches!(report.scope, ExecutionScope::Global) {
        let section = hygiene_lines(report);
        if !section.is_empty() {
            lines.extend(section);
            lines.push(String::new());
        }
    }

    // State footer box.
    lines.extend(exit_box(
        report.exit_code,
        &check_exit_reason(report),
        &report.footer.next_actions,
    ));
    lines.join("\n")
}

/// POSTURE strip: unit census, phase counts, FAIL/DRIFT/OK, debt, wave label.
fn posture_line(report: &CheckReport) -> String {
    let summary = summary_or(report);
    let total: u32 = if summary.total > 0 {
        summary.total
    } else {
        report.phase_posture.values().sum()
    };
    let posture: Vec<String> = report
        .phase_posture
        .iter()
        .map(|(phase, count)| format!("{}:{}", phase.0, count))
        .collect();
    let ok = total.saturating_sub(summary.failing + summary.drifting);
    let mut line = format!(
        "POSTURE ({} units: {} | FAIL:{} DRIFT:{} OK:{}",
        total,
        posture.join(" "),
        summary.failing,
        summary.drifting,
        ok
    );
    if report.hygiene.baseline_debt_count > 0 {
        let frozen = if report
            .hygiene_ext
            .as_ref()
            .is_some_and(|ext| ext.frozen_baseline_count > 0)
        {
            "frozen@P3+"
        } else {
            "frozen"
        };
        line.push_str(&format!(
            " | DEBT:{} {frozen}",
            group_thousands(u64::from(report.hygiene.baseline_debt_count))
        ));
    }
    if let Some(wave) = &report.wave_label {
        line.push_str(&format!(" | WAVE: {wave}"));
    }
    line.push(')');
    line
}

/// Scoped posture line: single-target census.
fn scoped_posture_line(report: &CheckReport) -> String {
    let target = match &report.scope {
        ExecutionScope::Domain { target } | ExecutionScope::App { target } => target.clone(),
        _ => "global".to_string(),
    };
    let status_word = if report.exit_code == 0 {
        "COMPLETE"
    } else {
        "INCOMPLETE"
    };
    let badges = report
        .unit_details
        .first()
        .map(|d| d.layer_badges.join(" "))
        .unwrap_or_default();
    let kind = report
        .units
        .first()
        .map(|u| unit_kind_label(u.kind))
        .unwrap_or("domain");
    let phase = report
        .units
        .first()
        .map(|u| u.current_phase.0.clone())
        .unwrap_or_else(|| "P0".to_string());
    let bpe = report.unit_details.first().map(|d| d.bpe_pct).unwrap_or(0);
    format!(
        "POSTURE: {target} ({kind} · {phase} · {status_word} · {}E/{}W{} | BPE:{bpe}%)",
        errors_total(report),
        warnings_total(report),
        if badges.is_empty() {
            String::new()
        } else {
            format!(" | {badges}")
        }
    )
}

/// NON-NOMINAL / PRESSURE unit table with aligned columns.
fn unit_table_lines(report: &CheckReport) -> Vec<String> {
    if report.units.is_empty() {
        return Vec::new();
    }
    let summary = summary_or(report);
    let wave = report.wave_label.is_some();
    let layers_head = if wave { "LAYERS" } else { "LAYERS (F/C/P/A)" };
    let title = if report.exit_code == 0 {
        format!(
            "PRESSURE UNITS ({} units w/ warnings, fakes, or >=80% BPE · {} clean units collapsed; --all)",
            report.units.len(),
            summary.nominal_hidden
        )
    } else if summary.drifting > 0 {
        format!(
            "NON-NOMINAL UNITS ({} failing / {} drifting · {} nominal collapsed; {})",
            summary.failing,
            summary.drifting,
            summary.nominal_hidden,
            if wave {
                "--all"
            } else {
                "pass --all to expand"
            }
        )
    } else {
        format!(
            "NON-NOMINAL UNITS ({} failing · {} nominal collapsed; {})",
            summary.failing,
            summary.nominal_hidden,
            if wave {
                "--all"
            } else {
                "pass --all to expand"
            }
        )
    };
    let header = format!(
        "  {:<19}{:<9}{:<4}{:<11}{:<8}{:<18}{:<10}{:<6}{:<5}{}",
        "UNIT", "KIND", "PH", "STATE", "E/W", layers_head, "STUB(A/X)", "BPE%", "DRT", "LOCK"
    );
    let mut lines = vec![title, header];
    for (i, unit) in report.units.iter().enumerate() {
        lines.push(unit_row(unit, report.unit_details.get(i)));
    }
    if report.units_hidden_count > 0 {
        if wave {
            let wave_range = report
                .wave_label
                .as_deref()
                .and_then(|label| label.split(' ').next())
                .map(|range| range.replace('-', "/"))
                .unwrap_or_else(|| "wave".to_string());
            lines.push(format!(
                "  [+{} more failing {wave_range} units]",
                report.units_hidden_count
            ));
        } else {
            lines.push(format!(
                "  [+{} more non-nominal units · `lasagna check --units-page {}`]",
                report.units_hidden_count,
                report.units_page.saturating_add(1)
            ));
        }
    }
    lines
}

/// One aligned unit table row.
fn unit_row(unit: &UnitPhaseStatus, detail: Option<&CheckUnitDetail>) -> String {
    let layers = detail
        .map(|d| d.layer_badges.join(" "))
        .unwrap_or_else(|| "--".to_string());
    let stub_cell = match (unit.stubs_allowed, unit.stubs_illegal) {
        (None, None) => "--".to_string(),
        (allowed, illegal) => format!("{}/{}", allowed.unwrap_or(0), illegal.unwrap_or(0)),
    };
    let bpe = detail
        .map(|d| format!("{}%", d.bpe_pct))
        .unwrap_or_else(|| "--".to_string());
    let drt = detail
        .map(|d| d.dirty_files.to_string())
        .unwrap_or_else(|| "--".to_string());
    let lock = detail
        .map(|d| d.lock_badge.clone())
        .unwrap_or_else(|| "baseline-open".to_string());
    format!(
        "  {:<19}{:<9}{:<4}{:<11}{:<8}{:<18}{:<10}{:<6}{:<5}{}",
        unit.unit.0,
        unit_kind_label(unit.kind),
        unit.current_phase.0,
        phase_status_word(unit.phase_status),
        format!(
            "{}/{}",
            unit.errors.unwrap_or(0),
            unit.warnings.unwrap_or(0)
        ),
        layers,
        stub_cell,
        bpe,
        drt,
        lock
    )
}

/// CROSS-PHASE COUPLINGS & QUARANTINES zone (degraded / fake-bound edges only).
fn coupling_lines(report: &CheckReport) -> Vec<String> {
    let degraded: Vec<&kernel_ir::idl::telemetry::CrossPhaseCoupling> = report
        .cross_phase_edges
        .iter()
        .filter(|edge| edge.pin_status == PinStatus::Mismatch || edge.fake_adapter.is_some())
        .collect();
    if degraded.is_empty() {
        return Vec::new();
    }
    let fakes = degraded.iter().filter(|e| e.fake_adapter.is_some()).count();
    let drift = degraded.len() - fakes;
    let total = if report.total_couplings_count > 0 {
        report.total_couplings_count
    } else {
        report.cross_phase_edges.len() as u32
    };
    let title = if report.exit_code == 0 {
        format!("ACTIVE QUARANTINES & BASELINE FRICTION ({fakes} fakes · {drift} ABI drift)")
    } else {
        format!(
            "CROSS-PHASE COUPLINGS & QUARANTINES ({} degraded / {} total)",
            degraded.len(),
            total
        )
    };
    let mut lines = vec![title];
    for edge in degraded.iter().take(COUPLING_ROWS) {
        lines.push(coupling_row(edge));
    }
    let hidden = degraded.len().saturating_sub(COUPLING_ROWS);
    if hidden > 0 {
        lines.push(format!(
            "  [+{hidden} more degraded edges · `lasagna contract diff --base main`]"
        ));
    }
    lines
}

/// One coupling row: `! consumer@P3 ──▶ contracts.billing@P2 ABI_PIN_MISMATCH (…)`.
fn coupling_row(edge: &kernel_ir::idl::telemetry::CrossPhaseCoupling) -> String {
    let consumer = format!("{}@{}", edge.consumer.0, edge.consumer_phase.0);
    let dependency = format!("{}@{}", edge.dependency.0, edge.dependency_phase.0);
    let clause = if let Some(note) = &edge.note {
        note.clone()
    } else if edge.fake_adapter.is_some() {
        let path = edge
            .fake_adapter
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let drops = edge
            .fake_drops_at
            .as_deref()
            .map(|phase| format!("drops@{phase}"))
            .unwrap_or_else(|| "—".to_string());
        format!("FAKE: {path:<30} ({drops})")
    } else {
        let pinned = short_hash(edge.pinned_abi_hash.as_deref());
        let live = short_hash(edge.live_abi_hash.as_deref());
        let mut clause = format!("ABI_PIN_MISMATCH ({pinned} != {live})");
        if phase_rank_of(&edge.consumer_phase.0) > phase_rank_of(&edge.dependency_phase.0) {
            clause.push_str(&format!(" + UPSTREAM<{}", edge.consumer_phase.0));
        }
        clause
    };
    let marker = if edge.fake_adapter.is_some() {
        '~'
    } else {
        '!'
    };
    format!("  {marker} {consumer:<14}──▶ {dependency:<23}{clause}")
}

/// Clustered violations zone (or the non-blocking warnings variant).
fn cluster_lines(report: &CheckReport) -> Vec<String> {
    if report.clusters.is_empty() {
        return Vec::new();
    }
    let warnings_only = report.exit_code == 0;
    let page = report.diagnostics_page.page.max(1);
    let total_pages = report.diagnostics_page.total_pages.max(1);
    let title = if warnings_only {
        format!(
            "NON-BLOCKING WARNINGS & EXPIRING SUPPRESSIONS ({}W · Page {}/{})",
            warnings_total(report),
            page,
            total_pages
        )
    } else if matches!(report.scope, ExecutionScope::Domain { .. }) {
        format!(
            "CLUSTERED VIOLATIONS (Exit Precedence 7>6>3>2>1>5>4 · {} of {} shown)",
            report.diagnostics_page.items.len(),
            report.diagnostics_page.total_diagnostics
        )
    } else {
        format!(
            "CLUSTERED VIOLATIONS (Exit Precedence 7>6>3>2>1>5>4 · Page {}/{} · {} of {} shown)",
            page,
            total_pages,
            report.diagnostics_page.items.len(),
            report.diagnostics_page.total_diagnostics
        )
    };
    let mut lines = vec![title];
    if !warnings_only {
        lines.push(String::new());
    }
    for (i, cluster) in report.clusters.iter().enumerate() {
        if i > 0 {
            lines.push(String::new());
        }
        lines.extend(cluster_block(cluster, i + 1));
    }
    lines
}

/// One cluster: header, sample rows, drill-down tail.
fn cluster_block(cluster: &DiagnosticCluster, index: usize) -> Vec<String> {
    let sev = cluster
        .samples
        .first()
        .map(|d| severity_char(d.severity))
        .unwrap_or('E');
    let qualifier = cluster.qualifier.clone().unwrap_or_else(|| {
        if cluster.unit_count > 1 {
            format!("hits across {} units", cluster.unit_count)
        } else {
            "hits".to_string()
        }
    });
    let sev_tag = if cluster
        .samples
        .first()
        .is_some_and(|d| d.severity == Severity::Warning)
    {
        format!("{sev}")
    } else {
        format!("{sev}{}", cluster.exit_code)
    };
    let mut header = format!(
        "  [{index}] {sev_tag}/{} · {} ({} {qualifier})",
        layer_name(cluster.pipeline_layer),
        cluster.rule_id,
        cluster.total_hits
    );
    if !cluster.fix_hint.is_empty() {
        header.push_str(&format!(" · fix: {}", cluster.fix_hint));
    }
    let unit_width = cluster
        .samples
        .iter()
        .map(|d| unit_phase_of(d).len())
        .max()
        .map(|longest| longest.saturating_add(2).max(15))
        .unwrap_or(15);
    let mut lines = vec![header];
    for sample in &cluster.samples {
        lines.push(sample_line(sample, unit_width));
    }
    let hidden = cluster
        .total_hits
        .saturating_sub(cluster.samples.len() as u32);
    if hidden > 0 && cluster.samples.len() >= 2 {
        let mut tail = format!("[+{hidden} more");
        if let Some(sample) = cluster.samples.first() {
            let drill: Vec<String> = sample.actions.iter().map(action_cmd).collect();
            if !drill.is_empty() {
                tail.push_str(&format!(" · {}", drill.join(" | ")));
            }
        }
        tail.push(']');
        lines.push(format!("      {tail}"));
    }
    lines
}

/// One clustered sample row: `path:line:col  unit@phase  evidence`. The
/// unit cell is at least 15 columns and stretches to the cluster's longest
/// unit id + 2 so long ids keep the evidence column aligned.
fn sample_line(diag: &Diagnostic, unit_width: usize) -> String {
    let loc = diagnostic_location(diag);
    let unit_phase = unit_phase_of(diag);
    let evidence = diag.snippet.clone().unwrap_or_else(|| diag.message.clone());
    if loc.len() >= 44 {
        // Overflowing locations keep a 3-space gap and a tight unit cell.
        format!("      {loc}   {unit_phase}  {evidence}")
    } else {
        format!("      {loc:<44}{unit_phase:<unit_width$}{evidence}")
    }
}

/// PRECEDENCE COLLISION MATRIX zone (`--no-fail-fast` multi-class failures).
fn precedence_matrix_lines(report: &CheckReport) -> Vec<String> {
    let over: Vec<String> = report
        .precedence_over
        .iter()
        .map(|c| c.to_string())
        .collect();
    let over_title = over.join(", ");
    let winner = report
        .precedence_winner
        .map(|w| w.to_string())
        .unwrap_or_else(|| report.exit_code.to_string());
    let mut lines = vec![format!(
        "PRECEDENCE COLLISION MATRIX (Winner: E{winner} over [{over_title}])"
    )];
    // One numbered entry per colliding exit class in precedence order
    // (7 > 6 > 3 > 2 > 1 > 5 > 4 > 0).
    let mut items: Vec<&Diagnostic> = report.diagnostics_page.items.iter().collect();
    items.sort_by_key(|d| exit_precedence_rank(d.exit_code));
    let mut seen: Vec<u8> = Vec::new();
    let mut index = 0;
    for diag in items {
        if seen.contains(&diag.exit_code) {
            continue;
        }
        seen.push(diag.exit_code);
        index += 1;
        lines.push(format!(
            "  {index}. [{}{}/{} · {}]",
            severity_char(diag.severity),
            diag.exit_code,
            layer_name(diag.pipeline_layer),
            diag.rule_id
        ));
        lines.push(format!(
            "     {} ({})",
            diagnostic_location(diag),
            diag.unit.clone().unwrap_or_else(|| "global".to_string())
        ));
        if !diag.message.is_empty() {
            lines.push(format!("     {}", diag.message));
        }
        if !diag.agent_fix_hint.is_empty() {
            lines.push(format!("     fix: {}", diag.agent_fix_hint));
        }
        lines.push(String::new());
    }
    lines.pop();
    lines
}

/// HYGIENE, BUDGETS & DEBT PRESSURE zone.
fn hygiene_lines(report: &CheckReport) -> Vec<String> {
    let h = &report.hygiene;
    let mut lines = vec!["HYGIENE, BUDGETS & DEBT PRESSURE".to_string()];
    if report.exit_code == 0 {
        // Nominal posture: budget/debt/legacy view.
        if h.baseline_debt_count > 0 {
            let frozen = report
                .hygiene_ext
                .as_ref()
                .map(|ext| ext.frozen_baseline_count)
                .unwrap_or(0);
            lines.push(format!(
                "  Baseline Debt : {} ratcheted ({} frozen@P3+ · `lasagna check --prune-baseline --reason ...`)",
                group_thousands(u64::from(h.baseline_debt_count)),
                group_thousands(u64::from(frozen))
            ));
        }
        if let Some(ext) = &report.hygiene_ext {
            if !ext.legacy_roots.is_empty() {
                let roots: Vec<String> = ext.legacy_roots.iter().map(|r| r.glob.clone()).collect();
                let loc: u32 = ext.legacy_roots.iter().map(|r| r.loc).sum();
                lines.push(format!(
                    "  Legacy Freeze : {} dirs ({} · {} LOC unprincipled)",
                    ext.legacy_roots.len(),
                    roots.join(", "),
                    k_label(u64::from(loc))
                ));
            }
        }
        lines.push(format!(
            "  Dirty/Scope   : {} dirty files · {} scope violations · {} hard-lock violations",
            h.dirty_files_count, h.scope_violations, h.hard_lock_violations
        ));
    } else {
        if !h.token_warn_files.is_empty() {
            let mut peaks: Vec<&kernel_ir::idl::telemetry::TokenWarnEntry> =
                h.token_warn_files.iter().collect();
            peaks.sort_by_key(|f| std::cmp::Reverse(f.tokens));
            let top: Vec<String> = peaks
                .iter()
                .take(2)
                .map(|f| {
                    let pct = f
                        .tokens
                        .checked_mul(100)
                        .and_then(|t| t.checked_div(f.cap))
                        .unwrap_or(0);
                    format!("{} {}/{} [{}%]", f.file.display(), f.tokens, f.cap, pct)
                })
                .collect();
            lines.push(format!(
                "  BPE Hot (>80%): {} files (peak: {})",
                h.token_warn_files.len(),
                top.join(", ")
            ));
        }
        if !h.active_pragmas.is_empty() || h.baseline_debt_count > 0 {
            let mut line = format!("  Pragmas       : {} active", h.active_pragmas.len());
            if let Some(ext) = &report.hygiene_ext {
                line.push_str(&format!(
                    " ({} EXPIRED, {} non-suppressible violations)",
                    ext.expired_pragmas_count, ext.non_suppressible_pragmas_count
                ));
            }
            if h.baseline_debt_count > 0 {
                let frozen = if h.is_baseline_frozen {
                    "FROZEN@P3+"
                } else {
                    "ratcheted"
                };
                let frozen_count = report
                    .hygiene_ext
                    .as_ref()
                    .map(|ext| ext.frozen_baseline_count)
                    .unwrap_or(0);
                line.push_str(&format!(
                    " | Baseline Debt: {} ({frozen}: {})",
                    group_thousands(u64::from(h.baseline_debt_count)),
                    group_thousands(u64::from(frozen_count))
                ));
            }
            lines.push(line);
        }
        let mut line = format!(
            "  Dirty/Scope   : {} dirty files · {} scope leaks · {} hard-lock warnings",
            h.dirty_files_count, h.scope_violations, h.hard_lock_violations
        );
        if let Some(stopped) = report.fail_fast_stopped_at {
            let next = match stopped {
                PipelineLayer::L0 => "L1–L6",
                PipelineLayer::L1 => "L2–L6",
                PipelineLayer::L2 => "L3–L6",
                PipelineLayer::L3 => "L4/L5",
                PipelineLayer::L4 => "L5/L6",
                PipelineLayer::L5 => "L6",
                PipelineLayer::L6 => "—",
            };
            line.push_str(&format!(
                " · {next} skipped (fail-fast @ {})",
                layer_name(stopped)
            ));
        }
        lines.push(line);
    }
    lines
}

/// Derived EXIT reason for the check state footer.
fn check_exit_reason(report: &CheckReport) -> String {
    if let Some(label) = &report.footer.status_label {
        return label.clone();
    }
    let errors = errors_total(report);
    let warnings = warnings_total(report);
    if collision_mode(report) {
        let over: Vec<String> = report
            .precedence_over
            .iter()
            .map(|c| c.to_string())
            .collect();
        let winner = report
            .precedence_winner
            .map(|w| w.to_string())
            .unwrap_or_else(|| report.exit_code.to_string());
        return format!("Precedence Winner E{winner} over [{}]", over.join(","));
    }
    if report.exit_code == 0 {
        return format!(
            "Current Phases Nominal ({}W, {} baselined debt)",
            warnings,
            group_thousands(u64::from(report.hygiene.baseline_debt_count))
        );
    }
    if matches!(report.scope, ExecutionScope::Domain { .. }) {
        let target = match &report.scope {
            ExecutionScope::Domain { target } => target.clone(),
            _ => String::new(),
        };
        let phase = report
            .units
            .first()
            .map(|u| u.current_phase.0.clone())
            .unwrap_or_else(|| "P0".to_string());
        return format!(
            "{target}@{phase} Blocked ({errors}E/{warnings}W in {} clusters)",
            report.clusters.len()
        );
    }
    let summary = summary_or(report);
    format!(
        "{errors}E/{warnings}W across {} units (p{}/{})",
        summary.failing + summary.drifting,
        report.diagnostics_page.page.max(1),
        report.diagnostics_page.total_pages.max(1)
    )
}

// ---------------------------------------------------------------------------
// ctx.pack
// ---------------------------------------------------------------------------

pub fn render_ctx_screen(r: &ContextPackReport) -> String {
    let mut lines: Vec<String> = Vec::new();
    let overflow = r.tokens_budget > 0 && r.tokens_used > r.tokens_budget;
    let pct = pct_of(r.tokens_used, r.tokens_budget);
    let hot = r.tokens_budget > 0 && pct >= 80;
    let budget_word = if overflow {
        format!("{pct}% OVERFLOW")
    } else if hot {
        format!("{pct}% HOT")
    } else if r.tokens_budget > 0 {
        format!("{pct}%")
    } else {
        String::new()
    };
    let header = format!(
        "LASAGNA CTX · {} · phase: {} · tier: {} · {}ms",
        scope_label(&r.scope),
        r.phase.0,
        r.tier_trace,
        r.elapsed_ms
    );
    let budget = format!(
        "budget: {} / {} BPE ({budget_word}) · compile-check: {}{} · chunk: {}/{} · trace: {}",
        group_thousands(u64::from(r.tokens_used)),
        group_thousands(u64::from(r.tokens_budget)),
        if r.compile_check_passed {
            "PASS"
        } else {
            "FAIL"
        },
        if r.compile_check_detail.is_empty() {
            String::new()
        } else {
            format!("({})", r.compile_check_detail)
        },
        r.chunk_index,
        r.total_chunks,
        trace_short(&r.trace_id)
    );
    lines.push(rule_line());
    lines.push(format!(" {header}"));
    lines.push(format!(" {budget}"));
    lines.push(rule_line());
    lines.push(String::new());

    // Containment & write boundary.
    lines.push("CONTAINMENT & WRITE BOUNDARY".to_string());
    lines.push(format!("  WRITABLE NOW : {}", join_dash(&r.writable_now)));
    lines.push(format!("  LOCKED       : {}", join_dash(&r.locked)));
    lines.push(format!("  EXCLUDED     : {}", join_dash(&r.excluded)));
    lines.push(String::new());

    // Packed slice inventory (skipped on the empty overflow slice).
    if !r.files.is_empty() {
        lines.push(format!(
            "PACKED SLICE INVENTORY ({} files total · {} in chunk {}/{} · {} deferred in chunks {}–{})",
            r.total_files,
            r.files.len(),
            r.chunk_index,
            r.total_chunks,
            r.total_files.saturating_sub(r.files.len() as u32),
            r.chunk_index.saturating_add(1),
            r.total_chunks
        ));
        lines.push(format!(
            "  {:<6}{:<46}{:<10}{:<12}{}",
            "TIER", "FILE", "MODE", "BPE", "STATUS / DIAGNOSTIC"
        ));
        for f in &r.files {
            let bpe = match f.cap {
                // Small budgets render wide (`540 / 600`), packed ones dense
                // (`4,032/4,200`).
                Some(cap) if f.tokens < 1000 => {
                    format!("{} / {}", group_thousands(u64::from(f.tokens)), cap)
                }
                Some(cap) => format!(
                    "{}/{}",
                    group_thousands(u64::from(f.tokens)),
                    group_thousands(u64::from(cap))
                ),
                None => group_thousands(u64::from(f.tokens)),
            };
            let path_len = f.path.display().to_string().chars().count();
            let file_mode = if path_len >= 46 {
                format!("{} {}", f.path.display(), f.mode)
            } else {
                format!("{:<46}{}", f.path.display(), f.mode)
            };
            lines.push(format!(
                "  {:<6}{:<56}{:<12}{}",
                f.tier, file_mode, bpe, f.status
            ));
        }
    }
    lines.push(String::new());

    // Tier sections with packed file bodies.
    let mut tier_order: Vec<String> = Vec::new();
    if r.files.is_empty() {
        return finish_ctx(lines, r);
    }
    let _ = &tier_order;
    for f in &r.files {
        if !tier_order.contains(&f.tier) {
            tier_order.push(f.tier.clone());
        }
    }
    for tier in &tier_order {
        let label = tier_section_label(tier);
        let head = format!("── [TIER {label}] ");
        lines.push(format!(
            "{head}{}",
            "─".repeat(SCREEN_WIDTH.saturating_sub(head.chars().count()))
        ));
        for f in r.files.iter().filter(|f| &f.tier == tier) {
            let Some(body) = &f.snippet else { continue };
            let mut body_lines = body.lines();
            if let Some(first) = body_lines.next() {
                lines.push(format!("▶ {}{first}", f.path.display()));
            }
            for body_line in body_lines {
                lines.push(format!(" {body_line}"));
            }
        }
        lines.push(String::new());
    }

    finish_ctx(lines, r)
}

/// ctx tail: deferred slice, overflow narrative, and the chunk/EXIT footer.
fn finish_ctx(lines: Vec<String>, r: &ContextPackReport) -> String {
    let mut lines = lines;
    let deferred_tokens: u32 = r.deferred.iter().map(|d| d.tokens).sum();
    if !r.deferred.is_empty() {
        let head = format!(
            "── DEFERRED IN CHUNKS {}–{} ({} files · {} BPE) ",
            r.chunk_index.saturating_add(1),
            r.total_chunks,
            r.total_files.saturating_sub(r.files.len() as u32),
            group_thousands(u64::from(deferred_tokens))
        );
        lines.push(format!(
            "{head}{}",
            "─".repeat(SCREEN_WIDTH.saturating_sub(head.chars().count()))
        ));
        let entries: Vec<String> = r
            .deferred
            .iter()
            .map(|d| {
                format!(
                    "{} ({})",
                    d.path.display(),
                    group_thousands(u64::from(d.tokens))
                )
            })
            .collect();
        lines.push(format!("  {}", entries.join(" · ")));
        lines.push(String::new());
    }

    // Overflow narrative (numbered remediation paragraphs).
    if let Some(remediation) = &r.overflow_remediation {
        lines.push("CONTEXT PACKING FAILURE (overflow_action: error · EXIT 4)".to_string());
        let mut index = 0;
        for paragraph in remediation.split("\n\n") {
            index += 1;
            for (i, line) in paragraph.lines().enumerate() {
                if i == 0 {
                    lines.push(format!("  {index}. {line}"));
                } else {
                    lines.push(format!("     {line}"));
                }
            }
        }
        lines.push(String::new());
    }

    // Chunk footer: chunk progress on success, EXIT box on overflow.
    if r.exit_code != 0 {
        let over = r.tokens_used.saturating_sub(r.tokens_budget);
        lines.extend(exit_box(
            r.exit_code,
            &format!(
                "Task Slice Budget Overflow (+{} BPE)",
                group_thousands(u64::from(over))
            ),
            &r.next_actions,
        ));
    } else {
        lines.push(rule_line());
        lines.push(format!(
            " CHUNK {}/{} · {}/{} BPE{}",
            r.chunk_index,
            r.total_chunks,
            group_thousands(u64::from(r.tokens_used)),
            group_thousands(u64::from(r.tokens_budget)),
            next_actions_clause(&r.next_actions)
        ));
        lines.push(rule_line());
    }
    lines.join("\n")
}

fn tier_section_label(tier: &str) -> String {
    match tier {
        "T2" => "2 · CONTROL & CONTRACTS (sigs)".to_string(),
        "T3" => "3 · TARGET SLICE (annotated inline faults)".to_string(),
        other => other.to_string(),
    }
}

fn join_dash(parts: &[String]) -> String {
    if parts.is_empty() {
        "-".to_string()
    } else {
        parts.join(", ")
    }
}

// ---------------------------------------------------------------------------
// promote
// ---------------------------------------------------------------------------

pub fn render_promote_screen(r: &PromoteReport) -> String {
    let mut lines: Vec<String> = Vec::new();
    let denied = r.exit_code != 0;
    let mut header = format!(
        "LASAGNA PROMOTE · unit: {} · {} ──▶ {}",
        r.unit.0, r.from_phase.0, r.to_phase.0
    );
    if denied {
        header.push_str(" · DENIED");
    } else {
        header.push_str(&format!(" · approval: {}", approval_word(r.approval)));
        if let Some(verifier) = &r.verifier_label {
            header.push_str(&format!(" ({verifier})"));
        }
    }
    if r.dry_run {
        header.push_str(" · dry-run");
    }
    header.push_str(&format!(" · {}ms", group_thousands(r.elapsed_ms)));
    let mut gate = format!("gate: {}", layer_strip_l1(&r.layer_health));
    if r.strict {
        gate.push_str(" (strict)");
    }
    if r.verifier_label.is_some() {
        // The verified gate names the frozen policy file (ARCH §9.2).
        gate.push_str(" · verifier: allowed_signers");
    } else {
        gate.push_str(&format!(" · approval: {}", approval_word(r.approval)));
    }
    gate.push_str(&format!(" · trace: {}", trace_short(&r.trace_id)));
    lines.push(rule_line());
    lines.push(format!(" {header}"));
    lines.push(format!(" {gate}"));
    lines.push(rule_line());
    lines.push(String::new());

    if !denied {
        // Success posture: transition plan, mutability shift, commit ledger.
        lines.push(format!(
            "TRANSITION PLAN & GATE CHECKLIST ({} ──▶ {})",
            r.from_phase.0, r.to_phase.0
        ));
        for g in &r.gates {
            lines.push(plan_gate_line(g));
        }
        lines.push(String::new());
        if let Some(shift) = &r.mutability_shift {
            lines.push(format!(
                "POST-TRANSITION MUTABILITY SHIFT ({})",
                r.to_phase.0
            ));
            lines.push(format!(
                "  WRITABLE NOW    : {}",
                shift.writable_now.join(", ")
            ));
            lines.push(format!(
                "  LOCKED ({})     : {}",
                r.to_phase.0,
                shift.locked.join(", ")
            ));
            lines.push(format!("  APP MOUNT       : {}", shift.app_mount));
            lines.push(String::new());
        }
        if !r.ledger.is_empty() {
            lines.push("TRANSACTIONAL COMMIT LEDGER".to_string());
            for entry in &r.ledger {
                if entry.detail.is_empty() {
                    lines.push(format!("  ✔ {}", entry.label));
                } else {
                    lines.push(format!("  ✔ {} {}", entry.label, entry.detail));
                }
            }
            lines.push(String::new());
        }
    } else {
        // Denied posture: gate checklist, blocking evidence, no-state-mutated.
        let signature_denied = signature_posture(r);
        let failed_gates = r.gates.iter().filter(|g| !g.passed).count();
        let label_width = if signature_denied { 16 } else { 21 };
        if signature_denied {
            lines.push(format!(
                "GATE CHECKLIST ({} ──▶ {})",
                r.from_phase.0, r.to_phase.0
            ));
        } else {
            lines.push(format!(
                "TRANSITION GATES ({}: {} ──▶ {} · {} blockers across {} P{}-hardening rules)",
                r.unit.0,
                r.from_phase.0,
                r.to_phase.0,
                r.blockers.len(),
                failed_gates,
                r.to_phase.0.trim_start_matches('P')
            ));
        }
        for g in &r.gates {
            lines.push(format!(
                "  [{}] {:<label_width$}: {}",
                if g.passed { "✓" } else { "✗" },
                g.label,
                g.detail
            ));
        }
        lines.push(String::new());
        if !r.blockers.is_empty() {
            if signature_denied {
                lines.push(format!("SIGNATURE ERRORS (EXIT {})", r.exit_code));
                for (i, d) in r.blockers.iter().enumerate() {
                    lines.push(format!(
                        "  {}. [{} · {}{}/{}]",
                        i + 1,
                        d.rule_id,
                        severity_char(d.severity),
                        d.exit_code,
                        layer_name(d.pipeline_layer)
                    ));
                    lines.push(format!(
                        "     {} ({})",
                        diagnostic_location(d),
                        unit_phase_of(d)
                    ));
                    if !d.message.is_empty() {
                        lines.push(format!("     {}", d.message));
                    }
                    if !d.agent_fix_hint.is_empty() {
                        lines.push(format!("     fix: {}", d.agent_fix_hint));
                    }
                }
            } else {
                lines.push(format!(
                    "BLOCKING EVIDENCE ({} of {} {} lookahead hits)",
                    r.blockers.len(),
                    r.blockers.len(),
                    r.to_phase.0
                ));
                let mut seen_rules: Vec<&str> = Vec::new();
                for d in &r.blockers {
                    if seen_rules.contains(&d.rule_id.as_str()) {
                        continue;
                    }
                    seen_rules.push(&d.rule_id);
                    lines.push(blocking_evidence_line(d));
                }
            }
            lines.push(String::new());
        }
        lines.push(format!(
            "NO STATE MUTATED (domains/{}/manifest.yaml untouched at {})",
            r.unit.0, r.from_phase.0
        ));
        lines.push(String::new());
    }

    lines.extend(exit_box(
        r.exit_code,
        &promote_exit_reason(r),
        &r.next_actions,
    ));
    lines.join("\n")
}

/// Plan-style gate row: `  Current Phase   : detail…` (wrapped details
/// continue on 20-space indented lines; `[PASS]` markers ride the data).
fn plan_gate_line(g: &kernel_ir::idl::reports::GateCheckItem) -> String {
    let mut lines: Vec<String> = Vec::new();
    for (i, line) in g.detail.lines().enumerate() {
        if i == 0 {
            lines.push(format!("  {:<16}: {line}", g.label));
        } else {
            lines.push(format!("                    {line}"));
        }
    }
    if lines.is_empty() {
        lines.push(format!("  {:<16}: ", g.label));
    }
    lines.join("\n")
}

fn approval_word(policy: kernel_ir::idl::lifecycle::ApprovalPolicy) -> &'static str {
    match policy {
        kernel_ir::idl::lifecycle::ApprovalPolicy::Auto => "Auto",
        kernel_ir::idl::lifecycle::ApprovalPolicy::Signed => "Signed",
    }
}

/// `  E3/L3 · RULE_ID            path:line   message` evidence row.
fn blocking_evidence_line(d: &Diagnostic) -> String {
    let mut loc = d.file.display().to_string();
    if let Some(span) = &d.span {
        loc.push_str(&format!(":{}", span.start_line));
    }
    let evidence = d.snippet.clone().unwrap_or_else(|| d.message.clone());
    format!(
        "  {}{}/{} · {:<29}{:<41}{}",
        severity_char(d.severity),
        d.exit_code,
        layer_name(d.pipeline_layer),
        d.rule_id,
        loc,
        evidence
    )
}

/// Signature-denied posture: EXIT 2 with a missing crypto blocker.
fn signature_posture(r: &PromoteReport) -> bool {
    r.exit_code == 2
        && r.blockers.iter().any(|d| {
            d.rule_id.contains("MISSING_CRYPTO_SIGNATURE") || d.rule_id.contains("SIGNATURE")
        })
}

fn promote_exit_reason(r: &PromoteReport) -> String {
    if r.exit_code == 0 {
        return format!(
            "Promoted {} {} ──▶ {}",
            r.unit.0, r.from_phase.0, r.to_phase.0
        );
    }
    if signature_posture(r) {
        return "Cryptographic Approval Required".to_string();
    }
    format!(
        "{} Promotion Denied ({} blockers)",
        r.to_phase.0,
        r.blockers.len()
    )
}

// ---------------------------------------------------------------------------
// demote
// ---------------------------------------------------------------------------

pub fn render_demote_screen(r: &DemoteReport) -> String {
    let mut lines: Vec<String> = Vec::new();
    let flags = format!(
        "{}{}",
        if r.soft { "--soft " } else { "" },
        if r.cascade { "--cascade" } else { "" }
    )
    .trim_end()
    .to_string();
    let flags_seg = if flags.is_empty() {
        String::new()
    } else {
        format!(" · {flags}")
    };
    let denied = if r.denied { " · DENIED" } else { "" };
    let header = format!(
        "LASAGNA DEMOTE · unit: {} · {} ──▶ {}{}{} · {}ms",
        r.unit.0,
        r.from_phase.0,
        r.to_phase.0,
        flags_seg,
        denied,
        group_thousands(r.elapsed_ms)
    );
    lines.push(rule_line());
    lines.push(format!(" {header}"));
    lines.push(format!(
        " approval: {} · trace: {}",
        r.approval_label,
        trace_short(&r.trace_id)
    ));
    lines.push(rule_line());
    lines.push(String::new());

    if !r.impact_rows.is_empty() {
        lines.push(format!(
            "CASCADING REVOCATION PLAN ({} {} impacted across DAG)",
            r.impact_rows.len(),
            if r.impact_rows.len() == 1 {
                "unit"
            } else {
                "units"
            }
        ));
        lines.push(format!(
            "  {:<19}{:<9}{:<15}{:<39}{}",
            "UNIT", "KIND", "TRANSITION", "MOUNT / QUARANTINE IMPACT", "APPROVAL"
        ));
        for row in &r.impact_rows {
            lines.push(format!(
                "  {:<19}{:<9}{:<15}{:<39}{}",
                row.unit.0,
                unit_kind_label(row.kind),
                format!("{} ──▶ {}", row.from_phase.0, row.to_label),
                row.impact,
                row.approval_label
            ));
        }
        lines.push(String::new());
    }

    if !r.blockers.is_empty() {
        lines.push(format!(
            "APPROVAL & FORENSIC BLOCKERS (EXIT {})",
            r.exit_code
        ));
        for (i, d) in r.blockers.iter().enumerate() {
            lines.push(format!(
                "  {}. [{} · {}{}/{}]",
                i + 1,
                d.rule_id,
                severity_char(d.severity),
                d.exit_code,
                layer_name(d.pipeline_layer)
            ));
            lines.push(format!("     {}", diagnostic_location(d)));
            if !d.message.is_empty() {
                lines.push(format!("     {}", d.message));
            }
            if !d.agent_fix_hint.is_empty() {
                lines.push(format!("     fix: {}", d.agent_fix_hint));
            }
        }
        lines.push(String::new());
    }

    if !r.reason.is_empty() {
        lines.push("PRE-MUTATION AUDIT SNAPSHOT (staged, uncommitted)".to_string());
        lines.push(format!("  Reason               : {}", r.reason));
        if let Some(hash) = &r.pre_restore_diff_hash {
            lines.push(format!("  Pre-Restore Diff Hash: {hash}"));
        }
        if r.denied {
            let apps = r
                .impact_rows
                .iter()
                .filter(|row| matches!(row.kind, UnitKind::App))
                .count();
            lines.push(format!(
                "  No state mutated     : manifests and {apps} `apps/*` mounts untouched."
            ));
        }
        lines.push(String::new());
    }

    lines.extend(exit_box(
        r.exit_code,
        &demote_exit_reason(r),
        &r.next_actions,
    ));
    lines.join("\n")
}

fn demote_exit_reason(r: &DemoteReport) -> String {
    if r.exit_code == 0 {
        return format!(
            "Demoted {} {} ──▶ {}",
            r.unit.0, r.from_phase.0, r.to_phase.0
        );
    }
    if r.cascade && r.exit_code == 2 {
        return "Signed Cascading Revocation Required".to_string();
    }
    if r.exit_code == 2 {
        return "Cryptographic Approval Required".to_string();
    }
    format!("Demotion Denied ({} blockers)", r.blockers.len())
}

// ---------------------------------------------------------------------------
// sweep
// ---------------------------------------------------------------------------

pub fn render_sweep_screen(r: &SweepReport) -> String {
    let mut lines: Vec<String> = Vec::new();
    if r.tamper_detected {
        let header = format!(
            "LASAGNA SWEEP · {} · HARD-LOCK TAMPER DETECTED · {}ms",
            scope_label(&r.scope),
            group_thousands(r.elapsed_ms)
        );
        lines.push(rule_line());
        lines.push(format!(" {header}"));
        lines.push(format!(
            " quarantine: {} · trace: {}",
            r.quarantine_id,
            trace_short(&r.trace_id)
        ));
        lines.push(rule_line());
        lines.push(String::new());

        lines.push(format!(
            "! SECURITY & CONTAINMENT VIOLATIONS (EXIT {} · {} ARTIFACTS)",
            r.exit_code, r.total_artifacts
        ));
        lines.push(
            "  Agent mutated kernel-locked files outside transactional CLI commands.".to_string(),
        );
        lines.push(String::new());
        lines.push(format!(
            "  {:<19}{:<45}{:<13}{}",
            "VIOLATION", "PATH", "PRE-BLAKE3", "ACTION TAKEN"
        ));
        for row in &r.rows {
            lines.push(sweep_row(row));
        }
        lines.push(String::new());
        lines.push(format!(
            "  ✔ Quarantined evidence → {}/manifest.json",
            r.quarantine_dir.display()
        ));
        lines.push(
            "  ✔ Appended high-severity AuditEvent (TamperRevert) → .lasagna/audit/events.jsonl"
                .to_string(),
        );
    } else {
        let header = format!(
            "LASAGNA SWEEP · {} · base: {} · {}ms",
            scope_label(&r.scope),
            r.base_sha,
            group_thousands(r.elapsed_ms)
        );
        lines.push(rule_line());
        lines.push(format!(" {header}"));
        lines.push(format!(
            " mode: non_destructive · quarantine: {} · trace: {}",
            r.quarantine_id,
            trace_short(&r.trace_id)
        ));
        lines.push(rule_line());
        lines.push(String::new());

        lines.push("CONTAINMENT & QUARANTINE SUMMARY".to_string());
        lines.push(format!(
            "  Swept Artifacts : {} ({}) → {}",
            r.total_artifacts,
            kib(r.total_bytes),
            r.quarantine_dir.display()
        ));
        lines.push(format!("  Breakdown       : {}", sweep_breakdown(r)));
        lines.push(
            "  Data Loss       : 0 (all pre-sweep bytes & diffs hashed → manifest.json + events.jsonl)"
                .to_string(),
        );
        lines.push(String::new());

        lines.push(format!(
            "SWEPT ARTIFACTS ({} of {} shown)",
            sweep_shown(&r.rows),
            r.total_artifacts
        ));
        lines.push(format!(
            "  {:<19}{:<45}{:<13}{}",
            "VIOLATION", "PATH", "PRE-BLAKE3", "DISPOSITION"
        ));
        for row in &r.rows {
            lines.push(sweep_row(row));
        }
        if let Some(warning) = &r.post_sweep_warning {
            lines.push(String::new());
            lines.push(format!("! POST-SWEEP WARNING: {warning}"));
        }
    }
    lines.push(String::new());
    lines.extend(exit_box(
        r.exit_code,
        &sweep_exit_reason(r),
        &r.next_actions,
    ));
    lines.join("\n")
}

fn sweep_violation_word(kind: kernel_ir::idl::reports::SweepViolationKind) -> &'static str {
    use kernel_ir::idl::reports::SweepViolationKind as K;
    match kind {
        K::HardLockTamper => "HARD_LOCK_TAMPER",
        K::LegacyExpansion => "LEGACY_EXPANSION",
        K::OutOfScope => "OUT_OF_SCOPE",
        K::AutoPurgeStem => "AUTO_PURGE_STEM",
    }
}

/// One sweep artifact row (count suffix collapses into the violation cell;
/// the `(xN)` suffix drops its space when the cell would overflow 19 columns).
fn sweep_row(row: &kernel_ir::idl::reports::SweepArtifactRow) -> String {
    let violation = sweep_violation_word(row.violation);
    let count = if row.count > 1 {
        let spaced = format!("{violation} (x{})", row.count);
        if spaced.chars().count() > 19 {
            format!("{violation}(x{})", row.count)
        } else {
            spaced
        }
    } else {
        violation.to_string()
    };
    format!(
        "  {:<19}{:<45}{:<13}{}",
        count, row.path, row.pre_blake3_short, row.disposition
    )
}

/// Total artifacts represented by the grouped sweep rows.
fn sweep_shown(rows: &[kernel_ir::idl::reports::SweepArtifactRow]) -> u32 {
    rows.iter().map(|row| row.count).sum()
}

fn sweep_breakdown(r: &SweepReport) -> String {
    use kernel_ir::idl::reports::SweepViolationKind as K;
    let count_of = |kind: K| {
        r.rows
            .iter()
            .filter(|row| std::mem::discriminant(&row.violation) == std::mem::discriminant(&kind))
            .map(|row| row.count)
            .sum::<u32>()
    };
    [
        format!("OUT_OF_SCOPE:{}", count_of(K::OutOfScope)),
        format!("LEGACY_EXPANSION:{}", count_of(K::LegacyExpansion)),
        format!("AUTO_PURGE_STEM:{}", count_of(K::AutoPurgeStem)),
        format!("HARD_LOCK_TAMPER:{}", count_of(K::HardLockTamper)),
    ]
    .join(" · ")
}

fn kib(bytes: u64) -> String {
    format!("{:.1} KiB", bytes as f64 / 1024.0)
}

fn sweep_exit_reason(r: &SweepReport) -> String {
    if r.tamper_detected {
        return format!("Hard-Lock Tamper Reverted ({} swept)", r.total_artifacts);
    }
    format!("Workspace Contained ({} swept)", r.total_artifacts)
}

// ---------------------------------------------------------------------------
// contract diff
// ---------------------------------------------------------------------------

pub fn render_contract_diff_screen(r: &ContractDiffReport) -> String {
    let mut lines: Vec<String> = Vec::new();
    let max = r
        .max_dependents
        .map(|m| m.to_string())
        .unwrap_or_else(|| "∞".to_string());
    let exceeded = r.max_dependents.is_some_and(|m| r.blast_count > m);
    let header = format!(
        "LASAGNA CONTRACT DIFF · base: {} ──▶ HEAD · target: {}@{} · {}ms",
        r.base_ref,
        r.target.0,
        r.target_phase.0,
        group_thousands(r.elapsed_ms)
    );
    let mut mode = format!(
        "mode: {} · blast_radius: {}/{} dependents",
        r.topology_mode, r.blast_count, max
    );
    if exceeded {
        mode.push_str(" (EXCEEDED)");
    }
    if r.offline {
        mode.push_str(" · offline");
    }
    if let PaginationState::PageLimit {
        page, total_pages, ..
    } = &r.page
    {
        if *total_pages > 1 {
            mode.push_str(&format!(" · p{}/{}", (*page).max(1), (*total_pages).max(1)));
        }
    }
    mode.push_str(&format!(" · trace: {}", trace_short(&r.trace_id)));
    lines.push(rule_line());
    lines.push(format!(" {header}"));
    lines.push(format!(" {mode}"));
    lines.push(rule_line());
    lines.push(String::new());

    let anchor = r
        .published_anchor
        .clone()
        .unwrap_or_else(|| "null".to_string());
    if r.violations.is_empty() {
        // Nominal posture block.
        lines.push(format!(
            "CONTRACT ABI & POLICY POSTURE (Pre-Ship Branch-Mutable · published_anchor: {anchor})"
        ));
        lines.push(format!(
            "  Contract        : {} (owner: {} · phase: {} · published_anchor: {})",
            r.target.0,
            r.target.0.trim_start_matches("contracts."),
            r.target_phase.0,
            anchor
        ));
        lines.push(format!(
            "  ABI Hash Shift  : {} ──▶ {} (Signature update on branch)",
            r.old_abi_hash, r.new_abi_hash
        ));
        let deps: Vec<String> = r
            .transitive_deps
            .iter()
            .map(|d| format!("{} ({} · {})", d.contract_id.0, d.abi_hash, d.status))
            .collect();
        lines.push(format!(
            "  Transitive Deps : {}",
            if deps.is_empty() {
                "—".to_string()
            } else {
                deps.join(", ")
            }
        ));
        lines.push(String::new());

        lines.push(format!(
            "SEMANTIC AST DIFF (Page 1 of {} · {} of {} shown)",
            page_total(&r.page),
            r.diffs.len(),
            r.diffs.len()
        ));
        for (i, entry) in r.diffs.iter().enumerate() {
            if i > 0 {
                lines.push(String::new());
            }
            lines.extend(contract_diff_entry(
                entry,
                i + 1,
                &r.target.0,
                &r.target_phase.0,
            ));
        }
        lines.push(String::new());

        lines.push(format!(
            "CONSUMER BLAST RADIUS & PIN PARITY ({} / {} max_dependents)",
            r.consumers.len(),
            max
        ));
        lines.push(format!(
            "  {:<17}{:<9}{:<13}{:<13}{}",
            "CONSUMER", "PHASE", "PINNED ABI", "LIVE ABI", "STATUS"
        ));
        for c in &r.consumers {
            lines.push(format!(
                "  {:<17}{:<9}{:<13}{:<13}{}",
                c.consumer.0,
                c.phase.0,
                c.pinned_abi.clone().unwrap_or_else(|| "--".to_string()),
                c.live_abi,
                c.status
            ));
        }
    } else {
        // Violations posture block.
        lines.push(format!(
            "CONTRACT ABI & TOPOLOGY VIOLATIONS (EXIT {} · {} BREAKING CLUSTERS)",
            r.exit_code,
            r.violations.len()
        ));
        for (i, d) in r.violations.iter().enumerate() {
            lines.extend(violation_cluster(d, i + 1));
        }
        lines.push(String::new());

        let shown = consumers_shown(&r.page).min(r.consumers.len());
        lines.push(format!(
            "CONSUMER BLAST MATRIX ({} / {} max_dependents · Page 1/{} · {} of {} shown)",
            r.blast_count,
            max,
            page_total(&r.page),
            shown,
            r.consumers.len()
        ));
        lines.push(format!(
            "  {:<17}{:<9}{:<4}{:<11}{:<11}{}",
            "CONSUMER", "KIND", "PH", "PINNED", "LIVE", "STATUS"
        ));
        for c in r.consumers.iter().take(shown) {
            lines.push(format!(
                "  {:<17}{:<9}{:<4}{:<11}{:<11}{}",
                c.consumer.0,
                unit_kind_label(c.kind),
                c.phase.0,
                c.pinned_abi.clone().unwrap_or_else(|| "--".to_string()),
                c.live_abi,
                c.status
            ));
        }
        let hidden = r.consumers.len().saturating_sub(shown);
        if hidden > 0 {
            lines.push(format!(
                "  [+{hidden} more consumers · `lasagna contract diff --page 2`]"
            ));
        }
    }
    lines.push(String::new());
    lines.extend(exit_box(
        r.exit_code,
        &contract_diff_exit_reason(r),
        &r.next_actions,
    ));
    lines.join("\n")
}

fn page_total(page: &PaginationState) -> u32 {
    match page {
        PaginationState::PageLimit { total_pages, .. } => (*total_pages).max(1),
        PaginationState::Cursor { .. } => 1,
        PaginationState::None => 1,
    }
}

fn consumers_shown(page: &PaginationState) -> usize {
    match page {
        PaginationState::PageLimit { limit, .. } => (*limit as usize).max(1),
        _ => usize::MAX,
    }
}

fn contract_diff_entry(
    entry: &ContractDiffEntry,
    index: usize,
    target: &str,
    phase: &str,
) -> Vec<String> {
    let mut lines = vec![format!(
        "  {index}. [{} · {} · OK]",
        entry.status_tag, entry.target_label
    )];
    lines.push(format!(
        "     {}:{}:{} ({target}@{phase})",
        entry.file.display(),
        entry.line,
        entry.col
    ));
    if !entry.summary.is_empty() {
        lines.push(format!("     {}", entry.summary));
    }
    for diff in &entry.diff_lines {
        lines.push(format!("       {diff}"));
    }
    if !entry.note.is_empty() {
        lines.push(format!("     note: {}", entry.note));
    }
    lines
}

fn violation_cluster(d: &Diagnostic, index: usize) -> Vec<String> {
    // Evidence-backed violations carry their message as the cluster
    // qualifier and render the snippet lines as the body; message-only
    // violations put the message on the location row.
    let qualifier = if d.snippet.is_some() && !d.message.is_empty() {
        format!(" ({})", d.message)
    } else {
        String::new()
    };
    let mut lines = vec![format!(
        "  [{index}] {}{}/{} · {}{qualifier}",
        severity_char(d.severity),
        d.exit_code,
        layer_name(d.pipeline_layer),
        d.rule_id
    )];
    if let Some(snippet) = &d.snippet {
        for line in snippet.lines() {
            lines.push(format!("      {line}"));
        }
    } else if !d.message.is_empty() {
        lines.push(format!("      {} · {}", diagnostic_location(d), d.message));
    } else {
        lines.push(format!("      {}", diagnostic_location(d)));
    }
    if !d.agent_fix_hint.is_empty() {
        lines.push(format!("      fix: {}", d.agent_fix_hint));
    }
    lines
}

fn contract_diff_exit_reason(r: &ContractDiffReport) -> String {
    if r.exit_code == 0 {
        return "Pre-Ship Contract Evolved".to_string();
    }
    let max = r
        .max_dependents
        .map(|m| m.to_string())
        .unwrap_or_else(|| "∞".to_string());
    format!(
        "Blast Radius ({}/{}) & {} Breaking Diffs",
        r.blast_count,
        max,
        r.diffs.len()
    )
}

// ---------------------------------------------------------------------------
// codegen
// ---------------------------------------------------------------------------

pub fn render_codegen_screen(r: &CodegenReport) -> String {
    let mut lines: Vec<String> = Vec::new();
    let header = format!(
        "LASAGNA CONTRACT CODEGEN · target: {} · {} · idl: {} · {}ms",
        r.target.0,
        if r.strict { "--strict" } else { "permissive" },
        r.idl_kind,
        group_thousands(r.elapsed_ms)
    );
    let parity = format!(
        "idl_blake3: {} · gen_blake3: {} ({}) · trace: {}",
        r.idl_blake3,
        r.gen_blake3,
        if r.parity_ok {
            "PARITY OK"
        } else {
            "PARITY MISMATCH"
        },
        trace_short(&r.trace_id)
    );
    lines.push(rule_line());
    lines.push(format!(" {header}"));
    lines.push(format!(" {parity}"));
    lines.push(rule_line());
    lines.push(String::new());

    lines.push(format!(
        "CODEGEN PARITY & SANDBOX VIOLATIONS (EXIT {} · {} FAILURES)",
        r.exit_code,
        r.violations.len()
    ));
    lines.push(format!(
        "  {:<40}{:<11}{:<29}{}",
        "FILE / TARGET", "LINE:COL", "RULE", "DETAIL"
    ));
    for v in &r.violations {
        lines.push(format!(
            "  {:<40}{:<11}{:<29}{}",
            v.file.display(),
            format!("{}:{}", v.line, v.col),
            v.rule_id,
            v.detail
        ));
    }
    if let Some(hint) = &r.fix_hint {
        lines.push(String::new());
        lines.push(format!("fix: {hint}"));
    }
    lines.push(String::new());
    lines.extend(exit_box(
        r.exit_code,
        &format!("Codegen Parity Mismatch ({} failures)", r.violations.len()),
        &r.next_actions,
    ));
    lines.join("\n")
}

// ---------------------------------------------------------------------------
// init.receipt
// ---------------------------------------------------------------------------

pub fn render_init_screen(r: &InitReport) -> String {
    let mut lines: Vec<String> = Vec::new();
    if r.aborted {
        // Failure posture: warnings, failures, rollback.
        let header = format!(
            "LASAGNA INIT · {} · ABORTED · {}ms",
            r.flags_summary.clone().unwrap_or_default(),
            group_thousands(r.elapsed_ms)
        );
        lines.push(rule_line());
        lines.push(format!(" {header}"));
        lines.push(format!(
            " detected: {} · ~{} LOC · {} harness · trace: {}",
            r.detected_lang,
            group_thousands(r.brownfield_loc),
            r.harness_count,
            trace_short(&r.trace_id)
        ));
        lines.push(rule_line());
        lines.push(String::new());

        if r.low_mass_warning {
            lines.push("! LOW-MASS ROI DISQUALIFICATION WARNING (< 5,000 LOC)".to_string());
            lines.push(format!(
                "  Detected workspace mass (~{} LOC) is below LASAGNA's 5,000 LOC ROI floor.",
                group_thousands(r.brownfield_loc)
            ));
            lines.push(
                "  Control-plane overhead (`manifest.yaml`, `AGENT.md`, `contracts/`) exceeds single-file read cost."
                    .to_string(),
            );
            lines.push(
                "  Proceed only if rapid multi-domain expansion is planned (`--force` required in non-TTY)."
                    .to_string(),
            );
            lines.push(String::new());
        }

        lines.push(format!(
            "INITIALIZATION & VALIDATION FAILURES (EXIT {})",
            r.exit_code
        ));
        for (i, d) in r.failures.iter().enumerate() {
            if i > 0 {
                lines.push(String::new());
            }
            lines.extend(init_failure_entry(d, i + 1));
        }
        lines.push(String::new());

        lines.push("ATOMIC 2PC ROLLBACK".to_string());
        for step in &r.rollback_steps {
            lines.push(format!("  ✔ {step}"));
        }
        lines.push(String::new());
        lines.extend(exit_box(
            r.exit_code,
            "Init Aborted (0 disk mutations)",
            &r.next_actions,
        ));
        return lines.join("\n");
    }

    // Receipt posture (frame 2): commit ledger, baseline clusters, day-1 verify.
    let header = format!(
        "LASAGNA INIT · preset: {} · brownfield ({} LOC) · {}ms · trace: {}",
        r.preset_ref,
        k_label(r.brownfield_loc),
        group_thousands(r.elapsed_ms),
        trace_short(&r.trace_id)
    );
    lines.push(rule_line());
    lines.push(format!(" {header}"));
    lines.push(rule_line());
    lines.push(String::new());

    lines.push("TRANSACTIONAL 2PC COMMIT".to_string());
    for step in &r.commit_steps {
        lines.push(format!("  ✔ {step}"));
    }
    lines.push(String::new());

    if !r.baseline_clusters.is_empty() {
        lines.push(format!(
            "ADOPTION DOWNGRADES & BASELINE DEBT CLUSTERS ({} ratcheted — net-new edits fail immediately)",
            group_thousands(u64::from(r.baseline_total))
        ));
        lines.push(format!(
            "  {:<30}{:<7}{:<18}{}",
            "CLUSTER", "COUNT", "WORST UNIT", "IMPACT"
        ));
        for c in &r.baseline_clusters {
            lines.push(format!(
                "  {:<30}{:<7}{:<18}{}",
                c.cluster, c.count, c.worst_unit, c.impact
            ));
        }
        lines.push(String::new());
    }

    // Day-1 verification.
    let posture: Vec<String> = r
        .phase_posture
        .iter()
        .map(|(phase, count)| format!("{}:{}", phase.0, count))
        .collect();
    let status_word = if r.exit_code == 0 {
        "Exit 0"
    } else {
        footer_status_word(status_for_exit_code(r.exit_code))
    };
    lines.push(format!(
        "DAY-1 VERIFICATION ({} · {} WITH {} BASELINED DEBT)",
        layer_strip(&r.layer_health),
        status_word,
        group_thousands(u64::from(r.baseline_total))
    ));
    lines.push(format!(
        "  Posture : {} | Legacy Frozen: {} dirs ({} LOC) | Baseline: {} ({} frozen)",
        posture.join(" "),
        r.legacy_dirs,
        k_label(r.legacy_loc),
        group_thousands(u64::from(r.baseline_total)),
        group_thousands(u64::from(r.baseline_frozen))
    ));
    if !r.failures.is_empty() {
        for d in &r.failures {
            lines.push(format!("  Warning : {}", d.message));
        }
    }
    if let Some(repro) = &r.repro_command {
        lines.push(String::new());
        lines.push(format!("Repro: {repro}"));
    }
    lines.push(String::new());
    lines.extend(exit_box(
        r.exit_code,
        &format!(
            "Baselined ({} ratcheted debt; 0 net-new)",
            group_thousands(u64::from(r.baseline_total))
        ),
        &r.next_actions,
    ));
    lines.join("\n")
}

fn init_failure_entry(d: &Diagnostic, index: usize) -> Vec<String> {
    let mut lines = vec![format!(
        "  {index}. [{} · {} · {}{}/{}]",
        d.domain
            .as_ref()
            .map(|id| id.0.clone())
            .unwrap_or_else(|| "TOPOLOGY".to_string()),
        d.rule_id,
        severity_char(d.severity),
        d.exit_code,
        layer_name(d.pipeline_layer)
    )];
    lines.push(format!("     {}", diagnostic_location(d)));
    if !d.message.is_empty() {
        lines.push(format!("     {}", d.message));
    }
    if !d.agent_fix_hint.is_empty() {
        lines.push(format!("     fix: {}", d.agent_fix_hint));
    }
    lines
}

// ---------------------------------------------------------------------------
// plugin.list_doctor
// ---------------------------------------------------------------------------

pub fn render_plugin_doctor_screen(r: &PluginDoctorReport) -> String {
    let mut lines: Vec<String> = Vec::new();
    let failed = r.rows.iter().filter(|row| !row.passed).count();
    let header = format!(
        "LASAGNA PLUGIN DOCTOR · lockfile: {} (abi: {}) · {} · {}ms",
        r.lockfile.display(),
        r.abi_version,
        if r.offline { "offline" } else { "online" },
        group_thousands(r.elapsed_ms)
    );
    lines.push(rule_line());
    lines.push(format!(" {header}"));
    lines.push(format!(
        " sandbox: stdio_timeout={}ms · env_scrub={} vars · trace: {}",
        group_thousands(r.stdio_timeout_ms),
        r.env_scrub_count,
        trace_short(&r.trace_id)
    ));
    lines.push(rule_line());
    lines.push(String::new());

    let presets = r.rows.iter().filter(|row| row.runtime == "preset").count();
    let external = r.rows.len() - presets;
    let census = if presets > 0 {
        format!("{external} external + {presets} preset")
    } else {
        format!("{external} rows")
    };
    lines.push(format!(
        "LOCKFILE & SANDBOX HEALTH ({census} · {failed} FAILED)"
    ));
    lines.push(format!(
        "  {:<18}{:<9}{:<9}{}",
        "ID", "RUNTIME", "STATE", "DIAGNOSTIC"
    ));
    for row in &r.rows {
        lines.push(format!(
            "  {:<18}{:<9}{:<9}{}",
            row.id,
            row.runtime,
            if row.passed { "✓ PASS" } else { "✗ FAIL" },
            row.diagnostic
        ));
    }
    if !r.faults.is_empty() {
        lines.push(String::new());
        lines.push(format!(
            "PLUGIN FAULTS (EXIT {} · {} of {} shown)",
            r.exit_code,
            r.faults.len(),
            r.faults.len()
        ));
        for (i, d) in r.faults.iter().enumerate() {
            lines.push(fault_line(d, i + 1));
        }
    }
    lines.push(String::new());
    let reason = if failed > 0 {
        format!("Plugin Verification Fault ({failed} failed)")
    } else {
        "Plugin Health Verified (0 failed)".to_string()
    };
    lines.extend(exit_box(r.exit_code, &reason, &r.next_actions));
    lines.join("\n")
}

fn fault_line(d: &Diagnostic, index: usize) -> String {
    let loc = d.file.display().to_string();
    let unit = d.unit.clone().unwrap_or_default();
    let fix = d.agent_fix_hint.trim();
    format!(
        "  [{index}] {}{}/{} · {:<27}{:<36}-> {}",
        severity_char(d.severity),
        d.exit_code,
        layer_name(d.pipeline_layer),
        d.rule_id,
        if unit.is_empty() {
            loc
        } else {
            format!("{loc} ({unit})")
        },
        fix
    )
}

// ---------------------------------------------------------------------------
// action receipts (domain/preset/contract add …)
// ---------------------------------------------------------------------------

pub fn render_receipt_screen(r: &ActionReceiptReport) -> String {
    let mut lines: Vec<String> = Vec::new();
    let header = format!(
        "LASAGNA RECEIPT · {} · {} · trace: {}",
        r.command,
        scope_label(&r.scope),
        hex_id(&r.trace_id)
    );
    lines.push(rule_line());
    lines.push(format!(" {header}"));
    lines.push(rule_line());
    lines.push(String::new());
    for summary in &r.summary_lines {
        lines.push(format!("  {summary}"));
    }
    lines.push(format!("items: {}", r.items.len()));
    if let Some(p) = &r.pagination {
        lines.push(pagination_line(p));
    }
    lines.push(String::new());
    lines.extend(exit_box(
        r.exit_code,
        &format!("{} Complete", r.command),
        &r.next_actions,
    ));
    lines.join("\n")
}

fn pagination_line(p: &PaginationState) -> String {
    match p {
        PaginationState::PageLimit {
            page,
            limit,
            total_pages,
            total_items,
            bypassed,
            bypass_reason,
            next_argv,
        } => {
            let mut s = format!(
                "pagination: page_limit p{page}/{total_pages} · limit {limit} · {total_items} items"
            );
            if *bypassed {
                s.push_str(" · bypassed");
                if let Some(reason) = bypass_reason {
                    s.push_str(&format!(" ({reason:?})"));
                }
            }
            if let Some(argv) = next_argv {
                s.push_str(&format!(" · next: `{}`", argv.join(" ")));
            }
            s
        }
        PaginationState::Cursor {
            cursor,
            next_cursor,
            has_more,
            tokens_used,
            tokens_budget,
            next_argv,
        } => {
            let mut s = format!(
                "pagination: cursor {} → {} · more: {}",
                cursor.clone().unwrap_or_else(|| "none".to_string()),
                next_cursor.clone().unwrap_or_else(|| "none".to_string()),
                if *has_more { "yes" } else { "no" }
            );
            if let Some(used) = tokens_used {
                s.push_str(&format!(" · {used}"));
            }
            if let Some(budget) = tokens_budget {
                s.push_str(&format!("/{budget} tok"));
            }
            if let Some(argv) = next_argv {
                s.push_str(&format!(" · next: `{}`", argv.join(" ")));
            }
            s
        }
        PaginationState::None => "pagination: none".to_string(),
    }
}

// ---------------------------------------------------------------------------
// Screen dispatch
// ---------------------------------------------------------------------------

/// Render any `ScreenPayload` variant as its fixture-parity TTY screen.
pub fn render_screen(screen: &ScreenPayload<'_>) -> String {
    match screen {
        ScreenPayload::Check(r) => render_check_screen(r),
        ScreenPayload::Ctx(r) => render_ctx_screen(r),
        ScreenPayload::Promote(r) => render_promote_screen(r),
        ScreenPayload::Demote(r) => render_demote_screen(r),
        ScreenPayload::Sweep(r) => render_sweep_screen(r),
        ScreenPayload::ContractDiff(r) => render_contract_diff_screen(r),
        ScreenPayload::Codegen(r) => render_codegen_screen(r),
        ScreenPayload::Init(r) => render_init_screen(r),
        ScreenPayload::PluginDoctor(r) => render_plugin_doctor_screen(r),
        ScreenPayload::ActionReceipt(r) => render_receipt_screen(r),
    }
}
