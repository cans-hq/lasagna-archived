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

/// Raw default control-plane template text (the CLI bootstrap synthesis
/// applies the init flags to these bytes before writing `lasagna.yaml`).
pub fn default_control_plane_yaml() -> &'static str {
    core::init_support::default_control_plane_yaml()
}

/// p3stab A4-T2: parse the `lasagna init` topology flags off a raw argv
/// (`--unit-root`/`--allow`/`--legacy`/`--adopt`) so the CLI bootstrap path
/// can synthesize a flag-aware control plane with the same pure plan the
/// scaffolder core applies.
pub fn parse_init_flag_plan(argv: &[String]) -> Result<core::init_support::InitFlagPlan, String> {
    core::init_support::parse_init_flag_plan(argv)
        .map_err(|err| err.message)
}

/// p3stab A4-T2: splice the flag plan into control-plane YAML text (the
/// pure transform the scaffolder flow applies to the bootstrap synthesis).
/// p3 (WO Agent 2): structural transform via `serde_yml::Value`; a strict
/// parse fault surfaces the reason and passes the raw template through
/// untouched — never a partial line-level splice.
pub fn apply_init_flags_to_control_plane(
    raw: &str,
    plan: &core::init_support::InitFlagPlan,
) -> String {
    match core::init_support::apply_init_flags_structural(raw, plan) {
        Ok(plane) => plane,
        Err(err) => {
            eprintln!("lasagna: init flag synthesis left the control plane untouched: {err}");
            raw.to_string()
        }
    }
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
