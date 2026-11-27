
// lasagna-ignore: ctx-bpe/token-budget (reason: flat app layout: one wiring file per unit; split blocked until app layer hybrid at P4, until: P4, approved_by: p3-boot-slice)
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Instant;
use kernel_ir::idl::config::{ReportFormat, ResolvedGlobalConfig, UnitRootRule};
use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::DomainGraph;
use kernel_ir::idl::reports::ScreenPayload;
use kernel_ir::idl::telemetry::{CheckStateFooter, CheckOptions, Diagnostic, ExecutionScope, ScreenId};
use kernel_ir::idl::workspace::{
    ContractId, ContractState, DomainId, LockfileManifest, LockedPlugin, LockedPreset,
    SourceUri, UnitId, UnitState, WorkspaceSnapshot,
};
use plugin_abi::idl::hooks::{
    CommandPlugin, ContextPlugin, ContextSlice, ContextTier, ContractDiffHook, DemoteMode,
    DemoteOpts, HookBundle, LifecyclePlugin, PromoteOpts, DemotionPlan, ReportSink,
    TransitionPlan, glob_match,
};
use domain_containment::adapters::gix_worktree::{GixWorktreeAdapter, SshSignerAdapter};
use domain_containment::flow::guard_scope::check_out_of_scope_output;
use domain_containment::flow::guard_scope::ContainmentPorts;
use domain_containment::flow::transition::{
    execute_demote, execute_promote, execute_promote_wave, PromoteOutcome,
};
use domain_containment::ContainmentScopeHook;
use plugin_abi::idl::hooks::ScopeVerifyHook;
use domain_pipeline::adapters::fs_workspace::{
    FsWorkspaceReader, FsWorkspaceWriter, OsDelegateRunner, RayonTreeSitterPool,
};
use domain_pipeline::flow::run_check::PipelinePorts;
use domain_pipeline::adapters::{SnapshotAssemblerPort, WorkspaceReaderPort};
use domain_pipeline::flow::run_check::execute_check_full;
use domain_plugin_registry::adapters::fs_registry::{FsRegistryStore, OfflineBlockedFetcher};
use domain_plugin_registry::flow::discover::{
    doctor_locked_plugins, RegistryPorts,
};
use plugin_ctx_bpe::CtxBpePlugin;
use plugin_lang_go::LangGoPlugin;
use plugin_lang_python::LangPythonPlugin;
use plugin_lang_rust::LangRustPlugin;
use plugin_lang_typescript::LangTypeScriptPlugin;
use plugin_cmd_scaffolder::CmdScaffolderPlugin;
use plugin_sync_harnesses::SyncHarnessesPlugin;
use plugin_codegen_idl::CodegenIdlPlugin;
use plugin_abi::idl::hooks::CodegenPlugin as _CodegenHook;
use plugin_lifecycle_sdd::LifecycleSddPlugin;
use plugin_rule_dag_purity::{RuleDagPurityCstPlugin, RuleDagPurityPlugin};
use plugin_rule_topology::{RuleTopologyCstPlugin, RuleTopologyPlugin};
use platform_cache::adapters::fs_store::{FsCacheStore, ModuleCacheStore};
use platform_telemetry::adapters::audit_jsonl::JsonlTelemetrySink;
const SNAPSHOT_CACHE_REL: &str = ".lasagna/cache/snapshot.json";
const RESOLVER_CONFIG_FILES: [&str; 5] = ["Cargo.toml", "Cargo.lock", "tsconfig.json", "go.mod", "pyproject.toml"];
const EXTERNAL_CONTRACT_PHASE: &str = "P4";
const EXIT_USAGE: u8 = 1;
const EXIT_LIFECYCLE: u8 = 2;
const EXIT_TOPOLOGY: u8 = 1;
const EXIT_FAULT: u8 = 7;
const KERNEL_ABI_VERSION: &str = "1.0.0";
pub(crate) fn die(code: u8, message: &str) -> ExitCode {
    eprintln!("lasagna: {message}");
    eprintln!("{}", state_footer_line(code));
    ExitCode::from(code)
}
fn state_footer_line(exit_code: u8) -> String {
    let footer = CheckStateFooter {
        exit_code,
        status: JsonlTelemetrySink::footer_status_for_exit_code(exit_code),
        token_count: 0,
        next_actions: Vec::new(),
        status_label: None,
    };
    JsonlTelemetrySink::render_footer(&footer)
}
fn load_config(root: &Path) -> Result<ResolvedGlobalConfig, String> {
    let raw = fs::read_to_string(root.join("lasagna.yaml"))
        .map_err(|err| format!("cannot read lasagna.yaml ({}): {err}", root.display()))?;
    domain_pipeline::adapters::fs_snapshot::enforce_yaml_strict(&raw, "lasagna.yaml")?;
    serde_yml::from_str(&raw).map_err(|err| format!("lasagna.yaml failed schema validation: {err}"))
}



