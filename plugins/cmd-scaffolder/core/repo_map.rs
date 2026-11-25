use std::path::PathBuf;

use kernel_ir::idl::reports::InitReport;
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use plugin_abi::idl::hooks::{ExitCode, PluginErr};

pub fn render_repo_map(_snapshot: &WorkspaceSnapshot) -> String {
    todo!("render REPO_MAP.md markdown table from WorkspaceSnapshot") // stub-until: P3
}

pub fn build_init_report(_args: &[String], _snapshot: &WorkspaceSnapshot) -> Result<(InitReport, Vec<(PathBuf, String)>), PluginErr> {
    todo!("synthesize 2PC init writes and InitReport") // stub-until: P3
}

pub fn plan_scaffold(_args: &[String], _snapshot: &WorkspaceSnapshot) -> Result<Vec<(PathBuf, String)>, ExitCode> {
    todo!("build scaffold writes for domain/contract") // stub-until: P3
}

pub fn plan_domain_add(_args: &[String], _snapshot: &WorkspaceSnapshot) -> Result<Vec<(PathBuf, String)>, ExitCode> {
    todo!("build atomic P0 domain skeleton writes (manifest.yaml, AGENT.md, REPO_MAP.md)")
}

pub fn plan_contract_cmd(_args: &[String], _snapshot: &WorkspaceSnapshot) -> Result<Vec<(PathBuf, String)>, ExitCode> {
    todo!("build contract add/extract writes respecting workspace.mode")
}

pub fn plan_preset_cmd(_args: &[String], _snapshot: &WorkspaceSnapshot) -> Result<Vec<(PathBuf, String)>, ExitCode> {
    todo!("build preset add/update/validate writes")
}
