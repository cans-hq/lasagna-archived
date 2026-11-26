use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::core::resolver::WorkspaceIndex;
use crate::ports::GoWorkspacePort;

const CANNED_MANIFESTS: &[(&str, &str)] = &[
    (
        "go.work",
        "go 1.22\n\nuse (\n\t./domains/pipeline\n\t./plugins/lang-go\n)\n",
    ),
    ("go.mod", "module lasagna.dev/root\n\ngo 1.22\n"),
    (
        "contracts/kernel-ir/go.mod",
        "module lasagna.dev/kernel-ir\n\ngo 1.22\n",
    ),
    (
        "contracts/plugin-abi/go.mod",
        "module lasagna.dev/plugin-abi\n\nrequire lasagna.dev/kernel-ir v0.1.0\n",
    ),
    (
        "domains/pipeline/go.mod",
        "module lasagna.dev/pipeline\n\nrequire (\n\tlasagna.dev/kernel-ir v0.1.0\n\tlasagna.dev/plugin-abi v0.2.0\n)\n",
    ),
    (
        "plugins/lang-go/go.mod",
        "module lasagna.dev/lang-go\n\nrequire (\n\tlasagna.dev/kernel-ir v0.1.0\n\tlasagna.dev/plugin-abi v0.2.0\n)\n\nreplace lasagna.dev/plugin-abi => ../../contracts/plugin-abi\n",
    ),
];

#[derive(Debug, Default)]
pub struct FakeGomodAdapter;

impl FakeGomodAdapter {
    fn module_index() -> BTreeMap<PathBuf, String> {
        CANNED_MANIFESTS
            .iter()
            .filter(|(path, _)| path.ends_with("go.mod"))
            .filter_map(|(path, body)| {
                let module = body
                    .lines()
                    .find_map(|line| line.strip_prefix("module "))?
                    .trim()
                    .to_string();
                let dir = PathBuf::from(*path)
                    .parent()
                    .unwrap_or(Path::new(""))
                    .to_path_buf();
                Some((dir, module))
            })
            .collect()
    }
}

impl GoWorkspacePort for FakeGomodAdapter {
    fn read_gomods(&self, _root: &Path) -> Result<Vec<(PathBuf, String)>, String> {
        Ok(CANNED_MANIFESTS
            .iter()
            .map(|(path, body)| (PathBuf::from(*path), body.to_string()))
            .collect())
    }
    fn has_gomod(&self, unit_root: &Path) -> bool {
        let dirs = Self::module_index();
        dirs.keys().any(|dir| unit_root == *dir || unit_root.ends_with(dir))
    }
    fn read_workspace_index(&self, _root: &Path) -> WorkspaceIndex {
        let unit_pairs: [(PathBuf, &str); 2] = [
            (PathBuf::from("domains/pipeline"), "pipeline"),
            (PathBuf::from("plugins/lang-go"), "lang-go"),
        ];
        let contract_pairs: [(PathBuf, &str); 2] = [
            (PathBuf::from("contracts/kernel-ir"), "contracts.kernel-ir"),
            (PathBuf::from("contracts/plugin-abi"), "contracts.plugin-abi"),
        ];
        let unit_ids: BTreeMap<PathBuf, String> = unit_pairs
            .iter()
            .map(|(path, id)| (path.clone(), (*id).to_string()))
            .collect();
        let contract_ids: BTreeMap<PathBuf, String> = contract_pairs
            .iter()
            .map(|(path, id)| (path.clone(), (*id).to_string()))
            .collect();
        WorkspaceIndex { unit_ids, contract_ids, external_roots: BTreeMap::new() }
    }
}
