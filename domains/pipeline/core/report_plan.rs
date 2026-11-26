//! Pure report-planning core (P3): `CheckReport` assembly (unit statuses,
//! cross-phase couplings, clusters, pagination, footer), deterministic
//! `REPO_MAP.md` rendering, and the baseline ratchet / prune helpers.
//!
//! Purity: zero fs/net/env/time and zero panicking APIs. Everything here is
//! derived from the snapshot, the collected diagnostics, and the check
//! options; time and cache telemetry arrive as pre-measured values.

// lasagna:waive ctx-bpe/token-budget until:P4 reason: report planning; split report/baseline/pagination at P4 approved_by: p3-boot-slice
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use kernel_ir::idl::lifecycle::{PhaseId, WriteAccess};
use kernel_ir::idl::reports::{CheckReport, CheckUnitDetail, DiagnosticCluster};
use kernel_ir::idl::telemetry::{
    AgentAction, AgentActionKind, CheckOptions, Diagnostic, DiagnosticPage, FooterStatus,
    HygieneReport, LayerHealth, LayerStatus, PaginationState, PhaseStatus, PipelineLayer, Severity,
    UnitPhaseStatus, UnitSummary,
};
use kernel_ir::idl::workspace::{
    BaselineEntry, BaselineFile, LayerKind, UnitId, UnitKind, WorkspaceSnapshot,
};

use super::precedence::{
    footer_status_for_exit, highest_exit_code, precedence_contenders,
};
use super::stage_plan::{
    effective_phase_spec, layer_of_file_in_unit, layer_segment, path_segments, phase_rank,
    unit_of_path,
};

/// Units-summary page size: the CLI paginates the unit table when the
/// workspace exceeds 12 non-nominal units (ARCH §4 command table).
const UNITS_PAGE_SIZE: u32 = 12;

/// Diagnostic page fallback when neither `--limit` nor config supplies one.
const DEFAULT_PAGE_SIZE: u32 = 50;

/// Diagnostic page ceiling fallback (mirrors `reporting.pagination
/// .max_page_size` default).
const MAX_PAGE_SIZE: u32 = 500;

/// Sample diagnostics kept per cluster.
const CLUSTER_SAMPLES: usize = 3;

// ---------------------------------------------------------------------------
// REPO_MAP.md
// ---------------------------------------------------------------------------

/// Deterministic `REPO_MAP.md` rendering: one row per unit (sorted by unit
/// root), kind/phase/contract-mode from the manifest, and the manifest
/// `depends_on` contract ids. The title phase is the highest unit phase.
pub fn build_repo_map_markdown(snap: &WorkspaceSnapshot) -> String {
    let mut rows: Vec<(String, String, String, String, String)> = Vec::new();
    let mut title_phase = snap
        .lifecycle_schema
        .phases
        .first()
        .map(|spec| spec.id.0.clone())
        .unwrap_or_else(|| snap.lifecycle_schema.initial_phase.0.clone());
    for (uid, unit) in &snap.units {
        let kind = unit_kind_str(unit.manifest.kind).to_string();
        let phase = unit.manifest.phase.0.clone();
        if phase_rank(&unit.manifest.phase)
            .unwrap_or(0)
            > phase_rank(&PhaseId(title_phase.clone())).unwrap_or(0)
        {
            title_phase = phase.clone();
        }
        let mode = match unit.manifest.contract_mode {
            kernel_ir::idl::workspace::ContractMode::Owned => "owned",
            kernel_ir::idl::workspace::ContractMode::Consumer => "consumer",
        }
        .to_string();
        let deps = if unit.manifest.depends_on.is_empty() {
            "—".to_string()
        } else {
            unit.manifest
                .depends_on
                .iter()
                .map(|pin| pin.contract_id.0.clone())
                .collect::<Vec<String>>()
                .join(", ")
        };
        rows.push((uid.0.clone(), kind, phase, mode, deps));
    }
    rows.sort();

    let mut out = String::new();
    out.push_str(&format!("# REPO_MAP.md (Phase: {title_phase})\n\n"));
    out.push_str("| Unit | Kind | Phase | Mode | Depends On |\n");
    out.push_str("|---|---|---|---|---|\n");
    for (unit, kind, phase, mode, deps) in rows {
        out.push_str(&format!("| `{unit}` | `{kind}` | `{phase}` | `{mode}` | {deps} |\n"));
    }
    out
}

