use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;

use domain_containment::adapters::gix_worktree::WorktreePort;
use domain_containment::adapters::gix_worktree::{GixWorktreeAdapter, SshSignerAdapter};
use domain_containment::flow::guard_scope::{
    check_out_of_scope_output, run_sweep_report, verify_l0_hard_locks,
    verify_l6_scope_and_locks_batch,
};
use domain_containment::flow::transition::{execute_demote, execute_promote};
use domain_pipeline::adapters::fs_workspace::{
    CacheBridgePort, CheckOptions, FsWorkspaceReader, HookBundle, OsDelegateRunner,
    PipelineError, RayonTreeSitterPool, ScopeVerifyPort, WorkspaceReaderPort,
};
use domain_pipeline::flow::run_check::execute_check_full;
use domain_pipeline::flow::stage_dispatch::run_l1_to_l3_static;
use domain_plugin_registry::adapters::fs_registry::{FsRegistryStore, LockfileStorePort};
use domain_plugin_registry::flow::discover::{
    doctor_locked_plugins, load_verified_index, plugin_binary_path, route_external_command, verify_locked_plugins,
};
use domain_sandbox::flow::dispatch_cmd::run_cmd_plugin;
use domain_sandbox::adapters::stdio_sandbox::OsStdioSandbox;
use kernel_ir::idl::config::PaginationConfig;
use kernel_ir::idl::lifecycle::{ApprovalPolicy, PhaseId};
use kernel_ir::idl::module_ir::DomainGraph;
use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::{
    CheckStateFooter, DemoteReport, Diagnostic, ExecutionScope, FooterStatus, InitReport,
    LayerStatus, PromoteReport, ScreenId, UnitScopeSpec,
};
use kernel_ir::idl::workspace::{DomainId, LayerKind};
use platform_cache::adapters::fs_store::{compute_module_key, CacheKeyInputs, FsCacheStore, ModuleCacheStore};
use platform_telemetry::adapters::audit_jsonl::{
    apply_pagination_state, check_report_to_envelope, render_agent_json, render_sarif_2_1_0,
    render_tty_footer, render_tty_hud, render_tty_screen, resolve_pagination_policy,
    screen_to_envelope, JsonlTelemetrySink, ScreenPayload,
};
use plugin_abi::idl::hooks::{
    CodegenPlugin, CommandPlugin, ContextPlugin, ContextSlice, ContextTier, ContractDiffHook,
    DemoteMode, DemoteOpts, LanguagePlugin, LifecyclePlugin, PluginErr, PromoteOpts, ReportSink,
    RepoMapSummary, RepoMapUnitEntry, RulePlugin, SyncPlugin,
};
use plugin_abi::idl::wire::InitRequest;
use plugin_cmd_scaffolder::CmdScaffolderPlugin;
use plugin_codegen_idl::CodegenIdlPlugin;
use plugin_ctx_bpe::CtxBpePlugin;
use plugin_lang_go::LangGoPlugin;
use plugin_lang_python::LangPythonPlugin;
use plugin_lang_rust::LangRustPlugin;
use plugin_lang_typescript::LangTypeScriptPlugin;
use plugin_lifecycle_sdd::LifecycleSddPlugin;
use plugin_rule_dag_purity::RuleDagPurityPlugin;
use plugin_rule_topology::RuleTopologyPlugin;
use plugin_sync_harnesses::SyncHarnessesPlugin;

pub struct BuiltinPlugins {
    pub lang_rust: LangRustPlugin,
    pub lang_ts: LangTypeScriptPlugin,
    pub lang_go: LangGoPlugin,
    pub lang_python: LangPythonPlugin,
    pub rule_topology: RuleTopologyPlugin,
    pub rule_dag_purity: RuleDagPurityPlugin,
    pub lifecycle: LifecycleSddPlugin,
    pub ctx: CtxBpePlugin,
    pub sync: SyncHarnessesPlugin,
    pub scaffolder: CmdScaffolderPlugin,
    pub codegen: CodegenIdlPlugin,
}

