use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;
use std::time::Instant;

use domain_containment::adapters::gix_worktree::{
    gix_containment_ports, GixScopeHook, GixWorktreeAdapter, SshSignerAdapter,
};
use domain_containment::flow::guard_scope::{
    check_out_of_scope_output, run_sweep_report, sync_harness_files, ContainmentError,
};
use domain_containment::flow::transition::{execute_demote, execute_promote, execute_promote_wave, PromoteOutcome};
use domain_pipeline::adapters::fs_workspace::{
    os_pipeline_ports, FsWorkspaceReader, FsWorkspaceWriter, OsDelegateRunner, RayonTreeSitterPool,
};
use domain_pipeline::flow::run_check::{
    collect_workspace_modules, execute_check_full, load_workspace_snapshot,
};
use domain_pipeline::flow::stage_dispatch::run_l1_to_l3_static;
use domain_plugin_registry::adapters::fs_registry::{fs_registry_ports, FsRegistryStore};
use domain_plugin_registry::flow::discover::{
    doctor_locked_plugins, load_verified_index, plugin_binary_path, read_lockfile_manifest,
    route_external_command, verify_locked_plugins, PluginProbeResult,
};
use domain_sandbox::adapters::stdio_sandbox::{os_sandbox_ports, OsStdioSandbox};
use domain_sandbox::flow::dispatch_cmd::run_cmd_plugin;
use domain_sandbox::flow::dispatch_rule::run_rule_plugin_batch;
use kernel_ir::idl::config::{PaginationConfig, ReportFormat, ReportingConfig, StateFooterSink, TelemetryConfig};
use kernel_ir::idl::lifecycle::{ApprovalPolicy, CapabilitySpec, PhaseId};
use kernel_ir::idl::module_ir::{DomainGraph, ParsedModule};
use kernel_ir::idl::telemetry::{
    ActionReceiptReport, CheckOptions, CheckStateFooter, DemoteReport, Diagnostic,
    ExecutionScope, FooterStatus, InitReport, LasagnaAgentScreenEnvelope, LayerStatus,
    PipelineLayer, PromoteReport, ScreenId, ScreenPayload, Severity,
};
use kernel_ir::idl::workspace::{DomainId, LayerKind, WorkspaceSnapshot};
use platform_cache::adapters::fs_store::FsCacheStore;
use platform_telemetry::adapters::audit_jsonl::JsonlTelemetrySink;
use plugin_abi::idl::hooks::{
    CodegenPlugin, CommandPlugin, ContextPlugin, ContextSlice, ContextTier, ContractDiffHook,
    DemoteMode, DemoteOpts, HookBundle, LanguagePlugin, LifecyclePlugin, PluginErr, PromoteOpts,
    ReportSink, RepoMapSummary, RepoMapUnitEntry, RulePlugin, SyncPlugin,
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

const KERNEL_ABI_VERSION: &str = env!("CARGO_PKG_VERSION");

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
    fn enabled(list: &[String], id: &str) -> bool {
        list.is_empty() || list.iter().any(|x| x == id)
    }

    pub fn languages(&self, enabled: &[String]) -> Vec<&dyn LanguagePlugin> {
        let all: [(&str, &dyn LanguagePlugin); 4] = [
            ("lang-rust", &self.lang_rust),
            ("lang-typescript", &self.lang_ts),
            ("lang-go", &self.lang_go),
            ("lang-python", &self.lang_python),
        ];
        all.into_iter().filter(|(id, _)| Self::enabled(enabled, id)).map(|(_, p)| p).collect()
    }

    pub fn rules(&self, enabled: &[String]) -> Vec<&dyn RulePlugin> {
        let all: [(&str, &dyn RulePlugin); 2] = [
            ("rule-topology", &self.rule_topology),
            ("rule-dag-purity", &self.rule_dag_purity),
        ];
        all.into_iter().filter(|(id, _)| Self::enabled(enabled, id)).map(|(_, p)| p).collect()
    }

    pub fn lifecycle(&self, id: &str) -> Option<&dyn LifecyclePlugin> {
        (id == "lifecycle-sdd").then_some(&self.lifecycle as &dyn LifecyclePlugin)
    }

    pub fn ctx(&self, enabled: &[String]) -> Option<&dyn ContextPlugin> {
        Self::enabled(enabled, "ctx-bpe").then_some(&self.ctx as &dyn ContextPlugin)
    }

    pub fn sync(&self, enabled: &[String]) -> Option<&dyn SyncPlugin> {
        Self::enabled(enabled, "sync-harnesses").then_some(&self.sync as &dyn SyncPlugin)
    }

    pub fn codegen(&self, enabled: &[String]) -> Option<&dyn CodegenPlugin> {
        Self::enabled(enabled, "codegen-idl").then_some(&self.codegen as &dyn CodegenPlugin)
    }

    pub fn scaffolder(&self, enabled: &[String]) -> Option<&dyn CommandPlugin> {
        Self::enabled(enabled, "cmd-scaffolder").then_some(&self.scaffolder as &dyn CommandPlugin)
    }

    pub fn contract_diff(&self, enabled: &[String]) -> Option<&dyn ContractDiffHook> {
        Self::enabled(enabled, "rule-dag-purity").then_some(&self.rule_dag_purity as &dyn ContractDiffHook)
    }
}

struct SandboxedRulePlugin<'a> {
    id: String,
    bin_path: PathBuf,
    caps: CapabilitySpec,
    env_scrub: Vec<String>,
    timeout_ms: u64,
    init: InitRequest,
    ports: domain_sandbox::flow::dispatch_cmd::SandboxPorts<'a>,
}

impl RulePlugin for SandboxedRulePlugin<'_> {
    fn target_layer(&self) -> PipelineLayer {
        PipelineLayer::L3
    }

    fn evaluate(&self, batch: &[ParsedModule], cfg: &serde_json::Value) -> Vec<Diagnostic> {
        match run_rule_plugin_batch(
            &self.bin_path,
            &self.caps,
            &self.env_scrub,
            self.timeout_ms,
            &self.init,
            batch.to_vec(),
            cfg.clone(),
            &self.ports,
        ) {
            Ok(diags) => diags,
            Err(err) => vec![Diagnostic {
                rule_id: "PLUGIN_SANDBOX_FAULT".into(),
                severity: Severity::Error,
                domain: None,
                file: self.bin_path.clone(),
                span: None,
                message: format!("{}: {err:?}", self.id),
                agent_fix_hint: "lasagna plugin doctor".into(),
                exit_code: 7,
                pipeline_layer: PipelineLayer::L0,
                unit: Some(self.id.clone()),
                phase: None,
                symbol: None,
                snippet: None,
                actions: Vec::new(),
            }],
        }
    }
}

