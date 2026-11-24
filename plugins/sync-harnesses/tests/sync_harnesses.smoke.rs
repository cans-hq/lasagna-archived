use std::path::Path;

use plugin_abi::idl::hooks::SyncPlugin;
use plugin_sync_harnesses::SyncHarnessesPlugin;

#[test]
fn targets_include_root_agents_md() {
    let plugin = SyncHarnessesPlugin;
    let targets = plugin.target_files(Path::new("."));
    assert_eq!(targets, vec![Path::new("./AGENTS.md")]);
}
