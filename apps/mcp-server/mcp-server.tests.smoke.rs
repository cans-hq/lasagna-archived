#[path = "mcp-server.wiring.rs"]
mod wiring;

#[test]
fn exposes_six_canonical_mcp_tools() {
    assert_eq!(wiring::list_tool_names().len(), 6);
}