fn unit_kind_str(kind: Option<UnitKind>) -> &'static str {
    match kind {
        Some(UnitKind::Domain) | None => "domain",
        Some(UnitKind::Kernel) => "kernel",
        Some(UnitKind::Plugin) => "plugin",
        Some(UnitKind::Contract) => "contract",
        Some(UnitKind::App) => "app",
        Some(UnitKind::Frontend) => "frontend",
        Some(UnitKind::Platform) => "platform",
        Some(UnitKind::Package) => "package",
        Some(UnitKind::Infra) => "infra",
    }
}

// ---------------------------------------------------------------------------
// Baseline ratchet / prune
// ---------------------------------------------------------------------------

/// Segment-normalized path equality (repo-relative and absolute spellings of
/// the same file compare equal only when their full segment sequences match).
fn paths_equivalent(a: &Path, b: &Path) -> bool {
    path_segments(a) == path_segments(b)
}

/// Prune baseline entries that no longer match an active diagnostic: an entry
/// survives only when no current diagnostic shares its `(rule_id, file)`
/// identity. Resolved debt disappears so the ratchet can only tighten.
pub fn prune_resolved_baseline(baseline: &BaselineFile, diags: &[Diagnostic]) -> BaselineFile {
    let entries: Vec<BaselineEntry> = baseline
        .entries
        .iter()
        .filter(|entry| {
            !diags.iter().any(|diag| {
                diag.rule_id == entry.rule_id && paths_equivalent(&diag.file, &entry.file)
            })
        })
        .cloned()
        .collect();
    BaselineFile { schema_version: baseline.schema_version, entries }
}

/// Apply the baseline ratchet: diagnostics whose `(rule_id, file)` already
/// sits in the baseline pass as pre-existing debt (they are filtered from the
/// failing set and counted); net-new violations fail immediately. The frozen
/// flag is raised when the baseline carries entries attributed to units at
/// phase rank >= 3 (`freeze-baseline` territory — frozen debt cannot grow or
/// shrink without an explicit signed prune). AST-hash-level matching is the
/// `freeze-baseline` rule plugin's job; the pipeline ratchet is
/// `(rule_id, file)`-keyed.
pub fn apply_baseline_ratchet(
    diags: Vec<Diagnostic>,
    baseline: &BaselineFile,
    snap: &WorkspaceSnapshot,
) -> (Vec<Diagnostic>, u32, bool) {
    let mut debt: u32 = 0;
    let remaining: Vec<Diagnostic> = diags
        .into_iter()
        .filter(|diag| {
            let matched = baseline.entries.iter().any(|entry| {
                entry.rule_id == diag.rule_id && paths_equivalent(&entry.file, &diag.file)
            });
            if matched {
                debt = debt.saturating_add(1);
            }
            !matched
        })
        .collect();

    let frozen = baseline.entries.iter().any(|entry| {
        unit_of_path(snap, &entry.file)
            .map(|(_, unit)| phase_rank(&unit.manifest.phase).unwrap_or(0) >= 3)
            .unwrap_or(false)
    });

    (remaining, debt, frozen)
}

// ---------------------------------------------------------------------------
// Pagination
// ---------------------------------------------------------------------------