fn locked_state_of(
    root: &Path,
    cfg: &ResolvedGlobalConfig,
) -> Result<(BTreeMap<String, LockedPreset>, BTreeMap<String, LockedPlugin>), String> {
    let mut presets = BTreeMap::new();
    let mut plugins = BTreeMap::new();
    let Ok(raw) = fs::read_to_string(root.join(&cfg.plugins.lockfile)) else {
        return Ok((presets, plugins));
    };
    let Ok(lock) = serde_yml::from_str::<LockfileManifest>(&raw) else {
        return Ok((presets, plugins));
    };
    for (id, entry) in lock.presets {
        presets.insert(
            id.clone(),
            LockedPreset {
                id,
                source: source_uri_of(&entry.source)?,
                sha256: decode_hex32(&entry.sha256)?,
            },
        );
    }
    for (id, entry) in lock.plugins {
        plugins.insert(
            id.clone(),
            LockedPlugin {
                id,
                source: source_uri_of(&entry.source)?,
                sha256: decode_hex32(&entry.sha256)?,
                commit_sha: entry.commit_sha,
                hooks: entry.hooks,
            },
        );
    }
    Ok((presets, plugins))
}
fn source_uri_of(raw: &str) -> Result<SourceUri, String> {
    domain_plugin_registry::flow::discover::parse_locked_source_uri(raw)
}
fn decode_hex32(raw: &str) -> Result<[u8; 32], String> {
    let mut out = [0u8; 32];
    hex::decode_to_slice(raw, &mut out)
        .map_err(|err| format!("malformed sha256 pin `{raw}`: {err}"))?;
    Ok(out)
}
fn assemble_workspace_snapshot(root: &Path, cfg: &ResolvedGlobalConfig) -> Result<WorkspaceSnapshot, String> {
    // Snapshot assembly lives in the pipeline adapter behind
    // SnapshotAssemblerPort (WO-3.3.1); the app only binds the lockfile
    // contract (plugin-registry) into typed locked state.
    let (locked_presets, locked_plugins) = locked_state_of(root, cfg)?;
    domain_pipeline::adapters::fs_snapshot::FsSnapshotAssembler
        .assemble_snapshot(root, cfg, &locked_presets, &locked_plugins)
        .map_err(|err| format!("{err:?}"))
}
fn persist_workspace_snapshot(root: &Path, snap: &WorkspaceSnapshot) -> Result<(), String> {
    domain_pipeline::adapters::fs_snapshot::FsSnapshotAssembler
        .persist_snapshot(root, snap)
        .map_err(|err| format!("{err:?}"))
}

pub(crate) struct PrepFault(pub u8, pub String);

fn prepare(root: &Path) -> Result<(ResolvedGlobalConfig, WorkspaceSnapshot), PrepFault> {
    let (cfg, snap, l0_fault) = prepare_inner(root)?;
    match l0_fault {
        Some(fault) => Err(fault),
        None => Ok((cfg, snap)),
    }
}
fn prepare_for_check(root: &Path, fail_fast: bool) -> Result<(ResolvedGlobalConfig, WorkspaceSnapshot), PrepFault> {
    let (cfg, snap, l0_fault) = prepare_inner(root)?;
    match l0_fault {
        Some(fault) if !fail_fast => {
            eprintln!("lasagna: WARN {} (L0; --no-fail-fast continues through L1-L6 per ARCH \u{00a7}9.3)", fault.1);
            Ok((cfg, snap))
        }
        Some(fault) => Err(fault),
        None => Ok((cfg, snap)),
    }
}
fn prepare_inner(root: &Path) -> Result<(ResolvedGlobalConfig, WorkspaceSnapshot, Option<PrepFault>), PrepFault> {
    // L0 tamper check runs BEFORE parsing lasagna.yaml: a tampered control
    // plane must surface Exit 6 (HARD_LOCK_TAMPER) rather than a parse-driven
    // Exit 1, and nothing may be cached under .lasagna/ until L0 is clean.
    let scope_hook = ContainmentScopeHook;
    let default_locks = [
        ".git/**".to_string(),
        ".lasagna/**".to_string(),
        "lasagna.yaml".to_string(),
        "lasagna.lock".to_string(),
        "AGENTS.md".to_string(),
    ];
    let l0_probe = scope_hook
        .verify_l0_hard_locks(root, &default_locks)
        .map_err(|err| PrepFault(EXIT_FAULT, format!("L0 scope fault: {}", err.message)))?;
    let cfg = load_config(root).map_err(|err| PrepFault(EXIT_USAGE, err))?;
    let l0 = scope_hook
        .verify_l0_hard_locks(root, &cfg.containment.hard_control_locks)
        .map_err(|err| PrepFault(EXIT_FAULT, format!("L0 scope fault: {}", err.message)))?;
    let reader = FsWorkspaceReader;
    let l0_files = reader
        .verify_l0_lockfiles(root)
        .map_err(|err| PrepFault(EXIT_FAULT, format!("L0 lockfile fault: {err:?}")))?;
    let has_error = |diags: &[kernel_ir::idl::telemetry::Diagnostic]| {
        diags.iter().any(|d| d.severity == kernel_ir::idl::telemetry::Severity::Error)
    };
    let l0_fault = if has_error(&l0) || has_error(&l0_files) || has_error(&l0_probe) {
        let first = l0_probe
            .iter()
            .chain(l0.iter())
            .chain(l0_files.iter())
            .find(|d| d.severity == kernel_ir::idl::telemetry::Severity::Error);
        let code = first.map(|d| d.exit_code).unwrap_or(EXIT_FAULT);
        let msg = first.map(|d| d.message.clone()).unwrap_or_else(|| "L0 integrity fault".into());
        Some(PrepFault(code, msg))
    } else {
        None
    };
    let snap = assemble_workspace_snapshot(root, &cfg).map_err(|err| PrepFault(EXIT_USAGE, err))?;
    // Snapshot cache persists only after L0 is clean: persisting a snapshot for a
    // tampered tree would write .lasagna/** state that a failed L0 run must not touch.
    if l0_fault.is_none() {
        persist_workspace_snapshot(root, &snap).map_err(|err| PrepFault(EXIT_FAULT, err))?;
    }
    Ok((cfg, snap, l0_fault))
}

