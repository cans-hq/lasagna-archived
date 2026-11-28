// lasagna-ignore: ctx-bpe/token-budget (reason: report planning; split report/baseline/pagination at P4, until: P4, approved_by: p3-boot-slice)
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use kernel_ir::idl::lifecycle::{PhaseId, PhaseSpec, WriteAccess};
use kernel_ir::idl::module_ir::hex_encode;
use kernel_ir::idl::reports::{CheckReport, CheckUnitDetail, DiagnosticCluster};
use kernel_ir::idl::telemetry::{
    AgentAction, AgentActionKind, CheckOptions, Diagnostic, DiagnosticPage, FooterStatus,
    HygieneReport, LayerHealth, LayerStatus, PaginationState, PhaseStatus, PipelineLayer, Severity,
    UnitPhaseStatus, UnitSummary,
};
use kernel_ir::idl::workspace::{
    BaselineEntry, BaselineFile, LayerKind, UnitId, UnitKind, WorkspaceSnapshot,
};
use super::precedence::{highest_exit_code, precedence_contenders};
use super::stage_plan::{
    effective_phase_spec, layer_of_file_in_unit, layer_segment, path_segments,
    unit_of_path,
};
const UNITS_PAGE_SIZE: u32 = 12;
const DEFAULT_PAGE_SIZE: u32 = 50;
const MAX_PAGE_SIZE: u32 = 500;
const CLUSTER_SAMPLES: usize = 3;
fn paths_equivalent(a: &Path, b: &Path) -> bool {
    path_segments(a) == path_segments(b)
}
fn canonical_rule_id(rule_id: &str) -> String {
    let leaf = rule_id.rsplit('/').next().unwrap_or(rule_id);
    leaf.chars()
        .filter_map(|c| match c {
            'a'..='z' | '0'..='9' => Some(c),
            'A'..='Z' => Some(c.to_ascii_lowercase()),
            _ => None,
        })
        .collect()
}
pub(crate) fn blake3_hex(hash: &[u8; 32]) -> String {
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}
pub(crate) fn normalized_ast_hash(module: &kernel_ir::idl::module_ir::ParsedModule) -> String {
    let mut hasher = blake3::Hasher::new();
    for export in &module.exports {
        hasher.update(export.name.as_bytes());
        hasher.update(&export.normalized_sig_hash.to_le_bytes());
        hasher.update(&export.transitive_type_hash.to_le_bytes());
        // Fold the body digest in so net-new body slop cannot hide behind an
        // unchanged export/import surface.
        if let Some(body) = export.body_span {
            hasher.update(&[0x01]);
            hasher.update(&body.start.to_le_bytes());
            hasher.update(&body.end.to_le_bytes());
        } else {
            hasher.update(&[0x00]);
        }
    }
    for import in &module.raw_imports {
        hasher.update(import.specifier.as_bytes());
        for symbol in &import.imported_symbols {
            hasher.update(symbol.as_bytes());
        }
    }
    for pragma in &module.pragmas {
        hasher.update(pragma.rule_id.as_bytes());
        hasher.update(pragma.until.0.as_bytes());
    }
    // Capture digests (query id + symbol + payload + metadata) keep the hash
    // sensitive to AST-level content even when export/import spans repeat.
    for (query_id, hits) in &module.captures {
        hasher.update(query_id.as_bytes());
        for hit in hits {
            hasher.update(&hit.span.start_line.to_le_bytes());
            hasher.update(&hit.span.start_col.to_le_bytes());
            hasher.update(hit.symbol.as_deref().unwrap_or("").as_bytes());
            hasher.update(hit.payload.as_deref().unwrap_or("").as_bytes());
        }
    }
    hasher.update(&[u8::from(module.has_impl_bodies)]);
    blake3_hex(hasher.finalize().as_bytes())
}
/// Full rule id of the PhaseSpec rule with the given leaf name, if the
/// spec activates it. Freeze/debt/badge behavior is driven by the spec:
/// the diagnostic carries the rule id exactly as the spec declares it, so
/// a preset that renames the gate rule flows through instead of a
/// scattered literal.
///
/// The two leaf selectors below are the ARCH §3.1 baseline gates
/// (`rule-topology/freeze-baseline`, `rule-topology/zero-baselined-debt`) —
/// PhaseSpec `ConfiguredRule` metadata carries no freeze/debt marker
/// field, so the canonical gate ids (one named constant each) are the
/// classification source; everything else classifies structurally by
/// `Diagnostic.pipeline_layer` / `exit_code` / message code.
// Canonical gate leaves and message-code families live in the shared
// ABI taxonomy (P3 WO A1 task 4: no scattered string literals here).
use plugin_abi::idl::rule_taxonomy::{
    BASELINE_DEBT_RULE_LEAF, BASELINE_FREEZE_RULE_LEAF, STUB_CODE_FAMILIES,
    ZERO_LOC_CODE_FAMILIES,
};
fn spec_rule_id<'a>(spec: &'a PhaseSpec, leaf: &str) -> Option<&'a str> {
    spec.rules
        .iter()
        .find(|rule| rule.rule_id.0.rsplit('/').next() == Some(leaf))
        .map(|rule| rule.rule_id.0.as_str())
}