/// Paginate diagnostics into a `DiagnosticPage`. `limit == 0` falls back to
/// the default page size; `page == 0` is defensively clamped to 1; a page
/// beyond the last yields empty items (the CLI warns); `bypass` returns the
/// full batch on a single page. `next_cursor` carries the next page number
/// while more pages remain.
pub fn paginate_diagnostics(diags: &[Diagnostic], page: u32, limit: u32, bypass: bool) -> DiagnosticPage {
    let page = page.max(1);
    let total = diags.len() as u32;
    if bypass {
        return DiagnosticPage {
            page,
            total_pages: 1,
            total_diagnostics: total,
            items: diags.to_vec(),
            next_cursor: None,
        };
    }
    let limit = if limit == 0 { DEFAULT_PAGE_SIZE } else { limit };
    let total_pages = if total == 0 {
        1
    } else {
        total.div_ceil(limit)
    };
    let start = (page.saturating_sub(1) as usize).saturating_mul(limit as usize);
    let end = start.saturating_add(limit as usize);
    let items: Vec<Diagnostic> = if start >= diags.len() {
        Vec::new()
    } else {
        diags[start..end.min(diags.len())].to_vec()
    };
    let next_cursor = (page < total_pages).then(|| (page + 1).to_string());
    DiagnosticPage { page, total_pages, total_diagnostics: total, items, next_cursor }
}

/// L1/L2/L3 health summary from a single layer's diagnostics: `Fail` on any
/// error, `Warn` when only warnings/infos fired, `Pass` when clean. All three
/// slots carry the same status — callers index the slot matching their layer.
pub fn split_l1_l2_l3_health(diags: &[Diagnostic]) -> [LayerStatus; 3] {
    let status = if diags.iter().any(|diag| diag.severity == Severity::Error) {
        LayerStatus::Fail
    } else if diags.is_empty() {
        LayerStatus::Pass
    } else {
        LayerStatus::Warn
    };
    [status, status, status]
}

// ---------------------------------------------------------------------------
// CheckReport assembly
// ---------------------------------------------------------------------------

fn write_access_str(access: WriteAccess) -> &'static str {
    match access {
        WriteAccess::Writable => "writable",
        WriteAccess::AdditiveContractOnly => "additive-contract-only",
        WriteAccess::Locked => "locked",
        WriteAccess::Forbidden => "forbidden",
    }
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

fn paginate_action(next_page: u32) -> AgentAction {
    AgentAction {
        id: "check-next-page".to_string(),
        kind: AgentActionKind::Paginate,
        label: Some(format!("diagnostics page {next_page}")),
        safe_auto: true,
        requires_approval: None,
        argv: vec![
            "lasagna".to_string(),
            "check".to_string(),
            "--page".to_string(),
            next_page.to_string(),
        ],
        mcp: None,
    }
}

fn ctx_action(unit: &str) -> AgentAction {
    AgentAction {
        id: format!("ctx-{unit}"),
        kind: AgentActionKind::Context,
        label: Some(format!("inspect `{unit}` context")),
        safe_auto: true,
        requires_approval: None,
        argv: vec!["lasagna".to_string(), "ctx".to_string(), unit.to_string()],
        mcp: None,
    }
}

