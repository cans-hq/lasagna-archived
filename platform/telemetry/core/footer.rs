//! Pure render + pagination logic for the LASAGNA telemetry unit.
//!
//! Purity contract (P3): this module performs no filesystem, network, clock,
//! or environment access, no panicking or infallible-extraction calls, no
//! `unsafe` blocks, and no print macros — all variability flows in via the
//! typed report structs, so every renderer here is byte-deterministic.

// lasagna:waive ctx-bpe/token-budget until:P4 reason: renderer family; split hud/envelope/screen renderers at P4 approved_by: p3-boot-slice
use kernel_ir::idl::config::PaginationConfig;
use kernel_ir::idl::reports::{
    ActionReceiptReport, CheckReport, CodegenReport, ContextPackReport, ContractDiffReport,
    DemoteReport, InitReport, PluginDoctorReport, PromoteReport, ScreenPayload, SweepReport,
};
use kernel_ir::idl::telemetry::{
    AgentAction, BypassReason, CheckStateFooter, Diagnostic, ExecutionScope, FooterStatus,
    LasagnaAgentScreenEnvelope, LayerStatus, PaginationResolution, PaginationState, PhaseStatus,
    PinStatus, PipelineLayer, ScreenId, ScreenItem, ScreenItemKind, ScreenLocation,
    ScreenOccurrence, Severity,
};
use kernel_ir::idl::workspace::{UnitId, UnitKind};

/// Envelope schema version pinned by `docs/examples/screens/screen-envelope.schema.json`.
const SCREEN_ENVELOPE_SCHEMA_VERSION: &str = "1.0";

// ---------------------------------------------------------------------------
// Exit-code / footer-status mapping (§9.3 of docs/lasagna-cli.architecture.md)
// ---------------------------------------------------------------------------

/// Map the deterministic exit-code table onto `FooterStatus`.
///
/// Meaning-based mapping of the eight governed codes (precedence
/// `7 > 6 > 3 > 2 > 1 > 5 > 4 > 0`):
///
/// | code | subsystem                                    | status                 |
/// |------|----------------------------------------------|------------------------|
/// | 0    | Pass                                         | `Pass`                 |
/// | 1    | Spatial topology / nominal type / manifest   | `ScopeViolation`       |
/// | 2    | Lifecycle / contract / approval gates        | `GateBlocked`          |
/// | 3    | Dependency / purity / AST (incl. ABI pins)   | `BreakingContractDrift`|
/// | 4    | Token budget / stub ceiling / slop           | `TokenCapBreached`     |
/// | 5    | Compiler / test / zombie failure             | `CompilerFault`        |
/// | 6    | Scope / git containment violation            | `ContainmentFault`     |
/// | 7    | Plugin / sandbox / lockfile / disk fault     | `InternalFault`        |
///
/// `PhaseIncomplete` is deliberately not produced here: it is a flow-level
/// posture (set by lifecycle/promote evaluation), not an exit-code artifact.
/// Unknown codes (`>= 8`) degrade to `InternalFault` so the footer can never
/// claim a false pass for an unclassified exit.
pub fn status_for_exit_code(exit_code: u8) -> FooterStatus {
    match exit_code {
        0 => FooterStatus::Pass,
        1 => FooterStatus::ScopeViolation,
        2 => FooterStatus::GateBlocked,
        3 => FooterStatus::BreakingContractDrift,
        4 => FooterStatus::TokenCapBreached,
        5 => FooterStatus::CompilerFault,
        6 => FooterStatus::ContainmentFault,
        7 => FooterStatus::InternalFault,
        _ => FooterStatus::InternalFault,
    }
}

/// Exit-precedence rank: lower rank wins (matches `7 > 6 > 3 > 2 > 1 > 5 > 4 > 0`).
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

// ---------------------------------------------------------------------------
// Pagination policy (§4.0.2)
// ---------------------------------------------------------------------------

/// Resolve pagination policy: effective limit (default + clamp), bypass rules
/// for SARIF / file sinks, and out-of-range page warnings.
///
/// Bypass semantics (per `reporting.pagination`):
/// * `bypass_for_sarif` + `--format sarif` → single flat full report,
///   `bypass_reason: Sarif`.
/// * `bypass_on_file_output` + file sink → full diffable artifact,
///   `bypass_reason: FileOutput`.
///
/// All `WARN` side conditions are returned as deterministic strings in
/// `warnings` so the adapter layer can route them to stderr (core stays pure).
pub fn resolve_pagination_policy(
    page: u32,
    requested_limit: Option<u32>,
    total_pages: u32,
    total_items: u32,
    format: &str,
    is_file_sink: bool,
    cfg: &PaginationConfig,
) -> PaginationResolution {
    let mut warnings: Vec<String> = Vec::new();

    // Defensive ceilings: L1 config validation rejects 0, but never trust it.
    let max_size = if cfg.max_page_size == 0 { 1 } else { cfg.max_page_size };
    let default_size = if cfg.default_page_size == 0 { 1 } else { cfg.default_page_size };

    // Effective limit: explicit request, else default page size; clamped to ceiling.
    let mut effective_limit = requested_limit.unwrap_or(default_size);
    if effective_limit == 0 {
        // Parse-time rejects `--limit 0`; defensively fall back to the default.
        effective_limit = default_size;
    }
    if effective_limit > max_size {
        warnings.push(format!(
            "--limit {effective_limit} exceeds max_page_size {max_size}; clamped"
        ));
        effective_limit = max_size;
    }

    // total_pages is 1-indexed per the envelope schema (minimum 1).
    let normalized_total_pages = if total_pages == 0 { 1 } else { total_pages };

    let sarif_bypass = cfg.bypass_for_sarif && format.trim().eq_ignore_ascii_case("sarif");
    let file_bypass = cfg.bypass_on_file_output && is_file_sink;
    let explicit_window = requested_limit.is_some() || page != 1;

    if sarif_bypass || file_bypass {
        if explicit_window && sarif_bypass {
            warnings.push(
                "--page/--limit ignored under --format sarif (full report emitted)".to_string(),
            );
        }
        if explicit_window && file_bypass {
            warnings.push(
                "--output targets a file; --page/--limit ignored (writing full report)".to_string(),
            );
        }
        return PaginationResolution {
            page: 1,
            effective_limit,
            total_pages: 1,
            total_items,
            bypassed: true,
            bypass_reason: Some(if sarif_bypass { BypassReason::Sarif } else { BypassReason::FileOutput }),
            next_argv: None,
            warnings,
        };
    }

    let mut page = page;
    if page == 0 {
        // Parse-time rejects `--page 0`; defensively normalize to first page.
        page = 1;
    }
    if page > normalized_total_pages {
        warnings.push(format!(
            "--page {page} beyond total_pages {normalized_total_pages} (empty items emitted)"
        ));
    }

    let next_argv = if page < normalized_total_pages {
        Some(vec![
            "--page".to_string(),
            (page + 1).to_string(),
            "--limit".to_string(),
            effective_limit.to_string(),
        ])
    } else {
        None
    };

    PaginationResolution {
        page,
        effective_limit,
        total_pages: normalized_total_pages,
        total_items,
        bypassed: false,
        bypass_reason: None,
        next_argv,
        warnings,
    }
}