fn prep_die(err: PrepFault) -> ExitCode {
    die(err.0, &err.1)
}

fn hex_trace(trace: [u8; 16]) -> String {
    hex::encode(trace)
}

fn format_str(cfg: &ResolvedGlobalConfig, cli_format: Option<&str>) -> String {
    match cli_format {
        Some(f) => f.to_string(),
        None => match cfg.telemetry.default_format {
            ReportFormat::Tty => "tty".into(),
            ReportFormat::AgentJson => "agent-json".into(),
            ReportFormat::Sarif => "sarif".into(),
        },
    }
}

fn synthesize_filename(
    template: &str,
    command: &str,
    scope: &str,
    trace_id: &str,
    ext: &str,
) -> Result<String, String> {
    let known = ["command", "scope", "trace_id", "phase", "timestamp", "ext"];
    let mut out = template.to_string();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close_rel) = after.find('}') else { break };
        let var = &after[..close_rel];
        if !known.contains(&var) {
            return Err(format!("unknown filename_template variable `{var}` (allowed: {known:?})"));
        }
        rest = &after[close_rel + 1..];
        let value = match var {
            "command" => command.to_string(),
            "scope" => scope.to_string(),
            "trace_id" => trace_id.to_string(),
            "phase" => String::new(),
            "timestamp" => std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs().to_string())
                .unwrap_or_default(),
            "ext" => ext.to_string(),
            _ => String::new(),
        };
        out = out.replace(&format!("{{{var}}}"), &value);
    }
    Ok(out)
}

fn ext_of(format: &str) -> &'static str {
    match format {
        "sarif" => "sarif",
        "agent-json" => "json",
        _ => "txt",
    }
}

#[allow(clippy::too_many_arguments)]
fn write_report(
    root: &Path,
    cfg: &ResolvedGlobalConfig,
    cli_format: Option<&str>,
    command: &str,
    scope: &str,
    trace_id: &str,
    rendered: &str,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
    strip_ansi: bool,
    live_unit_files: &[PathBuf],
) -> Option<u8> {
    let format = format_str(cfg, cli_format);
    let cli_target = output_path
        .filter(|raw| *raw != "-")
        .map(|raw| raw.to_string())
        .or_else(|| cfg.reporting.output.clone());
    let Some(raw_target) = cli_target else {
        println!("{rendered}");
        return None;
    };
    let target: PathBuf = if raw_target.ends_with('/') {
        let filename = synthesize_filename(
            &cfg.reporting.filename_template,
            command,
            scope,
            trace_id,
            ext_of(&format),
        )
        .map_err(|err| {
            eprintln!("lasagna: {err}");
            err
        })
        .ok()?;
        Path::new(&raw_target).join(filename)
    } else if Path::new(&raw_target).is_dir() {
        let filename = synthesize_filename(
            &cfg.reporting.filename_template,
            command,
            scope,
            trace_id,
            ext_of(&format),
        )
        .map_err(|err| {
            eprintln!("lasagna: {err}");
            err
        })
        .ok()?;
        Path::new(&raw_target).join(filename)
    } else {
        PathBuf::from(raw_target)
    };
    if let Err(err) = check_out_of_scope_output(
        root,
        &target,
        &root.join(&cfg.reporting.output_dir),
        &cfg.containment.hard_control_locks,
        live_unit_files,
        &cfg.reporting.filename_template,
        allow_out_of_scope,
    ) {
        return match err {
            domain_containment::flow::guard_scope::ContainmentError::LiveSourceOutputTarget(p) => {
                eprintln!("lasagna: live-source output target rejected: {}", p.display());
                Some(1)
            }
            domain_containment::flow::guard_scope::ContainmentError::InvalidFilenameTemplate(t) => {
                eprintln!("lasagna: invalid filename template {t}");
                Some(1)
            }
            domain_containment::flow::guard_scope::ContainmentError::HardLockTamper(p) => {
                eprintln!("lasagna: hard-lock output target rejected: {}", p.display());
                Some(6)
            }
            domain_containment::flow::guard_scope::ContainmentError::ScopeViolation(p) => {
                eprintln!("lasagna: out-of-scope output target rejected: {} (use --allow-out-of-scope-write)", p.display());
                Some(6)
            }
            other => {
                let (code, message) = containment_exit(other);
                eprintln!("lasagna: {message}");
                Some(code)
            }
        };
    }
    match JsonlTelemetrySink::write_report_atomic(
        &target,
        rendered,
        strip_ansi,
        cfg.reporting.atomic_write,
        cfg.reporting.create_parent_dirs,
        cfg.reporting.max_bytes,
    ) {
        Ok(truncated) => {
            if truncated {
                eprintln!(
                    "lasagna: WARN report truncated at max_bytes {} (marked \"truncated\": true)",
                    cfg.reporting.max_bytes
                );
            }
            None
        }
        Err(err) => {
            eprintln!("lasagna: report sink fault: {err:?}");
            Some(7)
        }
    }
}

