use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::core::resolver::WorkspaceIndex;
use crate::ports::PyWorkspacePort;

const CANNED_PYPROJECTS: &[(&str, &str)] = &[
    ("pyproject.toml", "[tool.poetry]\nname = \"workspace-root\"\n"),
    (
        "contracts/kernel-ir/pyproject.toml",
        "[project]\nname = \"kernel-ir\"\n",
    ),
    (
        "contracts/plugin-abi/pyproject.toml",
        "[project]\nname = \"plugin-abi\"\n",
    ),
    (
        "domains/pipeline/pyproject.toml",
        "[project]\nname = \"domain-pipeline\"\ndependencies = [\n    \"kernel-ir\",\n    \"plugin-abi>=1.0\",\n]\n",
    ),
    (
        "domains/containment/pyproject.toml",
        "[project]\nname = \"domain-containment\"\ndependencies = [\"kernel-ir==1.0.0\", \"plugin-abi==1.0.0\"]\n\n[project.optional-dependencies]\ntest = [\"pytest>=7.0\"]\n",
    ),
    (
        "plugins/lang-python/pyproject.toml",
        "[project]\nname = \"plugin-lang-python\"\ndependencies = [\"kernel-ir==1.0.0\", \"plugin-abi==1.0.0\"]\n\n[tool.poetry.dependencies]\npython = \"^3.11\"\n",
    ),
];

#[derive(Debug, Default)]
pub struct FakePyprojectAdapter;

impl FakePyprojectAdapter {
    fn fixture_dirs() -> Vec<PathBuf> {
        CANNED_PYPROJECTS
            .iter()
            .map(|(path, _)| PathBuf::from(path).parent().unwrap_or(Path::new("")).to_path_buf())
            .filter(|dir| !dir.as_os_str().is_empty())
            .collect()
    }
}

impl PyWorkspacePort for FakePyprojectAdapter {
    fn read_pyprojects(&self, _root: &Path) -> Result<Vec<(PathBuf, String)>, String> {
        Ok(CANNED_PYPROJECTS
            .iter()
            .map(|(path, body)| (PathBuf::from(*path), body.to_string()))
            .collect())
    }
    fn has_pyproject(&self, unit_root: &Path) -> bool {
        Self::fixture_dirs()
            .iter()
            .any(|dir| unit_root == dir || unit_root.ends_with(dir))
    }
    fn read_workspace_index(&self, _root: &Path) -> WorkspaceIndex {
        WorkspaceIndex {
            unit_ids: BTreeMap::from([
                (PathBuf::from("domains/pipeline"), "pipeline".to_string()),
                (PathBuf::from("domains/containment"), "containment".to_string()),
                (PathBuf::from("plugins/lang-python"), "lang-python".to_string()),
            ]),
            contract_ids: BTreeMap::from([
                (PathBuf::from("contracts/kernel-ir"), "contracts.kernel-ir".to_string()),
                (PathBuf::from("contracts/plugin-abi"), "contracts.plugin-abi".to_string()),
            ]),
            external_roots: BTreeMap::new(),
        }
    }
}