/// Apply a resolved pagination policy onto a `PaginationState` slot.
///
/// * `None` / `PageLimit` / `None`-variant states are (re)written from the
///   resolution as a `page_limit` projection.
/// * An active `Cursor` state is preserved untouched: cursor flows (`ctx`)
///   advance via `next_cursor`, never via page/limit windows.
pub fn apply_pagination_state(state: &mut Option<PaginationState>, res: &PaginationResolution) {
    if matches!(state.as_ref(), Some(PaginationState::Cursor { .. })) {
        return;
    }
    *state = Some(PaginationState::PageLimit {
        page: res.page,
        limit: res.effective_limit,
        total_pages: res.total_pages,
        total_items: res.total_items,
        bypassed: res.bypassed,
        bypass_reason: res.bypass_reason,
        next_argv: res.next_argv.clone(),
    });
}

/// Strip ANSI escape sequences (CSI parameter/intermediate/final bytes, OSC
/// payloads, and two-byte escapes) so file artifacts stay plain and diffable.
pub fn strip_ansi_escapes(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == 0x1b {
            match bytes.get(i + 1) {
                Some(b'[') => {
                    // CSI: consume parameter/intermediate bytes up to the final
                    // byte in 0x40..=0x7E (inclusive).
                    i += 2;
                    while i < bytes.len() && !(0x40..=0x7e).contains(&bytes[i]) {
                        i += 1;
                    }
                    if i < bytes.len() {
                        i += 1;
                    }
                }
                Some(b']') => {
                    // OSC: consume until BEL (0x07) or string terminator ESC \.
                    i += 2;
                    while i < bytes.len() {
                        if bytes[i] == 0x07 {
                            i += 1;
                            break;
                        }
                        if bytes[i] == 0x1b && bytes.get(i + 1) == Some(&b'\\') {
                            i += 2;
                            break;
                        }
                        i += 1;
                    }
                }
                Some(_) => {
                    // Other two-byte escape sequences.
                    i += 2;
                }
                None => {
                    // Trailing lone ESC byte.
                    i += 1;
                }
            }
        } else {
            out.push(b);
            i += 1;
        }
    }
    // We only removed whole ASCII-lead escape sequences from valid UTF-8, so
    // the lossy conversion is exact; lossy keeps the function total (no panic).
    String::from_utf8_lossy(&out).into_owned()
}

// ---------------------------------------------------------------------------
// TTY renderers (deterministic, ANSI-free, compact)
// ---------------------------------------------------------------------------

/// Render the `< 250` token `CheckStateFooter` line: exit code, status label,
/// optional token budget, and executable next actions.
pub fn render_tty_footer(footer: &CheckStateFooter) -> String {
    let mut line = format!("EXIT {} · {}", footer.exit_code, status_label(footer.status));
    if footer.token_count > 0 {
        line.push_str(&format!(" · {} tokens", footer.token_count));
    }
    if !footer.next_actions.is_empty() {
        let cmds: Vec<String> = footer
            .next_actions
            .iter()
            .map(|a| format!("`{}`", a.argv.join(" ")))
            .collect();
        line.push_str(&format!(" · Next: {}", cmds.join(" | ")));
    }
    line
}

/// Serialize a `LasagnaAgentScreenEnvelope` as pretty agent-json.
pub fn render_agent_json(
    envelope: &LasagnaAgentScreenEnvelope,
) -> Result<String, kernel_ir::idl::telemetry::TelemetryError> {
    serde_json::to_string_pretty(envelope)
        .map_err(|e| kernel_ir::idl::telemetry::TelemetryError::SerializationFault(e.to_string()))
}

/// Render the paginated Phase HUD for a `CheckReport` (six compact zones:
/// telemetry header, engine badges, posture, units, diagnostics, footer).
pub fn render_tty_hud(report: &CheckReport) -> String {
    let mut lines: Vec<String> = Vec::new();

    let total_pages = if report.diagnostics_page.total_pages == 0 {
        1
    } else {
        report.diagnostics_page.total_pages
    };

    // Zone 1 — telemetry header.
    let mut header = format!("LASAGNA CHECK · {}", scope_label(&report.scope));
    if let (Some(git_ref), Some(git_sha)) = (&report.git_ref, &report.git_sha) {
        header.push_str(&format!(" · {git_ref} @ {git_sha}"));
    }
    if report.offline {
        header.push_str(" · offline");
    }
    header.push_str(&format!(" · {}ms", report.elapsed_ms));
    if let Some(pct) = report.cache_hit_pct {
        header.push_str(&format!(" ({pct:.0}% cache)"));
    }
    header.push_str(&format!(" · p{}/{}", report.diagnostics_page.page, total_pages));
    lines.push(header);

    let errors = report
        .diagnostics_page
        .items
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count();
    let warnings = report
        .diagnostics_page
        .items
        .iter()
        .filter(|d| d.severity == Severity::Warning)
        .count();
    lines.push(format!(
        "engine: {} · {}E {}W ({}/{} shown) · trace: {}",
        layer_badges(&report.layer_health),
        errors,
        warnings,
        report.diagnostics_page.items.len(),
        report.diagnostics_page.total_diagnostics,
        trace_short(&report.trace_id)
    ));

    // Zone 2 — phase posture strip.
    if !report.phase_posture.is_empty() {
        let posture: Vec<String> = report
            .phase_posture
            .iter()
            .map(|(phase, count)| format!("{}:{}", phase.0, count))
            .collect();
        lines.push(format!("posture: {}", posture.join(" ")));
    }

    // Zone 3 — unit posture (summary + compact per-unit rows).
    if let Some(summary) = &report.unit_summary {
        lines.push(format!(
            "units: {} total · {} failing · {} drifting · {} nominal hidden",
            summary.total, summary.failing, summary.drifting, summary.nominal_hidden
        ));
    }
    for u in &report.units {
        lines.push(format!(
            "  {} · {} · {} · {} · {}E/{}W",
            u.unit.0,
            unit_kind_label(u.kind),
            u.current_phase.0,
            phase_status_label(u.phase_status),
            u.errors.unwrap_or(0),
            u.warnings.unwrap_or(0)
        ));
    }

    // Zone 4 — cross-phase couplings.
    if !report.cross_phase_edges.is_empty() {
        let mismatches = report
            .cross_phase_edges
            .iter()
            .filter(|e| e.pin_status == PinStatus::Mismatch)
            .count();
        lines.push(format!(
            "couplings: {} edges · {} pin mismatch",
            report.cross_phase_edges.len(),
            mismatches
        ));
    }

    // Zone 5 — hygiene + paginated diagnostics sorted by exit precedence.
    let h = &report.hygiene;
    lines.push(format!(
        "hygiene: {} hot files · {} pragmas · {} debt · frozen {} · {} dirty · {} scope leaks · {} hard-lock · {} zero-loc",
        h.token_warn_files.len(),
        h.active_pragmas.len(),
        h.baseline_debt_count,
        yes_no(h.is_baseline_frozen),
        h.dirty_files_count,
        h.scope_violations,
        h.hard_lock_violations,
        h.zero_loc_violations
    ));
    if !report.diagnostics_page.items.is_empty() {
        lines.push(format!(
            "diagnostics (page {}/{}, {} shown):",
            report.diagnostics_page.page,
            total_pages,
            report.diagnostics_page.items.len()
        ));
        for d in precedence_sorted(&report.diagnostics_page.items) {
            lines.push(diagnostic_line(d));
        }
    }

    // Zone 6 — state footer.
    lines.push(render_tty_footer(&report.footer));
    lines.join("\n")
}

