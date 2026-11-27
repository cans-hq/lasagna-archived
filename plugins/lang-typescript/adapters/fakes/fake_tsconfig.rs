use std::path::Path;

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

    fn has_tsconfig(&self, unit_root: &Path) -> bool {
        CANNED_MANIFESTS.iter().any(|(path, _)| {
            path.ends_with("tsconfig.json") && Path::new(path).parent() == Some(unit_root)
        })
    }

}
