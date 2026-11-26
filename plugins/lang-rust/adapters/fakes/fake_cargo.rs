//! Deterministic in-memory `RustWorkspacePort` fake mirroring the lasagna
//! workspace shape (two contract crates, two kernel domains, one plugin).
//! Zero filesystem IO — `quarantined_fakes` material for P4 harnesses.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::core::resolver::package_name_of;
use crate::ports::RustWorkspacePort;

const CANNED_MANIFESTS: &[(&str, &str)] = &[
    ("Cargo.toml", "[workspace]\nmembers = []\n"),
    (
        "contracts/kernel-ir/Cargo.toml",
        "[package]\nname = \"kernel-ir\"\n\n[lib]\npath = \"lib.rs\"\n",
    ),
    (
        "contracts/plugin-abi/Cargo.toml",
        "[package]\nname = \"plugin-abi\"\n\n[lib]\npath = \"lib.rs\"\n\n[dependencies]\nkernel-ir = { path = \"../kernel-ir\" }\n",
    ),
    (
        "domains/pipeline/Cargo.toml",
        "[package]\nname = \"domain-pipeline\"\n\n[dependencies]\nkernel-ir = { path = \"../../contracts/kernel-ir\" }\nplugin-abi = { path = \"../../contracts/plugin-abi\" }\n",
    ),
    (
        "domains/containment/Cargo.toml",
        "[package]\nname = \"domain-containment\"\n\n[dependencies]\nkernel-ir = { path = \"../../contracts/kernel-ir\" }\nplugin-abi = { path = \"../../contracts/plugin-abi\" }\n",
    ),
    (
        "plugins/lang-rust/Cargo.toml",
        "[package]\nname = \"plugin-lang-rust\"\n\n[dependencies]\nkernel-ir = { path = \"../../contracts/kernel-ir\" }\nplugin-abi = { path = \"../../contracts/plugin-abi\" }\n",
    ),
];

#[derive(Debug, Default)]
pub struct FakeCargoAdapter;

impl FakeCargoAdapter {
    fn package_index() -> BTreeMap<PathBuf, String> {
        CANNED_MANIFESTS
            .iter()
            .filter_map(|(path, body)| {
                package_name_of(body).map(|name| (PathBuf::from(*path), name))
            })
            .map(|(manifest, name)| (manifest.parent().unwrap_or(Path::new("")).to_path_buf(), name))
            .collect()
    }
}

impl RustWorkspacePort for FakeCargoAdapter {
    fn read_manifests(&self, _root: &Path) -> Result<Vec<(PathBuf, String)>, String> {
        Ok(CANNED_MANIFESTS
            .iter()
            .map(|(path, body)| (PathBuf::from(*path), body.to_string()))
            .collect())
    }

    fn resolve_package_name(&self, unit_root: &Path) -> Option<String> {
        let index = Self::package_index();
        index
            .iter()
            .find(|(dir, _)| unit_root == *dir || unit_root.ends_with(dir))
            .map(|(_, name)| name.clone())
    }
}
