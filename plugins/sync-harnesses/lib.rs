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
    fn inject_fence(&self, existing: &str, fence_body: &str) -> String {
        flow::inject_fence(existing, fence_body)
    }
    fn render_repo_map(&self, map: &RepoMapSummary) -> String { flow::render_repo_map(map) }
}
