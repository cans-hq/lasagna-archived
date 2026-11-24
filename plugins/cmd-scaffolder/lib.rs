mod core;

use kernel_ir::idl::telemetry::ExecutionScope;
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use plugin_abi::idl::hooks::{CommandPlugin, CommandSpec, ExitCode, ReportSink};

pub struct CmdScaffolderPlugin;

impl CommandPlugin for CmdScaffolderPlugin {
    fn spec(&self) -> CommandSpec {
        CommandSpec {
            name: "scaffold".into(),
            about: "Generate LASAGNA units, contracts, and REPO_MAP.md".into(),
            plugin_id: "cmd-scaffolder".into(),
            supports_report: true,
            supports_scope: false,
        }
    }

    fn run(
        &self,
        args: &[String],
        snapshot: &WorkspaceSnapshot,
        _scope: Option<ExecutionScope>,
        _report_sink: Option<&dyn ReportSink>,
    ) -> ExitCode {
        if args.is_empty() {
            return ExitCode(1);
        }
        core::repo_map::execute_scaffold(args, snapshot)
    }
}
