use kernel_ir::idl::telemetry::ExecutionScope;
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use plugin_abi::idl::hooks::{CommandSpec, ExitCode, ReportSink};

use crate::core::repo_map;
use crate::ports::ScaffoldIoPort;

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "scaffold".into(),
        about: "Generate LASAGNA units, contracts, and REPO_MAP.md".into(),
        plugin_id: "cmd-scaffolder".into(),
        supports_report: true,
        supports_scope: false,
    }
}

fn run_init_flow(
    args: &[String],
    snap: &WorkspaceSnapshot,
    report_sink: Option<&dyn ReportSink>,
    port: &dyn ScaffoldIoPort,
) -> ExitCode {
    let Ok((report, writes)) = repo_map::build_init_report(args, snap) else { return ExitCode(1) };
    if port.acquire_lock(&snap.repo_root).is_err() { return ExitCode(7); }
    let commit_res = port.stage_and_commit(&snap.repo_root, &writes);
    port.release_lock(&snap.repo_root);
    if commit_res.is_err() { return ExitCode(7); }
    if let Some(sink) = report_sink {
        let Ok(bytes) = serde_json::to_vec(&report) else { return ExitCode(7) };
        if sink.write_report(&bytes).is_err() { return ExitCode(7); }
    }
    if report.aborted { ExitCode(1) } else { ExitCode(0) }
}

fn run_init_flow(
    args: &[String],
    snap: &WorkspaceSnapshot,
    report_sink: Option<&dyn ReportSink>,
    port: &dyn ScaffoldIoPort,
) -> ExitCode {
    if port.acquire_lock(&snap.repo_root).is_err() {
        return ExitCode(7);
    }
    let code = match repo_map::build_init_report(args, snap) {
        Ok(report) => write_init_report(&report, report_sink),
        Err(_) => ExitCode(1),
    };
    port.release_lock(&snap.repo_root);
    code
}

fn write_init_report(report: &kernel_ir::idl::telemetry::InitReport, sink: Option<&dyn ReportSink>) -> ExitCode {
    if let Some(s) = sink {
        let Ok(bytes) = serde_json::to_vec(report) else { return ExitCode(7) };
        if s.write_report(&bytes).is_err() {
            return ExitCode(7);
        }
    }
    if report.aborted { ExitCode(1) } else { ExitCode(0) }
}

fn plan_subcommand_writes(args: &[String], snap: &WorkspaceSnapshot) -> Result<Vec<(std::path::PathBuf, String)>, ExitCode> {
    match args.first().map(String::as_str) {
        Some("domain") => repo_map::plan_domain_add(&args[1..], snap),
        Some("contract") => repo_map::plan_contract_cmd(&args[1..], snap),
        Some("preset") => repo_map::plan_preset_cmd(&args[1..], snap),
        _ => repo_map::plan_scaffold(args, snap),
    }
}

pub fn run_scaffold(
    args: &[String],
    snapshot: Option<&WorkspaceSnapshot>,
    _scope: Option<ExecutionScope>,
    report_sink: Option<&dyn ReportSink>,
    port: &dyn ScaffoldIoPort,
) -> ExitCode {
    let Some(snap) = snapshot else { return ExitCode(7) };
    if args.first().map(String::as_str) == Some("init") {
        return run_init_flow(args, snap, report_sink, port);
    }
    let writes = match repo_map::plan_scaffold(args, snap) {
        Ok(w) => w,
        Err(code) => return code,
    };
    if port.acquire_lock(&snap.repo_root).is_err() { return ExitCode(7); }
    let res = port.stage_and_commit(&snap.repo_root, &writes);
    port.release_lock(&snap.repo_root);
    if res.is_err() { ExitCode(7) } else { ExitCode(0) }
}