impl Default for BuiltinPlugins {
    fn default() -> Self {
        Self {
            lang_rust: LangRustPlugin,
            lang_ts: LangTypeScriptPlugin,
            lang_go: LangGoPlugin,
            lang_python: LangPythonPlugin,
            rule_topology: RuleTopologyPlugin,
            rule_dag_purity: RuleDagPurityPlugin,
            lifecycle: LifecycleSddPlugin,
            ctx: CtxBpePlugin,
            sync: SyncHarnessesPlugin,
            scaffolder: CmdScaffolderPlugin,
            codegen: CodegenIdlPlugin,
        }
    }
}

impl BuiltinPlugins {
    pub fn language_count(&self) -> usize {
        let langs: [&dyn LanguagePlugin; 4] =
            [&self.lang_rust, &self.lang_ts, &self.lang_go, &self.lang_python];
        langs.len()
    }

    pub fn other_hooks_registered(&self) -> bool {
        let _: &dyn LifecyclePlugin = &self.lifecycle;
        let _: &dyn ContextPlugin = &self.ctx;
        let _: &dyn SyncPlugin = &self.sync;
        let _: &dyn CommandPlugin = &self.scaffolder;
        let _: &dyn CodegenPlugin = &self.codegen;
        true
    }
}

struct ContainmentScopeBridge<'a>(&'a GixWorktreeAdapter);

impl<'a> ScopeVerifyPort for ContainmentScopeBridge<'a> {
    fn verify_l0_hard_locks(&self, root: &Path, hard_locks: &[String]) -> Result<Vec<Diagnostic>, PipelineError> {
        verify_l0_hard_locks(root, hard_locks, self.0)
            .map_err(|e| PipelineError::LockTamper(format!("{e:?}")))
    }

    fn verify_l6_scope_batch(
        &self,
        root: &Path,
        scope: &ExecutionScope,
        units: &[UnitScopeSpec],
        legacy_paths: &[PathBuf],
    ) -> Result<Vec<Diagnostic>, PipelineError> {
        verify_l6_scope_and_locks_batch(root, scope, units, legacy_paths, self.0)
            .map_err(|e| PipelineError::LockTamper(format!("{e:?}")))
    }
}

struct FsCacheBridge<'a> {
    store: &'a FsCacheStore,
    domain_config_hash: [u8; 32],
    preset_sha256: [u8; 32],
    lang_profile_hash: [u8; 32],
    resolver_configs_hash: [u8; 32],
    external_contracts_hash: [u8; 32],
    plugin_abi_hash: [u8; 32],
    baseline_hash: [u8; 32],
}