/// Assemble the final `CheckReport` and its `CheckStateFooter`: precedence
/// exit code and winner matrix, paginated diagnostics, unit phase-status
/// table (paginated at 12 non-nominal units unless `--all`), cross-phase
/// coupling edges, diagnostic clusters, hygiene counts, and the footer with
/// an estimated token budget (serialized footer bytes / 4).
#[allow(clippy::too_many_arguments)]
pub fn build_check_report(
    trace_id: [u8; 16],
    opts: &CheckOptions,
    snap: Option<&WorkspaceSnapshot>,
    layer_health: [LayerStatus; 7],
    diags: &[Diagnostic],
    git_ref: Option<String>,
    git_sha: Option<String>,
    elapsed_ms: u64,
    cache_hit_pct: Option<f64>,
    baseline_debt_count: u32,
    is_baseline_frozen: bool,
    fail_fast_stopped_at: Option<PipelineLayer>,
) -> CheckReport {
    let exit_code = highest_exit_code(diags);
    let footer_status: FooterStatus = footer_status_for_exit(exit_code);

    // Diagnostics pagination (config-bounded).
    let (cfg_default, cfg_max) = snap
        .map(|snapshot| {
            (
                snapshot.config.reporting.pagination.default_page_size,
                snapshot.config.reporting.pagination.max_page_size,
            )
        })
        .unwrap_or((DEFAULT_PAGE_SIZE, MAX_PAGE_SIZE));
    let resolved_limit = if opts.limit == 0 { cfg_default } else { opts.limit };
    let resolved_limit = resolved_limit.clamp(1, cfg_max.max(1));
    let diagnostics_page = paginate_diagnostics(diags, opts.page, resolved_limit, opts.bypass_pagination);
    let truncated = (diagnostics_page.items.len() as u32) < diagnostics_page.total_diagnostics;
    let more_pages = diagnostics_page
        .next_cursor
        .as_deref()
        .and_then(|cursor| cursor.parse::<u32>().ok());

    // Unit posture, summaries, and pagination.
    let (unit_statuses, unit_details, phase_posture, failing, drifting, nominal, nominal_hidden, units_page, units_total_pages, units_hidden_count) =
        match snap {
            Some(snapshot) => unit_table(snapshot, diags, opts),
            None => (Vec::new(), Vec::new(), BTreeMap::new(), 0, 0, 0, 0, 1, 1, 0),
        };

    // Cross-phase couplings (manifest pins vs live contracts).
    let cross_phase_edges = snap.map(cross_phase_couplings).unwrap_or_default();
    let total_couplings_count = cross_phase_edges.len() as u32;

    // Precedence collision matrix.
    let contenders = precedence_contenders(diags);
    let precedence_winner = contenders.first().copied().filter(|_| contenders.len() >= 2);
    let precedence_over: Vec<u8> = if contenders.len() >= 2 {
        contenders.iter().skip(1).copied().collect()
    } else {
        Vec::new()
    };

    // Clusters.
    let clusters = build_clusters(diags);

    // Footer with deterministic token estimate (bytes/4 of the serialized footer).
    let next_actions: Vec<AgentAction> = more_pages.map(paginate_action).into_iter().collect();
    let mut footer = kernel_ir::idl::telemetry::CheckStateFooter {
        exit_code,
        status: footer_status,
        token_count: 0,
        next_actions,
    };
    footer.token_count = footer_token_estimate(&footer);

    let hygiene = HygieneReport {
        token_warn_files: Vec::new(),
        active_pragmas: Vec::new(),
        baseline_debt_count,
        is_baseline_frozen,
        dirty_files_count: 0,
        hard_lock_violations: count_rule_family(diags, &["HARD_LOCK", "LOCK_TAMPER", "LOCKFILE"]),
        zero_loc_violations: count_rule_family(diags, &["ZERO_LOC"]),
        scope_violations: count_scope_violations(diags),
    };

    let pagination = PaginationState::PageLimit {
        page: diagnostics_page.page,
        limit: resolved_limit,
        total_pages: diagnostics_page.total_pages,
        total_items: diagnostics_page.total_diagnostics,
        bypassed: opts.bypass_pagination,
        bypass_reason: None,
        next_argv: more_pages.map(|next| {
            vec![
                "lasagna".to_string(),
                "check".to_string(),
                "--page".to_string(),
                next.to_string(),
            ]
        }),
    };

    let wave_label = match &opts.scope {
        kernel_ir::idl::telemetry::ExecutionScope::Wave { target } => Some(target.clone()),
        _ => None,
    };

    CheckReport {
        trace_id,
        scope: opts.scope.clone(),
        layer_health,
        phase_posture,
        units: unit_statuses,
        cross_phase_edges,
        diagnostics_page,
        hygiene,
        footer,
        exit_code,
        clusters,
        wave_label,
        unit_details,
        units_page,
        units_total_pages,
        units_hidden_count,
        total_couplings_count,
        hygiene_ext: None,
        precedence_winner,
        precedence_over,
        fail_fast_stopped_at,
        unit_summary: Some(UnitSummary {
            total: failing + drifting + nominal,
            failing,
            drifting,
            nominal_hidden,
        }),
        pagination: Some(pagination),
        truncated,
        git_ref,
        git_sha,
        offline: opts.frozen,
        elapsed_ms,
        cache_hit_pct,
    }
}

/// Estimated footer token count: serialized footer bytes divided by four
/// (the real BPE count is the `ctx-bpe` plugin's measurement; the estimate
/// only guards the `state_footer` cap deterministically).
fn footer_token_estimate(footer: &kernel_ir::idl::telemetry::CheckStateFooter) -> u32 {
    let bytes = serde_json::to_vec(footer).map(|vec| vec.len()).unwrap_or(0);
    (bytes as u64 / 4).min(u64::from(u32::MAX)) as u32
}