/// Render any `ScreenPayload` variant as its compact deterministic TTY screen.
pub fn render_tty_screen(screen: &ScreenPayload<'_>) -> String {
    match screen {
        ScreenPayload::Check(r) => render_tty_hud(r),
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

/// Render a `LasagnaAgentScreenEnvelope` back into a compact TTY screen
/// (the human mirror of the agent-json contract).
pub fn render_tty_envelope(envelope: &LasagnaAgentScreenEnvelope) -> String {
    let mut lines: Vec<String> = Vec::new();

    let mut header = format!(
        "LASAGNA {} · cmd: {} · {}",
        screen_id_label(&envelope.screen_id),
        envelope.command,
        scope_label(&envelope.scope)
    );
    header.push_str(&format!(" · trace: {}", envelope.trace_id));
    header.push_str(&format!(" · exit: {}", envelope.exit_code));
    lines.push(header);

    if let Some(health) = &envelope.layer_health {
        lines.push(format!("engine: {}", layer_badges(health)));
    }
    if let Some(summary) = &envelope.unit_summary {
        lines.push(format!(
            "units: {} total · {} failing · {} drifting · {} nominal hidden",
            summary.total, summary.failing, summary.drifting, summary.nominal_hidden
        ));
    } else if let Some(units) = &envelope.units {
        lines.push(format!("units: {}", units.len()));
    }
    if let Some(posture) = &envelope.phase_posture {
        if !posture.is_empty() {
            let entries: Vec<String> =
                posture.iter().map(|(phase, count)| format!("{}:{}", phase.0, count)).collect();
            lines.push(format!("posture: {}", entries.join(" ")));
        }
    }
    if let Some(edges) = &envelope.cross_phase_edges {
        let mismatches = edges.iter().filter(|e| e.pin_status == PinStatus::Mismatch).count();
        lines.push(format!("couplings: {} edges · {} pin mismatch", edges.len(), mismatches));
    }
    if let Some(h) = &envelope.hygiene {
        lines.push(format!(
            "hygiene: {} hot files · {} pragmas · {} debt · frozen {} · {} dirty · {} scope leaks",
            h.token_warn_files.len(),
            h.active_pragmas.len(),
            h.baseline_debt_count,
            yes_no(h.is_baseline_frozen),
            h.dirty_files_count,
            h.scope_violations
        ));
    }
    if !envelope.items.is_empty() {
        lines.push(format!("items: {}", envelope.items.len()));
        for item in &envelope.items {
            lines.push(screen_item_line(item));
        }
    }
    if let Some(p) = &envelope.pagination {
        lines.push(pagination_line(p));
    }
    if envelope.truncated == Some(true) {
        lines.push("truncated: yes".to_string());
    }
    match &envelope.footer {
        Some(footer) => lines.push(render_tty_footer(footer)),
        None => lines.push(format!("EXIT {}", envelope.exit_code)),
    }
    lines.join("\n")
}

// ---------------------------------------------------------------------------
// Envelope conversions (CheckReport / ScreenPayload → LasagnaAgentScreenEnvelope)
// ---------------------------------------------------------------------------

/// Convert a `CheckReport` into the uniform agent-json envelope, mapping the
/// current diagnostics page into `items` (sorted by exit precedence) and
/// carrying posture, units, couplings, hygiene, pagination, and footer.
pub fn check_report_to_envelope(
    report: &CheckReport,
    command: &str,
    screen_id: ScreenId,
) -> LasagnaAgentScreenEnvelope {
    LasagnaAgentScreenEnvelope {
        schema_version: SCREEN_ENVELOPE_SCHEMA_VERSION.to_string(),
        screen_id,
        command: command.to_string(),
        trace_id: hex_id(&report.trace_id),
        git_ref: report.git_ref.clone(),
        git_sha: report.git_sha.clone(),
        offline: Some(report.offline),
        elapsed_ms: Some(report.elapsed_ms),
        cache_hit_pct: report.cache_hit_pct,
        scope: report.scope.clone(),
        exit_code: report.exit_code,
        layer_health: Some(report.layer_health),
        phase_posture: Some(report.phase_posture.clone()),
        units: Some(report.units.clone()),
        unit_summary: report.unit_summary.clone(),
        cross_phase_edges: Some(report.cross_phase_edges.clone()),
        hygiene: Some(report.hygiene.clone()),
        pagination: report.pagination.clone(),
        truncated: Some(report.truncated),
        items: diagnostics_to_items(&report.diagnostics_page.items),
        footer: Some(report.footer.clone()),
    }
}

/// Map any `ScreenPayload` variant into the uniform agent-json envelope.
/// Non-check screens carry no footer (per the screen registry: footers are
/// required only for `check.global` / `check.scoped`); their next actions are
/// surfaced by the TTY renderers and by per-item `actions`.
pub fn screen_to_envelope(
    screen: &ScreenPayload<'_>,
    command: &str,
    screen_id: ScreenId,
) -> LasagnaAgentScreenEnvelope {
    match screen {
        ScreenPayload::Check(r) => check_report_to_envelope(r, command, screen_id),
        ScreenPayload::Ctx(r) => ctx_envelope(r, command, screen_id),
        ScreenPayload::Promote(r) => promote_envelope(r, command, screen_id),
        ScreenPayload::Demote(r) => demote_envelope(r, command, screen_id),
        ScreenPayload::Sweep(r) => sweep_envelope(r, command, screen_id),
        ScreenPayload::ContractDiff(r) => contract_diff_envelope(r, command, screen_id),
        ScreenPayload::Codegen(r) => codegen_envelope(r, command, screen_id),
        ScreenPayload::Init(r) => init_envelope(r, command, screen_id),
        ScreenPayload::PluginDoctor(r) => plugin_doctor_envelope(r, command, screen_id),
        ScreenPayload::ActionReceipt(r) => receipt_envelope(r, command, screen_id),
    }
}

// ---------------------------------------------------------------------------
// Per-screen TTY renderers
// ---------------------------------------------------------------------------

fn render_ctx_screen(r: &ContextPackReport) -> String {
    let mut lines = vec![
        format!(
            "LASAGNA CTX · {} · phase {} · tier: {}",
            scope_label(&r.scope),
            r.phase.0,
            r.tier_trace
        ),
        format!(
            "compile: {} · {}",
            if r.compile_check_passed { "PASS" } else { "FAIL" },
            r.compile_check_detail
        ),
        format!(
            "tokens: {}/{} · files: {} · chunk: {}/{} · cursor: {} → {}",
            r.tokens_used,
            r.tokens_budget,
            r.total_files,
            r.chunk_index,
            r.total_chunks,
            opt_str(&r.cursor),
            opt_str(&r.next_cursor)
        ),
        format!(
            "writable-now: {} · locked: {} · excluded: {}",
            join_or_none(&r.writable_now),
            join_or_none(&r.locked),
            join_or_none(&r.excluded)
        ),
    ];
    if !r.files.is_empty() {
        lines.push("files:".to_string());
        for f in &r.files {
            let cap = f.cap.map(|c| format!(" (cap {c})")).unwrap_or_default();
            lines.push(format!("  {} · {} · {} tok{} · {}", f.tier, f.path.display(), f.tokens, cap, f.status));
        }
    }
    if !r.deferred.is_empty() {
        let rows: Vec<String> = r
            .deferred
            .iter()
            .map(|d| format!("{} ({} tok)", d.path.display(), d.tokens))
            .collect();
        lines.push(format!("deferred: {}", rows.join(", ")));
    }
    if let Some(remediation) = &r.overflow_remediation {
        lines.push(format!("overflow: {remediation}"));
    }
    lines.push(exit_line(r.exit_code, &r.next_actions));
    lines.join("\n")
}

fn render_promote_screen(r: &PromoteReport) -> String {
    let dry_run = if r.dry_run { " · dry-run" } else { "" };
    let mut lines = vec![format!(
        "LASAGNA PROMOTE · unit: {} · {} ──▶ {} · approval: {}{} · {}ms",
        r.unit.0,
        r.from_phase.0,
        r.to_phase.0,
        approval_label(r.approval),
        dry_run,
        r.elapsed_ms
    )];
    if let Some(signer) = &r.signer {
        let verifier = r.verifier_label.clone().unwrap_or_default();
        lines.push(format!("signer: {signer} · verifier: {verifier}"));
    }
    if r.e2e_total > 0 {
        lines.push(format!(
            "e2e: {}/{} green · fake fallback: {} · tests: {}",
            r.e2e_passed,
            r.e2e_total,
            yes_no(r.allow_fake_fallback),
            join_or_none(&r.test_globs)
        ));
    }
    if let Some(floor) = &r.upstream_floor {
        lines.push(format!("upstream floor: {}", floor.0));
    }
    lines.push(format!("engine: {}", layer_badges(&r.layer_health)));
    let passed = r.gates.iter().filter(|g| g.passed).count();
    lines.push(format!("gates: {}/{} passed", passed, r.gates.len()));
    for g in &r.gates {
        lines.push(format!(
            "  [{}] {} · {}",
            if g.passed { "PASS" } else { "FAIL" },
            g.label,
            g.detail
        ));
    }
    lines.push(format!("blockers: {}", r.blockers.len()));
    for d in precedence_sorted(&r.blockers) {
        lines.push(diagnostic_line(d));
    }
    if let Some(shift) = &r.mutability_shift {
        lines.push(format!(
            "mutability: writable {} · locked {} · mount {}",
            join_or_none(&shift.writable_now),
            join_or_none(&shift.locked),
            shift.app_mount
        ));
    }
    if !r.ledger.is_empty() {
        lines.push("ledger:".to_string());
        for entry in &r.ledger {
            lines.push(format!("  ✔ {} · {}", entry.label, entry.detail));
        }
    }
    lines.push(exit_line(r.exit_code, &r.next_actions));
    lines.join("\n")
}

fn render_demote_screen(r: &DemoteReport) -> String {
    let denied = if r.denied { " · DENIED" } else { "" };
    let mut lines = vec![format!(
        "LASAGNA DEMOTE · unit: {} · {} ──▶ {} · soft: {} · cascade: {} · approval: {}{}",
        r.unit.0,
        r.from_phase.0,
        r.to_phase.0,
        yes_no(r.soft),
        yes_no(r.cascade),
        r.approval_label,
        denied
    )];
    lines.push(format!("reason: {}", r.reason));
    if let Some(hash) = &r.pre_restore_diff_hash {
        lines.push(format!("pre-restore diff: {hash}"));
    }
    if !r.impact_rows.is_empty() {
        lines.push("impact:".to_string());
        for row in &r.impact_rows {
            lines.push(format!(
                "  {} · {} · {} → {} · {} · approval: {}",
                row.unit.0,
                unit_kind_label(row.kind),
                row.from_phase.0,
                row.to_label,
                row.impact,
                row.approval_label
            ));
        }
    }
    lines.push(format!("blockers: {}", r.blockers.len()));
    for d in precedence_sorted(&r.blockers) {
        lines.push(diagnostic_line(d));
    }
    lines.push(exit_line(r.exit_code, &r.next_actions));
    lines.join("\n")
}

fn render_sweep_screen(r: &SweepReport) -> String {
    let mut lines = vec![
        format!(
            "LASAGNA SWEEP · {} · base: {} · quarantine: {} ({})",
            scope_label(&r.scope),
            r.base_sha,
            r.quarantine_id,
            r.quarantine_dir.display()
        ),
        format!(
            "non-destructive: {} · tamper: {} · artifacts: {} ({} bytes)",
            yes_no(r.non_destructive),
            yes_no(r.tamper_detected),
            r.total_artifacts,
            r.total_bytes
        ),
    ];
    for row in &r.rows {
        lines.push(format!(
            "  {} · {} · {} · {} · ×{}",
            sweep_violation_label(row.violation),
            row.path,
            row.pre_blake3_short,
            row.disposition,
            row.count
        ));
    }
    if let Some(warning) = &r.post_sweep_warning {
        lines.push(format!("post-sweep: {warning}"));
    }
    lines.push(exit_line(r.exit_code, &r.next_actions));
    lines.join("\n")
}

fn render_contract_diff_screen(r: &ContractDiffReport) -> String {
    let anchor = r.published_anchor.clone().unwrap_or_else(|| "none".to_string());
    let max = r.max_dependents.map(|m| m.to_string()).unwrap_or_else(|| "unlimited".to_string());
    let mut lines = vec![
        format!(
            "LASAGNA CONTRACT DIFF · target: {} · phase {} · base: {} · topology: {}",
            r.target.0, r.target_phase.0, r.base_ref, r.topology_mode
        ),
        format!(
            "abi: {} ──▶ {} · blast: {} (max: {}) · anchor: {} · offline: {}",
            r.old_abi_hash, r.new_abi_hash, r.blast_count, max, anchor, yes_no(r.offline)
        ),
        format!(
            "transitive deps: {} · violations: {} · diffs: {} · consumers: {}",
            r.transitive_deps.len(),
            r.violations.len(),
            r.diffs.len(),
            r.consumers.len()
        ),
    ];
    for d in precedence_sorted(&r.violations) {
        lines.push(diagnostic_line(d));
    }
    for e in &r.diffs {
        lines.push(format!(
            "  {} · {}:{}:{} · {} · {} · {}",
            e.status_tag,
            e.file.display(),
            e.line,
            e.col,
            e.target_label,
            e.summary,
            e.note
        ));
    }
    for c in &r.consumers {
        lines.push(format!(
            "  {} · {} · {} · {}",
            c.consumer.0,
            unit_kind_label(c.kind),
            c.phase.0,
            c.status
        ));
    }
    lines.push(pagination_line(&r.page));
    lines.push(exit_line(r.exit_code, &r.next_actions));
    lines.join("\n")
}

fn render_codegen_screen(r: &CodegenReport) -> String {
    let mut lines = vec![
        format!(
            "LASAGNA CONTRACT CODEGEN · target: {} · strict: {}",
            r.target.0,
            yes_no(r.strict)
        ),
        format!(
            "idl: {} (blake3 {}) · gen: blake3 {} · parity: {}",
            r.idl_kind,
            r.idl_blake3,
            r.gen_blake3,
            if r.parity_ok { "OK" } else { "FAIL" }
        ),
        format!("violations: {}", r.violations.len()),
    ];
    for v in &r.violations {
        lines.push(format!(
            "  {}:{}:{} · {} · {}",
            v.file.display(),
            v.line,
            v.col,
            v.rule_id,
            v.detail
        ));
    }
    if let Some(hint) = &r.fix_hint {
        lines.push(format!("fix: {hint}"));
    }
    lines.push(exit_line(r.exit_code, &r.next_actions));
    lines.join("\n")
}

fn render_init_screen(r: &InitReport) -> String {
    let aborted = if r.aborted { " · ABORTED" } else { "" };
    let low_mass = if r.low_mass_warning { " · low-mass warning" } else { "" };
    let flags = match &r.flags_summary {
        Some(summary) => format!(" · flags: {summary}"),
        None => String::new(),
    };
    let mut lines = vec![
        format!(
            "LASAGNA INIT · preset: {} · lang: {} · loc: {}{}{}",
            r.preset_ref, r.detected_lang, r.brownfield_loc, aborted, low_mass
        ),
        format!(
            "harnesses: {} · legacy: {} dirs / {} loc · baseline: {} total / {} frozen",
            r.harness_count, r.legacy_dirs, r.legacy_loc, r.baseline_total, r.baseline_frozen
        ),
        format!(
            "commit: {} steps · rollback: {} steps{}",
            r.commit_steps.len(),
            r.rollback_steps.len(),
            flags
        ),
    ];
    if !r.baseline_clusters.is_empty() {
        lines.push("baseline clusters:".to_string());
        for c in &r.baseline_clusters {
            lines.push(format!("  {} · ×{} · worst: {} · {}", c.cluster, c.count, c.worst_unit, c.impact));
        }
    }
    if !r.failures.is_empty() {
        lines.push(format!("failures: {}", r.failures.len()));
        for d in precedence_sorted(&r.failures) {
            lines.push(diagnostic_line(d));
        }
    }
    lines.push(format!("engine: {}", layer_badges(&r.layer_health)));
    if let Some(repro) = &r.repro_command {
        lines.push(format!("repro: {repro}"));
    }
    lines.push(exit_line(r.exit_code, &r.next_actions));
    lines.join("\n")
}

fn render_plugin_doctor_screen(r: &PluginDoctorReport) -> String {
    let mut lines = vec![
        format!(
            "LASAGNA PLUGIN DOCTOR · lockfile: {} · abi: {} · offline: {} · timeout: {}ms",
            r.lockfile.display(),
            r.abi_version,
            yes_no(r.offline),
            r.stdio_timeout_ms
        ),
        format!("env scrub: {} vars · rows: {}", r.env_scrub_count, r.rows.len()),
    ];
    for row in &r.rows {
        lines.push(format!(
            "  {} · {} · {} · {}",
            row.id,
            row.runtime,
            if row.passed { "PASS" } else { "FAIL" },
            row.diagnostic
        ));
    }
    if !r.faults.is_empty() {
        lines.push(format!("faults: {}", r.faults.len()));
        for d in precedence_sorted(&r.faults) {
            lines.push(diagnostic_line(d));
        }
    }
    lines.push(exit_line(r.exit_code, &r.next_actions));
    lines.join("\n")
}

fn render_receipt_screen(r: &ActionReceiptReport) -> String {
    let mut lines = vec![format!(
        "LASAGNA RECEIPT · {} · {} · trace: {}",
        r.command,
        scope_label(&r.scope),
        hex_id(&r.trace_id)
    )];
    for summary in &r.summary_lines {
        lines.push(format!("  {summary}"));
    }
    lines.push(format!("items: {}", r.items.len()));
    for item in &r.items {
        lines.push(screen_item_line(item));
    }
    if let Some(p) = &r.pagination {
        lines.push(pagination_line(p));
    }
    lines.push(exit_line(r.exit_code, &r.next_actions));
    lines.join("\n")
}

// ---------------------------------------------------------------------------
// Per-screen envelope builders
// ---------------------------------------------------------------------------

fn base_envelope(
    command: &str,
    screen_id: ScreenId,
    trace_id: &[u8; 16],
    elapsed_ms: u64,
    exit_code: u8,
    scope: ExecutionScope,
) -> LasagnaAgentScreenEnvelope {
    LasagnaAgentScreenEnvelope {
        schema_version: SCREEN_ENVELOPE_SCHEMA_VERSION.to_string(),
        screen_id,
        command: command.to_string(),
        trace_id: hex_id(trace_id),
        git_ref: None,
        git_sha: None,
        offline: None,
        elapsed_ms: Some(elapsed_ms),
        cache_hit_pct: None,
        scope,
        exit_code,
        layer_health: None,
        phase_posture: None,
        units: None,
        unit_summary: None,
        cross_phase_edges: None,
        hygiene: None,
        pagination: None,
        truncated: None,
        items: Vec::new(),
        footer: None,
    }
}

/// Heuristic unit scope: `apps.*` units map to `App`, everything else to
/// `Domain` (deterministic, derived from the unit id namespace).
fn unit_scope(unit: &UnitId) -> ExecutionScope {
    if unit.0.starts_with("apps.") {
        ExecutionScope::App { target: unit.0.clone() }
    } else {
        ExecutionScope::Domain { target: unit.0.clone() }
    }
}

fn ctx_envelope(r: &ContextPackReport, command: &str, screen_id: ScreenId) -> LasagnaAgentScreenEnvelope {
    let mut env = base_envelope(command, screen_id, &r.trace_id, r.elapsed_ms, r.exit_code, r.scope.clone());
    env.items = r
        .files
        .iter()
        .enumerate()
        .map(|(i, f)| ScreenItem {
            item_id: format!("ctx-{}", i + 1),
            kind: ScreenItemKind::CtxChunk,
            rule_id: None,
            severity: None,
            exit_code: None,
            pipeline_layer: None,
            unit: None,
            phase: Some(r.phase.0.clone()),
            next_phase: None,
            location: Some(ScreenLocation {
                file: f.path.display().to_string(),
                line: None,
                col: None,
            }),
            boundary_locks: None,
            tokens: Some(f.tokens),
            hash_before: None,
            hash_after: None,
            summary: format!("{} · {} · {}", f.tier, f.mode, f.status),
            content: f.snippet.clone(),
            evidence: None,
            actions: Vec::new(),
            occurrences: Vec::new(),
        })
        .collect();
    env.pagination = Some(PaginationState::Cursor {
        cursor: r.cursor.clone(),
        next_cursor: r.next_cursor.clone(),
        has_more: r.next_cursor.is_some(),
        tokens_used: Some(r.tokens_used),
        tokens_budget: Some(r.tokens_budget),
        next_argv: None,
    });
    env
}

fn promote_envelope(r: &PromoteReport, command: &str, screen_id: ScreenId) -> LasagnaAgentScreenEnvelope {
    let mut env = base_envelope(
        command,
        screen_id,
        &r.trace_id,
        r.elapsed_ms,
        r.exit_code,
        unit_scope(&r.unit),
    );
    env.layer_health = Some(r.layer_health);
    let mut items: Vec<ScreenItem> = r
        .gates
        .iter()
        .enumerate()
        .map(|(i, g)| ScreenItem {
            item_id: format!("gate-{}", i + 1),
            kind: ScreenItemKind::TransitionStep,
            summary: format!("{} · {}", g.label, if g.passed { "PASS" } else { "FAIL" }),
            content: Some(g.detail.clone()),
            next_phase: Some(r.to_phase.0.clone()),
            ..empty_screen_item()
        })
        .collect();
    items.extend(r.ledger.iter().enumerate().map(|(i, e)| ScreenItem {
        item_id: format!("ledger-{}", i + 1),
        kind: ScreenItemKind::TransitionStep,
        summary: e.label.clone(),
        content: Some(e.detail.clone()),
        next_phase: Some(r.to_phase.0.clone()),
        ..empty_screen_item()
    }));
    if let Some(shift) = &r.mutability_shift {
        items.push(ScreenItem {
            item_id: "mutability".to_string(),
            kind: ScreenItemKind::TransitionStep,
            summary: "mutability shift".to_string(),
            content: Some(format!(
                "writable: {} · locked: {} · mount: {}",
                join_or_none(&shift.writable_now),
                join_or_none(&shift.locked),
                shift.app_mount
            )),
            next_phase: Some(r.to_phase.0.clone()),
            ..empty_screen_item()
        });
    }
    items.extend(diagnostics_to_items(&r.blockers));
    env.items = items;
    env
}

fn demote_envelope(r: &DemoteReport, command: &str, screen_id: ScreenId) -> LasagnaAgentScreenEnvelope {
    let mut env = base_envelope(
        command,
        screen_id,
        &r.trace_id,
        r.elapsed_ms,
        r.exit_code,
        unit_scope(&r.unit),
    );
    let mut items: Vec<ScreenItem> = r
        .impact_rows
        .iter()
        .enumerate()
        .map(|(i, row)| ScreenItem {
            item_id: format!("impact-{}", i + 1),
            kind: ScreenItemKind::TransitionStep,
            summary: format!("{} · {} · {} → {}", row.unit.0, unit_kind_label(row.kind), row.from_phase.0, row.to_label),
            content: Some(format!("{} · approval: {}", row.impact, row.approval_label)),
            next_phase: Some(r.to_phase.0.clone()),
            ..empty_screen_item()
        })
        .collect();
    items.extend(diagnostics_to_items(&r.blockers));
    env.items = items;
    env
}

fn sweep_envelope(r: &SweepReport, command: &str, screen_id: ScreenId) -> LasagnaAgentScreenEnvelope {
    let mut env = base_envelope(command, screen_id, &r.trace_id, r.elapsed_ms, r.exit_code, r.scope.clone());
    env.items = r
        .rows
        .iter()
        .enumerate()
        .map(|(i, row)| ScreenItem {
            item_id: format!("sweep-{}", i + 1),
            kind: ScreenItemKind::ArtifactMutation,
            rule_id: Some(sweep_violation_label(row.violation).to_string()),
            location: Some(ScreenLocation {
                file: row.path.clone(),
                line: None,
                col: None,
            }),
            hash_before: Some(row.pre_blake3_short.clone()),
            summary: format!("{} · ×{}", row.disposition, row.count),
            ..empty_screen_item()
        })
        .collect();
    env
}

fn contract_diff_envelope(r: &ContractDiffReport, command: &str, screen_id: ScreenId) -> LasagnaAgentScreenEnvelope {
    let mut env = base_envelope(
        command,
        screen_id,
        &r.trace_id,
        r.elapsed_ms,
        r.exit_code,
        ExecutionScope::Domain { target: r.target.0.clone() },
    );
    env.offline = Some(r.offline);
    let mut items: Vec<ScreenItem> = r
        .diffs
        .iter()
        .enumerate()
        .map(|(i, e)| ScreenItem {
            item_id: format!("diff-{}", i + 1),
            kind: ScreenItemKind::ContractDiff,
            location: Some(ScreenLocation {
                file: e.file.display().to_string(),
                line: Some(e.line),
                col: Some(e.col),
            }),
            summary: format!("{} · {} · {}", e.status_tag, e.target_label, e.summary),
            content: Some(e.diff_lines.join("\n")),
            ..empty_screen_item()
        })
        .collect();
    items.extend(r.consumers.iter().enumerate().map(|(i, c)| ScreenItem {
        item_id: format!("consumer-{}", i + 1),
        kind: ScreenItemKind::ContractDiff,
        summary: format!("{} · {} · {}", c.consumer.0, c.phase.0, c.status),
        content: Some(format!(
            "{} · pinned: {} · live: {}",
            unit_kind_label(c.kind),
            c.pinned_abi.clone().unwrap_or_else(|| "-".to_string()),
            c.live_abi
        )),
        ..empty_screen_item()
    }));
    items.extend(diagnostics_to_items(&r.violations));
    env.items = items;
    env.pagination = Some(r.page.clone());
    env
}

fn codegen_envelope(r: &CodegenReport, command: &str, screen_id: ScreenId) -> LasagnaAgentScreenEnvelope {
    let mut env = base_envelope(
        command,
        screen_id,
        &r.trace_id,
        r.elapsed_ms,
        r.exit_code,
        ExecutionScope::Domain { target: r.target.0.clone() },
    );
    env.items = r
        .violations
        .iter()
        .enumerate()
        .map(|(i, v)| ScreenItem {
            item_id: format!("gen-{}", i + 1),
            kind: ScreenItemKind::Diagnostic,
            rule_id: Some(v.rule_id.clone()),
            location: Some(ScreenLocation {
                file: v.file.display().to_string(),
                line: Some(v.line),
                col: Some(v.col),
            }),
            summary: v.detail.clone(),
            ..empty_screen_item()
        })
        .collect();
    env
}

fn init_envelope(r: &InitReport, command: &str, screen_id: ScreenId) -> LasagnaAgentScreenEnvelope {
    let mut env = base_envelope(command, screen_id, &r.trace_id, r.elapsed_ms, r.exit_code, ExecutionScope::Global);
    env.layer_health = Some(r.layer_health);
    env.phase_posture = Some(r.phase_posture.clone());
    let mut items: Vec<ScreenItem> = r
        .baseline_clusters
        .iter()
        .enumerate()
        .map(|(i, c)| ScreenItem {
            item_id: format!("baseline-{}", i + 1),
            kind: ScreenItemKind::Diagnostic,
            summary: format!("{} · ×{} · worst: {}", c.cluster, c.count, c.worst_unit),
            content: Some(c.impact.clone()),
            ..empty_screen_item()
        })
        .collect();
    items.extend(diagnostics_to_items(&r.failures));
    env.items = items;
    env.footer = Some(CheckStateFooter {
        exit_code: r.exit_code,
        status: status_for_exit_code(r.exit_code),
        token_count: 0,
        next_actions: r.next_actions.clone(),
    });
    env
}

fn plugin_doctor_envelope(r: &PluginDoctorReport, command: &str, screen_id: ScreenId) -> LasagnaAgentScreenEnvelope {
    let mut env = base_envelope(command, screen_id, &r.trace_id, r.elapsed_ms, r.exit_code, ExecutionScope::Global);
    env.offline = Some(r.offline);
    let mut items: Vec<ScreenItem> = r
        .rows
        .iter()
        .enumerate()
        .map(|(i, row)| ScreenItem {
            item_id: format!("plugin-{}", i + 1),
            kind: ScreenItemKind::PluginStatus,
            summary: format!("{} · {} · {}", row.id, row.runtime, if row.passed { "PASS" } else { "FAIL" }),
            content: Some(row.diagnostic.clone()),
            ..empty_screen_item()
        })
        .collect();
    items.extend(diagnostics_to_items(&r.faults));
    env.items = items;
    env
}

fn receipt_envelope(r: &ActionReceiptReport, command: &str, screen_id: ScreenId) -> LasagnaAgentScreenEnvelope {
    let mut env = base_envelope(command, screen_id, &r.trace_id, r.elapsed_ms, r.exit_code, r.scope.clone());
    env.items = r.items.clone();
    env.pagination = r.pagination.clone();
    env
}

// ---------------------------------------------------------------------------
// Shared mapping + label helpers (all pure)
// ---------------------------------------------------------------------------

fn empty_screen_item() -> ScreenItem {
    ScreenItem {
        item_id: String::new(),
        kind: ScreenItemKind::Diagnostic,
        rule_id: None,
        severity: None,
        exit_code: None,
        pipeline_layer: None,
        unit: None,
        phase: None,
        next_phase: None,
        location: None,
        boundary_locks: None,
        tokens: None,
        hash_before: None,
        hash_after: None,
        summary: String::new(),
        content: None,
        evidence: None,
        actions: Vec::new(),
        occurrences: Vec::new(),
    }
}

fn diagnostics_to_items(diagnostics: &[Diagnostic]) -> Vec<ScreenItem> {
    precedence_sorted(diagnostics)
        .into_iter()
        .enumerate()
        .map(|(i, d)| diagnostic_to_screen_item(d, i))
        .collect()
}

fn diagnostic_to_screen_item(d: &Diagnostic, index: usize) -> ScreenItem {
    let occurrences = match &d.span {
        Some(span) => vec![ScreenOccurrence {
            file: d.file.display().to_string(),
            line: span.start_line,
            col: span.start_col,
            symbol: d.symbol.clone(),
            snippet: d.snippet.clone(),
        }],
        None => Vec::new(),
    };
    ScreenItem {
        item_id: format!("diag-{}", index + 1),
        kind: ScreenItemKind::Diagnostic,
        rule_id: Some(d.rule_id.clone()),
        severity: Some(d.severity),
        exit_code: Some(d.exit_code),
        pipeline_layer: Some(d.pipeline_layer),
        unit: d.unit.clone(),
        phase: d.phase.as_ref().map(|p| p.0.clone()),
        next_phase: None,
        location: Some(ScreenLocation {
            file: d.file.display().to_string(),
            line: d.span.as_ref().map(|s| s.start_line),
            col: d.span.as_ref().map(|s| s.start_col),
        }),
        boundary_locks: None,
        tokens: None,
        hash_before: None,
        hash_after: None,
        summary: d.message.clone(),
        content: Some(d.agent_fix_hint.clone()),
        evidence: None,
        actions: d.actions.clone(),
        occurrences,
    }
}

/// Stable sort by exit precedence, then severity, then rule id (§3.4 HUD law).
fn precedence_sorted(diagnostics: &[Diagnostic]) -> Vec<&Diagnostic> {
    let mut sorted: Vec<&Diagnostic> = diagnostics.iter().collect();
    sorted.sort_by(|a, b| {
        exit_precedence_rank(a.exit_code)
            .cmp(&exit_precedence_rank(b.exit_code))
            .then(a.severity.cmp(&b.severity))
            .then_with(|| a.rule_id.cmp(&b.rule_id))
    });
    sorted
}

fn diagnostic_line(d: &Diagnostic) -> String {
    let sev = match d.severity {
        Severity::Error => 'E',
        Severity::Warning => 'W',
        Severity::Info => 'I',
    };
    let mut location = d.file.display().to_string();
    if let Some(span) = &d.span {
        location.push_str(&format!(":{}:{}", span.start_line, span.start_col));
    }
    let unit_phase = match (&d.unit, &d.phase) {
        (Some(unit), Some(phase)) => format!("{}@{}", unit, phase.0),
        (Some(unit), None) => unit.clone(),
        (None, Some(phase)) => phase.0.clone(),
        (None, None) => "-".to_string(),
    };
    format!(
        "  {sev}{}/{} · {} · {} · {} · {}",
        d.exit_code,
        pipeline_layer_label(d.pipeline_layer),
        d.rule_id,
        location,
        unit_phase,
        d.message
    )
}

fn screen_item_line(item: &ScreenItem) -> String {
    let mut line = format!("  [{}] {}", item_kind_label(item.kind), item.summary);
    if let Some(rule) = &item.rule_id {
        line.push_str(&format!(" · {rule}"));
    }
    if let Some(sev) = item.severity {
        line.push_str(&format!(" · {}", severity_label(sev)));
    }
    if let Some(code) = item.exit_code {
        line.push_str(&format!(" · exit {code}"));
    }
    if let Some(loc) = &item.location {
        line.push_str(&format!(" · {}", loc.file));
        if let Some(l) = loc.line {
            line.push_str(&format!(":{l}"));
            if let Some(c) = loc.col {
                line.push_str(&format!(":{c}"));
            }
        }
    }
    if let Some(tokens) = item.tokens {
        line.push_str(&format!(" · {tokens} tok"));
    }
    line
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
            let mut s = format!("pagination: page_limit p{page}/{total_pages} · limit {limit} · {total_items} items");
            if *bypassed {
                s.push_str(" · bypassed");
                if let Some(reason) = bypass_reason {
                    s.push_str(&format!(" ({})", bypass_reason_label(*reason)));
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
                opt_str(cursor),
                opt_str(next_cursor),
                yes_no(*has_more)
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

fn exit_line(exit_code: u8, actions: &[AgentAction]) -> String {
    let mut line = format!("EXIT {exit_code}");
    if !actions.is_empty() {
        let cmds: Vec<String> = actions.iter().map(|a| format!("`{}`", a.argv.join(" "))).collect();
        line.push_str(&format!(" · Next: {}", cmds.join(" | ")));
    }
    line
}

fn layer_badges(health: &[LayerStatus; 7]) -> String {
    let mut s = String::new();
    for (i, status) in health.iter().enumerate() {
        if i > 0 {
            s.push(' ');
        }
        s.push_str(&format!("L{}:{}", i, layer_status_label(*status)));
    }
    s
}

fn scope_label(scope: &ExecutionScope) -> String {
    match scope {
        ExecutionScope::Global => "global".to_string(),
        ExecutionScope::Wave { target } => format!("wave:{target}"),
        ExecutionScope::Domain { target } => format!("domain:{target}"),
        ExecutionScope::App { target } => format!("app:{target}"),
    }
}

fn status_label(status: FooterStatus) -> &'static str {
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

fn layer_status_label(status: LayerStatus) -> &'static str {
    match status {
        LayerStatus::Pass => "pass",
        LayerStatus::Warn => "warn",
        LayerStatus::Fail => "fail",
        LayerStatus::Skip => "skip",
    }
}

fn phase_status_label(status: PhaseStatus) -> &'static str {
    match status {
        PhaseStatus::Complete => "complete",
        PhaseStatus::Incomplete => "incomplete",
        PhaseStatus::DriftWarn => "drift_warn",
    }
}

fn severity_label(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Info => "info",
    }
}

fn pipeline_layer_label(layer: PipelineLayer) -> &'static str {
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

fn item_kind_label(kind: ScreenItemKind) -> &'static str {
    match kind {
        ScreenItemKind::Diagnostic => "diagnostic",
        ScreenItemKind::CtxChunk => "ctx_chunk",
        ScreenItemKind::ContractDiff => "contract_diff",
        ScreenItemKind::TransitionStep => "transition_step",
        ScreenItemKind::ArtifactMutation => "artifact_mutation",
        ScreenItemKind::PluginStatus => "plugin_status",
    }
}

fn bypass_reason_label(reason: BypassReason) -> &'static str {
    match reason {
        BypassReason::FileOutput => "file_output",
        BypassReason::Sarif => "sarif",
    }
}

