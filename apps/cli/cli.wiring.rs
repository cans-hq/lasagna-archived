use std::path::Path;
use std::process::ExitCode;
use kernel_ir::idl::telemetry::ExecutionScope;

#[allow(clippy::too_many_arguments)]
pub fn run_check_command(
    _root: &Path, _scope: ExecutionScope, _fail_fast: bool, _strict: bool, _base_ref: Option<String>,
    _tokens: bool, _prune_baseline: bool, _prune_reason: Option<String>, _no_sync: bool, _frozen: bool,
    _all: bool, _units_page: u32, _cli_format: Option<&str>, _output_path: Option<&str>,
    _allow_out_of_scope: bool, _page: u32, _limit: Option<u32>,
) -> ExitCode {
    todo!("wire check command")
}

#[allow(clippy::too_many_arguments)]
pub fn run_sweep_command(
    _root: &Path, _scope: ExecutionScope, _restore: Option<&str>, _force: bool, _reason: Option<&str>,
    _cli_format: Option<&str>, _output_path: Option<&str>, _allow_out_of_scope: bool,
) -> ExitCode {
    todo!("wire sweep command")
}

#[allow(clippy::too_many_arguments)]
pub fn run_promote_command(
    _root: &Path, _unit_id: Option<&str>, _phase: Option<&str>, _wave: Option<&str>, _dry_run: bool,
    _sign: bool, _sig: Option<&str>, _cli_format: Option<&str>, _output_path: Option<&str>, _allow_out_of_scope: bool,
) -> ExitCode {
    todo!("wire promote command")
}

#[allow(clippy::too_many_arguments)]
pub fn run_demote_command(
    _root: &Path, _unit_id: &str, _phase: &str, _reason: &str, _soft: bool, _cascade: bool, _forced: bool,
    _sign: bool, _sig: Option<&str>, _cli_format: Option<&str>, _output_path: Option<&str>, _allow_out_of_scope: bool,
) -> ExitCode {
    todo!("wire demote command")
}

#[allow(clippy::too_many_arguments)]
pub fn run_ctx_command(
    _root: &Path, _unit: Option<&str>, _contracts_all: bool, _app: Option<&str>, _layer: Option<&str>, _tier: &str,
    _budget: bool, _cursor: Option<&str>, _cli_format: Option<&str>, _output_path: Option<&str>, _allow_out_of_scope: bool,
) -> ExitCode {
    todo!("wire ctx command")
}

pub fn run_init_command(
    _root: &Path, _args: &[String], _yes: bool, _is_tty: bool, _cli_format: Option<&str>,
    _output_path: Option<&str>, _allow_out_of_scope: bool,
) -> ExitCode {
    todo!("wire init command")
}

pub fn run_scaffold_command(
    _root: &Path, _args: &[String], _cli_format: Option<&str>, _output_path: Option<&str>, _allow_out_of_scope: bool,
) -> ExitCode {
    todo!("wire scaffold command")
}

pub fn run_domain_command(
    _root: &Path, _args: &[String], _cli_format: Option<&str>, _output_path: Option<&str>, _allow_out_of_scope: bool,
) -> ExitCode {
    todo!("wire domain add command")
}

pub fn run_preset_command(
    _root: &Path, _args: &[String], _cli_format: Option<&str>, _output_path: Option<&str>, _allow_out_of_scope: bool,
) -> ExitCode {
    todo!("wire preset command")
}

pub fn run_contract_command(
    _root: &Path, _args: &[String], _cli_format: Option<&str>, _output_path: Option<&str>, _allow_out_of_scope: bool,
) -> ExitCode {
    todo!("wire contract command")
}

pub fn run_plugin_command(
    _root: &Path, _args: &[String], _cli_format: Option<&str>, _output_path: Option<&str>, _allow_out_of_scope: bool,
) -> ExitCode {
    todo!("wire plugin command")
}

pub fn run_mcp_command(_stdio: bool, _sse: Option<&str>) -> ExitCode {
    todo!("wire mcp command")
}

pub fn run_external_command(_root: &Path, _args: &[String]) -> ExitCode {
    todo!("wire external cmd-* plugin command")
}