/// Build the paginated unit table: statuses, detail rows, phase posture
/// counts, failing/drifting/nominal totals, and `--all` / `--units-page`
/// handling (non-nominal units first, nominal hidden unless `--all`).
///
/// Resolve the owning unit id for a diagnostic: the `unit` field when it
/// names a known unit, else the unit whose root contains the evidence file.
fn diag_owner_id(snap: &WorkspaceSnapshot, diag: &Diagnostic) -> Option<String> {
    if let Some(unit) = diag.unit.as_deref() {
        if snap.units.contains_key(&UnitId(unit.to_string())) {
            return Some(unit.to_string());
        }
    }
    unit_of_path(snap, &diag.file).map(|(uid, _)| uid.0.clone())
}

type UnitTable = (
    Vec<UnitPhaseStatus>,
    Vec<CheckUnitDetail>,
    BTreeMap<PhaseId, u32>,
    u32,
    u32,
    u32,
    u32,
    u32,
    u32,
    u32,
);

#[allow(clippy::type_complexity)]
fn unit_table(
    snap: &WorkspaceSnapshot,
    diags: &[Diagnostic],
    opts: &CheckOptions,
) -> UnitTable {
    // Per-unit error/warning attribution.
    let mut attribution: BTreeMap<String, (u32, u32)> = BTreeMap::new();
    for diag in diags {
        let Some(owner) = diag_owner_id(snap, diag) else { continue };
        let entry = attribution.entry(owner).or_insert((0, 0));
        match diag.severity {
            Severity::Error => entry.0 = entry.0.saturating_add(1),
            Severity::Warning | Severity::Info => entry.1 = entry.1.saturating_add(1),
        }
    }

    let mut posture: BTreeMap<PhaseId, u32> = BTreeMap::new();
    let mut failing = 0u32;
    let mut drifting = 0u32;
    let mut nominal = 0u32;
    let mut rows: Vec<(&UnitId, &kernel_ir::idl::workspace::UnitState, u32, u32)> = Vec::new();
    for (uid, unit) in &snap.units {
        *posture.entry(unit.manifest.phase.clone()).or_insert(0) += 1;
        let (errors, warnings) = attribution.get(&uid.0).copied().unwrap_or((0, 0));
        if errors > 0 {
            failing += 1;
        } else if warnings > 0 {
            drifting += 1;
        } else {
            nominal += 1;
        }
        rows.push((uid, unit, errors, warnings));
    }

    // Visible rows: all units under `--all`, otherwise non-nominal only,
    // ordered worst-first.
    let visible: Vec<(&UnitId, &kernel_ir::idl::workspace::UnitState, u32, u32)> = if opts.all {
        rows.clone()
    } else {
        rows.iter()
            .filter(|(_, _, errors, warnings)| *errors > 0 || *warnings > 0)
            .copied()
            .collect()
    };
    let mut visible_sorted = visible;
    visible_sorted.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| b.3.cmp(&a.3))
            .then_with(|| a.0.cmp(&b.0))
    });

    let units_page = opts.units_page.max(1);
    let units_total_pages = if visible_sorted.is_empty() {
        1
    } else {
        (visible_sorted.len() as u32).div_ceil(UNITS_PAGE_SIZE)
    };
    let start = (units_page.saturating_sub(1) as usize).saturating_mul(UNITS_PAGE_SIZE as usize);
    let end = start.saturating_add(UNITS_PAGE_SIZE as usize);
    let shown: Vec<(&UnitId, &kernel_ir::idl::workspace::UnitState, u32, u32)> = if start
        >= visible_sorted.len()
    {
        Vec::new()
    } else {
        visible_sorted[start..end.min(visible_sorted.len())].to_vec()
    };
    let units_hidden_count = (visible_sorted.len() - shown.len()) as u32;
    let nominal_hidden = if opts.all { 0 } else { nominal };

    let unit_statuses: Vec<UnitPhaseStatus> = shown
        .iter()
        .map(|(uid, unit, errors, warnings)| unit_phase_status(snap, uid, unit, *errors, *warnings, diags))
        .collect();
    let unit_details: Vec<CheckUnitDetail> = shown
        .iter()
        .map(|(uid, unit, errors, warnings)| check_unit_detail(uid, unit, *errors, *warnings, diags))
        .collect();

    (
        unit_statuses,
        unit_details,
        posture,
        failing,
        drifting,
        nominal,
        nominal_hidden,
        units_page,
        units_total_pages,
        units_hidden_count,
    )
}

