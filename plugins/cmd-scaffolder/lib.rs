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

/// Canonical default control plane (`assets/lasagna.yaml.tmpl`) parsed
/// into the resolved config: the CLI's bootstrap `init` path assembles its
/// synthesized snapshot from this when the repo has no prior
/// `lasagna.yaml` (codegendrop Agent 4; ARCH §8.7 steps 1-3).
pub fn default_control_plane() -> Result<kernel_ir::idl::config::ResolvedGlobalConfig, String> {
    core::init_support::default_control_plane()
}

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