fn emit_state_footer(format: &str, output_path: Option<&str>, footer: Option<&kernel_ir::idl::telemetry::CheckStateFooter>) {
    let file_sink = output_path.is_some();
    let structured_stdout = output_path.is_none() && (format == "agent-json" || format == "sarif");
    if !(file_sink || structured_stdout) {
        return;
    }
    if let Some(footer) = footer {
        // `--output -` streams the report body to stdout; the deterministic
        // footer must ride the same stream so pipe consumers never have to
        // scrape stderr for it.
        if output_path == Some("-") {
            println!("{}", JsonlTelemetrySink::render_footer(footer));
        } else {
            eprintln!("{}", JsonlTelemetrySink::render_footer(footer));
        }
    }
}


fn mounted_hooks<'a>(
    cfg: &ResolvedGlobalConfig,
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
    allow_out_of_scope: bool, page: u32, limit: Option<u32>,
) -> ExitCode {
    let (cfg, snap) = match prepare_for_check(root, fail_fast) {
        Ok(pair) => pair,
        Err(err) => return prep_die(err),
    };
    let reader = FsWorkspaceReader;
    let runner = OsDelegateRunner;
    let cst_pool = RayonTreeSitterPool;
    let writer = FsWorkspaceWriter;
    let ports = PipelinePorts::new(&reader, &runner, Some(&cst_pool), Some(&writer), Some(snap.clone()));
    let cache = FsCacheStore::new(root.join(&cfg.platform.cache_dir));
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
    let effective_limit = limit
        .unwrap_or(pagination.default_page_size)
        .clamp(1, pagination.max_page_size.max(1));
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
    match execute_check_full(root, &opts, &ports, &hooks, Some(&scope_hook), Some(&cache)) {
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
            let rendered = match JsonlTelemetrySink::render_check_output(
                &report, screen, &format, &cfg.telemetry.sarif_taxonomies,
            ) {
                Ok(text) => text,
                Err(err) => return die(EXIT_FAULT, &format!("report render fault: {err:?}")),
            };
            let strip = output_path.is_some();
            let live_files: Vec<PathBuf> = snap
                .units
                .values()
                .flat_map(|u| u.layers.values().flatten().chain(u.root_files.iter()).cloned())
                .collect();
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
    let (cfg, snap) = match prepare(root) {
        Ok(pair) => pair,
        Err(err) => return prep_die(err),
    };
    let reader = FsWorkspaceReader;
    let runner = OsDelegateRunner;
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
    let baseline = match reader.load_baseline(root) {
        Ok(baseline) => baseline,
        Err(err) => return die(EXIT_USAGE, &format!("baseline read fault: {err:?}")),
    };
    let baseline_digest = *blake3::hash(&serde_json::to_vec(&baseline).unwrap_or_default()).as_bytes();
    let modules = match domain_pipeline::flow::stage_dispatch::collect_cst_modules(
        &ports, &hooks, &snap, None, Some(baseline_digest),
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
                &[],
            ) {
                return die(code, "report sink rejected the output target");
            }
            ExitCode::from(report.exit_code)
        }
        Err(err) => die(EXIT_FAULT, &format!("ctx-bpe serialize fault: {} ({})", err.message, err.code)),
    }
}
fn graph_of(snap: &WorkspaceSnapshot) -> DomainGraph {
    let mut nodes: Vec<DomainId> = Vec::new();
    let mut edges: Vec<kernel_ir::idl::module_ir::DomainGraphEdge> = Vec::new();
    for unit in snap.units.values() {
        let consumer = DomainId(unit.manifest.id.0.clone());
        nodes.push(consumer.clone());
        for pin in &unit.manifest.depends_on {
            edges.push(kernel_ir::idl::module_ir::DomainGraphEdge {
                from: consumer.clone(),
                to: DomainId(pin.contract_id.0.clone()),
                via_files: Vec::new(),
            });
        }
    }
    DomainGraph { nodes, edges }
}
fn resolve_lifecycle_schema(snap: &mut WorkspaceSnapshot) -> Result<(), String> {
    let lifecycle = LifecycleSddPlugin;
    let cfg_value = serde_json::to_value(&snap.config).map_err(|err| format!("config serialize: {err}"))?;
    let cache = FsCacheStore::new(snap.repo_root.join(&snap.config.platform.cache_dir));
    let mut key_parts: Vec<u8> = Vec::new();
    key_parts.extend_from_slice(snap.config.lifecycle.plugin.as_bytes());
    key_parts.extend_from_slice(snap.config.lifecycle.preset.as_bytes());
    if let Ok(section) = serde_json::to_vec(&snap.config.lifecycle) {
        key_parts.extend_from_slice(&section);
    }
    let key = blake3::hash(&key_parts);
    if let Ok(Some(schema)) = cache.get_lifecycle(key.as_bytes()) {
        snap.lifecycle_schema = schema;
        return Ok(());
    }
    let schema = lifecycle
        .describe(&cfg_value)
        .map_err(|err| err.message)?;
    let _ = cache.put_lifecycle(key.as_bytes(), &schema);
    snap.lifecycle_schema = schema;
    Ok(())
}
fn containment_exit(err: domain_containment::flow::guard_scope::ContainmentError) -> (u8, String) {
    use domain_containment::flow::guard_scope::ContainmentError as E;
    match err {
        E::NotImplemented => (7, "containment adapter not implemented".into()),
        E::HardLockTamper(p) => (6, format!("hard-lock tamper at {}", p.display())),
        E::ScopeViolation(p) => (6, format!("scope violation at {}", p.display())),
        E::LiveSourceOutputTarget(p) => (1, format!("live-source output target {}", p.display())),
        E::InvalidFilenameTemplate(t) => (1, format!("invalid filename template {t}")),
        E::DirtyTreeRequiresForce => (2, "dirty tree requires --force".into()),
        E::GateBlocked(diags) => {
            let first = diags.first().map(|d| d.message.clone()).unwrap_or_default();
            (2, format!("gate blocked: {first}"))
        }
        E::PromoteGateBlocked { blockers, exit_code, .. } => {
            let first = blockers.first().map(|d| d.message.clone()).unwrap_or_default();
            (exit_code, format!("promote gate blocked: {first}"))
        }
        E::PromoteSignatureDenied { reason, .. } => (2, format!("signature denied: {reason}")),
        E::DemoteGateBlocked { blockers, exit_code, .. } => {
            let first = blockers.first().map(|d| d.message.clone()).unwrap_or_default();
            (exit_code, format!("demote gate blocked: {first}"))
        }
        E::DemoteSignatureDenied { reason, .. } => (2, format!("signature denied: {reason}")),
        E::SignatureRequired(reason) => (2, format!("signature required: {reason}")),
        E::SignatureInvalid(reason) => (2, format!("signature invalid: {reason}")),
        E::GitFault(msg) => (7, format!("git fault: {msg}")),
        E::LockBusy => (7, "containment lock busy".into()),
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
    let started = Instant::now();
    let (cfg, mut snap) = match prepare(root) {
        Ok(pair) => pair,
        Err(err) => return prep_die(err),
    };
    if let Err(err) = resolve_lifecycle_schema(&mut snap) {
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
    let signer = SshSignerAdapter;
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
            let target_rank = lifecycle_phase_rank(&snap, &target).unwrap_or(u32::MAX);
            for unit in snap.units.values() {
                if lifecycle_phase_rank(&snap, &unit.manifest.phase).is_some_and(|rank| rank >= target_rank) {
                    continue;
                }
                if let Err((code, blockers)) = verify_unit_before_promote(root, &cfg, &snap, unit, &target) {
                    return promote_verify_failure(
                        root, &cfg, unit, &target, code, blockers, dry_run, started,
                        cli_format, output_path, allow_out_of_scope,
                    );
                }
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
                    cli_format, output_path, allow_out_of_scope,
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
    cfg: &ResolvedGlobalConfig,
    unit: &UnitState,
    target: &PhaseId,
    code: u8,
    blockers: Vec<Diagnostic>,
    dry_run: bool,
    started: Instant,
    cli_format: Option<&str>,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    let plan = bare_promote_plan(UnitId(unit.manifest.id.0.clone()), unit.manifest.phase.clone(), target);
    let report = promote_report(&plan, None, blockers, code, dry_run, started);
    let exit_code = report.exit_code;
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
    cfg: &ResolvedGlobalConfig,
    payload: ScreenPayload<'_>,
    command: &str,
    screen_id: ScreenId,
    cli_format: Option<&str>,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
    exit_code: u8,
) -> ExitCode {
    let format = format_str(cfg, cli_format);
    let rendered =
        match JsonlTelemetrySink::render_screen_output(&payload, command, screen_id, &format, &cfg.telemetry.sarif_taxonomies) {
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
        &[],
    ) {
        return die(code, "report sink rejected the output target");
    }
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
fn lifecycle_phase_rank(snap: &WorkspaceSnapshot, id: &PhaseId) -> Option<u32> {
    snap.lifecycle_schema.phases.iter().find(|p| &p.id == id).map(|p| p.rank)
}
fn verify_unit_before_promote(
    root: &Path,
    cfg: &ResolvedGlobalConfig,
    snap: &WorkspaceSnapshot,
    unit: &UnitState,
    target: &PhaseId,
) -> Result<(), (u8, Vec<Diagnostic>)> {
    let reader = FsWorkspaceReader;
    let runner = OsDelegateRunner;
    let cst_pool = RayonTreeSitterPool;
    let ports = PipelinePorts::new(&reader, &runner, Some(&cst_pool), None, Some(snap.clone()));
    let cache = FsCacheStore::new(root.join(&cfg.platform.cache_dir));
    let scope_hook = ContainmentScopeHook;
    let languages: [&dyn plugin_abi::idl::hooks::LanguagePlugin; 4] =
        [&LangRustPlugin, &LangTypeScriptPlugin, &LangGoPlugin, &LangPythonPlugin];
    let rules: [&dyn plugin_abi::idl::hooks::RulePlugin; 5] =
        [&RuleTopologyPlugin, &RuleTopologyCstPlugin, &RuleDagPurityPlugin, &RuleDagPurityCstPlugin, &CtxBpePlugin];
    let lifecycle = LifecycleSddPlugin;
    let contract_diff = RuleDagPurityPlugin;
    let telemetry = JsonlTelemetrySink::new(root.join(&cfg.telemetry.audit_log));
    let hooks = mounted_hooks(&cfg, &telemetry, &languages, &rules, &lifecycle, &contract_diff);
    let opts = CheckOptions {
        scope: ExecutionScope::Domain { target: unit.manifest.id.0.clone() },
        fail_fast: true,
        strict: false,
        base_ref: None,
        page: 1,
        limit: cfg.reporting.pagination.default_page_size,
        tokens: false,
        all: true,
        units_page: 1,
        bypass_pagination: false,
        no_sync: true,
        frozen: false,
        trace_id: JsonlTelemetrySink::new_trace_id(),
        prune_baseline: false,
        prune_reason: None,
        hard_control_locks: cfg.containment.hard_control_locks.clone(),
    };
    let mut blockers: Vec<Diagnostic> = Vec::new();
    let mut exit_code: Option<u8> = None;
    match execute_check_full(root, &opts, &ports, &hooks, Some(&scope_hook), Some(&cache)) {
        Ok(report) if report.exit_code == 0 => {}
        Ok(report) => {
            for diag in &report.diagnostics_page.items {
                if diag.severity == kernel_ir::idl::telemetry::Severity::Error {
                    blockers.push(diag.clone());
                }
            }
            if !blockers.is_empty() {
                exit_code = Some(report.exit_code);
            }
        }
        Err(err) => {
            return Err((
                EXIT_FAULT,
                vec![verify_fault_blocker(format!("promote verification fault: {err:?}"))],
            ))
        }
    }
    let modules = match domain_pipeline::flow::stage_dispatch::collect_cst_modules(
        &ports,
        &hooks,
        snap,
        Some(&cache),
        None,
    ) {
        Ok((modules, _)) => modules,
        Err(err) => {
            return Err((
                EXIT_FAULT,
                vec![verify_fault_blocker(format!("target-phase module staging fault: {err:?}"))],
            ))
        }
    };
    let graph = graph_of(snap);
    let input = plugin_abi::idl::hooks::LifecycleEvalInput {
        unit,
        modules: &modules,
        graph: &graph,
        snapshot: snap,
    };
    for diag in lifecycle.evaluate_target_phase_entry(&input, target) {
        if diag.severity == kernel_ir::idl::telemetry::Severity::Error {
            exit_code = exit_code.or(Some(diag.exit_code));
            blockers.push(diag);
        }
    }
    if blockers.is_empty() {
        return Ok(());
    }
    let mut report_blockers = vec![current_complete_blocker(unit, target, blockers.len())];
    report_blockers.append(&mut blockers);
    Err((exit_code.unwrap_or(EXIT_LIFECYCLE), report_blockers))
}

#[allow(clippy::too_many_arguments)]
pub fn run_demote_command(
    root: &Path,
    unit_id: &str,
    phase: &str,
    reason: &str,
    restore: bool,
    soft: bool,
    cascade: bool,
    forced: bool,
    sign: bool,
    sig: Option<&str>,
    cli_format: Option<&str>,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    let started = Instant::now();
    let (cfg, mut snap) = match prepare(root) {
        Ok(pair) => pair,
        Err(err) => return prep_die(err),
    };
    if let Err(err) = resolve_lifecycle_schema(&mut snap) {
        return die(EXIT_LIFECYCLE, &err);
    }
    let target = PhaseId(phase.to_string());
    let lock_path = root.join(".lasagna/.lock");
    let lifecycle = LifecycleSddPlugin;
    let graph = graph_of(&snap);
    let worktree = GixWorktreeAdapter;
    let signer = SshSignerAdapter;
    let ports = ContainmentPorts::new(&worktree, &signer);
    let telemetry = JsonlTelemetrySink::new(root.join(&cfg.telemetry.audit_log));
    let opts = DemoteOpts {
        mode: if restore {
            DemoteMode::Restore
        } else {
            DemoteMode::Soft { cascade: cascade || !soft }
        },
        reason: reason.to_string(),
        forced,
    };
    let unit = match snap.units.get(&UnitId(unit_id.to_string())) {
        Some(unit) => unit,
        None => return die(EXIT_USAGE, &format!("unknown unit `{unit_id}`")),
    };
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
    let signer = SshSignerAdapter;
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
                &[],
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



pub fn run_plugin_command(
    root: &Path, args: &[String], cli_format: Option<&str>, output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    let (cfg, _snap) = match prepare(root) {
        Ok(pair) => pair,
        Err(err) => return prep_die(err),
    };
    let verb = args.first().map(String::as_str).unwrap_or("list");
    let store = FsRegistryStore;
    let offline_fetcher = OfflineBlockedFetcher;
    let ports = RegistryPorts::new(&store, Some(&offline_fetcher));
    let lockfile_path = root.join(&cfg.plugins.lockfile);
    let download_dir = root.join(&cfg.plugins.remote.download_dir);
    let lock = match domain_plugin_registry::flow::discover::read_lockfile_manifest(&ports, &lockfile_path) {
        Ok(lock) => lock,
        Err(err) => return die(EXIT_FAULT, &format!("lockfile read fault: {err:?}")),
    };
    match verb {
        "list" | "doctor" => {
            match doctor_locked_plugins(
                &lockfile_path,
                KERNEL_ABI_VERSION,
                "pin plugin sources and re-run lasagna plugin doctor",
                JsonlTelemetrySink::new_trace_id(),
                &ports,
            ) {
                Ok(report) => {
                    let format = format_str(&cfg, cli_format);
                    let payload = ScreenPayload::PluginDoctor(&report);
                    let rendered = match JsonlTelemetrySink::render_screen_output(
                        &payload, "lasagna plugin", ScreenId::PluginListDoctor, &format, &[]) {
                        Ok(text) => text,
                        Err(err) => return die(EXIT_FAULT, &format!("plugin render fault: {err:?}")),
                    };
                    let trace = JsonlTelemetrySink::new_trace_id();
                    if let Some(code) = write_report(
                        root,
                        &cfg,
                        cli_format,
                        "plugin",
                        "list",
                        &hex_trace(trace),
                        &rendered,
                        output_path,
                        allow_out_of_scope,
                        output_path.is_some(),
                        &[],
                    ) {
                        return die(code, "report sink rejected the output target");
                    }
                    ExitCode::from(report.exit_code)
                }
                Err(err) => die(EXIT_FAULT, &format!("plugin doctor fault: {err:?}")),
            }
        }
        "add" | "update" | "remove" => die(
            EXIT_FAULT,
            "plugin add/update/remove require network egress; offline runtime refuses (plugins.remote.enforce_offline_runtime)",
        ),
        "fetch" => {
            let uris = match domain_plugin_registry::flow::fetch::resolve_locked_fetch_uris(&lock) {
                Ok(uris) => uris,
                Err(err) => return die(EXIT_FAULT, &format!("lockfile uri fault: {err:?}")),
            };
            // The fetch command owns the only network window (Arch §7.3):
            // it runs with the real HTTPS fetcher regardless of
            // plugins.remote.enforce_offline_runtime (a runtime-only gate).
            let https_fetcher =
                domain_plugin_registry::adapters::fs_registry::HttpsFetcher::new(
                    (cfg.plugins.remote.timeout_ms / 1000).max(1),
                );
            let fetch_ports = RegistryPorts::new(&store, Some(&https_fetcher));
            match domain_plugin_registry::flow::fetch::fetch_locked_batch(
                &lockfile_path,
                &download_dir,
                &uris,
                &fetch_ports,
            ) {
                Ok(_) => {
                    eprintln!("lasagna: plugin fetch completed; re-run lasagna plugin doctor");
                    ExitCode::SUCCESS
                }
                Err(domain_plugin_registry::flow::discover::RegistryError::OfflineNetworkForbidden) => {
                    die(EXIT_FAULT, "plugin fetch requires network egress; offline runtime refuses (plugins.remote.enforce_offline_runtime)")
                }
                Err(err) => die(EXIT_FAULT, &format!("plugin fetch fault: {err:?}")),
            }
        }
        other => die(EXIT_USAGE, &format!("unknown plugin subcommand `{other}` (list|doctor|add|fetch|update|remove)")),
    }
}
pub fn run_external_command(
    root: &Path,
    args: &[String],
    scope: ExecutionScope,
    output_path: Option<&str>,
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
    dispatch_builtin_command(&spec, root, args, &scope, output_path)
}
fn builtin_command_specs() -> Vec<plugin_abi::idl::hooks::CommandSpec> {
    vec![CmdScaffolderPlugin.spec()]
}
/// Report sink adapter routing a plugin's JSON report envelope through the
/// CLI report writer (output dir templates, out-of-scope containment).
struct CliReportSink<'a> {
    root: &'a Path,
    cfg: &'a ResolvedGlobalConfig,
    command: &'a str,
    output_path: Option<&'a str>,
    allow_out_of_scope: bool,
}
impl ReportSink for CliReportSink<'_> {
    fn write_report(&self, bytes: &[u8]) -> Result<(), plugin_abi::idl::hooks::PluginErr> {
        let rendered = String::from_utf8_lossy(bytes).into_owned();
        let trace = JsonlTelemetrySink::new_trace_id();
        match write_report(
            self.root,
            self.cfg,
            Some("json"),
            self.command,
            "global",
            &hex_trace(trace),
            &rendered,
            self.output_path,
            self.allow_out_of_scope,
            self.output_path.is_some(),
            &[],
        ) {
            Some(code) => Err(plugin_abi::idl::hooks::PluginErr {
                code: "REPORT_SINK_REJECTED".into(),
                message: format!("report sink rejected the output target (exit {code})"),
            }),
            None => Ok(()),
        }
    }
}
fn dispatch_builtin_command(
    _spec: &plugin_abi::idl::hooks::CommandSpec,
    root: &Path,
    args: &[String],
    scope: &ExecutionScope,
    output_path: Option<&str>,
) -> ExitCode {
    let (cfg, snap) = match prepare(root) {
        Ok(pair) => pair,
        Err(err) => return prep_die(err),
    };
    let sink = CliReportSink {
        root,
        cfg: &cfg,
        command: "scaffold",
        output_path,
        allow_out_of_scope: false,
    };
    let exit = CommandPlugin::run(&CmdScaffolderPlugin, args, Some(&snap), Some(scope.clone()), Some(&sink));
    ExitCode::from(exit.0)
}
fn run_scaffolder_command(
    root: &Path,
    argv: &[String],
    output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    let (cfg, snap) = match prepare(root) {
        Ok(pair) => pair,
        Err(err) => return prep_die(err),
    };
    let sink = CliReportSink {
        root,
        cfg: &cfg,
        command: "scaffold",
        output_path,
        allow_out_of_scope,
    };
    let exit = CommandPlugin::run(&CmdScaffolderPlugin, argv, Some(&snap), None, Some(&sink));
    ExitCode::from(exit.0)
}
#[allow(clippy::too_many_arguments)]
pub fn run_init_command(
    root: &Path, args: &[String], _yes: bool, _is_tty: bool, _cli_format: Option<&str>,
    output_path: Option<&str>, allow_out_of_scope: bool,
) -> ExitCode {
    let mut argv = vec!["init".to_string()];
    argv.extend_from_slice(args);
    run_scaffolder_command(root, &argv, output_path, allow_out_of_scope)
}
pub fn run_scaffold_command(
    root: &Path, args: &[String], _cli_format: Option<&str>, output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    run_scaffolder_command(root, args, output_path, allow_out_of_scope)
}
pub fn run_domain_command(
    root: &Path, args: &[String], _cli_format: Option<&str>, output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    let mut argv = vec!["domain".to_string()];
    argv.extend_from_slice(args);
    run_scaffolder_command(root, &argv, output_path, allow_out_of_scope)
}
pub fn run_preset_command(
    root: &Path, args: &[String], _cli_format: Option<&str>, output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    let mut argv = vec!["preset".to_string()];
    argv.extend_from_slice(args);
    run_scaffolder_command(root, &argv, output_path, allow_out_of_scope)
}
pub fn run_contract_command(
    root: &Path, args: &[String], cli_format: Option<&str>, output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    let (cfg, snap) = match prepare(root) {
        Ok(pair) => pair,
        Err(err) => return prep_die(err),
    };
    let verb = args.first().map(String::as_str).unwrap_or("diff");
    match verb {
        "codegen" => {
            let Some(id) = args.get(1) else {
                return die(EXIT_USAGE, "codegen requires a contract id (`lasagna contract codegen <id> [--strict]`)");
            };
            let strict = args.iter().any(|arg| arg == "--strict");
            let unit_dir = format!("contracts/{id}");
            let idl_dir = root.join(&unit_dir).join("idl");
            let Some(idl_path) = std::fs::read_dir(&idl_dir)
                .ok()
                .and_then(|entries| {
                    entries
                        .flatten()
                        .map(|entry| entry.path())
                        .find(|path| {
                            path.extension()
                                .and_then(|ext| ext.to_str())
                                .is_some_and(|ext| matches!(ext, "proto" | "yaml" | "yml" | "json"))
                        })
                })
            else {
                return die(EXIT_USAGE, &format!("no supported IDL found under {}", idl_dir.display()));
            };
            let out_dir = root.join(".lasagna").join("tmp").join("codegen").join(id);
            let report = match CodegenIdlPlugin.compile_idl(&idl_path, &out_dir, strict) {
                Ok(report) => report,
                Err(err) => return die(EXIT_FAULT, &format!("codegen fault: {} ({})", err.message, err.code)),
            };
            let format = format_str(&cfg, cli_format);
            let payload = ScreenPayload::Codegen(&report);
            let rendered = match JsonlTelemetrySink::render_screen_output(
                &payload, "lasagna contract", ScreenId::ContractCodegenReport, &format, &[]) {
                Ok(text) => text,
                Err(err) => return die(EXIT_FAULT, &format!("codegen render fault: {err:?}")),
            };
            let trace = JsonlTelemetrySink::new_trace_id();
            if let Some(code) = write_report(
                root,
                &cfg,
                cli_format,
                "contract",
                "codegen",
                &hex_trace(trace),
                &rendered,
                output_path,
                allow_out_of_scope,
                output_path.is_some(),
                &[],
            ) {
                return die(code, "report sink rejected the output target");
            }
            ExitCode::from(report.exit_code)
        }
        "diff" => {
            let base_ref = args.get(1).cloned().unwrap_or_else(|| "HEAD".into());
            let target = args.get(2).cloned();
            let report = RuleDagPurityPlugin.diff_contracts(
                &base_ref,
                target.as_deref(),
                false,
                &snap,
            );
            let format = format_str(&cfg, cli_format);
            let payload = ScreenPayload::ContractDiff(&report);
            let rendered = match JsonlTelemetrySink::render_screen_output(
                &payload, "lasagna contract", ScreenId::ContractDiffReport, &format, &[]) {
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
                &[],
            ) {
                return die(code, "report sink rejected the output target");
            }
            ExitCode::from(report.exit_code)
        }
        "add" | "extract" | "pin" => {
            let mut argv = vec!["contract".to_string()];
            argv.extend_from_slice(args);
            run_scaffolder_command(root, &argv, output_path, allow_out_of_scope)
        }
        other => die(EXIT_USAGE, &format!("unknown contract subcommand `{other}` (diff|codegen|add|extract|pin)")),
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