fn unit_phase_status(
    snap: &WorkspaceSnapshot,
    uid: &UnitId,
    unit: &kernel_ir::idl::workspace::UnitState,
    errors: u32,
    warnings: u32,
    diags: &[Diagnostic],
) -> UnitPhaseStatus {
    let phase_status = if errors > 0 {
        PhaseStatus::Incomplete
    } else if warnings > 0 {
        PhaseStatus::DriftWarn
    } else {
        PhaseStatus::Complete
    };

    let mut layer_health: BTreeMap<LayerKind, LayerHealth> = BTreeMap::new();
    for (layer, files) in &unit.layers {
        let health = if files.is_empty() {
            LayerHealth::Stubbed
        } else {
            let layer_failed = diags.iter().any(|diag| {
                diag.severity == Severity::Error
                    && layer_of_file_in_unit(unit, &diag.file).is_some_and(|diag_layer| diag_layer == *layer)
            });
            if layer_failed {
                LayerHealth::Blocked
            } else {
                LayerHealth::Complete
            }
        };
        layer_health.insert(*layer, health);
    }

    let boundary_locks: Vec<String> = effective_phase_spec(snap, &unit.manifest.phase)
        .map(|spec| {
            spec.write_rules
                .iter()
                .filter(|rule| matches!(rule.access, WriteAccess::Locked | WriteAccess::Forbidden))
                .map(|rule| format!("{} ({})", rule.target, write_access_str(rule.access)))
                .collect()
        })
        .unwrap_or_default();

    let stubs_illegal = diags
        .iter()
        .filter(|diag| {
            diag.severity == Severity::Error
                && diag.rule_id.to_lowercase().contains("stub")
                && (diag.unit.as_deref() == Some(uid.0.as_str())
                    || layer_of_file_in_unit(unit, &diag.file).is_some())
        })
        .count();

    UnitPhaseStatus {
        unit: uid.clone(),
        kind: unit.manifest.kind.unwrap_or(UnitKind::Domain),
        current_phase: unit.manifest.phase.clone(),
        phase_status,
        errors: Some(errors),
        warnings: Some(warnings),
        layer_health,
        boundary_locks,
        stubs_allowed: None,
        stubs_illegal: Some(stubs_illegal as u32),
        drill_down: Some(ctx_action(&uid.0)),
    }
}

fn check_unit_detail(
    uid: &UnitId,
    unit: &kernel_ir::idl::workspace::UnitState,
    _errors: u32,
    _warnings: u32,
    diags: &[Diagnostic],
) -> CheckUnitDetail {
    let mut layer_badges: Vec<String> = Vec::new();
    for (layer, _) in &unit.layers {
        let mut errors = 0u32;
        let mut warnings = 0u32;
        for diag in diags {
            if layer_of_file_in_unit(unit, &diag.file).is_some_and(|diag_layer| diag_layer == *layer) {
                match diag.severity {
                    Severity::Error => errors = errors.saturating_add(1),
                    Severity::Warning | Severity::Info => warnings = warnings.saturating_add(1),
                }
            }
        }
        if errors + warnings > 0 {
            layer_badges.push(format!("{}:{}E/{}W", layer_segment(*layer), errors, warnings));
        }
    }
    let lock_badge = if phase_rank(&unit.manifest.phase).unwrap_or(0) >= 3 {
        "baseline-frozen"
    } else {
        "baseline-open"
    };
    CheckUnitDetail {
        unit: uid.clone(),
        layer_badges,
        bpe_pct: 0,
        dirty_files: 0,
        lock_badge: lock_badge.to_string(),
    }
}

