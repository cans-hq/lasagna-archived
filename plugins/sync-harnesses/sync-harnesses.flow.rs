use std::path::{Path, PathBuf};

use plugin_abi::idl::hooks::RepoMapSummary;

use crate::core::{fence_render, targets};
use crate::ports::HarnessTargetPort;

pub fn target_files(root: &Path, port: &dyn HarnessTargetPort) -> Vec<PathBuf> {
    let sync = port.read_sync_config(root);
    let candidates = targets::resolve_targets(root, sync.as_ref());
    port.probe_existing_targets(root, &candidates)
}

pub fn render_fence(map: &RepoMapSummary) -> String {
    fence_render::render_summary_fence(map)
}

pub fn inject_fence(existing: &str, fence_body: &str) -> String {
    targets::inject_fenced_content(existing, fence_body)
}

pub fn render_repo_map(map: &RepoMapSummary) -> String {
    fence_render::render_repo_map_markdown(map)
}
