// lasagna-ignore: ctx-bpe/token-budget (reason: flat app layout: workers split out of the wiring file per the p3stab A4-T4 decomposition; further split blocked until app layer hybrid at P4, until: P4, approved_by: p3-boot-slice)
//! Command execution workers (p3stab A4-T4): every `run_*_command` lives
//! here, split out of `cli.wiring.rs` so the wiring file keeps only the
//! config/plugin bootstrap and report-sink plumbing (`apps/cli/manifest.yaml`
//! allows `[routes, workers, wiring, tests]` with `layout: flat`).
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Instant;

use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::reports::{PluginDoctorReport, PluginHealthRow, ScreenPayload};
use kernel_ir::idl::telemetry::{CheckOptions, Diagnostic, ExecutionScope, ScreenId};
use kernel_ir::idl::workspace::{
    ContractState, DomainId, SourceUri, UnitId, UnitState, WorkspaceSnapshot,
};
use plugin_abi::idl::hooks::{
    ContextPlugin, ContextSlice, ContextTier, DemoteMode, DemoteOpts, DemotionPlan, HookBundle,
    PromoteOpts, TransitionPlan,
};

use domain_containment::adapters::gix_worktree::{DetachedSignerAdapter, GixWorktreeAdapter};
use domain_containment::flow::guard_scope::ContainmentPorts;
use domain_containment::flow::transition::{
    execute_demote, execute_promote, execute_promote_wave, PromoteOutcome,
};
use domain_containment::ContainmentScopeHook;
use domain_pipeline::adapters::fs_workspace::{
    FsWorkspaceReader, FsWorkspaceWriter, RayonTreeSitterPool,
};
// p3 Agent 4 build-fix: `WorkspaceReaderPort` (load_baseline) and
// `ContractDiffHook` (diff_contracts) are trait methods used below; the
// development baseline did not compile without their imports.
use domain_pipeline::adapters::WorkspaceReaderPort;
use plugin_abi::idl::hooks::ContractDiffHook;
use domain_pipeline::flow::run_check::{execute_check_full, PipelinePorts};
use plugin_ctx_bpe::CtxBpePlugin;
use plugin_lang_go::LangGoPlugin;
use plugin_lang_python::LangPythonPlugin;
use plugin_lang_rust::LangRustPlugin;
use plugin_lang_typescript::LangTypeScriptPlugin;
use plugin_lifecycle_sdd::LifecycleSddPlugin;
use plugin_rule_dag_purity::{RuleDagPurityCstPlugin, RuleDagPurityPlugin};
use plugin_rule_topology::{RuleTopologyCstPlugin, RuleTopologyPlugin};
use plugin_sync_harnesses::SyncHarnessesPlugin;
use platform_telemetry::adapters::audit_jsonl::JsonlTelemetrySink;

use super::wiring::{
    builtin_command_specs, builtin_rule_taxa, combined_window, containment_exit, decode_hex32,
    delegate_runner, die, emit_state_footer, format_str, format_str_cfg, graph_of, has_git_head,
    hex_trace, parse_locked_source_uri, prep_die, prepare, prepare_for_check,
    report_page_window, resolve_lifecycle_schema, run_scaffolder_command, unit_root_guards,
    write_report, ModuleCache, EXIT_FAULT, EXIT_LIFECYCLE, EXIT_TOPOLOGY, EXIT_USAGE,
};

/// Window a `PromoteReport`'s blockers for display (WO Agent 4 task 2):
/// the exit code was already computed from the full blocker set, so the gate
/// itself is unaffected — only the rendered screen shows the requested page.
fn paginate_promote_report(
    cfg: &kernel_ir::idl::config::ResolvedGlobalConfig,
    format: &str,
    is_file_sink: bool,
    page: u32,
    limit: Option<u32>,
    mut report: kernel_ir::idl::reports::PromoteReport,
) -> kernel_ir::idl::reports::PromoteReport {
    let window =
        report_page_window(cfg, format, is_file_sink, page, limit, report.blockers.len());
    let range = combined_window(report.blockers.len(), 0, window.start, window.end);
    report.blockers = report.blockers[range].to_vec();
    report
}

/// Window a `DemoteReport`'s impact rows + blockers (combined stream, in
/// screen order: impact rows first, then blockers).
fn paginate_demote_report(
    cfg: &kernel_ir::idl::config::ResolvedGlobalConfig,
    format: &str,
    is_file_sink: bool,
    page: u32,
    limit: Option<u32>,
    mut report: kernel_ir::idl::reports::DemoteReport,
) -> kernel_ir::idl::reports::DemoteReport {
    let total = report.impact_rows.len() + report.blockers.len();
    let window = report_page_window(cfg, format, is_file_sink, page, limit, total);
    let rows = combined_window(report.impact_rows.len(), 0, window.start, window.end);
    let blockers = combined_window(
        report.blockers.len(),
        report.impact_rows.len(),
        window.start,
        window.end,
    );
    report.impact_rows = report.impact_rows[rows].to_vec();
    report.blockers = report.blockers[blockers].to_vec();
    report
}

/// Window a `PluginDoctorReport`'s health rows + faults (combined stream,
/// screen order: rows first, then faults).
fn paginate_plugin_doctor_report(
    cfg: &kernel_ir::idl::config::ResolvedGlobalConfig,
    format: &str,
    is_file_sink: bool,
    page: u32,
    limit: Option<u32>,
    mut report: PluginDoctorReport,
) -> PluginDoctorReport {
    let total = report.rows.len() + report.faults.len();
    let window = report_page_window(cfg, format, is_file_sink, page, limit, total);
    let rows = combined_window(report.rows.len(), 0, window.start, window.end);
    let faults = combined_window(report.faults.len(), report.rows.len(), window.start, window.end);
    report.rows = report.rows[rows].to_vec();
    report.faults = report.faults[faults].to_vec();
    report
}

/// Window a `ContractDiffReport`'s consumer blast rows and carry the window
/// into its `page` state.
fn paginate_contract_diff_report(
    cfg: &kernel_ir::idl::config::ResolvedGlobalConfig,
    format: &str,
    is_file_sink: bool,
    page: u32,
    limit: Option<u32>,
    mut report: kernel_ir::idl::reports::ContractDiffReport,
) -> kernel_ir::idl::reports::ContractDiffReport {
    let window =
        report_page_window(cfg, format, is_file_sink, page, limit, report.consumers.len());
    let consumers = combined_window(report.consumers.len(), 0, window.start, window.end);
    report.consumers = report.consumers[consumers].to_vec();
    let mut page_state = Some(report.page.clone());
    JsonlTelemetrySink::apply_pagination(&mut page_state, &window.resolution);
    if let Some(state) = page_state {
        report.page = state;
    }
    report
}

