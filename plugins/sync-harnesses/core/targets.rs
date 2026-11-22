use std::path::{Path, PathBuf};

pub fn default_targets(_root: &Path) -> Vec<PathBuf> {
    todo!("resolve default harness target file paths")
}

pub fn inject_fenced_content(_existing: &str, _fence_body: &str) -> String {
    todo!("replace content strictly between fence_begin and fence_end") // stub-until: P3
}
