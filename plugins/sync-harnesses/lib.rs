mod core;

use std::path::{Path, PathBuf};

use plugin_abi::idl::hooks::{RepoMapSummary, SyncPlugin};

pub struct SyncHarnessesPlugin;

impl SyncPlugin for SyncHarnessesPlugin {
    fn target_files(&self, _root: &Path) -> Vec<PathBuf> {
        todo!("resolve harness target files")
    }

    fn render_fence(&self, _map: &RepoMapSummary) -> String {
        todo!("render fenced summary block")
    }
}
