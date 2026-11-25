use std::path::Path;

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

pub fn run_scaffold(
    args: &[String],
    snapshot: Option<&WorkspaceSnapshot>,
    _scope: Option<ExecutionScope>,
    report_sink: Option<&dyn ReportSink>,
    port: &dyn ScaffoldIoPort,
) -> ExitCode {
    let Some(snap) = snapshot else { return ExitCode(7) };
    if args.first().map(String::as_str) == Some("init") {
        if port.acquire_lock(&snap.repo_root).is_err() { return ExitCode(7); }
        if let Ok(report) = repo_map::build_init_report(args, snap) {
            if let (Some(sink), Ok(bytes)) = (report_sink, serde_json::to_vec(&report)) {
                let _ = sink.write_report(&bytes);
            }
            port.release_lock(&snap.repo_root);
            return if report.aborted { ExitCode(1) } else { ExitCode(0) };
        }
        port.release_lock(&snap.repo_root);
        return ExitCode(1);
    }
    let _ = port.stage_and_commit(Path::new(&snap.repo_root), &[]);
    repo_map::execute_scaffold(args, snap)
}