impl<'a> CacheBridgePort for FsCacheBridge<'a> {
    fn cached_modules_batch(&self, keys: &[(Option<DomainId>, [u8; 32])]) -> Vec<Option<ParsedModule>> {
        keys.iter()
            .map(|(_, blake3)| {
                let key = compute_module_key(&CacheKeyInputs {
                    file_bytes: blake3,
                    domain_config_hash: &self.domain_config_hash,
                    preset_sha256: &self.preset_sha256,
                    lang_profile_hash: &self.lang_profile_hash,
                    resolver_configs_hash: &self.resolver_configs_hash,
                    external_contracts_hash: &self.external_contracts_hash,
                    plugin_abi_hash: &self.plugin_abi_hash,
                    baseline_hash: &self.baseline_hash,
                });
                self.store.get_module(&key).ok().flatten()
            })
            .collect()
    }
    fn store_modules_batch(&self, _modules: &[ParsedModule]) -> Result<(), PipelineError> {
        Err(PipelineError::NotImplemented)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn run_check_command(
    root: &Path,
    scope: ExecutionScope,
    fail_fast: bool,
    strict: bool,
    base_ref: Option<String>,
    tokens: bool,
    prune_baseline: bool,
    prune_reason: Option<String>,
    no_sync: bool,
    frozen: bool,
    all: bool,
    units_page: u32,
    format: &str,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
    page: u32,
    limit: Option<u32>,
) -> ExitCode {
    let trace_id = JsonlTelemetrySink::new_trace_id();
    let resolved_out = resolve_output_path(output_path, "check", &scope, trace_id, format);
    let is_file_sink = resolved_out.is_some();
    if let Some(out) = resolved_out.as_deref() {
        if let Some(code) = enforce_output_containment(root, &out.to_string_lossy(), allow_out_of_scope) {
            return code;
        }
    }
    if verify_locked_plugins(&root.join("lasagna.lock"), &root.join(".lasagna/cache/sources"), &FsRegistryStore).is_err() {
        return emit_fault(7, FooterStatus::InternalFault);
    }
    let cache = FsCacheStore::new(root.join(".lasagna/cache"));
    let snap_opt = FsWorkspaceReader.load_snapshot(root).ok();
    let cache_bridge = FsCacheBridge {
        store: &cache,
        domain_config_hash: snap_opt.as_ref().map(|s| s.resolver_configs_hash).unwrap_or([0u8; 32]),
        preset_sha256: snap_opt.as_ref().and_then(|s| s.locked_presets.values().next().map(|p| p.sha256)).unwrap_or([0u8; 32]),
        lang_profile_hash: [0u8; 32],
        resolver_configs_hash: snap_opt.as_ref().map(|s| s.resolver_configs_hash).unwrap_or([0u8; 32]),
        external_contracts_hash: snap_opt.as_ref().map(|s| s.external_contracts_hash).unwrap_or([0u8; 32]),
        plugin_abi_hash: snap_opt.as_ref().and_then(|s| s.locked_plugins.values().next().map(|p| p.sha256)).unwrap_or([0u8; 32]),
        baseline_hash: [0u8; 32],
    };
    let screen_id = match scope {
        ExecutionScope::Global => ScreenId::CheckGlobal,
        _ => ScreenId::CheckScoped,
    };
    let pag_cfg = PaginationConfig {
        default_page_size: 50,
        max_page_size: 500,
        bypass_on_file_output: true,
        bypass_for_sarif: true,
    };
    let pag_probe = resolve_pagination_policy(page, limit, 1, format, is_file_sink, &pag_cfg);

    let builtins = BuiltinPlugins::default();
    let langs: [&dyn LanguagePlugin; 4] = [
        &builtins.lang_rust,
        &builtins.lang_ts,
        &builtins.lang_go,
        &builtins.lang_python,
    ];
    let rules: [&dyn RulePlugin; 2] = [&builtins.rule_topology, &builtins.rule_dag_purity];
    let sink = JsonlTelemetrySink::new(root.join(".lasagna/audit/events.jsonl"));
    let hooks = HookBundle {
        languages: &langs,
        rules: &rules,
        lifecycle: Some(&builtins.lifecycle),
        telemetry: Some(&sink),
        sync: Some(&builtins.sync),
        contract_diff: Some(&builtins.rule_dag_purity),
    };
    let opts = CheckOptions {
        scope,
        fail_fast,
        strict,
        base_ref,
        page,
        limit: pag_probe.effective_limit,
        tokens,
        all,
        units_page,
        bypass_pagination: pag_probe.bypassed,
        no_sync,
        frozen,
        trace_id,
        prune_baseline,
        prune_reason,
    };
    let worktree = GixWorktreeAdapter;
    let bridge = ContainmentScopeBridge(&worktree);

    match execute_check_full(root, &opts, &FsWorkspaceReader, &OsDelegateRunner, &hooks, Some(&RayonTreeSitterPool), Some(&bridge), Some(&cache_bridge)) {
        Ok(mut report) => {
            let total_pages = report.diagnostics_page.total_pages;
            let pag = resolve_pagination_policy(page, limit, total_pages, format, is_file_sink, &pag_cfg);
            for w in &pag.warnings {
                eprintln!("{w}");
            }
            apply_pagination_state(&mut report.pagination, &pag);
            if report.exit_code == 0 && !no_sync && !strict {
                if let Some(s) = snap_opt.as_ref() {
                    let _ = sync_check_harnesses(root, s, &builtins.sync, &worktree);
                }
            }
            let taxa: Vec<String> = snap_opt.as_ref().map(|s| s.config.telemetry.sarif_taxonomies.clone()).unwrap_or_else(|| vec!["CWE".into(), "SOC2".into(), "ISO27001".into()]);
            let rendered = match format {
                "agent-json" => render_agent_json(&check_report_to_envelope(&report, "lasagna check", screen_id)).ok(),
                "sarif" => render_sarif_2_1_0(&report, &report.diagnostics_page.items, &taxa).ok(),
                _ => Some(render_tty_hud(&report)),
            };
            let Some(body) = rendered else {
                return emit_fault(7, FooterStatus::InternalFault);
            };
            if let Some(path) = resolved_out.as_deref() {
                if JsonlTelemetrySink::write_report_atomic(path, &body, format == "tty", true, true, 10_485_760).is_err() {
                    return emit_fault(7, FooterStatus::InternalFault);
                }
            } else {
                println!("{body}");
            }
            if JsonlTelemetrySink::footer_target_is_stderr(format, is_file_sink) {
                if let Ok(json) = serde_json::to_string(&report.footer) {
                    eprintln!("{json}");
                }
            } else {
                println!("{}", render_tty_footer(&report.footer));
            }
            ExitCode::from(report.exit_code)
        }
        Err(_) => emit_fault(7, FooterStatus::InternalFault),
    }
}

pub fn run_sweep_command(
    root: &Path,
    scope: ExecutionScope,
    restore: Option<&str>,
    _force: bool,
    _reason: Option<&str>,
    format: &str,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    if let Some(out) = output_path.filter(|p| *p != "-") {
        if let Some(code) = enforce_output_containment(root, out, allow_out_of_scope) {
            return code;
        }
    }
    let worktree = GixWorktreeAdapter;
    let qdir = root.join(".lasagna/quarantine");
    match run_sweep_report(root, &qdir, &scope, &[], restore, &worktree) {
        Ok(report) => emit_screen_report(&ScreenPayload::Sweep(&report), "lasagna sweep", ScreenId::SweepReceipt, format, output_path, report.exit_code),
        Err(_) => ExitCode::from(7),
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
    format: &str,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    if let Some(out) = output_path.filter(|p| *p != "-") {
        if let Some(code) = enforce_output_containment(root, out, allow_out_of_scope) {
            return code;
        }
    }
    let (Some(uid), Some(ph)) = (unit_id, phase) else { return ExitCode::from(1) };
    let Ok(snap) = FsWorkspaceReader.load_snapshot(root) else { return ExitCode::from(7) };
    let Some(unit) = snap.units.values().find(|u| u.manifest.id.0 == uid) else { return ExitCode::from(1) };
    let graph = build_runtime_domain_graph(root, &snap);
    let sink = JsonlTelemetrySink::new(root.join(".lasagna/audit/events.jsonl"));
    let opts = PromoteOpts { wave: wave.map(|w| PhaseId(w.into())), dry_run };
    match execute_promote(root, unit, &PhaseId(ph.into()), &opts, sign, sig.map(Path::new), &LifecycleSddPlugin, &graph, &snap, &GixWorktreeAdapter, &SshSignerAdapter, Some(&sink), Some(&SyncHarnessesPlugin)) {
        Ok(plan) => {
            let report = PromoteReport {
                unit: plan.unit,
                from_phase: plan.from_phase,
                to_phase: plan.to_phase,
                dry_run,
                approval: if plan.requires_signature { ApprovalPolicy::Signed } else { ApprovalPolicy::Auto },
                signer: None,
                layer_health: [LayerStatus::Pass; 7],
                gates: plan.gate_checks,
                blockers: Vec::new(),
                mutability_shift: plan.mutability_shift,
                ledger: Vec::new(),
                exit_code: 0,
                next_actions: Vec::new(),
            };
            let sid = if dry_run { ScreenId::PromotePlan } else { ScreenId::PromoteReceipt };
            emit_screen_report(&ScreenPayload::Promote(&report), "lasagna promote", sid, format, output_path, 0)
        }
        Err(_) => ExitCode::from(2),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn run_demote_command(
    root: &Path,
    unit_id: &str,
    phase: &str,
    reason: &str,
    soft: bool,
    cascade: bool,
    forced: bool,
    sign: bool,
    sig: Option<&str>,
    format: &str,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    if let Some(out) = output_path.filter(|p| *p != "-") {
        if let Some(code) = enforce_output_containment(root, out, allow_out_of_scope) {
            return code;
        }
    }
    let Ok(snap) = FsWorkspaceReader.load_snapshot(root) else { return ExitCode::from(7) };
    let Some(unit) = snap.units.values().find(|u| u.manifest.id.0 == unit_id) else { return ExitCode::from(1) };
    let approval_for = |p: &PhaseId| -> ApprovalPolicy {
        snap.lifecycle_schema.phases.iter().find(|s| &s.id == p).map(|s| s.approval).unwrap_or(ApprovalPolicy::Signed)
    };
    let target = PhaseId(phase.into());
    let graph = build_runtime_domain_graph(root, &snap);
    let sink = JsonlTelemetrySink::new(root.join(".lasagna/audit/events.jsonl"));
    let mode = if soft { DemoteMode::Soft { cascade } } else { DemoteMode::Restore };
    let opts = DemoteOpts { mode, reason: reason.into(), forced };
    match execute_demote(root, unit, &target, &opts, approval_for(&unit.manifest.phase), approval_for(&target), sign, sig.map(Path::new), &LifecycleSddPlugin, &graph, &snap, &GixWorktreeAdapter, &SshSignerAdapter, Some(&sink), Some(&SyncHarnessesPlugin)) {
        Ok(plan) => {
            let report = DemoteReport {
                unit: plan.unit,
                from_phase: plan.from_phase,
                to_phase: plan.to_phase,
                soft,
                cascade,
                denied: false,
                approval_label: if plan.requires_signature { "Signed".into() } else { "Auto".into() },
                impact_rows: plan.impact_rows,
                blockers: Vec::new(),
                reason: reason.into(),
                pre_restore_diff_hash: plan.pre_restore_diff_hash,
                exit_code: 0,
                next_actions: Vec::new(),
            };
            emit_screen_report(&ScreenPayload::Demote(&report), "lasagna demote", ScreenId::DemotePlan, format, output_path, 0)
        }
        Err(_) => ExitCode::from(2),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn run_ctx_command(
    root: &Path,
    unit: Option<&str>,
    contracts_all: bool,
    layer: Option<&str>,
    tier: &str,
    _budget: bool,
    cursor: Option<&str>,
    format: &str,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    if unit.is_none() && !contracts_all {
        return ExitCode::from(1);
    }
    if let Some(out) = output_path.filter(|p| *p != "-") {
        if let Some(code) = enforce_output_containment(root, out, allow_out_of_scope) {
            return code;
        }
    }
    let Ok(snap) = FsWorkspaceReader.load_snapshot(root) else { return ExitCode::from(7) };
    let Ok(modules) = FsWorkspaceReader.collect_modules(&snap) else { return ExitCode::from(7) };
    let parsed_tier = match tier {
        "full" => ContextTier::Full,
        "sigs" => ContextTier::Sigs,
        "used" => ContextTier::Used,
        _ => ContextTier::Auto,
    };
    let parsed_layer = layer.and_then(|l| serde_json::from_str::<LayerKind>(&format!("\"{l}\"")).ok());
    let slice = ContextSlice {
        target_domain: unit.map(|s| DomainId(s.into())),
        layer: parsed_layer,
        tier: parsed_tier,
        cursor: cursor.map(String::from),
        config: snap.config,
        modules,
        contracts: snap.contracts.into_values().collect(),
    };
    match CtxBpePlugin.serialize(&slice) {
        Ok(report) => emit_screen_report(&ScreenPayload::Ctx(&report), "lasagna ctx", ScreenId::CtxPack, format, output_path, report.exit_code),
        Err(_) => ExitCode::from(4),
    }
}

struct BufferedReportSink(Mutex<Vec<u8>>);

impl ReportSink for BufferedReportSink {
    fn write_report(&self, bytes: &[u8]) -> Result<(), PluginErr> {
        let mut guard = self.0.lock().map_err(|e| PluginErr { code: "SINK_LOCK".into(), message: e.to_string() })?;
        *guard = bytes.to_vec();
        Ok(())
    }
}

pub fn run_scaffold_command(
    root: &Path,
    args: &[String],
    format: &str,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    if let Some(out) = output_path.filter(|p| *p != "-") {
        if let Some(code) = enforce_output_containment(root, out, allow_out_of_scope) {
            return code;
        }
    }
    let Ok(snap) = FsWorkspaceReader.load_snapshot(root) else { return ExitCode::from(7) };
    let sink = BufferedReportSink(Mutex::new(Vec::new()));
    let code = CmdScaffolderPlugin.run(args, &snap, None, Some(&sink));
    if let Ok(bytes) = sink.0.lock() {
        if let Ok(report) = serde_json::from_slice::<InitReport>(&bytes) {
            return emit_screen_report(&ScreenPayload::Init(&report), "lasagna init", ScreenId::InitReceipt, format, output_path, code.0);
        }
    }
    ExitCode::from(code.0)
}

pub fn run_contract_command(
    root: &Path,
    args: &[String],
    format: &str,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    if let Some(out) = output_path.filter(|p| *p != "-") {
        if let Some(code) = enforce_output_containment(root, out, allow_out_of_scope) {
            return code;
        }
    }
    match args.first().map(String::as_str) {
        Some("codegen") => {
            if let Some(idl) = args.get(1) {
                let strict = args.iter().any(|a| a == "--strict");
                return match CodegenIdlPlugin.compile_idl(&root.join(idl), &root.join("contracts"), strict) {
                    Ok(report) => emit_screen_report(&ScreenPayload::Codegen(&report), "lasagna contract codegen", ScreenId::ContractCodegenReport, format, output_path, report.exit_code),
                    Err(_) => ExitCode::from(1),
                };
            }
        }
        Some("diff") => {
            let Ok(snap) = FsWorkspaceReader.load_snapshot(root) else { return ExitCode::from(7) };
            let base = args.windows(2).find(|w| w[0] == "--base").map(|w| w[1].as_str()).unwrap_or("HEAD~1");
            let allow = args.iter().any(|a| a == "--allow-contract-change");
            let target = args.get(1).filter(|s| !s.starts_with('-')).map(String::as_str);
            let diff_hook: &dyn ContractDiffHook = &RuleDagPurityPlugin;
            let report = diff_hook.diff_contracts(base, target, allow, &snap);
            return emit_screen_report(&ScreenPayload::ContractDiff(&report), "lasagna contract diff", ScreenId::ContractDiffReport, format, output_path, report.exit_code);
        }
        Some("add" | "extract" | "pin") => {
            let mut full = vec!["contract".into()];
            full.extend(args.iter().cloned());
            return run_scaffold_command(root, &full, format, output_path, allow_out_of_scope);
        }
        _ => {}
    }
    ExitCode::from(7)
}

pub fn run_plugin_command(
    root: &Path,
    args: &[String],
    format: &str,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    match args.first().map(String::as_str) {
        Some("doctor") | Some("list") | None => run_plugin_doctor(root, format, output_path, allow_out_of_scope),
        Some("fetch") => match verify_locked_plugins(&root.join("lasagna.lock"), &root.join(".lasagna/cache/sources"), &FsRegistryStore) {
            Ok(_) => ExitCode::from(0),
            Err(_) => ExitCode::from(7),
        },
        _ => ExitCode::from(1),
    }
}

pub fn run_plugin_doctor(
    root: &Path,
    format: &str,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    if let Some(out) = output_path.filter(|p| *p != "-") {
        if let Some(code) = enforce_output_containment(root, out, allow_out_of_scope) {
            return code;
        }
    }
    match doctor_locked_plugins(&root.join("lasagna.lock"), &root.join(".lasagna/cache/sources"), "1.0.0", 10_000, 5, &FsRegistryStore) {
        Ok(report) => emit_screen_report(&ScreenPayload::PluginDoctor(&report), "lasagna plugin doctor", ScreenId::PluginListDoctor, format, output_path, report.exit_code),
        Err(_) => ExitCode::from(7),
    }
}

pub fn run_mcp_command(stdio: bool, sse: Option<&str>) -> ExitCode {
    let Ok(exe) = std::env::current_exe() else { return ExitCode::from(7) };
    let mcp_bin = exe.with_file_name(format!("lasagna-mcp{}", std::env::consts::EXE_SUFFIX));
    let mut cmd = std::process::Command::new(mcp_bin);
    if stdio {
        cmd.arg("--stdio");
    }
    if let Some(addr) = sse {
        cmd.args(["--sse", addr]);
    }
    match cmd.status() {
        Ok(status) => ExitCode::from(status.code().unwrap_or(7) as u8),
        Err(_) => ExitCode::from(7),
    }
}

pub fn run_external_command(root: &Path, args: &[String]) -> ExitCode {
    let Some(verb) = args.first() else { return ExitCode::from(1) };
    let Ok(snap) = FsWorkspaceReader.load_snapshot(root) else { return ExitCode::from(7) };
    let Ok(idx) = load_verified_index(&FsRegistryStore, &root.join(".lasagna/plugins.idx")) else {
        return ExitCode::from(7);
    };
    let Some(spec) = route_external_command(&idx, verb) else {
        return ExitCode::from(1);
    };
    let Ok(lock) = FsRegistryStore.read_lockfile(&root.join("lasagna.lock")) else { return ExitCode::from(7) };
    let Some(entry) = lock.plugins.get(&spec.plugin_id) else { return ExitCode::from(7) };
    let env_scrub = snap.config.containment.isolation.env_scrub.clone();
    let timeout_ms = snap.config.plugins.sandbox.stdio_process_timeout_ms;
    let bin_path = plugin_binary_path(&root.join(&snap.config.plugins.remote.download_dir), &spec.plugin_id);
    let init = InitRequest {
        abi_version: "1.0.0".into(),
        repo_root: root.to_path_buf(),
        resolved_config: snap.config,
        active_domains: snap.units.values().map(|u| u.manifest.id.clone()).collect(),
    };
    match run_cmd_plugin(&bin_path, &entry.capabilities, &env_scrub, timeout_ms, &init, verb.clone(), args[1..].to_vec(), &OsStdioSandbox) {
        Ok(code) => ExitCode::from(code.0),
        Err(_) => ExitCode::from(7),
    }
}

fn build_runtime_domain_graph(root: &Path, snap: &kernel_ir::idl::workspace::WorkspaceSnapshot) -> DomainGraph {
    let builtins = BuiltinPlugins::default();
    let langs: [&dyn LanguagePlugin; 4] = [&builtins.lang_rust, &builtins.lang_ts, &builtins.lang_go, &builtins.lang_python];
    let rules: [&dyn RulePlugin; 2] = [&builtins.rule_topology, &builtins.rule_dag_purity];
    let hooks = HookBundle { languages: &langs, rules: &rules, lifecycle: Some(&builtins.lifecycle), telemetry: None, sync: None, contract_diff: Some(&builtins.rule_dag_purity) };
    let modules = FsWorkspaceReader.collect_modules(snap).unwrap_or_default();
    run_l1_to_l3_static(root, &hooks, &modules, snap).map(|(_, g)| g).unwrap_or_else(|_| DomainGraph(Default::default()))
}

fn sync_check_harnesses(root: &Path, snap: &kernel_ir::idl::workspace::WorkspaceSnapshot, sync: &dyn SyncPlugin, worktree: &GixWorktreeAdapter) -> Result<(), ()> {
    let entries = snap.units.values().map(|u| RepoMapUnitEntry {
        unit: kernel_ir::idl::workspace::UnitId(u.manifest.id.0.clone()),
        phase: u.manifest.phase.clone(),
        depends_on: u.manifest.depends_on.iter().map(|d| d.contract_id.clone()).collect(),
    }).collect();
    let body = sync.render_fence(&RepoMapSummary { units: entries, config: snap.config.clone() });
    let updates: Vec<(PathBuf, String)> = sync.target_files(root).into_iter().map(|p| (p, body.clone())).collect();
    worktree.sync_harnesses_batch(&updates).map_err(|_| ())
}

fn resolve_output_path(raw: Option<&str>, cmd: &str, scope: &ExecutionScope, trace_id: [u8; 16], format: &str) -> Option<PathBuf> {
    let out = raw.filter(|p| *p != "-")?;
    let p = Path::new(out);
    if out.ends_with(['/', std::path::MAIN_SEPARATOR]) || p.is_dir() {
        let scope_label = match scope {
            ExecutionScope::Global => "global",
            ExecutionScope::Domain { target } | ExecutionScope::App { target } | ExecutionScope::Wave { target } => target.as_str(),
        };
        let ext = match format { "agent-json" => "json", "sarif" => "sarif", _ => "txt" };
        let tid: String = trace_id[..4].iter().map(|b| format!("{b:02x}")).collect();
        return Some(p.join(format!("report-{cmd}-{scope_label}-{tid}.{ext}")));
    }
    Some(p.to_path_buf())
}

fn enforce_output_containment(root: &Path, out: &str, allow_out_of_scope: bool) -> Option<ExitCode> {
    let locks = vec![".git/**".into(), ".lasagna/**".into(), "lasagna.yaml".into(), "lasagna.lock".into(), "AGENTS.md".into()];
    if check_out_of_scope_output(Path::new(out), &root.join(".lasagna/reports"), &locks, allow_out_of_scope).is_err() {
        return Some(emit_fault(6, FooterStatus::ScopeViolation));
    }
    None
}

fn emit_screen_report(
    payload: &ScreenPayload<'_>,
    command: &str,
    screen_id: ScreenId,
    format: &str,
    output_path: Option<&str>,
    exit_code: u8,
) -> ExitCode {
    let rendered = match format {
        "agent-json" => render_agent_json(&screen_to_envelope(payload, command, screen_id)).ok(),
        _ => Some(render_tty_screen(payload)),
    };
    let Some(body) = rendered else {
        return ExitCode::from(7);
    };
    if let Some(path) = output_path.filter(|p| *p != "-") {
        if JsonlTelemetrySink::write_report_atomic(Path::new(path), &body, format == "tty", true, true, 10_485_760).is_err() {
            return ExitCode::from(7);
        }
    } else {
        println!("{body}");
    }
    ExitCode::from(exit_code)
}

fn emit_fault(code: u8, status: FooterStatus) -> ExitCode {
    let footer = CheckStateFooter { exit_code: code, status, token_count: 0, next_actions: Vec::new() };
    if let Ok(json) = serde_json::to_string(&footer) {
        eprintln!("{json}");
    }
    ExitCode::from(code)
}