fn sweep_violation_label(kind: kernel_ir::idl::reports::SweepViolationKind) -> &'static str {
    match kind {
        kernel_ir::idl::reports::SweepViolationKind::HardLockTamper => "HARD_LOCK_TAMPER",
        kernel_ir::idl::reports::SweepViolationKind::LegacyExpansion => "LEGACY_EXPANSION",
        kernel_ir::idl::reports::SweepViolationKind::OutOfScope => "OUT_OF_SCOPE",
        kernel_ir::idl::reports::SweepViolationKind::AutoPurgeStem => "AUTO_PURGE_STEM",
    }
}

fn approval_label(policy: kernel_ir::idl::lifecycle::ApprovalPolicy) -> &'static str {
    match policy {
        kernel_ir::idl::lifecycle::ApprovalPolicy::Auto => "auto",
        kernel_ir::idl::lifecycle::ApprovalPolicy::Signed => "signed",
    }
}

fn screen_id_label(id: &ScreenId) -> &'static str {
    match id {
        ScreenId::InitReceipt => "init.receipt",
        ScreenId::PresetList => "preset.list",
        ScreenId::PresetReceipt => "preset.receipt",
        ScreenId::DomainAddReceipt => "domain.add.receipt",
        ScreenId::ContractAddReceipt => "contract.add.receipt",
        ScreenId::ContractExtractReceipt => "contract.extract.receipt",
        ScreenId::ContractCodegenReport => "contract.codegen.report",
        ScreenId::ContractDiffReport => "contract.diff.report",
        ScreenId::ContractPinReceipt => "contract.pin.receipt",
        ScreenId::CheckGlobal => "check.global",
        ScreenId::CheckScoped => "check.scoped",
        ScreenId::CtxPack => "ctx.pack",
        ScreenId::SweepReceipt => "sweep.receipt",
        ScreenId::DemotePlan => "demote.plan",
        ScreenId::PromotePlan => "promote.plan",
        ScreenId::PromoteReceipt => "promote.receipt",
        ScreenId::PluginListDoctor => "plugin.list_doctor",
        ScreenId::PluginReceipt => "plugin.receipt",
        ScreenId::PluginDynamicCmd => "plugin.dynamic_cmd",
    }
}

fn opt_str(value: &Option<String>) -> String {
    value.clone().unwrap_or_else(|| "none".to_string())
}

fn yes_no(flag: bool) -> &'static str {
    if flag { "yes" } else { "no" }
}

fn join_or_none(parts: &[String]) -> String {
    if parts.is_empty() {
        "-".to_string()
    } else {
        parts.join(", ")
    }
}

const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

fn hex_id(bytes: &[u8; 16]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(HEX_DIGITS[(b >> 4) as usize] as char);
        s.push(HEX_DIGITS[(b & 0x0f) as usize] as char);
    }
    s
}

fn trace_short(bytes: &[u8; 16]) -> String {
    let mut s = String::with_capacity(8);
    for b in &bytes[..4] {
        s.push(HEX_DIGITS[(b >> 4) as usize] as char);
        s.push(HEX_DIGITS[(b & 0x0f) as usize] as char);
    }
    s
}
