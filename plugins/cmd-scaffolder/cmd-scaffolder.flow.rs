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
        let code = match repo_map::build_init_report(args, snap) {
            Ok(report) => {
                if let Some(sink) = report_sink {
                    match serde_json::to_vec(&report) {
                        Ok(bytes) if sink.write_report(&bytes).is_ok() => {}
                        _ => {
                            port.release_lock(&snap.repo_root);
                            return ExitCode(7);
                        }
                    }
                }
                if report.aborted { ExitCode(1) } else { ExitCode(0) }
            }
            Err(_) => ExitCode(1),
        };
        port.release_lock(&snap.repo_root);
        return code;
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
