use plugin_abi::idl::hooks::RepoMapSummary;

pub fn render_summary_fence(map: &RepoMapSummary) -> String {
    let begin = &map.config.containment.sync.fence_begin;
    let end = &map.config.containment.sync.fence_end;
    format!("{begin}\n- **Tracked Units:** {}\n{end}", map.units.len())
}