/// Cross-phase couplings from every unit's `depends_on` pins: pinned ABI hash
/// vs the live contract `abi_hash` (hex), with quarantine-fake adapters from
/// the consuming manifest.
fn cross_phase_couplings(snap: &WorkspaceSnapshot) -> Vec<kernel_ir::idl::telemetry::CrossPhaseCoupling> {
    let mut out = Vec::new();
    for (uid, unit) in &snap.units {
        for pin in &unit.manifest.depends_on {
            let contract = snap.contracts.get(&pin.contract_id);
            let dependency_phase = contract
                .map(|contract| contract.phase.clone())
                .unwrap_or_else(|| unit.manifest.phase.clone());
            let live_abi_hash = contract.map(|contract| hex_encode(&contract.abi_hash));
            let pin_status = match (&live_abi_hash, contract) {
                (Some(live), Some(_)) if *live == pin.pinned_abi_hash => {
                    kernel_ir::idl::telemetry::PinStatus::Nominal
                }
                _ => kernel_ir::idl::telemetry::PinStatus::Mismatch,
            };
            out.push(kernel_ir::idl::telemetry::CrossPhaseCoupling {
                consumer: uid.clone(),
                consumer_phase: unit.manifest.phase.clone(),
                dependency: pin.contract_id.clone(),
                dependency_phase,
                pin_status,
                pinned_abi_hash: Some(pin.pinned_abi_hash.clone()),
                live_abi_hash,
                fake_adapter: unit.manifest.quarantined_fakes.get(&pin.contract_id).cloned(),
                fake_drops_at: None,
            });
        }
    }
    out
}

/// Diagnostic clusters keyed by `(rule_id, exit_code, pipeline_layer)`,
/// ordered by exit precedence then rule id, with bounded samples.
fn build_clusters(diags: &[Diagnostic]) -> Vec<DiagnosticCluster> {
    let mut keys: Vec<(String, u8, PipelineLayer)> = diags
        .iter()
        .map(|diag| (diag.rule_id.clone(), diag.exit_code, diag.pipeline_layer))
        .collect();
    keys.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    keys.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1 && a.2 == b.2);
    keys.sort_by(|a, b| {
        super::precedence::exit_priority(a.1)
            .cmp(&super::precedence::exit_priority(b.1))
            .then_with(|| a.0.cmp(&b.0))
    });

    keys.into_iter()
        .filter_map(|(rule_id, exit_code, pipeline_layer)| {
            let members: Vec<&Diagnostic> = diags
                .iter()
                .filter(|diag| {
                    diag.rule_id == rule_id
                        && diag.exit_code == exit_code
                        && diag.pipeline_layer == pipeline_layer
                })
                .collect();
            if members.is_empty() {
                return None;
            }
            let mut units: BTreeSet<&str> = BTreeSet::new();
            for member in &members {
                if let Some(unit) = member.unit.as_deref() {
                    units.insert(unit);
                }
            }
            let fix_hint = members
                .iter()
                .map(|member| member.agent_fix_hint.as_str())
                .find(|hint| !hint.is_empty())
                .unwrap_or("")
                .to_string();
            let samples: Vec<Diagnostic> =
                members.iter().take(CLUSTER_SAMPLES).map(|member| (*member).clone()).collect();
            Some(DiagnosticCluster {
                rule_id,
                exit_code,
                pipeline_layer,
                total_hits: members.len() as u32,
                unit_count: units.len() as u32,
                fix_hint,
                samples,
            })
        })
        .collect()
}

fn count_rule_family(diags: &[Diagnostic], needles: &[&str]) -> u32 {
    diags
        .iter()
        .filter(|diag| {
            let upper = diag.rule_id.to_uppercase();
            needles.iter().any(|needle| upper.contains(needle))
        })
        .count() as u32
}

fn count_scope_violations(diags: &[Diagnostic]) -> u32 {
    diags
        .iter()
        .filter(|diag| {
            diag.pipeline_layer == PipelineLayer::L6
                || diag.rule_id.to_uppercase().contains("SCOPE")
                || diag.rule_id.to_uppercase().contains("CONTAINMENT")
        })
        .count() as u32
}
