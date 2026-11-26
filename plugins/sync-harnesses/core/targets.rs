use std::path::{Path, PathBuf};

use kernel_ir::idl::config::SyncConfig;

pub const FENCE_BEGIN: &str = "<!-- lasagna:begin -->";
pub const FENCE_END: &str = "<!-- lasagna:end -->";

pub fn default_targets(root: &Path) -> Vec<PathBuf> {
    vec![root.join("AGENTS.md")]
}

pub fn resolve_targets(root: &Path, sync: Option<&SyncConfig>) -> Vec<PathBuf> {
    let Some(sync) = sync else {
        return default_targets(root);
    };
    if sync.targets.is_empty() {
        return default_targets(root);
    }
    sync.targets.iter().map(|target| root.join(&target.file)).collect()
}

pub fn fence_markers(sync: Option<&SyncConfig>) -> (String, String) {
    match sync {
        Some(sync) => (sync.fence_begin.clone(), sync.fence_end.clone()),
        None => (FENCE_BEGIN.to_string(), FENCE_END.to_string()),
    }
}

pub fn inject_fenced_content(existing: &str, fence_body: &str) -> String {
    let (begin, end) = fence_markers(None);
    inject_with_markers(existing, fence_body, &begin, &end)
}

pub fn inject_with_markers(existing: &str, fence_body: &str, begin: &str, end: &str) -> String {
    match (existing.find(begin), existing.find(end)) {
        (Some(b), Some(e)) if e > b => {
            let head = &existing[..b + begin.len()];
            let tail = &existing[e..];
            format!("{head}\n{fence_body}\n{tail}")
        }
        _ => {
            let mut out = existing.trim_end().to_string();
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&format!("\n{begin}\n{fence_body}\n{end}\n"));
            out
        }
    }
}