fn mounted_hooks<'a>(
    cfg: &kernel_ir::idl::config::ResolvedGlobalConfig,
    telemetry: &'a JsonlTelemetrySink,
    languages: &'a [&'a dyn plugin_abi::idl::hooks::LanguagePlugin],
    rules: &'a [&'a dyn plugin_abi::idl::hooks::RulePlugin],
    lifecycle: &'a LifecycleSddPlugin,
    contract_diff: &'a RuleDagPurityPlugin,
) -> HookBundle<'a> {
    let _ = cfg;
    HookBundle {
        languages,
        rules,
        lifecycle: Some(lifecycle),
        telemetry: Some(telemetry),
        sync: Some(&SyncHarnessesPlugin),
        contract_diff: Some(contract_diff),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn run_check_command(
    root: &Path, scope: ExecutionScope, fail_fast: bool, strict: bool, base_ref: Option<String>,
    tokens: bool, prune_baseline: bool, prune_reason: Option<String>, no_sync: bool, frozen: bool,
    all: bool, units_page: u32, cli_format: Option<&str>, output_path: Option<&str>,
    allow_out_of_scope: bool, page: u32, limit: Option<u32>, affected: bool,
) -> ExitCode {
    // `--prune-baseline` without `--reason` is a silent ratchet rewrite:
    // refuse it here (the pipeline also gates on a non-empty reason) so the
    // audit trail always justifies the prune (ARCH §4.1).
    if prune_baseline
        && !prune_reason
            .as_deref()
            .is_some_and(|reason| !reason.trim().is_empty())
    {
        return die(
            EXIT_USAGE,
            "--prune-baseline requires --reason <text> (ARCH §4.1); refusing to prune the baseline without an audit reason",
        );
    }
    if affected && base_ref.is_some() {
        return die(
            EXIT_USAGE,
            "--affected conflicts with --base <ref>; pass one pruning mode (ARCH §6.4)",
        );
    }
    let (cfg, snap, l0_clean) = match prepare_for_check(root, fail_fast) {
        Ok(triple) => triple,
        Err(err) => return prep_die(err),
    };
    let reader = FsWorkspaceReader;
    let runner = delegate_runner(&cfg);
    let cst_pool = RayonTreeSitterPool;
    let writer = FsWorkspaceWriter;
    let mut ports = PipelinePorts::new(&reader, &runner, Some(&cst_pool), Some(&writer), Some(snap.clone()))
        .with_affected_dirty(affected);
    if l0_clean {
        ports = ports.with_l0_verified();
    }
    // Persistent module cache (p3 Agent 4 D1): `.lasagna/cache/modules/**`
    // populated on cold runs and hit on warm runs, with a safe in-memory
    // fallback when the cache dir is read-only/unwritable.
    let cache = ModuleCache::open(root, &cfg);
    let scope_hook = ContainmentScopeHook;
    let languages: [&dyn plugin_abi::idl::hooks::LanguagePlugin; 4] =
        [&LangRustPlugin, &LangTypeScriptPlugin, &LangGoPlugin, &LangPythonPlugin];
    let rules: [&dyn plugin_abi::idl::hooks::RulePlugin; 5] =
        [&RuleTopologyPlugin, &RuleTopologyCstPlugin, &RuleDagPurityPlugin, &RuleDagPurityCstPlugin, &CtxBpePlugin];
    let lifecycle = LifecycleSddPlugin;
    let contract_diff = RuleDagPurityPlugin;
    let telemetry = JsonlTelemetrySink::new(root.join(&cfg.telemetry.audit_log));
    let hooks = mounted_hooks(&cfg, &telemetry, &languages, &rules, &lifecycle, &contract_diff);
    let format = format_str(&cfg, cli_format);
    let is_file_sink = output_path.is_some();
    let pagination = &cfg.reporting.pagination;
    // The raw `--limit` rides into CheckOptions unclamped: build_check_report
    // clamps it to max_page_size, and the post-run resolve_pagination_policy
    // call below emits the mandatory stderr WARN for --limit > max_page_size.
    // Pre-clamping here would hide the requested value from both.
    let effective_limit = limit.unwrap_or(0);
    let bypass_pagination = (pagination.bypass_for_sarif && format == "sarif")
        || (pagination.bypass_on_file_output && is_file_sink);
    let opts = CheckOptions {
        scope,
        fail_fast,
        strict,
        base_ref,
        page,
        limit: effective_limit,
        tokens,
        all,
        units_page: units_page.max(1),
        bypass_pagination,
        no_sync,
        frozen,
        trace_id: JsonlTelemetrySink::new_trace_id(),
        prune_baseline,
        prune_reason,
        hard_control_locks: cfg.containment.hard_control_locks.clone(),
    };
    match execute_check_full(root, &opts, &ports, &hooks, Some(&scope_hook), Some(cache.hook())) {
        Ok(mut report) => {
            let resolved = JsonlTelemetrySink::resolve_pagination(
                page,
                limit,
                report.diagnostics_page.total_pages,
                report.diagnostics_page.total_diagnostics,
                &format,
                is_file_sink,
                pagination,
            );
            for warning in &resolved.warnings {
                eprintln!("lasagna: WARN {warning}");
            }
            JsonlTelemetrySink::apply_pagination(&mut report.pagination, &resolved);
            let screen = match &opts.scope {
                ExecutionScope::Global => ScreenId::CheckGlobal,
                _ => ScreenId::CheckScoped,
            };
            let rendered = match JsonlTelemetrySink::render_check_output_with_taxa(
                &report, screen, &format, &cfg.telemetry.sarif_taxonomies, builtin_rule_taxa(),
            ) {
                Ok(text) => text,
                Err(err) => return die(EXIT_FAULT, &format!("report render fault: {err:?}")),
            };
            let strip = output_path.is_some();
            // Live-source guard (p3 Agent 4 D2): unit ROOT dirs, not just
            // the files that exist today — `--output domains/foo/new.json`
            // lands under a unit root and is rejected even though the file
            // itself does not exist yet.
            let mut live_files: Vec<PathBuf> = unit_root_guards(&snap);
            live_files.extend(
                snap.units
                    .values()
                    .flat_map(|u| u.layers.values().flatten().chain(u.root_files.iter()).cloned()),
            );
            let scope_label = scope_label(&opts.scope);
            if let Some(code) = write_report(
                root,
                &cfg,
                cli_format,
                "check",
                &scope_label,
                &hex_trace(opts.trace_id),
                &rendered,
                output_path,
                allow_out_of_scope,
                strip,
                &live_files,
            ) {
                return die(code, "report sink rejected the output target");
            }
            emit_state_footer(&format, output_path, Some(&report.footer));
            ExitCode::from(report.exit_code)
        }
        Err(err) => {
            let code = match err {
                domain_pipeline::flow::run_check::PipelineError::SnapshotFault(msg) => {
                    return die(EXIT_USAGE, &format!("snapshot fault: {msg}"))
                }
                domain_pipeline::flow::run_check::PipelineError::LockTamper(msg) => {
                    return die(6, &format!("hard-lock tamper: {msg}"))
                }
                domain_pipeline::flow::run_check::PipelineError::RepoMapDrift(msg) => {
                    return die(EXIT_TOPOLOGY, &format!("REPO_MAP drift under --strict: {msg}"))
                }
                domain_pipeline::flow::run_check::PipelineError::DelegateFault(msg) => {
                    return die(5, &format!("compiler delegate fault: {msg}"))
                }
                domain_pipeline::flow::run_check::PipelineError::NotImplemented => 7,
            };
            die(code, "pipeline fault")
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn run_ctx_command(
    root: &Path, dom: Option<&str>, contracts_all: bool, app: Option<&str>, layer: Option<&str>, tier: &str,
    budget: bool, cursor: Option<&str>, cli_format: Option<&str>, output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    let target = match (dom, app) {
        (Some(_), Some(_)) => {
            return die(EXIT_USAGE, "ctx accepts either a positional <dom> or --app <id>, not both (ARCH §4)")
        }
        (Some(dom), None) => Some(dom.to_string()),
        (None, Some(app)) => Some(app.to_string()),
        (None, None) if contracts_all => None,
        (None, None) => {
            return die(EXIT_USAGE, "ctx requires a positional <dom> (or --app <id> / --contracts-all) target (ARCH §4)")
        }
    };
    let (cfg, mut snap) = match prepare(root) {
        Ok(pair) => pair,
        Err(err) => return prep_die(err),
    };
    // The assembled snapshot carries an empty lifecycle schema (phases are
    // resolved by LifecycleSddPlugin.describe); without this, ctx-bpe's
    // write_boundary sees no phases and writable_now/locked come out blank.
    if let Err(err) = resolve_lifecycle_schema(root, &mut snap) {
        return die(EXIT_LIFECYCLE, &err);
    }
    let reader = FsWorkspaceReader;
    let runner = delegate_runner(&cfg);
    let cst_pool = RayonTreeSitterPool;
    let languages: [&dyn plugin_abi::idl::hooks::LanguagePlugin; 4] =
        [&LangRustPlugin, &LangTypeScriptPlugin, &LangGoPlugin, &LangPythonPlugin];
    let hooks = HookBundle {
        languages: &languages,
        rules: &[],
        lifecycle: None,
        telemetry: None,
        sync: None,
        contract_diff: None,
    };
    let ports = PipelinePorts::new(&reader, &runner, Some(&cst_pool), None, Some(snap.clone()));
    // `check` and `ctx` share the persistent module cache (p3 Agent 4 D1):
    // the same staged CST modules back both commands, cold runs populate
    // `.lasagna/cache/modules/**` and warm runs hit it (the dead
    // `None`-cache / ephemeral-cache inconsistency is gone).
    let cache = ModuleCache::open(root, &cfg);
    let baseline = match reader.load_baseline(root) {
        Ok(baseline) => baseline,
        Err(err) => return die(EXIT_USAGE, &format!("baseline read fault: {err:?}")),
    };
    let baseline_digest = *blake3::hash(&serde_json::to_vec(&baseline).unwrap_or_default()).as_bytes();
    let modules = match domain_pipeline::flow::stage_dispatch::collect_cst_modules(
        &ports, &hooks, &snap, Some(cache.hook()), Some(baseline_digest),
    ) {
        Ok((modules, _)) => modules,
        Err(err) => return die(EXIT_USAGE, &format!("module staging fault: {err:?}")),
    };
    let tier = match tier {
        "full" => ContextTier::Full,
        "sigs" => ContextTier::Sigs,
        "used" => ContextTier::Used,
        _ => ContextTier::Auto,
    };
    let layer_kind = layer.and_then(domain_pipeline::adapters::fs_snapshot::layer_kind_of);
    let contracts: Vec<ContractState> = if contracts_all {
        snap.contracts.values().cloned().collect()
    } else {
        Vec::new()
    };
    let slice = ContextSlice {
        trace_id: JsonlTelemetrySink::new_trace_id(),
        target_domain: target.clone().map(|target| DomainId(target)),
        layer: layer_kind,
        tier,
        budget_only: budget,
        cursor: cursor.map(str::to_string),
        config: cfg.clone(),
        modules,
        contracts,
        root: root.to_path_buf(),
        lifecycle_schema: snap.lifecycle_schema.clone(),
    };
    match CtxBpePlugin.serialize(&slice) {
        Ok(report) => {
            let format = format_str(&cfg, cli_format);
            let payload = ScreenPayload::Ctx(&report);
            let rendered = match JsonlTelemetrySink::render_screen_output(&payload, "lasagna ctx", ScreenId::CtxPack, &format, &cfg.telemetry.sarif_taxonomies) {
                Ok(text) => text,
                Err(err) => return die(EXIT_FAULT, &format!("ctx render fault: {err:?}")),
            };
            let trace = JsonlTelemetrySink::new_trace_id();
            if let Some(code) = write_report(
                root,
                &cfg,
                cli_format,
                "ctx",
                target.as_deref().unwrap_or("contracts"),
                &hex_trace(trace),
                &rendered,
                output_path,
                allow_out_of_scope,
                output_path.is_some(),
                &unit_root_guards(&snap),
            ) {
                return die(code, "report sink rejected the output target");
            }
            ExitCode::from(report.exit_code)
        }
        Err(err) => die(EXIT_FAULT, &format!("ctx-bpe serialize fault: {} ({})", err.message, err.code)),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn run_promote_command(
    root: &Path,
    unit_id: Option<&str>,
    phase: Option<&str>,
    wave: Option<&str>,
    dry_run: bool,
    sign: bool,
    sig: Option<&str>,
    cli_format: Option<&str>,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
    page: u32,
    limit: Option<u32>,
) -> ExitCode {
    let started = Instant::now();
    let (cfg, mut snap) = match prepare(root) {
        Ok(pair) => pair,
        Err(err) => return prep_die(err),
    };
    if let Err(err) = resolve_lifecycle_schema(root, &mut snap) {
        return die(EXIT_LIFECYCLE, &err);
    }
    let Some(phase_raw) = phase else {
        return die(
            EXIT_USAGE,
            "promote requires a target phase (lasagna promote <unit> <phase>|--wave <phase>)",
        );
    };
    let target = PhaseId(phase_raw.to_string());
    let lock_path = root.join(".lasagna/.lock");
    let lifecycle = LifecycleSddPlugin;
    let graph = graph_of(&snap);
    let worktree = GixWorktreeAdapter;
    let signer = DetachedSignerAdapter;
    let ports = ContainmentPorts::new(&worktree, &signer);
    let telemetry = JsonlTelemetrySink::new(root.join(&cfg.telemetry.audit_log));
    let opts = PromoteOpts {
        wave: wave.map(|w| PhaseId(w.to_string())),
        dry_run,
    };

    enum Transition {
        Done(PromoteOutcome),
        Blocked(Box<TransitionPlan>, Vec<Diagnostic>, u8),
        SignatureDenied(Box<TransitionPlan>, String),
    }

    let result: Result<Transition, domain_containment::flow::guard_scope::ContainmentError> =
        if wave.is_some() {
            // One global/wave verification pass, not one execute_check_full
            // per unit: verify_wave_before_promote runs the pipeline once
            // over the simulated target-phase snapshot.
            if let Err((code, blockers, failing_unit)) =
                verify_wave_before_promote(root, &cfg, &snap, &target)
            {
                let Some(unit) = snap.units.get(&failing_unit) else {
                    return die(EXIT_FAULT, "wave verification failed for an unknown unit");
                };
                return promote_verify_failure(
                    root, &cfg, unit, &target, code, blockers, dry_run, started,
                    cli_format, output_path, allow_out_of_scope, page, limit,
                );
            }
            execute_promote_wave(
                root,
                &lock_path,
                &target,
                &opts,
                sign,
                sig.map(Path::new),
                &lifecycle,
                &graph,
                &snap,
                &ports,
                Some(&telemetry),
                None,
            )
            .map(|mut outcomes| match outcomes.pop() {
                Some(outcome) => Transition::Done(outcome),
                None => Transition::Done(PromoteOutcome {
                    plan: bare_promote_plan(UnitId(String::new()), PhaseId("P0".into()), &target),
                    signer: None,
                }),
            })
        } else {
            let Some(unit_raw) = unit_id else {
                return die(EXIT_USAGE, "promote requires <unit> or --wave <phase>");
            };
            let unit = match snap.units.get(&UnitId(unit_raw.to_string())) {
                Some(unit) => unit,
                None => return die(EXIT_USAGE, &format!("unknown unit `{unit_raw}`")),
            };
            if let Err((code, blockers)) = verify_unit_before_promote(root, &cfg, &snap, unit, &target) {
                return promote_verify_failure(
                    root, &cfg, unit, &target, code, blockers, dry_run, started,
                    cli_format, output_path, allow_out_of_scope, page, limit,
                );
            }
            execute_promote(
                root,
                &lock_path,
                unit,
                &target,
                &opts,
                sign,
                sig.map(Path::new),
                &lifecycle,
                &graph,
                &snap,
                &ports,
                Some(&telemetry),
                None,
            )
            .map(Transition::Done)
        };

    let report = match result {
        Ok(Transition::Done(outcome)) => promote_report(
            &outcome.plan,
            outcome.signer.as_deref(),
            Vec::new(),
            0,
            dry_run,
            started,
        ),
        Ok(Transition::Blocked(plan, blockers, exit_code)) => {
            promote_report(&plan, None, blockers, exit_code, dry_run, started)
        }
        Ok(Transition::SignatureDenied(plan, reason)) => {
            promote_signature_denied(&plan, &reason, &snap, started)
        }
        Err(err) => match err {
            domain_containment::flow::guard_scope::ContainmentError::PromoteGateBlocked {
                plan,
                blockers,
                exit_code,
            } => promote_report(&plan, None, blockers, exit_code, dry_run, started),
            domain_containment::flow::guard_scope::ContainmentError::PromoteSignatureDenied {
                plan,
                reason,
            } => promote_signature_denied(&plan, &reason, &snap, started),
            other => {
                let (code, message) = containment_exit(other);
                return die(code, &message);
            }
        },
    };
    let exit_code = report.exit_code;
    let screen_id = if exit_code == 0 && !dry_run {
        ScreenId::PromoteReceipt
    } else {
        ScreenId::PromotePlan
    };
    // Display pagination (WO Agent 4 task 2): the exit code above was decided
    // by the full blocker set; the rendered screen carries the requested page.
    let report = paginate_promote_report(
        &cfg,
        &format_str(&cfg, cli_format),
        output_path.is_some(),
        page,
        limit,
        report,
    );
    emit_screen_report(
        root,
        &cfg,
        ScreenPayload::Promote(&report),
        "lasagna promote",
        screen_id,
        cli_format,
        output_path,
        allow_out_of_scope,
        exit_code,
        &unit_root_guards(&snap),
    )
}

fn bare_promote_plan(unit: UnitId, from_phase: PhaseId, target: &PhaseId) -> TransitionPlan {
    TransitionPlan {
        unit,
        from_phase,
        to_phase: target.clone(),
        approval: kernel_ir::idl::lifecycle::ApprovalPolicy::Auto,
        stages: Vec::new(),
        test_globs: Vec::new(),
        requires_signature: false,
        gate_checks: Vec::new(),
        e2e_passed: 0,
        e2e_total: 0,
        upstream_floor: None,
        allow_fake_fallback: false,
        mutability_shift: None,
        ledger: Vec::new(),
    }
}

#[allow(clippy::too_many_arguments)]
fn promote_verify_failure(
    root: &Path,
    cfg: &kernel_ir::idl::config::ResolvedGlobalConfig,
    unit: &UnitState,
    target: &PhaseId,
    code: u8,
    blockers: Vec<Diagnostic>,
    dry_run: bool,
    started: Instant,
    cli_format: Option<&str>,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
    page: u32,
    limit: Option<u32>,
) -> ExitCode {
    let plan = bare_promote_plan(UnitId(unit.manifest.id.0.clone()), unit.manifest.phase.clone(), target);
    let report = promote_report(&plan, None, blockers, code, dry_run, started);
    let exit_code = report.exit_code;
    let report = paginate_promote_report(
        cfg,
        &format_str(cfg, cli_format),
        output_path.is_some(),
        page,
        limit,
        report,
    );
    emit_screen_report(
        root,
        cfg,
        ScreenPayload::Promote(&report),
        "lasagna promote",
        ScreenId::PromotePlan,
        cli_format,
        output_path,
        allow_out_of_scope,
        exit_code,
        &[unit.root_dir.clone()],
    )
}

fn promote_report(
    plan: &TransitionPlan,
    signer: Option<&str>,
    blockers: Vec<Diagnostic>,
    exit_code: u8,
    dry_run: bool,
    started: Instant,
) -> kernel_ir::idl::reports::PromoteReport {
    let healthy = blockers.is_empty() && exit_code == 0;
    let mut next_actions = Vec::new();
    if healthy {
        next_actions.push(next_action("check", &["lasagna", "check"]));
    } else {
        next_actions.push(next_action("ctx", &["lasagna", "ctx", &plan.unit.0]));
        next_actions.push(next_action(
            "check",
            &["lasagna", "check", "--scope", &plan.unit.0],
        ));
    }
    kernel_ir::idl::reports::PromoteReport {
        trace_id: JsonlTelemetrySink::new_trace_id(),
        elapsed_ms: started.elapsed().as_millis() as u64,
        unit: plan.unit.clone(),
        from_phase: plan.from_phase.clone(),
        to_phase: plan.to_phase.clone(),
        dry_run,
        strict: false,
        approval: plan.approval,
        signer: signer.map(str::to_string),
        verifier_label: None,
        e2e_passed: plan.e2e_passed,
        e2e_total: plan.e2e_total,
        upstream_floor: plan.upstream_floor.clone(),
        allow_fake_fallback: plan.allow_fake_fallback,
        test_globs: plan.test_globs.clone(),
        layer_health: if healthy {
            [kernel_ir::idl::telemetry::LayerStatus::Pass; 7]
        } else {
            [kernel_ir::idl::telemetry::LayerStatus::Fail; 7]
        },
        gates: plan.gate_checks.clone(),
        blockers,
        mutability_shift: plan.mutability_shift.clone(),
        ledger: plan.ledger.clone(),
        exit_code,
        next_actions,
    }
}

fn unit_manifest_file(snap: &WorkspaceSnapshot, unit: &UnitId) -> PathBuf {
    snap.units
        .get(unit)
        .map(|state| state.root_dir.join("manifest.yaml"))
        .unwrap_or_else(|| PathBuf::from(format!("domains/{}/manifest.yaml", unit.0)))
}

fn promote_signature_denied(
    plan: &TransitionPlan,
    reason: &str,
    snap: &WorkspaceSnapshot,
    started: Instant,
) -> kernel_ir::idl::reports::PromoteReport {
    let blocker = Diagnostic {
        rule_id: "MISSING_CRYPTO_SIGNATURE".to_string(),
        severity: kernel_ir::idl::telemetry::Severity::Error,
        domain: None,
        file: unit_manifest_file(snap, &plan.unit),
        span: Some(kernel_ir::idl::module_ir::LineColSpan {
            start_line: 1,
            start_col: 1,
            end_line: 1,
            end_col: 1,
        }),
        message: reason.to_string(),
        agent_fix_hint: format!(
            "Pass `--sign` (FIDO2/SSH key) or `--sig <path>` matching `.lasagna/allowed_signers`."
        ),
        exit_code: 2,
        pipeline_layer: kernel_ir::idl::telemetry::PipelineLayer::L6,
        unit: Some(plan.unit.0.clone()),
        phase: Some(plan.from_phase.clone()),
        symbol: None,
        snippet: None,
        actions: Vec::new(),
    };
    let mut report = promote_report(plan, None, vec![blocker], 2, false, started);
    report.next_actions = vec![next_action(
        "promote",
        &[
            "lasagna",
            "promote",
            &plan.unit.0,
            &plan.to_phase.0,
            "--sign",
        ],
    )];
    report
}

fn next_action(id: &str, argv: &[&str]) -> kernel_ir::idl::telemetry::AgentAction {
    kernel_ir::idl::telemetry::AgentAction {
        id: id.to_string(),
        kind: kernel_ir::idl::telemetry::AgentActionKind::Inspect,
        label: None,
        safe_auto: true,
        requires_approval: None,
        argv: argv.iter().map(|s| s.to_string()).collect(),
        mcp: None,
    }
}

fn emit_screen_report(
    root: &Path,
    cfg: &kernel_ir::idl::config::ResolvedGlobalConfig,
    payload: ScreenPayload<'_>,
    command: &str,
    screen_id: ScreenId,
    cli_format: Option<&str>,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
    exit_code: u8,
    unit_guards: &[PathBuf],
) -> ExitCode {
    let format = format_str(cfg, cli_format);
    let rendered = match JsonlTelemetrySink::render_screen_output_with_taxa(
        &payload, command, screen_id, &format, &cfg.telemetry.sarif_taxonomies, builtin_rule_taxa(),
    ) {
        Ok(text) => text,
        Err(err) => return die(EXIT_FAULT, &format!("render fault: {err:?}")),
    };
    let trace = JsonlTelemetrySink::new_trace_id();
    if let Some(code) = write_report(
        root,
        cfg,
        cli_format,
        command,
        "-",
        &hex_trace(trace),
        &rendered,
        output_path,
        allow_out_of_scope,
        output_path.is_some(),
        unit_guards,
    ) {
        return die(code, "report sink rejected the output target");
    }
    // Spec §4.0.3: the deterministic CheckStateFooter rides stderr on a
    // file sink or structured stdout (the tty body already ends in its own
    // EXIT box, so emit_state_footer stays silent there).
    emit_state_footer(
        &format,
        output_path,
        Some(&kernel_ir::idl::telemetry::CheckStateFooter {
            exit_code,
            status: JsonlTelemetrySink::footer_status_for_exit_code(exit_code),
            token_count: 0,
            next_actions: Vec::new(),
            status_label: None,
        }),
    );
    ExitCode::from(exit_code)
}

fn verify_fault_blocker(message: String) -> Diagnostic {
    Diagnostic {
        rule_id: "PROMOTE_VERIFY_FAULT".to_string(),
        severity: kernel_ir::idl::telemetry::Severity::Error,
        domain: None,
        file: PathBuf::new(),
        span: None,
        message,
        agent_fix_hint: "re-run `lasagna check` and inspect the pipeline fault before promoting".to_string(),
        exit_code: EXIT_FAULT,
        pipeline_layer: kernel_ir::idl::telemetry::PipelineLayer::L6,
        unit: None,
        phase: None,
        symbol: None,
        snippet: None,
        actions: Vec::new(),
    }
}
fn current_complete_blocker(unit: &UnitState, target: &PhaseId, errors: usize) -> Diagnostic {
    Diagnostic {
        rule_id: "PROMOTE_REQUIRES_CURRENT_COMPLETE".to_string(),
        severity: kernel_ir::idl::telemetry::Severity::Error,
        domain: Some(unit.manifest.id.clone()),
        file: unit.root_dir.join("manifest.yaml"),
        span: Some(kernel_ir::idl::module_ir::LineColSpan {
            start_line: 1,
            start_col: 1,
            end_line: 1,
            end_col: 1,
        }),
        message: format!(
            "unit `{}` must complete phase {} before entering {} ({} blocking error(s))",
            unit.manifest.id.0,
            unit.manifest.phase.0,
            target.0,
            errors
        ),
        agent_fix_hint: "run `lasagna check --scope <unit>` and fix every error before promoting".to_string(),
        exit_code: EXIT_LIFECYCLE,
        pipeline_layer: kernel_ir::idl::telemetry::PipelineLayer::L6,
        unit: Some(unit.manifest.id.0.clone()),
        phase: Some(unit.manifest.phase.clone()),
        symbol: None,
        snippet: None,
        actions: Vec::new(),
    }
}
fn verify_unit_before_promote(
    root: &Path,
    cfg: &kernel_ir::idl::config::ResolvedGlobalConfig,
    snap: &WorkspaceSnapshot,
    unit: &UnitState,
    target: &PhaseId,
) -> Result<(), (u8, Vec<Diagnostic>)> {
    // One shared target-phase verification (domains/pipeline flow): the
    // full L1–L5 check runs against a snapshot where this unit already
    // carries the target phase, plus the lifecycle entry gates and the
    // TransitionPlan gates. L0 was verified once by the caller's prepare().
    // Persistent module cache (p3 Agent 4 D1), same as `check`.
    let cache = ModuleCache::open(root, cfg);
    let scope_hook = ContainmentScopeHook;
    let languages: [&dyn plugin_abi::idl::hooks::LanguagePlugin; 4] =
        [&LangRustPlugin, &LangTypeScriptPlugin, &LangGoPlugin, &LangPythonPlugin];
    let rules: [&dyn plugin_abi::idl::hooks::RulePlugin; 5] =
        [&RuleTopologyPlugin, &RuleTopologyCstPlugin, &RuleDagPurityPlugin, &RuleDagPurityCstPlugin, &CtxBpePlugin];
    let lifecycle = LifecycleSddPlugin;
    let contract_diff = RuleDagPurityPlugin;
    let telemetry = JsonlTelemetrySink::new(root.join(&cfg.telemetry.audit_log));
    let hooks = mounted_hooks(&cfg, &telemetry, &languages, &rules, &lifecycle, &contract_diff);
    match domain_pipeline::flow::verify_promote::verify_target_phase(
        root,
        cfg,
        snap,
        unit,
        target,
        &hooks,
        Some(&scope_hook),
        Some(cache.hook()),
        &lifecycle,
        true,
        JsonlTelemetrySink::new_trace_id(),
    ) {
        Ok(report) if report.blockers.is_empty() => Ok(()),
        Ok(report) => {
            let mut report_blockers =
                vec![current_complete_blocker(unit, target, report.blockers.len())];
            report_blockers.extend(report.blockers);
            Err((report.exit_code, report_blockers))
        }
        Err(message) => Err((EXIT_FAULT, vec![verify_fault_blocker(message)])),
    }
}

/// Wave verification (domains/pipeline flow, formerly duplicated inline
/// here): one global pass over the simulated target-phase snapshot, then
/// the per-unit lifecycle gates. The failing unit is derived from the
/// first blocker naming a below-target unit (falling back to the first
/// below-target unit in the snapshot).
fn verify_wave_before_promote(
    root: &Path,
    cfg: &kernel_ir::idl::config::ResolvedGlobalConfig,
    snap: &WorkspaceSnapshot,
    target: &PhaseId,
) -> Result<(), (u8, Vec<Diagnostic>, UnitId)> {
    // Persistent module cache (p3 Agent 4 D1), same as `check`.
    let cache = ModuleCache::open(root, cfg);
    let scope_hook = ContainmentScopeHook;
    let languages: [&dyn plugin_abi::idl::hooks::LanguagePlugin; 4] =
        [&LangRustPlugin, &LangTypeScriptPlugin, &LangGoPlugin, &LangPythonPlugin];
    let rules: [&dyn plugin_abi::idl::hooks::RulePlugin; 5] =
        [&RuleTopologyPlugin, &RuleTopologyCstPlugin, &RuleDagPurityPlugin, &RuleDagPurityCstPlugin, &CtxBpePlugin];
    let lifecycle = LifecycleSddPlugin;
    let contract_diff = RuleDagPurityPlugin;
    let telemetry = JsonlTelemetrySink::new(root.join(&cfg.telemetry.audit_log));
    let hooks = mounted_hooks(&cfg, &telemetry, &languages, &rules, &lifecycle, &contract_diff);
    let report = match domain_pipeline::flow::verify_promote::verify_wave_target_phase(
        root,
        cfg,
        snap,
        target,
        &hooks,
        Some(&scope_hook),
        Some(cache.hook()),
        &lifecycle,
        JsonlTelemetrySink::new_trace_id(),
    ) {
        Ok(report) => report,
        Err(message) => {
            let fault = verify_fault_blocker(format!("wave verification fault: {message}"));
            return Err((EXIT_FAULT, vec![fault], first_wave_unit(snap, target)));
        }
    };
    if report.blockers.is_empty() {
        return Ok(());
    }
    let failing = report
        .blockers
        .iter()
        .find_map(|diag| diag.unit.clone().map(UnitId))
        .filter(|uid| is_below_target(snap, uid, target))
        .unwrap_or_else(|| first_wave_unit(snap, target));
    let mut blockers =
        vec![current_complete_blocker(
            snap.units.get(&failing).unwrap_or_else(|| snap.units.values().next().expect("wave unit")),
            target,
            report.blockers.len(),
        )];
    blockers.extend(report.blockers);
    Err((report.exit_code, blockers, failing))
}

fn is_below_target(snap: &WorkspaceSnapshot, uid: &UnitId, target: &PhaseId) -> bool {
    let target_rank = snap.lifecycle_schema.phase_rank(target).unwrap_or(u32::MAX);
    snap.units.get(uid).is_some_and(|unit| {
        snap.lifecycle_schema
            .phase_rank(&unit.manifest.phase)
            .is_some_and(|rank| rank < target_rank)
    })
}

fn first_wave_unit(snap: &WorkspaceSnapshot, target: &PhaseId) -> UnitId {
    let target_rank = snap.lifecycle_schema.phase_rank(target).unwrap_or(u32::MAX);
    snap.units
        .iter()
        .find(|(_, unit)| {
            snap.lifecycle_schema
                .phase_rank(&unit.manifest.phase)
                .is_some_and(|rank| rank < target_rank)
        })
        .map(|(uid, _)| uid.clone())
        .unwrap_or_else(|| UnitId(String::new()))
}

#[allow(clippy::too_many_arguments)]
pub fn run_demote_command(
    root: &Path,
    unit_id: &str,
    phase: &str,
    reason: &str,
    soft: bool,
    cascade: bool,
    restore: bool,
    forced: bool,
    sign: bool,
    sig: Option<&str>,
    cli_format: Option<&str>,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
    page: u32,
    limit: Option<u32>,
) -> ExitCode {
    let started = Instant::now();
    let (cfg, mut snap) = match prepare(root) {
        Ok(pair) => pair,
        Err(err) => return prep_die(err),
    };
    if let Err(err) = resolve_lifecycle_schema(root, &mut snap) {
        return die(EXIT_LIFECYCLE, &err);
    }
    let target = PhaseId(phase.to_string());
    let lock_path = root.join(".lasagna/.lock");
    let lifecycle = LifecycleSddPlugin;
    let graph = graph_of(&snap);
    let worktree = GixWorktreeAdapter;
    let signer = DetachedSignerAdapter;
    let ports = ContainmentPorts::new(&worktree, &signer);
    let telemetry = JsonlTelemetrySink::new(root.join(&cfg.telemetry.audit_log));
    // Soft transition request by default; `--restore` upgrades the request
    // to the destructive rewind (`DemoteMode::Restore`, executed by
    // containment's `run_demote_restore` against the target phase's anchor;
    // `--force` skips its clean-unit gate). An anchored target phase also
    // makes the plan restore-eligible via `restore_anchor_sha` (planner).
    // p3stab A4-T1: an explicit `--restore` to an unanchored target is
    // ANCHOR_MISSING (pre-checked here for the usage-fault message; the
    // planner emits the same blocker for other callers).
    let opts = DemoteOpts {
        mode: if restore {
            DemoteMode::Restore { forced }
        } else {
            DemoteMode::Soft { cascade: cascade || !soft }
        },
        reason: reason.to_string(),
    };
    let unit = match snap.units.get(&UnitId(unit_id.to_string())) {
        Some(unit) => unit,
        None => return die(EXIT_USAGE, &format!("unknown unit `{unit_id}`")),
    };
    if restore && !unit.manifest.phase_anchors.contains_key(&target) {
        let blocker = plugin_lifecycle_sdd::restore_anchor_missing_diag(unit, &target);
        return die(blocker.exit_code, &blocker.message);
    }
    let result = execute_demote(
        root,
        &lock_path,
        unit,
        &target,
        &opts,
        sign,
        sig.map(Path::new),
        &lifecycle,
        &graph,
        &snap,
        &ports,
        Some(&telemetry),
        None,
    );
    let report = match result {
        Ok(plan) => demote_report(&plan, Vec::new(), 0, soft, cascade, reason, started),
        Err(err) => match err {
            domain_containment::flow::guard_scope::ContainmentError::DemoteGateBlocked {
                plan,
                blockers,
                exit_code,
            } => demote_report(&plan, blockers, exit_code, soft, cascade, reason, started),
            domain_containment::flow::guard_scope::ContainmentError::DemoteSignatureDenied {
                plan,
                reason: why,
            } => demote_signature_denied(&plan, &why, &snap, soft, cascade, reason, started),
            other => {
                let (code, message) = containment_exit(other);
                return die(code, &message);
            }
        },
    };
    let exit_code = report.exit_code;
    let report = paginate_demote_report(
        &cfg,
        &format_str(&cfg, cli_format),
        output_path.is_some(),
        page,
        limit,
        report,
    );
    emit_screen_report(
        root,
        &cfg,
        ScreenPayload::Demote(&report),
        "lasagna demote",
        ScreenId::DemotePlan,
        cli_format,
        output_path,
        allow_out_of_scope,
        exit_code,
        &unit_root_guards(&snap),
    )
}

fn demote_report(
    plan: &DemotionPlan,
    blockers: Vec<Diagnostic>,
    exit_code: u8,
    soft: bool,
    cascade: bool,
    reason: &str,
    started: Instant,
) -> kernel_ir::idl::reports::DemoteReport {
    let mut next_actions = Vec::new();
    if exit_code == 0 {
        next_actions.push(next_action(
            "check",
            &["lasagna", "check", "--scope", &plan.unit.0],
        ));
    } else {
        let mut argv = vec![
            "lasagna".to_string(),
            "demote".to_string(),
            plan.unit.0.clone(),
            plan.to_phase.0.clone(),
        ];
        if soft {
            argv.push("--soft".to_string());
        }
        if cascade {
            argv.push("--cascade".to_string());
        }
        argv.push("--reason".to_string());
        argv.push(reason.to_string());
        argv.push("--sign".to_string());
        next_actions.push(kernel_ir::idl::telemetry::AgentAction {
            id: "demote".to_string(),
            kind: kernel_ir::idl::telemetry::AgentActionKind::Demote,
            label: None,
            safe_auto: false,
            requires_approval: None,
            argv,
            mcp: None,
        });
    }
    kernel_ir::idl::reports::DemoteReport {
        trace_id: JsonlTelemetrySink::new_trace_id(),
        elapsed_ms: started.elapsed().as_millis() as u64,
        unit: plan.unit.clone(),
        from_phase: plan.from_phase.clone(),
        to_phase: plan.to_phase.clone(),
        soft,
        cascade,
        denied: exit_code != 0,
        approval_label: plan.approval_label.clone(),
        impact_rows: plan.impact_rows.clone(),
        blockers,
        reason: reason.to_string(),
        pre_restore_diff_hash: plan.pre_restore_diff_hash.clone(),
        exit_code,
        next_actions,
    }
}

fn demote_signature_denied(
    plan: &DemotionPlan,
    why: &str,
    snap: &WorkspaceSnapshot,
    soft: bool,
    cascade: bool,
    reason: &str,
    started: Instant,
) -> kernel_ir::idl::reports::DemoteReport {
    let blocker = Diagnostic {
        rule_id: "MISSING_CRYPTO_SIGNATURE".to_string(),
        severity: kernel_ir::idl::telemetry::Severity::Error,
        domain: None,
        file: unit_manifest_file(snap, &plan.unit),
        span: Some(kernel_ir::idl::module_ir::LineColSpan {
            start_line: 1,
            start_col: 1,
            end_line: 1,
            end_col: 1,
        }),
        message: why.to_string(),
        agent_fix_hint: "Re-run with `--sign` matching `.lasagna/allowed_signers`.".to_string(),
        exit_code: 2,
        pipeline_layer: kernel_ir::idl::telemetry::PipelineLayer::L6,
        unit: Some(plan.unit.0.clone()),
        phase: Some(plan.from_phase.clone()),
        symbol: None,
        snippet: None,
        actions: Vec::new(),
    };
    demote_report(plan, vec![blocker], 2, soft, cascade, reason, started)
}

#[allow(clippy::too_many_arguments)]
pub fn run_sweep_command(
    root: &Path, scope: ExecutionScope, restore: Option<&str>, force: bool, reason: Option<&str>,
    cli_format: Option<&str>, output_path: Option<&str>, allow_out_of_scope: bool,
) -> ExitCode {
    let (cfg, _snap) = match prepare(root) {
        Ok(pair) => pair,
        Err(err) => return prep_die(err),
    };
    let lock_path = root.join(".lasagna/.lock");
    let quarantine_dir = root.join(&cfg.containment.sweep.quarantine_dir);
    let worktree = GixWorktreeAdapter;
    let signer = DetachedSignerAdapter;
    let ports = ContainmentPorts::new(&worktree, &signer);
    let telemetry = JsonlTelemetrySink::new(root.join(&cfg.telemetry.audit_log));
    let patterns = cfg.containment.sweep.auto_purge_patterns.clone();
    let legacy_paths: Vec<PathBuf> = cfg.topology.legacy_paths.iter().map(PathBuf::from).collect();
    let hard_locks = cfg.containment.hard_control_locks.clone();
    let unit_specs = domain_pipeline::flow::stage_dispatch::unit_specs_of(&_snap);
    match domain_containment::flow::guard_scope::run_sweep_report(
        root,
        &lock_path,
        &quarantine_dir,
        &scope,
        &patterns,
        &legacy_paths,
        &hard_locks,
        &unit_specs,
        restore,
        JsonlTelemetrySink::new_trace_id(),
        &ports,
        force,
        reason,
        Some(&telemetry),
    ) {
        Ok(report) => {
            let format = format_str(&cfg, cli_format);
            let payload = ScreenPayload::Sweep(&report);
            let rendered = match JsonlTelemetrySink::render_screen_output(&payload, "lasagna sweep", ScreenId::SweepReceipt, &format, &cfg.telemetry.sarif_taxonomies) {
                Ok(text) => text,
                Err(err) => return die(EXIT_FAULT, &format!("sweep render fault: {err:?}")),
            };
            let trace = JsonlTelemetrySink::new_trace_id();
            if let Some(code) = write_report(
                root,
                &cfg,
                cli_format,
                "sweep",
                &scope_label(&scope),
                &hex_trace(trace),
                &rendered,
                output_path,
                allow_out_of_scope,
                output_path.is_some(),
                &unit_root_guards(&_snap),
            ) {
                return die(code, "report sink rejected the output target");
            }
            ExitCode::from(report.exit_code)
        }
        Err(err) => {
            let (code, message) = containment_exit(err);
            die(code, &message)
        }
    }
}

fn scope_label(scope: &ExecutionScope) -> String {
    match scope {
        ExecutionScope::Global => "global".into(),
        ExecutionScope::Domain { target } => target.clone(),
        ExecutionScope::App { target } => format!("app:{target}"),
        ExecutionScope::Wave { target } => format!("wave:{target}"),
    }
}

pub fn run_external_command(
    root: &Path,
    args: &[String],
    scope: ExecutionScope,
    output_path: Option<&str>,
    cli_format: Option<&str>,
) -> ExitCode {
    let Some(verb) = args.first() else {
        return die(EXIT_USAGE, "external command requires a verb");
    };
    let (cfg, _snap) = match prepare(root) {
        Ok(pair) => pair,
        Err(err) => return prep_die(err),
    };
    let _ = &cfg;
    let Some(spec) = builtin_command_specs()
        .into_iter()
        .find(|spec| spec.name == *verb)
    else {
        return die(EXIT_USAGE, &format!("unknown command `{verb}`; run `lasagna plugin list`"));
    };
    if output_path.is_some() && !spec.supports_report {
        return die(
            EXIT_USAGE,
            &format!("command `{verb}` does not opt into --output (supports_report: false)"),
        );
    }
    if !matches!(scope, ExecutionScope::Global) && !spec.supports_scope {
        return die(
            EXIT_USAGE,
            &format!("command `{verb}` does not opt into --scope (supports_scope: false)"),
        );
    }
    super::wiring::dispatch_builtin_command(&spec, root, args, &scope, output_path, cli_format)
}

/// `lasagna init` (bootstrap + already-initialized paths).
#[allow(clippy::too_many_arguments)]
pub fn run_init_command(
    root: &Path, args: &[String], _yes: bool, _is_tty: bool, cli_format: Option<&str>,
    output_path: Option<&str>, allow_out_of_scope: bool,
) -> ExitCode {
    let mut argv = vec!["init".to_string()];
    argv.extend_from_slice(args);
    // Bootstrap path: no prior `lasagna.yaml` means the scaffolder
    // synthesizes the control plane itself, and a verification `check`
    // runs post-commit against the freshly written plane (ARCH §8.7
    // step 7). On an already-initialized repo the plain scaffolder flow
    // runs unchanged (no verification re-run: a re-stamped lockfile is
    // a working-tree mutation the L0 gate would rightly fault).
    if root.join("lasagna.yaml").is_file() {
        return run_scaffolder_command(root, &argv, cli_format, output_path, allow_out_of_scope, None);
    }
    let exit = super::wiring::bootstrap_init(root, &argv, output_path, allow_out_of_scope);
    if exit != ExitCode::SUCCESS {
        return exit;
    }
    // The verification gate needs a git HEAD to diff the worktree against
    // (L0); on a zero-commit repository it degrades to a note instead of a
    // spurious internal fault.
    if !has_git_head(root) {
        eprintln!("lasagna: verification check skipped (no git HEAD yet); commit the bootstrap, then run `lasagna check`");
        return exit;
    }
    let check = run_check_command(
        root,
        ExecutionScope::Global,
        true,
        false,
        None,
        false,
        false,
        None,
        false,
        false,
        true,
        1,
        cli_format,
        output_path,
        allow_out_of_scope,
        1,
        None,
        false,
    );
    // A freshly synthesized control plane is a working-tree mutation until
    // the bootstrap is git-stamped — L0 rightly faults it (Exit 6). The
    // scaffolder may not write git (that is containment's ledgered job),
    // so the bootstrap reports the stamp step instead of failing the
    // already-committed 2PC init. Any other verdict propagates.
    if check == ExitCode::from(6u8) {
        eprintln!(
            "lasagna: bootstrap control plane written but not yet git-stamped; commit it, then re-run `lasagna check`"
        );
        return exit;
    }
    check
}

pub fn run_scaffold_command(
    root: &Path, args: &[String], cli_format: Option<&str>, output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    run_scaffolder_command(root, args, cli_format, output_path, allow_out_of_scope, None)
}

pub fn run_domain_command(
    root: &Path, args: &[String], cli_format: Option<&str>, output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    let mut argv = vec!["domain".to_string()];
    argv.extend_from_slice(args);
    run_scaffolder_command(root, &argv, cli_format, output_path, allow_out_of_scope, None)
}

pub fn run_preset_command(
    root: &Path, args: &[String], cli_format: Option<&str>, output_path: Option<&str>,
    allow_out_of_scope: bool, page: u32, limit: Option<u32>,
) -> ExitCode {
    let mut argv = vec!["preset".to_string()];
    argv.extend_from_slice(args);
    // WO Agent 4 task 2: the global --page/--limit window rides into the
    // scaffolder's report sink so `ActionReceiptReport::items` pages like
    // every other list-shaped CLI report.
    let pagination = super::wiring::SinkPagination {
        page,
        limit,
        format: format_str_cfg(cli_format),
    };
    run_scaffolder_command(root, &argv, cli_format, output_path, allow_out_of_scope, Some(pagination))
}

pub fn run_contract_command(
    root: &Path, args: &[String], cli_format: Option<&str>, output_path: Option<&str>,
    allow_out_of_scope: bool, page: u32, limit: Option<u32>,
) -> ExitCode {
    let (cfg, snap) = match prepare(root) {
        Ok(pair) => pair,
        Err(err) => return prep_die(err),
    };
    let verb = args.first().map(String::as_str).unwrap_or("diff");
    match verb {
        "diff" => {
            // Flags are stripped before positional assignment: otherwise
            // `contract diff --allow-contract-change` parses the flag
            // itself as the base ref.
            let allow_contract_change = args.iter().any(|arg| arg == "--allow-contract-change");
            let positionals: Vec<&str> = args[1..]
                .iter()
                .map(String::as_str)
                .filter(|arg| *arg != "--allow-contract-change")
                .collect();
            let base_ref = positionals.first().copied().unwrap_or("HEAD").to_string();
            let target = positionals.get(1).copied().map(str::to_string);
            let report = RuleDagPurityPlugin.diff_contracts(
                &base_ref,
                target.as_deref(),
                allow_contract_change,
                &snap,
            );
            let format = format_str(&cfg, cli_format);
            let report = paginate_contract_diff_report(
                &cfg,
                &format,
                output_path.is_some(),
                page,
                limit,
                report,
            );
            let payload = ScreenPayload::ContractDiff(&report);
            let rendered = match JsonlTelemetrySink::render_screen_output_with_taxa(
                &payload, "lasagna contract", ScreenId::ContractDiffReport, &format, &[], builtin_rule_taxa()) {
                Ok(text) => text,
                Err(err) => return die(EXIT_FAULT, &format!("contract render fault: {err:?}")),
            };
            let trace = JsonlTelemetrySink::new_trace_id();
            if let Some(code) = write_report(
                root,
                &cfg,
                cli_format,
                "contract",
                "diff",
                &hex_trace(trace),
                &rendered,
                output_path,
                allow_out_of_scope,
                output_path.is_some(),
                &unit_root_guards(&snap),
            ) {
                return die(code, "report sink rejected the output target");
            }
            ExitCode::from(report.exit_code)
        }
        "add" | "extract" | "pin" => {
            let mut argv = vec!["contract".to_string()];
            argv.extend_from_slice(args);
            run_scaffolder_command(root, &argv, cli_format, output_path, allow_out_of_scope, None)
        }
        other => die(EXIT_USAGE, &format!("unknown contract subcommand `{other}` (diff|add|extract|pin)")),
    }
}

pub fn run_mcp_command(stdio: bool, sse: Option<&str>) -> ExitCode {
    let mut exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(err) => return die(EXIT_FAULT, &format!("cannot resolve the lasagna binary: {err}")),
    };
    exe.set_file_name("lasagna-mcp");
    if !exe.is_file() {
        return die(
            EXIT_FAULT,
            "lasagna-mcp binary not found next to lasagna; build it with `cargo build -p app-mcp-server`",
        );
    }
    let mut command = Command::new(&exe);
    if stdio {
        command.arg("--stdio");
    }
    if let Some(addr) = sse {
        command.arg("--sse").arg(addr);
    }
    match command.status() {
        Ok(status) => ExitCode::from(u8::try_from(status.code().unwrap_or(0)).unwrap_or(0)),
        Err(err) => die(EXIT_FAULT, &format!("cannot spawn {}: {err}", exe.display())),
    }
}

/// `lasagna plugin <list|doctor|fetch|add|update|remove>` (p3stab A4-T4):
/// the plugin control surface. `list`/`doctor` are fully local; the remote
/// verbs validate their pins offline and refuse networked mutation with
/// Exit 7 (floating URIs or zero digests are Exit 7 pin faults).
#[allow(clippy::too_many_arguments)]
pub fn run_plugin_command(
    root: &Path,
    args: &[String],
    cli_format: Option<&str>,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
    page: u32,
    limit: Option<u32>,
) -> ExitCode {
    let started = Instant::now();
    let verb = args.first().map(String::as_str).unwrap_or_default();
    match verb {
        "list" => plugin_list(root),
        "doctor" => plugin_doctor(
            root, cli_format, output_path, allow_out_of_scope, page, limit, started,
        ),
        "fetch" | "add" | "update" | "remove" => {
            plugin_remote_verb(root, verb, &args[1..])
        }
        other => die(
            EXIT_USAGE,
            &format!("unknown plugin subcommand `{other}` (list|doctor|fetch|add|update|remove)"),
        ),
    }
}

fn plugin_list(root: &Path) -> ExitCode {
    let (cfg, snap) = match prepare(root) {
        Ok(pair) => pair,
        Err(err) => return prep_die(err),
    };
    for id in &cfg.plugins.builtin_enabled {
        println!("lasagna: plugin {id} builtin enabled (statically linked)");
    }
    for (id, plugin) in &snap.locked_plugins {
        println!(
            "lasagna: plugin {id} locked source={} sha256={}",
            source_label(&plugin.source),
            hex::encode(plugin.sha256)
        );
    }
    ExitCode::SUCCESS
}

fn source_label(source: &SourceUri) -> String {
    match source {
        SourceUri::GitHub { org, repo, subpath, commit_sha } => format!(
            "github:{org}/{repo}{}#{}",
            subpath.as_ref().map(|p| format!("//{}", p.display())).unwrap_or_default(),
            hex::encode(commit_sha)
        ),
        SourceUri::GitHttps { url, subpath, commit_sha } => format!(
            "{url}{}#{}",
            subpath.as_ref().map(|p| format!("//{}", p.display())).unwrap_or_default(),
            hex::encode(commit_sha)
        ),
        SourceUri::Https { url, sha256 } => format!("{url}#sha256:{}", hex::encode(sha256)),
        SourceUri::Local { path } => format!("local:{}", path.display()),
    }
}

fn plugin_pin_fault(id: &str, message: &str) -> Diagnostic {
    Diagnostic {
        rule_id: "plugin-pin/immutable".to_string(),
        severity: kernel_ir::idl::telemetry::Severity::Error,
        domain: None,
        file: PathBuf::from("lasagna.lock"),
        span: None,
        message: message.to_string(),
        agent_fix_hint: format!(
            "pin `{id}` to an immutable source (github:org/repo#<40-hex>, git+https://…#<40-hex>, https://…#sha256:<64-hex>) and a non-zero sha256"
        ),
        exit_code: 7,
        pipeline_layer: kernel_ir::idl::telemetry::PipelineLayer::L0,
        unit: Some(id.to_string()),
        phase: None,
        symbol: None,
        snippet: None,
        actions: Vec::new(),
    }
}

#[allow(clippy::too_many_arguments)]
fn plugin_doctor(
    root: &Path,
    cli_format: Option<&str>,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
    page: u32,
    limit: Option<u32>,
    started: Instant,
) -> ExitCode {
    let (cfg, snap) = match prepare(root) {
        Ok(pair) => pair,
        Err(err) => return prep_die(err),
    };
    let mut rows: Vec<PluginHealthRow> = Vec::new();
    let mut faults: Vec<Diagnostic> = Vec::new();
    for id in &cfg.plugins.builtin_enabled {
        rows.push(PluginHealthRow {
            id: id.clone(),
            runtime: "builtin".into(),
            passed: true,
            diagnostic: "statically linked, built-in enabled".into(),
        });
    }
    for (id, plugin) in &snap.locked_plugins {
        // Offline/immutable pin checks (p3stab A4-T4): the lockfile parse
        // already rejects floating source URIs, so the doctor's per-entry
        // check is the digest: a zero sha256 is an unpinned entry.
        let zero_digest = plugin.sha256.iter().all(|byte| *byte == 0);
        let (passed, diagnostic) = if zero_digest {
            (false, "zero sha256 digest (unpinned)".to_string())
        } else {
            (true, format!("immutable pin ok ({})", source_label(&plugin.source)))
        };
        if !passed {
            faults.push(plugin_pin_fault(id, &diagnostic));
        }
        rows.push(PluginHealthRow {
            id: id.clone(),
            runtime: "locked".into(),
            passed,
            diagnostic,
        });
    }
    let exit_code = if faults.is_empty() { 0 } else { 7 };
    let report = PluginDoctorReport {
        trace_id: JsonlTelemetrySink::new_trace_id(),
        elapsed_ms: started.elapsed().as_millis() as u64,
        lockfile: root.join(&cfg.plugins.lockfile),
        abi_version: env!("CARGO_PKG_VERSION").to_string(),
        offline: true,
        rows,
        faults,
        exit_code,
        next_actions: Vec::new(),
    };
    let report = paginate_plugin_doctor_report(
        &cfg,
        &format_str(&cfg, cli_format),
        output_path.is_some(),
        page,
        limit,
        report,
    );
    emit_screen_report(
        root,
        &cfg,
        ScreenPayload::PluginDoctor(&report),
        "lasagna plugin doctor",
        ScreenId::PluginListDoctor,
        cli_format,
        output_path,
        allow_out_of_scope,
        exit_code,
        &unit_root_guards(&snap),
    )
}

/// Offline/immutable pin enforcement for the remote verbs (p3stab A4-T4):
/// a provided `--source` must parse as an immutable pin (floating URI ->
/// Exit 7) and a provided `--sha256` must decode to a non-zero digest
/// (zero/absent digest -> Exit 7); after validation the mutation itself is
/// refused offline (Exit 7) — the frozen `PluginsConfig` contract carries
/// no remote section, so remote fetch stays unwired.
fn plugin_remote_verb(root: &Path, verb: &str, args: &[String]) -> ExitCode {
    let (cfg, snap) = match prepare(root) {
        Ok(pair) => pair,
        Err(err) => return prep_die(err),
    };
    let _ = &cfg;
    let value_of = |flag: &str| -> Option<String> {
        args.iter()
            .position(|arg| arg == flag)
            .and_then(|idx| args.get(idx + 1))
            .cloned()
    };
    if let Some(source) = value_of("--source") {
        if parse_locked_source_uri(&source).is_err() {
            return die(
                7,
                &format!("plugin {verb}: floating/unparsable source `{source}` rejected (immutable pins only: github:org/repo#<40-hex> | git+https://…#<40-hex> | https://…#sha256:<64-hex>)"),
            );
        }
    }
    match value_of("--sha256") {
        Some(raw) => match decode_hex32(&raw) {
            Ok(digest) if digest.iter().all(|byte| *byte == 0) => {
                return die(7, &format!("plugin {verb}: zero sha256 digest `{raw}` rejected (pin a real digest)"));
            }
            Ok(_) => {}
            Err(err) => return die(7, &format!("plugin {verb}: malformed sha256 `{raw}`: {err}")),
        },
        None if matches!(verb, "add" | "update") => {
            return die(
                7,
                &format!("plugin {verb}: requires `--sha256 <64-hex>` (zero/absent digest refused: exit 7)"),
            );
        }
        None => {}
    }
    // p3 Agent 4 D2 (remote plugin verbs): `fetch`/`add`/`update`/
    // `remove` refuse the mutation offline (Exit 7) — remote plugin
    // materialization is Post-v1.0 (there is no dynamic loading surface;
    // built-ins are statically linked). The refusal message is the help/
    // error CONTRACT: it names the exact offline reason, the local
    // alternatives (`plugin list` / `plugin doctor`), and — when the
    // lockfile carries locked pins — says so explicitly instead of a
    // generic "registry is unwired" stub.
    let locked_count = snap.locked_plugins.len();
    die(
        7,
        &format!(
            "plugin {verb} refused: offline runtime — remote plugin sources are not materialized in this build (Post-v1.0). {}Run `lasagna plugin doctor` to verify the locked pins or `lasagna plugin list` to enumerate them. Pin validation ran: OK.",
            if locked_count > 0 {
                format!(
                    "The lockfile carries {locked_count} locked plugin pin(s) whose sources stay immutable in lasagna.lock; fetching their bytes requires the unwired remote materializer. "
                )
            } else {
                "No locked remote plugins are recorded in lasagna.lock. ".to_string()
            }
        ),
    )
}
