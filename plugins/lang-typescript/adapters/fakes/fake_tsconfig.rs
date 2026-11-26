use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::core::resolver::WorkspaceIndex;
use crate::ports::TsWorkspacePort;

const CANNED_MANIFESTS: &[(&str, &str)] = &[
    (
        "package.json",
        "{\n  \"name\": \"lasagna-fixture\",\n  \"private\": true,\n  \"featureFlags\": [\"FEATURE_BILLING\", \"lasagna-telemetry\"]\n}\n",
    ),
    (
        "contracts/ts-ir/package.json",
        "{\n  \"name\": \"@fixture/ts-ir\",\n  \"version\": \"0.1.0\",\n  \"dependencies\": { \"serde-json\": \"1.0.133\" }\n}\n",
    ),
    (
        "contracts/ts-ir/tsconfig.json",
        "{\n  \"compilerOptions\": { \"baseUrl\": \".\", \"strict\": true }\n}\n",
    ),
    (
        "domains/billing/package.json",
        "{\n  \"name\": \"@fixture/billing\",\n  \"version\": \"0.1.0\",\n  \"imports\": { \"#util\": \"./src/shared/util.ts\" }\n}\n",
    ),
    (
        "domains/billing/tsconfig.json",
        "{\n  \"compilerOptions\": {\n    \"baseUrl\": \".\",\n    \"paths\": { \"@billing/*\": [\"src/*\"] }\n  }\n}\n",
    ),
    (
        "plugins/lang-typescript/package.json",
        "{\n  \"name\": \"@fixture/lang-typescript\",\n  \"version\": \"0.1.0\",\n  \"dependencies\": { \"@fixture/ts-ir\": \"workspace:*\" }\n}\n",
    ),
    (
        "plugins/lang-typescript/tsconfig.json",
        "{\n  \"compilerOptions\": {\n    \"baseUrl\": \".\",\n    \"paths\": { \"@billing/*\": [\"../../domains/billing/src/*\"] }\n  }\n}\n",
    ),
];

#[derive(Debug, Default)]
pub struct FakeTsconfigAdapter;

impl TsWorkspacePort for FakeTsconfigAdapter {
    fn read_tsconfigs(&self, _root: &Path) -> Result<Vec<(PathBuf, String)>, String> {
        Ok(CANNED_MANIFESTS
            .iter()
            .map(|(path, body)| (PathBuf::from(*path), body.to_string()))
            .collect())
    }
    fn has_tsconfig(&self, unit_root: &Path) -> bool {
        CANNED_MANIFESTS.iter().any(|(path, _)| {
            path.ends_with("tsconfig.json") && Path::new(path).parent() == Some(unit_root)
        })
    }
    fn read_workspace_index(&self, _root: &Path) -> WorkspaceIndex {
        let unit_pairs: [(PathBuf, &str); 2] = [
            (PathBuf::from("domains/billing"), "billing"),
            (PathBuf::from("plugins/lang-typescript"), "lang-typescript"),
        ];
        let contract_pairs: [(PathBuf, &str); 1] =
            [(PathBuf::from("contracts/ts-ir"), "contracts.ts-ir")];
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
