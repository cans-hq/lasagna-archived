#[path = "cmd-scaffolder.flow.rs"]
mod flow;
#[path = "cmd-scaffolder.ports.rs"]
mod ports;
mod core;
pub mod adapters;

use kernel_ir::idl::telemetry::ExecutionScope;
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use plugin_abi::idl::hooks::{CommandPlugin, CommandSpec, ExitCode, ReportSink};

pub struct CmdScaffolderPlugin;

impl CommandPlugin for CmdScaffolderPlugin {
    fn spec(&self) -> CommandSpec { flow::spec() }
    fn run(
        &self,
        args: &[String],
        snapshot: Option<&WorkspaceSnapshot>,
        scope: Option<ExecutionScope>,
        report_sink: Option<&dyn ReportSink>,
    ) -> ExitCode {
        flow::run_scaffold(args, snapshot, scope, report_sink, &adapters::fs_scaffolder::FsScaffolderAdapter::default())
    }
}