/// Git-tracked symlink/hardlink violations from the snapshot/L1
/// discovery walk (P3 WO A1 task 2): `topology.reject_symlinks_and_hardlinks`
/// gates on, the adapter's git-tracked inventory is checked for on-disk
/// symlink file types and multi-link inodes. Repo discovery faults
/// surface as pipeline L1 errors rather than silence.
pub fn build_link_violation_diagnostics(
    root: &Path,
    snap: &WorkspaceSnapshot,
) -> Vec<Diagnostic> {
    let rule_id = "topology/reject-symlinks-and-hardlinks";
    let violation_diag = |violation: &crate::adapters::fs_snapshot::LinkViolation| {
        // Kernel message-code prefix taxonomy (the family classifiers read
        // it): `SYMLINK_REJECTED` / `HARDLINK_REJECTED`.
        let message = match violation {
            crate::adapters::fs_snapshot::LinkViolation::Symlink(path) => format!(
                "SYMLINK_REJECTED: git-tracked path `{}` is a symbolic link (topology.reject_symlinks_and_hardlinks)",
                path.display()
            ),
            crate::adapters::fs_snapshot::LinkViolation::HardLink { path, links } => format!(
                "HARDLINK_REJECTED: git-tracked path `{}` is a hard link with {} links (topology.reject_symlinks_and_hardlinks)",
                path.display(),
                links
            ),
        };
        Diagnostic {
            rule_id: rule_id.to_string(),
            severity: Severity::Error,
            domain: None,
            file: violation.path().to_path_buf(),
            span: None,
            message,
            agent_fix_hint: "replace the link with a real file (git tracked content must be a plain file)".to_string(),
            exit_code: 2,
            pipeline_layer: PipelineLayer::L1,
            unit: None,
            phase: None,
            symbol: None,
            snippet: None,
            actions: Vec::new(),
        }
    };
    match crate::adapters::fs_snapshot::git_link_violations(root, &snap.config) {
        Ok(violations) => violations.iter().map(violation_diag).collect(),
        Err(fault) => vec![Diagnostic {
            rule_id: rule_id.to_string(),
            severity: Severity::Error,
            domain: None,
            file: PathBuf::new(),
            span: None,
            message: format!("git inventory fault during link discovery: {fault}"),
            agent_fix_hint: "repair the repository git index (git fsck) and re-run `lasagna check`".to_string(),
            exit_code: 7,
            pipeline_layer: PipelineLayer::L1,
            unit: None,
            phase: None,
            symbol: None,
            snippet: None,
            actions: Vec::new(),
        }],
    }
}

