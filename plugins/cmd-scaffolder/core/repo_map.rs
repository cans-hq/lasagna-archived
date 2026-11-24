use kernel_ir::idl::workspace::WorkspaceSnapshot;
use plugin_abi::idl::hooks::ExitCode;

pub fn render_repo_map(_snapshot: &WorkspaceSnapshot) -> String {
    todo!("render REPO_MAP.md markdown table from WorkspaceSnapshot") // stub-until: P3
}

pub fn execute_scaffold(_args: &[String], _snapshot: &WorkspaceSnapshot) -> ExitCode {
    todo!("dispatch init/domain/contract scaffolding") // stub-until: P3
}
