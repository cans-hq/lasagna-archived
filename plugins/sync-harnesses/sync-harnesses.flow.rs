use std::path::{Path, PathBuf};

use plugin_abi::idl::hooks::RepoMapSummary;

use crate::core::{fence_render, targets};
use crate::ports::HarnessTargetPort;

pub fn target_files(root: &Path, port: &dyn HarnessTargetPort) -> Vec<PathBuf> {
    let candidates = targets::default_targets(root);
    port.probe_existing_targets(root, &candidates)
}

pub fn render_fence(map: &RepoMapSummary) -> String {
    fence_render::render_summary_fence(map)
}
