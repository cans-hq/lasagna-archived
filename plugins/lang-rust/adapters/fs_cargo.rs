use std::path::Path;

use crate::ports::RustWorkspacePort;

#[derive(Debug, Default)]
pub struct FsCargoAdapter;

fn package_name_of(manifest: &str) -> Option<String> {
    let mut in_package_table = false;
    for raw_line in manifest.lines() {
        let line = raw_line.trim();
        if let Some(header) = line.strip_prefix('[') {
            let header = header.strip_suffix(']').unwrap_or(header);
            in_package_table = header.trim() == "package";
            continue;
        }
        if !in_package_table || line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        if key.trim() == "name" {
            let trimmed = value.trim();
            let inner = trimmed.strip_prefix('"').unwrap_or(trimmed);
            let inner = inner.strip_suffix('"').unwrap_or(inner);
            return Some(inner.to_string());
        }
    }
    None
}

impl RustWorkspacePort for FsCargoAdapter {

    fn resolve_package_name(&self, unit_root: &Path) -> Option<String> {
        let manifest = std::fs::read_to_string(unit_root.join("Cargo.toml")).ok()?;
        package_name_of(&manifest)
    }

}