fn default_hard_locks() -> Vec<String> {
    vec![".git/**".into(), ".lasagna/**".into(), "lasagna.yaml".into(), "lasagna.lock".into(), "AGENTS.md".into()]
}

fn kernel_lock_path(root: &Path) -> PathBuf {
    root.join(".lasagna/.lock")
}

fn load_snap_opt(root: &Path) -> Option<WorkspaceSnapshot> {
    let reader = FsWorkspaceReader;
    let runner = OsDelegateRunner;
    let ports = os_pipeline_ports(&reader, &runner, None, None);
    load_workspace_snapshot(root, &ports).ok()
}

fn effective_format<'a>(cli_fmt: Option<&'a str>, tel: Option<&TelemetryConfig>) -> &'a str {
    if let Some(f) = cli_fmt {
        return f;
    }
    match tel.map(|t| t.default_format) {
        Some(ReportFormat::AgentJson) => "agent-json",
        Some(ReportFormat::Sarif) => "sarif",
        _ => "tty",
    }
}

fn effective_output<'a>(cli_out: Option<&'a str>, rep: Option<&'a ReportingConfig>) -> Option<&'a str> {
    cli_out.or_else(|| rep.and_then(|r| r.output.as_deref()))
}

fn effective_allow_oos(cli_allow: bool, rep: Option<&ReportingConfig>) -> bool {
    cli_allow || rep.is_some_and(|r| r.allow_out_of_scope)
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
    cli_format: Option<&str>,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
    page: u32,
    limit: Option<u32>,
) -> ExitCode {
    let trace_id = JsonlTelemetrySink::new_trace_id();
    let snap_opt = load_snap_opt(root);
    let cfg_ref = snap_opt.as_ref().map(|s| &s.config);
    let format = effective_format(cli_format, cfg_ref.map(|c| &c.telemetry));
    let rep_cfg = cfg_ref.map(|c| &c.reporting);
    let out_raw = effective_output(output_path, rep_cfg);
    let tmpl = rep_cfg.map(|r| r.filename_template.as_str()).unwrap_or("report-{command}-{scope}-{trace_id}.{ext}");
    let resolved_out = resolve_output_path(out_raw, "check", &scope, trace_id, format, tmpl);
    let is_file_sink = resolved_out.is_some();
    let hard_locks = cfg_ref.map(|c| c.containment.hard_control_locks.clone()).unwrap_or_else(default_hard_locks);
    let out_dir = cfg_ref.map(|c| root.join(&c.reporting.output_dir)).unwrap_or_else(|| root.join(".lasagna/reports"));
    if let Some(out) = resolved_out.as_deref() {
        if let Some(code) = enforce_output_containment(out, &out_dir, &hard_locks, effective_allow_oos(allow_out_of_scope, rep_cfg)) {
            return code;
        }
    }
    let lockfile = cfg_ref.map(|c| root.join(&c.plugins.lockfile)).unwrap_or_else(|| root.join("lasagna.lock"));
    let download_dir = cfg_ref.map(|c| root.join(&c.plugins.remote.download_dir)).unwrap_or_else(|| root.join(".lasagna/cache/sources"));
    let reg_ports = fs_registry_ports(&FsRegistryStore, None);
    let Ok(lock_manifest) = verify_locked_plugins(&lockfile, &download_dir, &reg_ports) else {
        return emit_fault(7, FooterStatus::InternalFault);
    };
    let cache_dir = cfg_ref.map(|c| root.join(&c.platform.cache_dir)).unwrap_or_else(|| root.join(".lasagna/cache"));
    let mut cache = FsCacheStore::new(cache_dir);
    if let Some(s) = snap_opt.as_ref() {
        cache.domain_config_hash = s.resolver_configs_hash;
        cache.preset_sha256 = s.locked_presets.values().next().map(|p| p.sha256).unwrap_or([0u8; 32]);
        cache.resolver_configs_hash = s.resolver_configs_hash;
        cache.external_contracts_hash = s.external_contracts_hash;
        cache.plugin_abi_hash = s.locked_plugins.values().next().map(|p| p.sha256).unwrap_or([0u8; 32]);
    }
    let screen_id = match scope {
        ExecutionScope::Global => ScreenId::CheckGlobal,
        _ => ScreenId::CheckScoped,
    };
    let pag_cfg = cfg_ref.map(|c| c.reporting.pagination.clone()).unwrap_or(PaginationConfig {
        default_page_size: 50, max_page_size: 500, bypass_on_file_output: true, bypass_for_sarif: true,
    });
    let pag_probe = JsonlTelemetrySink::resolve_pagination(page, limit, 1, 0, format, is_file_sink, &pag_cfg);

    let builtins = BuiltinPlugins::default();
    let builtin_ids = cfg_ref.map(|c| c.plugins.builtin_enabled.as_slice()).unwrap_or(&[]);
    let langs = builtins.languages(builtin_ids);
    let stdio_sandbox = OsStdioSandbox;
    let ext_rules: Vec<SandboxedRulePlugin<'_>> = snap_opt
        .as_ref()
        .map(|s| {
            s.config.plugins.external_enabled.iter().filter(|e| e.hooks.iter().any(|h| h == "RulePlugin")).filter_map(|e| {
                let entry = lock_manifest.plugins.get(&e.id)?;
                Some(SandboxedRulePlugin {
                    id: e.id.clone(),
                    bin_path: plugin_binary_path(&download_dir, &e.id),
                    caps: entry.capabilities.clone(),
                    env_scrub: s.config.containment.isolation.env_scrub.clone(),
                    timeout_ms: s.config.plugins.sandbox.stdio_process_timeout_ms,
                    init: InitRequest {
                        abi_version: KERNEL_ABI_VERSION.into(),
                        repo_root: root.to_path_buf(),
                        plugin_config: s.config.plugin_configs.get(&e.id).cloned().unwrap_or_default(),
                        active_domains: s.units.values().map(|u| u.manifest.id.clone()).collect(),
                    },
                    ports: os_sandbox_ports(&stdio_sandbox),
                })
            }).collect()
        })
        .unwrap_or_default();
    let mut rules = builtins.rules(builtin_ids);
    rules.extend(ext_rules.iter().map(|r| r as &dyn RulePlugin));
    let audit_path = cfg_ref.map(|c| root.join(&c.telemetry.audit_log)).unwrap_or_else(|| root.join(".lasagna/audit/events.jsonl"));
    let sink = JsonlTelemetrySink::new(audit_path);
    let lc_id = cfg_ref.map(|c| c.lifecycle.plugin.as_str()).unwrap_or("lifecycle-sdd");
    let hooks = HookBundle {
        languages: &langs,
        rules: &rules,
        lifecycle: builtins.lifecycle(lc_id),
        telemetry: Some(&sink),
        sync: builtins.sync(builtin_ids),
        contract_diff: builtins.contract_diff(builtin_ids),
    };
    let opts = CheckOptions {
        scope,
        fail_fast: fail_fast && cfg_ref.is_none_or(|c| c.pipeline.fail_fast),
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
        hard_control_locks: hard_locks,
    };
    let writer = FsWorkspaceWriter;
    let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, Some(&RayonTreeSitterPool), (!no_sync).then_some(&writer));
    let scope_hook = GixScopeHook;

    match execute_check_full(root, &opts, &p_ports, &hooks, Some(&scope_hook), Some(&cache)) {
        Ok(mut report) => {
            let total_pages = report.diagnostics_page.total_pages;
            let total_items = report.diagnostics_page.total_diagnostics;
            let pag = JsonlTelemetrySink::resolve_pagination(page, limit, total_pages, total_items, format, is_file_sink, &pag_cfg);
            for w in &pag.warnings {
                eprintln!("{w}");
            }
            JsonlTelemetrySink::apply_pagination(&mut report.pagination, &pag);
            if report.exit_code == 0 && !no_sync && !strict {
                if let Some(s) = snap_opt.as_ref() {
                    if let Some(sp) = hooks.sync {
                        let _ = sync_check_harnesses(root, s, sp);
                    }
                }
            }
            let taxa = cfg_ref.map(|c| c.telemetry.sarif_taxonomies.clone()).unwrap_or_default();
            let Ok(body) = JsonlTelemetrySink::render_check_output(&report, screen_id, format, &taxa) else {
                return emit_fault(7, FooterStatus::InternalFault);
            };
            let max_bytes = cfg_ref.map(|c| c.reporting.max_bytes).unwrap_or(10_485_760);
            let atomic = cfg_ref.map(|c| c.reporting.atomic_write).unwrap_or(true);
            let parents = cfg_ref.map(|c| c.reporting.create_parent_dirs).unwrap_or(true);
            if let Some(path) = resolved_out.as_deref() {
                if JsonlTelemetrySink::write_report_atomic(path, &body, format == "tty", atomic, parents, max_bytes).is_err() {
                    return emit_fault(7, FooterStatus::InternalFault);
                }
            } else {
                println!("{body}");
            }
            let to_stderr = match rep_cfg.map(|r| r.state_footer).unwrap_or(StateFooterSink::Auto) {
                StateFooterSink::Stderr => true,
                StateFooterSink::Stdout => is_file_sink,
                StateFooterSink::Auto => JsonlTelemetrySink::footer_target_is_stderr(format, is_file_sink),
            };
            if to_stderr {
                if let Ok(json) = serde_json::to_string(&report.footer) {
                    eprintln!("{json}");
                }
            } else {
                println!("{}", JsonlTelemetrySink::render_footer(&report.footer));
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
    force: bool,
    reason: Option<&str>,
    cli_format: Option<&str>,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    let trace_id = JsonlTelemetrySink::new_trace_id();
    let snap_opt = load_snap_opt(root);
    let cfg_ref = snap_opt.as_ref().map(|s| &s.config);
    let format = effective_format(cli_format, cfg_ref.map(|c| &c.telemetry));
    let out_dir = cfg_ref.map(|c| root.join(&c.reporting.output_dir)).unwrap_or_else(|| root.join(".lasagna/reports"));
    let rep_cfg = cfg_ref.map(|c| &c.reporting);
    let out_raw = effective_output(output_path, rep_cfg);
    let hard_locks = cfg_ref.map(|c| c.containment.hard_control_locks.clone()).unwrap_or_else(default_hard_locks);
    if let Some(out) = out_raw.filter(|p| *p != "-") {
        if let Some(code) = enforce_output_containment(Path::new(out), &out_dir, &hard_locks, effective_allow_oos(allow_out_of_scope, rep_cfg)) {
            return code;
        }
    }
    let qdir = cfg_ref.map(|c| root.join(&c.containment.sweep.quarantine_dir)).unwrap_or_else(|| root.join(".lasagna/quarantine"));
    let patterns = cfg_ref.map(|c| c.containment.sweep.auto_purge_patterns.as_slice()).unwrap_or(&[]);
    let sink = JsonlTelemetrySink::new(cfg_ref.map(|c| root.join(&c.telemetry.audit_log)).unwrap_or_else(|| root.join(".lasagna/audit/events.jsonl")));
    let c_ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
    match run_sweep_report(root, &kernel_lock_path(root), &qdir, &scope, patterns, restore, trace_id, &c_ports, force, reason, Some(&sink)) {
        Ok(report) => emit_screen_report(&ScreenPayload::Sweep(&report), "lasagna sweep", ScreenId::SweepReceipt, format, out_raw, &scope, trace_id, report.exit_code, rep_cfg),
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
    cli_format: Option<&str>,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    let trace_id = JsonlTelemetrySink::new_trace_id();
    let started = Instant::now();
    let Some(snap) = load_snap_opt(root) else { return ExitCode::from(7) };
    let format = effective_format(cli_format, Some(&snap.config.telemetry));
    let rep_cfg = Some(&snap.config.reporting);
    let out_raw = effective_output(output_path, rep_cfg);
    if let Some(out) = out_raw.filter(|p| *p != "-") {
        if let Some(code) = enforce_output_containment(Path::new(out), &root.join(&snap.config.reporting.output_dir), &snap.config.containment.hard_control_locks, effective_allow_oos(allow_out_of_scope, rep_cfg)) {
            return code;
        }
    }
    let builtins = BuiltinPlugins::default();
    let Some(lc) = builtins.lifecycle(&snap.config.lifecycle.plugin) else { return ExitCode::from(7) };
    let graph = build_runtime_domain_graph(root, &snap, &builtins);
    let sink = JsonlTelemetrySink::new(root.join(&snap.config.telemetry.audit_log));
    let opts = PromoteOpts { wave: wave.map(|w| PhaseId(w.into())), dry_run };
    let c_ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
    if unit_id.is_none() {
        let Some(target_w) = wave.or(phase) else { return ExitCode::from(1) };
        return match execute_promote_wave(root, &kernel_lock_path(root), &PhaseId(target_w.into()), &opts, sign, sig.map(Path::new), lc, &graph, &snap, &c_ports, Some(&sink), builtins.sync(&snap.config.plugins.builtin_enabled)) {
            Ok(outcomes) => match outcomes.into_iter().last() {
                Some(PromoteOutcome { plan, signer }) => {
                    let report = promote_report_from_plan(trace_id, started.elapsed().as_millis() as u64, plan, dry_run, signer, Vec::new(), 0);
                    let sid = if dry_run { ScreenId::PromotePlan } else { ScreenId::PromoteReceipt };
                    emit_screen_report(&ScreenPayload::Promote(&report), "lasagna promote", sid, format, out_raw, &ExecutionScope::Wave { target: target_w.into() }, trace_id, 0, rep_cfg)
                }
                None => ExitCode::from(0),
            },
            Err(ContainmentError::PromoteGateBlocked { plan, blockers, exit_code }) => {
                let report = promote_report_from_plan(trace_id, started.elapsed().as_millis() as u64, *plan, dry_run, None, blockers, exit_code);
                emit_screen_report(&ScreenPayload::Promote(&report), "lasagna promote", ScreenId::PromotePlan, format, out_raw, &ExecutionScope::Wave { target: target_w.into() }, trace_id, exit_code, rep_cfg)
            }
            Err(ContainmentError::PromoteSignatureDenied { plan, reason }) => {
                let sig_diag = missing_sig_diag(PathBuf::from("manifest.yaml"), &plan.unit.0, &plan.from_phase, &reason, &format!("lasagna promote --wave {} --sign", plan.to_phase.0));
                let report = promote_report_from_plan(trace_id, started.elapsed().as_millis() as u64, *plan, dry_run, None, vec![sig_diag], 2);
                emit_screen_report(&ScreenPayload::Promote(&report), "lasagna promote", ScreenId::PromotePlan, format, out_raw, &ExecutionScope::Wave { target: target_w.into() }, trace_id, 2, rep_cfg)
            }
            Err(_) => ExitCode::from(7),
        };
    }
    let (Some(uid), Some(ph)) = (unit_id, phase) else { return ExitCode::from(1) };
    let Some(unit) = snap.units.values().find(|u| u.manifest.id.0 == uid) else { return ExitCode::from(1) };
    match execute_promote(root, &kernel_lock_path(root), unit, &PhaseId(ph.into()), &opts, sign, sig.map(Path::new), lc, &graph, &snap, &c_ports, Some(&sink), builtins.sync(&snap.config.plugins.builtin_enabled)) {
        Ok(PromoteOutcome { plan, signer }) => {
            let report = promote_report_from_plan(trace_id, started.elapsed().as_millis() as u64, plan, dry_run, signer, Vec::new(), 0);
            let sid = if dry_run { ScreenId::PromotePlan } else { ScreenId::PromoteReceipt };
            emit_screen_report(&ScreenPayload::Promote(&report), "lasagna promote", sid, format, out_raw, &ExecutionScope::Domain { target: uid.into() }, trace_id, 0, rep_cfg)
        }
        Err(ContainmentError::PromoteGateBlocked { plan, blockers, exit_code }) => {
            let report = promote_report_from_plan(trace_id, started.elapsed().as_millis() as u64, *plan, dry_run, None, blockers, exit_code);
            emit_screen_report(&ScreenPayload::Promote(&report), "lasagna promote", ScreenId::PromotePlan, format, out_raw, &ExecutionScope::Domain { target: uid.into() }, trace_id, exit_code, rep_cfg)
        }
        Err(ContainmentError::PromoteSignatureDenied { plan, reason }) => {
            let sig_diag = missing_sig_diag(unit.root_dir.join("manifest.yaml"), &plan.unit.0, &plan.from_phase, &reason, &format!("lasagna promote {} {} --sign", plan.unit.0, plan.to_phase.0));
            let report = promote_report_from_plan(trace_id, started.elapsed().as_millis() as u64, *plan, dry_run, None, vec![sig_diag], 2);
            emit_screen_report(&ScreenPayload::Promote(&report), "lasagna promote", ScreenId::PromotePlan, format, out_raw, &ExecutionScope::Domain { target: uid.into() }, trace_id, 2, rep_cfg)
        }
        Err(_) => ExitCode::from(7),
    }
}

fn promote_report_from_plan(
    trace_id: [u8; 16],
    elapsed_ms: u64,
    plan: plugin_abi::idl::hooks::TransitionPlan,
    dry_run: bool,
    signer: Option<String>,
    blockers: Vec<Diagnostic>,
    exit_code: u8,
) -> PromoteReport {
    PromoteReport {
        trace_id,
        elapsed_ms,
        unit: plan.unit,
        from_phase: plan.from_phase,
        to_phase: plan.to_phase,
        dry_run,
        approval: plan.approval,
        signer,
        verifier_label: Some("allowed_signers".into()),
        e2e_passed: plan.e2e_passed,
        e2e_total: plan.e2e_total,
        upstream_floor: plan.upstream_floor,
        allow_fake_fallback: plan.allow_fake_fallback,
        test_globs: plan.test_globs,
        layer_health: [LayerStatus::Pass; 7],
        gates: plan.gate_checks,
        blockers,
        mutability_shift: plan.mutability_shift,
        ledger: plan.ledger,
        exit_code,
        next_actions: Vec::new(),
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
    cli_format: Option<&str>,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    let trace_id = JsonlTelemetrySink::new_trace_id();
    let started = Instant::now();
    let Some(snap) = load_snap_opt(root) else { return ExitCode::from(7) };
    let format = effective_format(cli_format, Some(&snap.config.telemetry));
    let rep_cfg = Some(&snap.config.reporting);
    let out_raw = effective_output(output_path, rep_cfg);
    if let Some(out) = out_raw.filter(|p| *p != "-") {
        if let Some(code) = enforce_output_containment(Path::new(out), &root.join(&snap.config.reporting.output_dir), &snap.config.containment.hard_control_locks, effective_allow_oos(allow_out_of_scope, rep_cfg)) {
            return code;
        }
    }
    let Some(unit) = snap.units.values().find(|u| u.manifest.id.0 == unit_id) else { return ExitCode::from(1) };
    let builtins = BuiltinPlugins::default();
    let Some(lc) = builtins.lifecycle(&snap.config.lifecycle.plugin) else { return ExitCode::from(7) };
    let approval_for = |p: &PhaseId| -> ApprovalPolicy {
        snap.lifecycle_schema.phases.iter().find(|s| &s.id == p).map(|s| s.approval).unwrap_or(ApprovalPolicy::Signed)
    };
    let target = PhaseId(phase.into());
    let graph = build_runtime_domain_graph(root, &snap, &builtins);
    let sink = JsonlTelemetrySink::new(root.join(&snap.config.telemetry.audit_log));
    let mode = if soft { DemoteMode::Soft { cascade } } else { DemoteMode::Restore };
    let opts = DemoteOpts { mode, reason: reason.into(), forced };
    let c_ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
    match execute_demote(root, &kernel_lock_path(root), unit, &target, &opts, approval_for(&unit.manifest.phase), approval_for(&target), sign, sig.map(Path::new), lc, &graph, &snap, &c_ports, Some(&sink), builtins.sync(&snap.config.plugins.builtin_enabled)) {
        Ok(plan) => {
            let report = demote_report_from_plan(trace_id, started.elapsed().as_millis() as u64, plan, soft, cascade, false, Vec::new(), reason, 0);
            emit_screen_report(&ScreenPayload::Demote(&report), "lasagna demote", ScreenId::DemotePlan, format, out_raw, &ExecutionScope::Domain { target: unit_id.into() }, trace_id, 0, rep_cfg)
        }
        Err(ContainmentError::DemoteGateBlocked { plan, blockers, exit_code }) => {
            let report = demote_report_from_plan(trace_id, started.elapsed().as_millis() as u64, *plan, soft, cascade, true, blockers, reason, exit_code);
            emit_screen_report(&ScreenPayload::Demote(&report), "lasagna demote", ScreenId::DemotePlan, format, out_raw, &ExecutionScope::Domain { target: unit_id.into() }, trace_id, exit_code, rep_cfg)
        }
        Err(ContainmentError::DemoteSignatureDenied { plan, reason: sig_err }) => {
            let sig_diag = missing_sig_diag(unit.root_dir.join("manifest.yaml"), &plan.unit.0, &plan.from_phase, &sig_err, &format!("lasagna demote {} {} --soft --cascade --reason {} --sign", plan.unit.0, plan.to_phase.0, reason));
            let report = demote_report_from_plan(trace_id, started.elapsed().as_millis() as u64, *plan, soft, cascade, true, vec![sig_diag], reason, 2);
            emit_screen_report(&ScreenPayload::Demote(&report), "lasagna demote", ScreenId::DemotePlan, format, out_raw, &ExecutionScope::Domain { target: unit_id.into() }, trace_id, 2, rep_cfg)
        }
        Err(_) => ExitCode::from(7),
    }
}

#[allow(clippy::too_many_arguments)]
fn demote_report_from_plan(
    trace_id: [u8; 16],
    elapsed_ms: u64,
    plan: plugin_abi::idl::hooks::DemotionPlan,
    soft: bool,
    cascade: bool,
    denied: bool,
    blockers: Vec<Diagnostic>,
    reason: &str,
    exit_code: u8,
) -> DemoteReport {
    DemoteReport {
        trace_id,
        elapsed_ms,
        unit: plan.unit,
        from_phase: plan.from_phase,
        to_phase: plan.to_phase,
        soft,
        cascade,
        denied,
        approval_label: plan.approval_label,
        impact_rows: plan.impact_rows,
        blockers,
        reason: reason.into(),
        pre_restore_diff_hash: plan.pre_restore_diff_hash,
        exit_code,
        next_actions: Vec::new(),
    }
}

fn missing_sig_diag(file: PathBuf, unit: &str, phase: &PhaseId, msg: &str, fix: &str) -> Diagnostic {
    Diagnostic {
        rule_id: "MISSING_CRYPTO_SIGNATURE".into(),
        severity: Severity::Error,
        domain: None,
        file,
        span: None,
        message: msg.into(),
        agent_fix_hint: fix.into(),
        exit_code: 2,
        pipeline_layer: PipelineLayer::L6,
        unit: Some(unit.into()),
        phase: Some(phase.clone()),
        symbol: None,
        snippet: None,
        actions: Vec::new(),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn run_ctx_command(
    root: &Path,
    unit: Option<&str>,
    contracts_all: bool,
    layer: Option<&str>,
    tier: &str,
    budget: bool,
    cursor: Option<&str>,
    cli_format: Option<&str>,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    if unit.is_none() && !contracts_all {
        return ExitCode::from(1);
    }
    let Some(snap) = load_snap_opt(root) else { return ExitCode::from(7) };
    let format = effective_format(cli_format, Some(&snap.config.telemetry));
    let rep_cfg = snap.config.reporting.clone();
    let out_raw = effective_output(output_path, Some(&rep_cfg));
    if let Some(out) = out_raw.filter(|p| *p != "-") {
        if let Some(code) = enforce_output_containment(Path::new(out), &root.join(&rep_cfg.output_dir), &snap.config.containment.hard_control_locks, effective_allow_oos(allow_out_of_scope, Some(&rep_cfg))) {
            return code;
        }
    }
    let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None, None);
    let Ok(modules) = collect_workspace_modules(&snap, &p_ports) else { return ExitCode::from(7) };
    let builtins = BuiltinPlugins::default();
    let Some(ctx_plugin) = builtins.ctx(&snap.config.plugins.builtin_enabled) else { return ExitCode::from(7) };
    let parsed_tier = match tier {
        "full" => ContextTier::Full,
        "sigs" => ContextTier::Sigs,
        "used" => ContextTier::Used,
        _ => ContextTier::Auto,
    };
    let parsed_layer = layer.and_then(|l| serde_json::from_str::<LayerKind>(&format!("\"{l}\"")).ok());
    let slice = ContextSlice {
        trace_id: JsonlTelemetrySink::new_trace_id(),
        target_domain: unit.map(|s| DomainId(s.into())),
        layer: parsed_layer,
        tier: parsed_tier,
        budget_only: budget,
        cursor: cursor.map(String::from),
        config: snap.config,
        modules,
        contracts: snap.contracts.into_values().collect(),
    };
    match ctx_plugin.serialize(&slice) {
        Ok(report) => emit_screen_report(&ScreenPayload::Ctx(&report), "lasagna ctx", ScreenId::CtxPack, format, out_raw, &report.scope, report.trace_id, report.exit_code, Some(&rep_cfg)),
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

pub fn run_init_command(
    root: &Path,
    args: &[String],
    yes: bool,
    is_tty: bool,
    cli_format: Option<&str>,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    if is_tty && !yes && cli_format.unwrap_or("tty") == "tty" {
        run_init_wizard_tui();
    }
    run_scaffold_command(root, args, cli_format, output_path, allow_out_of_scope)
}

fn run_init_wizard_tui() {
    if let Ok(mut term) = ratatui::try_init() {
        let _ = term.draw(|frame| {
            let area = frame.area();
            frame.render_widget(ratatui::widgets::Paragraph::new("LASAGNA INIT WIZARD"), area);
        });
        ratatui::restore();
    }
}

pub fn run_scaffold_command(
    root: &Path,
    args: &[String],
    cli_format: Option<&str>,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    let trace_id = JsonlTelemetrySink::new_trace_id();
    let is_init = args.first().map(String::as_str) == Some("init");
    let snap_opt = load_snap_opt(root);
    if !is_init && snap_opt.is_none() {
        return ExitCode::from(7);
    }
    let cfg_ref = snap_opt.as_ref().map(|s| &s.config);
    let rep_cfg = cfg_ref.map(|c| &c.reporting);
    let format = effective_format(cli_format, cfg_ref.map(|c| &c.telemetry));
    let out_dir = cfg_ref.map(|c| root.join(&c.reporting.output_dir)).unwrap_or_else(|| root.join(".lasagna/reports"));
    let hard_locks = cfg_ref.map(|c| c.containment.hard_control_locks.clone()).unwrap_or_else(default_hard_locks);
    let out_raw = effective_output(output_path, rep_cfg);
    if let Some(out) = out_raw.filter(|p| *p != "-") {
        if let Some(code) = enforce_output_containment(Path::new(out), &out_dir, &hard_locks, effective_allow_oos(allow_out_of_scope, rep_cfg)) {
            return code;
        }
    }
    let builtins = BuiltinPlugins::default();
    let builtin_ids = cfg_ref.map(|c| c.plugins.builtin_enabled.as_slice()).unwrap_or(&[]);
    let Some(scaffolder) = builtins.scaffolder(builtin_ids) else { return ExitCode::from(7) };
    let sink = BufferedReportSink(Mutex::new(Vec::new()));
    let code = scaffolder.run(args, snap_opt.as_ref(), None, Some(&sink));
    if let Ok(bytes) = sink.0.lock() {
        if is_init {
            if let Ok(report) = serde_json::from_slice::<InitReport>(&bytes) {
                return emit_screen_report(&ScreenPayload::Init(&report), "lasagna init", ScreenId::InitReceipt, format, out_raw, &ExecutionScope::Global, trace_id, report.exit_code, rep_cfg);
            }
        }
        if let Ok(receipt) = serde_json::from_slice::<ActionReceiptReport>(&bytes) {
            return emit_screen_report(&ScreenPayload::ActionReceipt(&receipt), &receipt.command, receipt.screen_id, format, out_raw, &receipt.scope, trace_id, receipt.exit_code, rep_cfg);
        }
        if let Ok(env) = serde_json::from_slice::<LasagnaAgentScreenEnvelope>(&bytes) {
            if let Ok(body) = JsonlTelemetrySink::render_envelope_output(&env, format) {
                let atomic = cfg_ref.map(|c| c.reporting.atomic_write).unwrap_or(true);
                let parents = cfg_ref.map(|c| c.reporting.create_parent_dirs).unwrap_or(true);
                let max_bytes = cfg_ref.map(|c| c.reporting.max_bytes).unwrap_or(10_485_760);
                if let Some(path) = out_raw.filter(|p| *p != "-") {
                    let _ = JsonlTelemetrySink::write_report_atomic(Path::new(path), &body, format == "tty", atomic, parents, max_bytes);
                } else {
                    println!("{body}");
                }
            }
        }
    }
    ExitCode::from(code.0)
}

pub fn run_contract_command(
    root: &Path,
    args: &[String],
    cli_format: Option<&str>,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    let trace_id = JsonlTelemetrySink::new_trace_id();
    let Some(snap) = load_snap_opt(root) else { return ExitCode::from(7) };
    let format = effective_format(cli_format, Some(&snap.config.telemetry));
    let rep_cfg = Some(&snap.config.reporting);
    let out_raw = effective_output(output_path, rep_cfg);
    if let Some(out) = out_raw.filter(|p| *p != "-") {
        if let Some(code) = enforce_output_containment(Path::new(out), &root.join(&snap.config.reporting.output_dir), &snap.config.containment.hard_control_locks, effective_allow_oos(allow_out_of_scope, rep_cfg)) {
            return code;
        }
    }
    let builtins = BuiltinPlugins::default();
    match args.first().map(String::as_str) {
        Some("codegen") => {
            if let Some(idl) = args.get(1) {
                let strict = args.iter().any(|a| a == "--strict");
                let Some(cg) = builtins.codegen(&snap.config.plugins.builtin_enabled) else { return ExitCode::from(7) };
                return match cg.compile_idl(&root.join(idl), &root.join("contracts"), strict) {
                    Ok(report) => emit_screen_report(&ScreenPayload::Codegen(&report), "lasagna contract codegen", ScreenId::ContractCodegenReport, format, out_raw, &ExecutionScope::Global, trace_id, report.exit_code, rep_cfg),
                    Err(_) => ExitCode::from(1),
                };
            }
        }
        Some("diff") => {
            let base = args.windows(2).find(|w| w[0] == "--base").map(|w| w[1].as_str()).unwrap_or("HEAD~1");
            let allow = args.iter().any(|a| a == "--allow-contract-change");
            let target = args.get(1).filter(|s| !s.starts_with('-')).map(String::as_str);
            let Some(diff_hook) = builtins.contract_diff(&snap.config.plugins.builtin_enabled) else { return ExitCode::from(7) };
            let report = diff_hook.diff_contracts(base, target, allow, &snap);
            return emit_screen_report(&ScreenPayload::ContractDiff(&report), "lasagna contract diff", ScreenId::ContractDiffReport, format, out_raw, &ExecutionScope::Global, trace_id, report.exit_code, rep_cfg);
        }
        Some("add" | "extract" | "pin") => {
            let mut full = vec!["contract".into()];
            full.extend(args.iter().cloned());
            return run_scaffold_command(root, &full, cli_format, output_path, allow_out_of_scope);
        }
        _ => {}
    }
    ExitCode::from(7)
}

pub fn run_plugin_command(
    root: &Path,
    args: &[String],
    cli_format: Option<&str>,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    let snap_opt = load_snap_opt(root);
    let cfg_ref = snap_opt.as_ref().map(|s| &s.config);
    let lockfile = cfg_ref.map(|c| root.join(&c.plugins.lockfile)).unwrap_or_else(|| root.join("lasagna.lock"));
    let download_dir = cfg_ref.map(|c| root.join(&c.plugins.remote.download_dir)).unwrap_or_else(|| root.join(".lasagna/cache/sources"));
    let reg_ports = fs_registry_ports(&FsRegistryStore, None);
    match args.first().map(String::as_str) {
        Some("doctor") | Some("list") | None => run_plugin_doctor(root, cli_format, output_path, allow_out_of_scope),
        Some("fetch") => match verify_locked_plugins(&lockfile, &download_dir, &reg_ports) {
            Ok(_) => ExitCode::from(0),
            Err(_) => ExitCode::from(7),
        },
        _ => ExitCode::from(1),
    }
}

pub fn run_plugin_doctor(
    root: &Path,
    cli_format: Option<&str>,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    let trace_id = JsonlTelemetrySink::new_trace_id();
    let snap_opt = load_snap_opt(root);
    let cfg_ref = snap_opt.as_ref().map(|s| &s.config);
    let rep_cfg = cfg_ref.map(|c| &c.reporting);
    let format = effective_format(cli_format, cfg_ref.map(|c| &c.telemetry));
    let out_dir = cfg_ref.map(|c| root.join(&c.reporting.output_dir)).unwrap_or_else(|| root.join(".lasagna/reports"));
    let hard_locks = cfg_ref.map(|c| c.containment.hard_control_locks.clone()).unwrap_or_else(default_hard_locks);
    let out_raw = effective_output(output_path, rep_cfg);
    if let Some(out) = out_raw.filter(|p| *p != "-") {
        if let Some(code) = enforce_output_containment(Path::new(out), &out_dir, &hard_locks, effective_allow_oos(allow_out_of_scope, rep_cfg)) {
            return code;
        }
    }
    let lockfile = cfg_ref.map(|c| root.join(&c.plugins.lockfile)).unwrap_or_else(|| root.join("lasagna.lock"));
    let download_dir = cfg_ref.map(|c| root.join(&c.plugins.remote.download_dir)).unwrap_or_else(|| root.join(".lasagna/cache/sources"));
    let timeout_ms = cfg_ref.map(|c| c.plugins.sandbox.stdio_process_timeout_ms).unwrap_or(10_000);
    let scrub_count = cfg_ref.map(|c| c.containment.isolation.env_scrub.len() as u32).unwrap_or(0);
    let reg_ports = fs_registry_ports(&FsRegistryStore, None);
    let probes: Vec<PluginProbeResult> = Vec::new();
    match doctor_locked_plugins(&lockfile, &download_dir, KERNEL_ABI_VERSION, timeout_ms, scrub_count, "lasagna plugin fetch --frozen", trace_id, &probes, &reg_ports) {
        Ok(report) => emit_screen_report(&ScreenPayload::PluginDoctor(&report), "lasagna plugin doctor", ScreenId::PluginListDoctor, format, out_raw, &ExecutionScope::Global, trace_id, report.exit_code, rep_cfg),
        Err(_) => ExitCode::from(7),
    }
}

pub fn run_mcp_command(stdio: bool, sse: Option<&str>) -> ExitCode {
    let Ok(exe) = std::env::current_exe() else { return ExitCode::from(7) };
    let mcp_bin = exe.with_file_name(format!("lasagna-mcp{}", std::env::consts::EXE_SUFFIX));
    let mut cmd = std::process::Command::new(mcp_bin);
    if let Some(addr) = sse {
        cmd.args(["--sse", addr]);
    } else if stdio {
        cmd.arg("--stdio");
    } else if let Some(snap) = load_snap_opt(Path::new(".")) {
        if snap.config.telemetry.mcp.transport == "sse" {
            cmd.args(["--sse", &snap.config.telemetry.mcp.sse_bind]);
        } else {
            cmd.arg("--stdio");
        }
    } else {
        cmd.arg("--stdio");
    }
    match cmd.status() {
        Ok(status) => ExitCode::from(status.code().unwrap_or(7) as u8),
        Err(_) => ExitCode::from(7),
    }
}

pub fn run_external_command(root: &Path, args: &[String]) -> ExitCode {
    let Some(verb) = args.first() else { return ExitCode::from(1) };
    let Some(snap) = load_snap_opt(root) else { return ExitCode::from(7) };
    let reg_ports = fs_registry_ports(&FsRegistryStore, None);
    let Ok(idx) = load_verified_index(&reg_ports, &root.join(&snap.config.plugins.index_cache)) else {
        return ExitCode::from(7);
    };
    let Some(spec) = route_external_command(&idx, verb) else {
        return ExitCode::from(1);
    };
    let Ok(lock) = read_lockfile_manifest(&reg_ports, &root.join(&snap.config.plugins.lockfile)) else { return ExitCode::from(7) };
    let Some(entry) = lock.plugins.get(&spec.plugin_id) else { return ExitCode::from(7) };
    let env_scrub = snap.config.containment.isolation.env_scrub.clone();
    let timeout_ms = snap.config.plugins.sandbox.stdio_process_timeout_ms;
    let bin_path = plugin_binary_path(&root.join(&snap.config.plugins.remote.download_dir), &spec.plugin_id);
    let init = InitRequest {
        abi_version: KERNEL_ABI_VERSION.into(),
        repo_root: root.to_path_buf(),
        plugin_config: snap.config.plugin_configs.get(&spec.plugin_id).cloned().unwrap_or_default(),
        active_domains: snap.units.values().map(|u| u.manifest.id.clone()).collect(),
    };
    let s_ports = os_sandbox_ports(&OsStdioSandbox);
    match run_cmd_plugin(&bin_path, &entry.capabilities, &env_scrub, timeout_ms, &init, verb.clone(), args[1..].to_vec(), &s_ports) {
        Ok(code) => ExitCode::from(code.0),
        Err(_) => ExitCode::from(7),
    }
}

fn build_runtime_domain_graph(root: &Path, snap: &WorkspaceSnapshot, builtins: &BuiltinPlugins) -> DomainGraph {
    let enabled = &snap.config.plugins.builtin_enabled;
    let langs = builtins.languages(enabled);
    let rules = builtins.rules(enabled);
    let hooks = HookBundle {
        languages: &langs,
        rules: &rules,
        lifecycle: builtins.lifecycle(&snap.config.lifecycle.plugin),
        telemetry: None,
        sync: None,
        contract_diff: builtins.contract_diff(enabled),
    };
    let p_ports = os_pipeline_ports(&FsWorkspaceReader, &OsDelegateRunner, None, None);
    let modules = collect_workspace_modules(snap, &p_ports).unwrap_or_default();
    run_l1_to_l3_static(root, &hooks, &modules, snap)
        .map(|(_, g)| g)
        .unwrap_or(DomainGraph { nodes: Vec::new(), edges: Vec::new() })
}

fn sync_check_harnesses(root: &Path, snap: &WorkspaceSnapshot, sync: &dyn SyncPlugin) -> Result<(), ()> {
    let entries = snap.units.values().map(|u| RepoMapUnitEntry {
        unit: kernel_ir::idl::workspace::UnitId(u.manifest.id.0.clone()),
        phase: u.manifest.phase.clone(),
        depends_on: u.manifest.depends_on.iter().map(|d| d.contract_id.clone()).collect(),
    }).collect();
    let body = sync.render_fence(&RepoMapSummary { units: entries, config: snap.config.clone() });
    let updates: Vec<(PathBuf, String)> = sync.target_files(root).into_iter().map(|p| (p, body.clone())).collect();
    let c_ports = gix_containment_ports(&GixWorktreeAdapter, &SshSignerAdapter);
    sync_harness_files(&updates, &c_ports).map_err(|_| ())
}

fn resolve_output_path(raw: Option<&str>, cmd: &str, scope: &ExecutionScope, trace_id: [u8; 16], format: &str, template: &str) -> Option<PathBuf> {
    let out = raw.filter(|p| *p != "-")?;
    let p = Path::new(out);
    if out.ends_with(['/', std::path::MAIN_SEPARATOR]) || p.is_dir() {
        let scope_label = match scope {
            ExecutionScope::Global => "global",
            ExecutionScope::Domain { target } | ExecutionScope::App { target } | ExecutionScope::Wave { target } => target.as_str(),
        };
        let ext = match format { "agent-json" => "json", "sarif" => "sarif", _ => "txt" };
        let tid: String = trace_id[..4].iter().map(|b| format!("{b:02x}")).collect();
        let rendered = template
            .replace("{command}", cmd)
            .replace("{scope}", scope_label)
            .replace("{trace_id}", &tid)
            .replace("{phase}", "active")
            .replace("{timestamp}", "0")
            .replace("{ext}", ext);
        return Some(p.join(rendered));
    }
    Some(p.to_path_buf())
}

fn enforce_output_containment(out: &Path, out_dir: &Path, hard_locks: &[String], allow_out_of_scope: bool) -> Option<ExitCode> {
    if check_out_of_scope_output(out, out_dir, hard_locks, allow_out_of_scope).is_err() {
        return Some(emit_fault(6, FooterStatus::ScopeViolation));
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn emit_screen_report(
    payload: &ScreenPayload<'_>,
    command: &str,
    screen_id: ScreenId,
    format: &str,
    output_path: Option<&str>,
    scope: &ExecutionScope,
    trace_id: [u8; 16],
    exit_code: u8,
    rep_cfg: Option<&ReportingConfig>,
) -> ExitCode {
    let Ok(body) = JsonlTelemetrySink::render_screen_output(payload, command, screen_id, format) else {
        return ExitCode::from(7);
    };
    let tmpl = rep_cfg.map(|r| r.filename_template.as_str()).unwrap_or("report-{command}-{scope}-{trace_id}.{ext}");
    if let Some(path) = resolve_output_path(output_path, command.strip_prefix("lasagna ").unwrap_or(command), scope, trace_id, format, tmpl) {
        let atomic = rep_cfg.is_none_or(|r| r.atomic_write);
        let parents = rep_cfg.is_none_or(|r| r.create_parent_dirs);
        let max_bytes = rep_cfg.map(|r| r.max_bytes).unwrap_or(10_485_760);
        if JsonlTelemetrySink::write_report_atomic(&path, &body, format == "tty", atomic, parents, max_bytes).is_err() {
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
