#[path = "mcp-server.wiring.rs"]
mod wiring;

use std::process::ExitCode;

fn main() -> ExitCode {
    let tools = wiring::list_tool_names();
    eprintln!("lasagna-mcp stdio transport pending P3 ({} tools registered)", tools.len());
    ExitCode::from(7)
}