pub fn build_baseline_debt_diagnostics(
    snap: &WorkspaceSnapshot,
    baseline: &BaselineFile,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for (uid, unit) in &snap.units {
        let Some(debt_rule_id) = effective_phase_spec(snap, &unit.manifest.phase)
            .and_then(|spec| spec_rule_id(&spec, BASELINE_DEBT_RULE_LEAF).map(str::to_string))
        else {
            continue;
        };
        let entries: Vec<&BaselineEntry> = baseline
            .entries
            .iter()
            .filter(|entry| {
                unit_of_path(snap, &entry.file)
                    .map(|(owner, _)| owner == uid)
                    .unwrap_or(false)
            })
            .collect();
        if entries.is_empty() {
            continue;
        }
        let first_file = entries
            .first()
            .map(|entry| entry.file.clone())
            .unwrap_or_else(|| unit.root_dir.clone());
        let diag = Diagnostic {
            rule_id: debt_rule_id,
            severity: Severity::Error,
            domain: None,
            file: first_file,
            span: None,
            message: format!(
                "ZERO_BASELINED_DEBT: unit `{}` at {} carries {} open baseline debt entr{}",
                uid.0,
                unit.manifest.phase.0,
                entries.len(),
                if entries.len() == 1 { "y" } else { "ies" }
            ),
            agent_fix_hint: "burn down the baselined debt (ratchet the entries away) before the unit can hold this phase".to_string(),
            exit_code: 2,
            pipeline_layer: PipelineLayer::L1,
            unit: Some(uid.0.clone()),
            phase: Some(unit.manifest.phase.clone()),
            symbol: None,
            snippet: None,
            actions: Vec::new(),
        };
        diags.push(diag);
    }
    diags
}
fn ast_hash_matches(
    entry: &BaselineEntry,
    diag_file: &Path,
    module_hashes: &BTreeMap<PathBuf, String>,
) -> bool {
    let entry_hash_empty = entry.normalized_ast_hash.is_empty();
    match module_hashes.get(diag_file) {
        Some(current) => entry_hash_empty || *current == entry.normalized_ast_hash,
        None => true,
    }
}
/// Scope-restricted, hash-verified baseline pruning (P3 WO A1 task 4):
/// an entry leaves the ratchet ONLY when a diagnostic from THIS run
/// actually resolved it — same rule, same file — AND the entry's owner
/// unit was actually evaluated by the run (`--scope <unit>` /
/// `--affected` skip other units' L4/L5: their absence from the run is
/// not resolution), AND the entry's `normalized_ast_hash` matches the
/// current module hash (the debt was verified against the tree the check
/// just saw, not a stale description of a file that changed since). The
/// old signature took every diagnostic of the run and deleted matching
/// entries blindly, silently erasing other units' baselined debt.
pub fn prune_resolved_baseline(
    baseline: &BaselineFile,
    diags: &[Diagnostic],
    snap: &WorkspaceSnapshot,
    evaluated_units: &BTreeSet<UnitId>,
    module_hashes: &BTreeMap<PathBuf, String>,
) -> BaselineFile {
    let entries: Vec<BaselineEntry> = baseline
        .entries
        .iter()
        .filter(|entry| {
            let resolved_by_run = diags.iter().any(|diag| {
                canonical_rule_id(&diag.rule_id) == canonical_rule_id(&entry.rule_id)
                    && paths_equivalent(&diag.file, &entry.file)
            });
            if !resolved_by_run {
                return true;
            }
            // Only units this run actually evaluated may lose debt.
            let owner_evaluated = unit_of_path(snap, &entry.file)
                .map(|(owner, _)| evaluated_units.contains(owner))
                .unwrap_or(false);
            if !owner_evaluated {
                return true;
            }
            // The debt must be verified against the current tree: a
            // non-empty entry hash equal to the module's current
            // `normalized_ast_hash`.
            let hash_verified = module_hashes
                .get(&entry.file)
                .map(|current| !entry.normalized_ast_hash.is_empty()
                    && *current == entry.normalized_ast_hash)
                .unwrap_or(false);
            !hash_verified
        })
        .cloned()
        .collect();
    BaselineFile { schema_version: baseline.schema_version, entries }
}
pub fn apply_baseline_ratchet(
    diags: Vec<Diagnostic>,
    baseline: &BaselineFile,
    snap: &WorkspaceSnapshot,
    module_hashes: &BTreeMap<PathBuf, String>,
) -> (Vec<Diagnostic>, u32, bool) {
    let mut debt: u32 = 0;
    let mut remaining: Vec<Diagnostic> = Vec::new();
    for diag in diags {
        let matched = baseline.entries.iter().any(|entry| {
            canonical_rule_id(&diag.rule_id) == canonical_rule_id(&entry.rule_id)
                && paths_equivalent(&diag.file, &entry.file)
                && ast_hash_matches(entry, &diag.file, module_hashes)
        });
        if matched {
            debt = debt.saturating_add(1);
        } else {
            remaining.push(diag);
        }
    }
    // A unit is baseline-frozen only when its own effective PhaseSpec
    // activates the freeze-baseline rule (Arch §3.1 P3 gate); the emitted
    // diagnostic carries the rule id exactly as the spec declares it.
    let mut frozen_rule_id: Option<String> = None;
    let frozen_units: BTreeSet<String> = baseline
        .entries
        .iter()
        .filter_map(|entry| {
            let (owner, unit) = unit_of_path(snap, &entry.file)?;
            let frozen_rule = effective_phase_spec(snap, &unit.manifest.phase)
                .and_then(|spec| spec_rule_id(&spec, BASELINE_FREEZE_RULE_LEAF).map(str::to_string));
            if frozen_rule_id.is_none() {
                frozen_rule_id = frozen_rule.clone();
            }
            frozen_rule.is_some().then(|| owner.0.clone())
        })
        .collect();
    let frozen = !frozen_units.is_empty();
    let frozen_net_new: Vec<&Diagnostic> = remaining
        .iter()
        .filter(|diag| {
            unit_of_path(snap, &diag.file)
                .map(|(owner, _)| frozen_units.contains(&owner.0))
                .unwrap_or(false)
        })
        .collect();
    if !frozen_net_new.is_empty() {
        // frozen_units is non-empty here, so a freeze rule id was recorded
        // from some unit's PhaseSpec above; the guard only satisfies the
        // type checker, it cannot fire on a reachable path.
        let Some(freeze_rule_id) = frozen_rule_id else {
            return (remaining, debt, frozen);
        };
        let first = frozen_net_new
            .first()
            .map(|diag| diag.file.clone())
            .unwrap_or_default();
        remaining.push(Diagnostic {
            rule_id: freeze_rule_id,
            severity: Severity::Error,
            domain: None,
            file: first,
            span: None,
            message: format!(
                "BASELINE_FROZEN_ERROR: {} net-new violation(s) inside frozen (P3+) baselined units",
                frozen_net_new.len()
            ),
            agent_fix_hint: "resolve the violations or prune the baseline with a signed approval"
                .to_string(),
            exit_code: 2,
            pipeline_layer: PipelineLayer::L1,
            unit: None,
            phase: None,
            symbol: None,
            snippet: None,
            actions: Vec::new(),
        });
    }
    (remaining, debt, frozen)
}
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
fn write_access_str(access: WriteAccess) -> &'static str {
    match access {
        WriteAccess::Writable => "writable",
        WriteAccess::AdditiveContractOnly => "additive-contract-only",
        WriteAccess::Locked => "locked",
        WriteAccess::Forbidden => "forbidden",
    }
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
#[allow(clippy::too_many_arguments)]
pub fn build_check_report(
    trace_id: [u8; 16],
    opts: &CheckOptions,
    snap: Option<&WorkspaceSnapshot>,
    layer_health: [LayerStatus; 7],
    diags: &[Diagnostic],
    modules: &[kernel_ir::idl::module_ir::ParsedModule],
    git_ref: Option<String>,
    git_sha: Option<String>,
    elapsed_ms: u64,
    cache_hit_pct: Option<f64>,
    baseline_debt_count: u32,
    is_baseline_frozen: bool,
    fail_fast_stopped_at: Option<PipelineLayer>,
) -> CheckReport {
    let exit_code = highest_exit_code(diags);
    let footer_status: FooterStatus = platform_telemetry::core::footer::status_for_exit_code(exit_code);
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
    let (unit_statuses, unit_details, phase_posture, failing, drifting, nominal, nominal_hidden, units_page, units_total_pages, units_hidden_count) =
        match snap {
            Some(snapshot) => unit_table(snapshot, diags, opts),
            None => (Vec::new(), Vec::new(), BTreeMap::new(), 0, 0, 0, 0, 1, 1, 0),
        };
    let cross_phase_edges = snap.map(cross_phase_couplings).unwrap_or_default();
    let total_couplings_count = cross_phase_edges.len() as u32;
    let contenders = precedence_contenders(diags);
    let precedence_winner = contenders.first().copied().filter(|_| contenders.len() >= 2);
    let precedence_over: Vec<u8> = if contenders.len() >= 2 {
        contenders.iter().skip(1).copied().collect()
    } else {
        Vec::new()
    };
    let clusters = build_clusters(diags);
    let next_actions: Vec<AgentAction> = more_pages.map(paginate_action).into_iter().collect();
    let mut footer = kernel_ir::idl::telemetry::CheckStateFooter {
        exit_code,
        status: footer_status,
        token_count: 0,
        next_actions,
        status_label: None,
    };
    footer.token_count = platform_telemetry::core::footer::footer_token_estimate(&footer);
    // Cap the footer the pipeline itself emits: the envelope builders
    // enforce the 250-token budget, but a footer built here and rendered
    // without an envelope would otherwise grow unbounded.
    let footer = platform_telemetry::core::footer::enforce_state_footer_budget(footer);
    let token_warn_files: Vec<kernel_ir::idl::telemetry::TokenWarnEntry> = modules
        .iter()
        .filter_map(|module| {
            let cap = snap
                .map(|snapshot| {
                    let owner = unit_of_path(snapshot, &module.path);
                    owner
                        .and_then(|(_, unit_state)| unit_state.manifest.token_budget.as_ref())
                        .and_then(|budget| budget.per_file)
                        .filter(|cap| *cap != 0)
                        .unwrap_or(snapshot.config.token_budget.caps.per_file)
                })
                .unwrap_or(0);
            if cap == 0 || module.bpe_tokens <= cap {
                return None;
            }
            Some(kernel_ir::idl::telemetry::TokenWarnEntry {
                file: module.path.clone(),
                tokens: module.bpe_tokens,
                cap,
            })
        })
        .collect();
    let active_pragmas: Vec<kernel_ir::idl::telemetry::PragmaStatus> = modules
        .iter()
        .flat_map(|module| {
            module.pragmas.iter().map(|pragma| {
                kernel_ir::idl::telemetry::PragmaStatus {
                    rule_id: pragma.rule_id.clone(),
                    file: module.path.clone(),
                    line: pragma.span.start_line,
                    until: pragma.until.clone(),
                }
            })
        })
        .collect();
    let dirty_files_count = diags
        .iter()
        .filter(|diag| diag.pipeline_layer == kernel_ir::idl::telemetry::PipelineLayer::L6)
        .map(|diag| diag.file.clone())
        .collect::<std::collections::BTreeSet<_>>()
        .len() as u32;
    let hygiene = HygieneReport {
        token_warn_files,
        active_pragmas,
        baseline_debt_count,
        is_baseline_frozen,
        dirty_files_count,
        // Hard-lock violations classify structurally: the L0 integrity
        // layer is exactly the hard-control-lock surface (containment
        // HARD_LOCK_TAMPER, pipeline lockfile integrity, frozen-lockfile
        // parity) — never a plugin rule-id string match.
        hard_lock_violations: count_layer(diags, PipelineLayer::L0),
        zero_loc_violations: count_code_family(diags, ZERO_LOC_CODE_FAMILIES),
        scope_violations: count_layer(diags, PipelineLayer::L6),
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
        errors_total: diags.iter().filter(|d| d.severity == Severity::Error).count() as u32,
        warnings_total: diags
            .iter()
            .filter(|d| d.severity == Severity::Warning)
            .count() as u32,
        no_fail_fast: !opts.fail_fast,
        git_ref,
        git_sha,
        offline: opts.frozen,
        elapsed_ms,
        cache_hit_pct,
    }
}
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
        .map(|(uid, unit, errors, warnings)| check_unit_detail(snap, uid, unit, *errors, *warnings, diags))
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
    // Stub-rule hits classified by kernel message code family (the stable
    // diagnostic taxonomy every rule plugin stamps into its message
    // prefix), not by plugin rule-id leaves.
    let stubs_illegal = diags
        .iter()
        .filter(|diag| {
            diag.severity == Severity::Error
                && code_family_hit(diag, STUB_CODE_FAMILIES)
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
    snap: &WorkspaceSnapshot,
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
    // Frozen iff the unit's effective PhaseSpec activates the
    // freeze-baseline rule — never a phase-rank threshold: a preset may
    // freeze at any rank, and a high-rank phase without the rule stays open.
    let lock_badge = if effective_phase_spec(snap, &unit.manifest.phase)
        .is_some_and(|spec| spec_rule_id(&spec, BASELINE_FREEZE_RULE_LEAF).is_some())
    {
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
                note: None,
            });
        }
    }
    out
}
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
            let samples: Vec<Diagnostic> = members
                .iter()
                .take(CLUSTER_SAMPLES)
                .map(|member| (*member).clone())
                .collect();
            Some(DiagnosticCluster {
                rule_id,
                exit_code,
                pipeline_layer,
                total_hits: members.len() as u32,
                unit_count: units.len() as u32,
                fix_hint,
                samples,
                qualifier: None,
            })
        })
        .collect()
}
/// Kernel message code of a diagnostic: rule plugins stamp the stable code
/// taxonomy into the message prefix (`"CODE (detail)"`), which is the
/// classification axis for hygiene counters — independent of how any
/// preset spells a rule id.
fn message_code(diag: &Diagnostic) -> &str {
    diag.message
        .split_once(" (")
        .map(|(code, _)| code)
        .unwrap_or(diag.message.as_str())
}
/// Does the diagnostic's kernel message code start with one of the
/// families (`ZERO_LOC` covers `ZERO_LOC_FILE_FORBIDDEN` etc.)?
fn code_family_hit(diag: &Diagnostic, families: &[&str]) -> bool {
    let code = message_code(diag);
    families
        .iter()
        .any(|family| code == *family || code.starts_with(&format!("{family}_")))
}
fn count_layer(diags: &[Diagnostic], layer: PipelineLayer) -> u32 {
    diags
        .iter()
        .filter(|diag| diag.pipeline_layer == layer)
        .count() as u32
}
fn count_code_family(diags: &[Diagnostic], families: &[&str]) -> u32 {
    diags
        .iter()
        .filter(|diag| code_family_hit(diag, families))
        .count() as u32
}
