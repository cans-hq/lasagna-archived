mod core;

use std::path::{Path, PathBuf};

use plugin_abi::idl::hooks::{RepoMapSummary, SyncPlugin};

pub struct SyncHarnessesPlugin;

impl SyncPlugin for SyncHarnessesPlugin {
    fn target_files(&self, root: &Path) -> Vec<PathBuf> {
        core::targets::default_targets(root)
    }

    fn render_fence(&self, map: &RepoMapSummary) -> String {
        core::fence_render::render_summary_fence(map)
    }
}
