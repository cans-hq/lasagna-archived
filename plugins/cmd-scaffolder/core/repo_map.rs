use std::path::PathBuf;

use kernel_ir::idl::telemetry::InitReport;
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use plugin_abi::idl::hooks::{ExitCode, PluginErr};

pub fn render_repo_map(_snapshot: &WorkspaceSnapshot) -> String {
    todo!("render REPO_MAP.md markdown table from WorkspaceSnapshot") // stub-until: P3
}

pub fn build_init_report(_args: &[String], _snapshot: &WorkspaceSnapshot) -> Result<InitReport, PluginErr> {
    todo!("run transactional 2PC init sequence and produce InitReport") // stub-until: P3
}

pub fn plan_scaffold(_args: &[String], _snapshot: &WorkspaceSnapshot) -> Result<Vec<(PathBuf, String)>, ExitCode> {
    todo!("build scaffold writes for domain/contract") // stub-until: P3
}
