#[path = "sync-harnesses.flow.rs"]
mod flow;
#[path = "sync-harnesses.ports.rs"]
mod ports;
mod core;
pub mod adapters;

use std::path::{Path, PathBuf};

use plugin_abi::idl::hooks::{RepoMapSummary, SyncPlugin};

pub struct SyncHarnessesPlugin;

impl SyncPlugin for SyncHarnessesPlugin {
    fn target_files(&self, root: &Path) -> Vec<PathBuf> {
        flow::target_files(root, &adapters::fs_targets::FsHarnessTargetAdapter)
    }
    fn render_fence(&self, map: &RepoMapSummary) -> String { flow::render_fence(map) }
}
