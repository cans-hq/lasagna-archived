use std::path::PathBuf;

use kernel_ir::idl::config::{
    MaxDependents, ReportingConfig, ResolvedGlobalConfig, StateFooterSink, UnlimitedKeyword,
};
use kernel_ir::idl::workspace::{
    BaselineFile, DomainManifest, LockfileManifest, PluginIndex, UnitKind,
};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn parses_root_lasagna_yaml_and_lockfile() {
    let root = repo_root();

    let yaml = std::fs::read_to_string(root.join("lasagna.yaml")).expect("read lasagna.yaml");
    let cfg: ResolvedGlobalConfig = serde_yml::from_str(&yaml).expect("parse lasagna.yaml");
    assert_eq!(cfg.schema_version, 1);
    assert_eq!(cfg.reporting.state_footer, StateFooterSink::Auto);
    assert_eq!(
        cfg.contracts.modes["hub_and_spoke"].max_dependents,
        Some(MaxDependents::Unlimited(UnlimitedKeyword::Unlimited))
    );

    let lock = std::fs::read_to_string(root.join("lasagna.lock")).expect("read lasagna.lock");
    let lockfile: LockfileManifest = serde_yml::from_str(&lock).expect("parse lasagna.lock");
    assert_eq!(lockfile.schema_version, 1);
    assert!(lockfile.presets.contains_key("sdd-5"));
}

#[test]
fn parses_control_plane_state_and_contract_manifests() {
    let root = repo_root();

    let baseline = std::fs::read_to_string(root.join(".lasagna/baseline.json")).unwrap();
    let baseline: BaselineFile = serde_json::from_str(&baseline).unwrap();
    assert_eq!(baseline.schema_version, 1);

    let idx = std::fs::read_to_string(root.join(".lasagna/plugins.idx")).unwrap();
    let idx: PluginIndex = serde_json::from_str(&idx).unwrap();
    assert_eq!(idx.schema_version, 1);

    for rel in [
        "contracts/kernel-ir/manifest.yaml",
        "contracts/plugin-abi/manifest.yaml",
    ] {
        let raw = std::fs::read_to_string(root.join(rel)).unwrap();
        let m: DomainManifest = serde_yml::from_str(&raw).unwrap();
        assert_eq!(m.kind, Some(UnitKind::Contract));
        assert_eq!(m.phase.0, "P1");
    }

    for group in ["domains", "plugins", "apps", "platform", "frontend", "infra"] {
        for entry in std::fs::read_dir(root.join(group)).unwrap() {
            let manifest_path = entry.unwrap().path().join("manifest.yaml");
            let raw = std::fs::read_to_string(&manifest_path).unwrap();
            let _: DomainManifest = serde_yml::from_str(&raw)
                .unwrap_or_else(|e| panic!("failed {}: {e}", manifest_path.display()));
        }
    }
}

#[test]
fn reporting_config_rejects_none_footer_and_unknown_fields() {
    let bad_footer = r#"
output: null
output_dir: .lasagna/reports
filename_template: "r.{ext}"
atomic_write: true
create_parent_dirs: true
max_bytes: 1024
allow_out_of_scope: false
pagination:
  default_page_size: 50
  max_page_size: 500
  bypass_on_file_output: true
  bypass_for_sarif: true
state_footer: none
"#;
    assert!(serde_yml::from_str::<ReportingConfig>(bad_footer).is_err());

    let unknown_field = bad_footer.replace("state_footer: none", "state_footer: auto\nextra: 1");
    assert!(serde_yml::from_str::<ReportingConfig>(&unknown_field).is_err());
}
