use std::path::{Path, PathBuf};

pub const FENCE_BEGIN: &str = "<!-- lasagna:begin -->";
pub const FENCE_END: &str = "<!-- lasagna:end -->";

pub fn default_targets(root: &Path) -> Vec<PathBuf> {
    vec![root.join("AGENTS.md")]
}

pub fn inject_fenced_content(existing: &str, fence_body: &str) -> String {
    let begin = FENCE_BEGIN;
    let end = FENCE_END;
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
