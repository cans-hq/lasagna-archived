pub const MCP_TOOLS: &[&str] = &[
    "lasagna_ctx",
    "lasagna_check",
    "lasagna_promote",
    "lasagna_sweep",
    "lasagna_contract_diff",
    "lasagna_contract_pin",
];

pub fn list_tool_names() -> &'static [&'static str] {
    MCP_TOOLS
}
