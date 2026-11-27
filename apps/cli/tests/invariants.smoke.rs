//! Real-binary E2E invariants (WO-3.3.5, part 1): CST-rule plumbing,
//! DomainGraph contract-edge normalization, namespace forbidden targets.
mod harness;

use harness::*;
/// L1/L2 empty-CST fix: CST-capture rules execute post-`collect_cst_modules`
/// and fire on real parsed code (a banned untyped escape hatch in a P3 core).
#[test]
fn cst_rules_fire_on_parsed_code() {
    let fixture = Fixture::new();
    fixture.write_unit(
        "sample-guard",
        "P3",
        "pub fn read_config() -> String {\n    std::fs::read_to_string(\"/tmp/config.toml\").unwrap_or_default()\n}\n",
    );
    fixture.commit_all();
    let (code, stdout, stderr) = fixture.run(&["check", "--scope", "global"]);
    let output = format!("{stdout}{stderr}");
    assert_eq!(code, 3, "impure core call must fail the gate (exit 3): {output}");
    assert!(
        output.contains("pure-only") || output.contains("std::fs"),
        "the CST purity rule names the impure call: {output}"
    );
    let _ = &fixture;
}

/// DomainGraph contract-edge normalization (contracts.<id>): a consumer pin
/// matching the live ABI is green; a tampered pin trips ABI_PIN_MISMATCH
/// naming the normalized contract id.
#[test]
fn contract_edges_normalize_and_pin_drift_fires() {
    let fixture = Fixture::new();
    let pin = kernel_ir_pin_from_repo();
    let root = fixture.root();
    // Copy the live kernel-ir contract unit so the consumer pin resolves
    // against the real (blake3 idl+tests) ABI hash.
    let src_contract = repo_root().join("contracts/kernel-ir");
    let dst_contract = root.join("contracts").join("kernel-ir");
    std::fs::create_dir_all(&dst_contract).expect("contract dir");
    for entry in walk_contract_files(&src_contract) {
        let target = dst_contract.join(&entry.0);
        std::fs::create_dir_all(target.parent().unwrap()).expect("contract subdirs");
        std::fs::write(target, entry.1).expect("contract file");
    }
    // Publish the copied contract so the consumer passes the
    // require-behavioral-contract-pass published-anchor gate.
    let contract_manifest = dst_contract.join("manifest.yaml");
    let manifest_text = std::fs::read_to_string(&contract_manifest).expect("contract manifest");
    std::fs::write(
        &contract_manifest,
        manifest_text.replace("phase: P3", "phase: P3\npublished_anchor: \"fixture\""),
    )
    .expect("stamp published_anchor");
    let unit = root.join("plugins").join("pinned-consumer");
    std::fs::create_dir_all(unit.join("core")).expect("unit dirs");
    std::fs::write(unit.join("core").join("guard.rs"), "pub fn pure() -> i32 {\n    7\n}\n").expect("core file");
    std::fs::write(
        unit.join("manifest.yaml"),
        format!(
            "id: pinned-consumer\nkind: plugin\nlanguage: rust\ncontract_mode: consumer\nreachability:\n  discovery: static\nallowed_layers: [flow, core, ports, adapters, assets, tests]\nlayout: {{ flow: flat, core: dir, ports: flat, adapters: dir, assets: dir, tests: dir }}\nphase: P3\nowns: []\ndepends_on:\n  - {{ contract_id: contracts.kernel-ir, pinned_abi_hash: \"{pin}\" }}\nquarantined_fakes: {{}}\n"
        ),
    )
    .expect("manifest");
    fixture.commit_all();
    let (code, stdout, stderr) = fixture.run(&["check", "--scope", "global"]);
    let output = format!("{stdout}{stderr}");
    assert!(
        !(output.contains("ABI_PIN_MISMATCH") && output.contains("pinned-consumer")),
        "matching pin must not fire a mismatch for the consumer: {output}"
    );
    // Tamper the pin: the contract edge resolves and the drift fires.
    let tampered = pin.replace(&pin[..8], "deadbeef");
    std::fs::write(
        unit.join("manifest.yaml"),
        format!(
            "id: pinned-consumer\nkind: plugin\nlanguage: rust\ncontract_mode: consumer\nreachability:\n  discovery: static\nallowed_layers: [flow, core, ports, adapters, assets, tests]\nlayout: {{ flow: flat, core: dir, ports: flat, adapters: dir, assets: dir, tests: dir }}\nphase: P3\nowns: []\ndepends_on:\n  - {{ contract_id: contracts.kernel-ir, pinned_abi_hash: \"{tampered}\" }}\nquarantined_fakes: {{}}\n"
        ),
    )
    .expect("manifest tamper");
    let (code, stdout, stderr) = fixture.run(&["check", "--scope", "global"]);
    let output = format!("{stdout}{stderr}");
    assert_eq!(code, 2, "ABI pin drift is a lifecycle violation (exit 2): {output}");
    assert!(
        output.contains("abi-pin-mismatch") && output.contains("contracts.kernel-ir"),
        "mismatch names the normalized contract node: {output}"
    );
}

/// `namespaces.forbidden_targets` (`source`, `pattern`, `severity: error`)
/// fires on declared file paths.
#[test]
fn forbidden_targets_fire() {
    let fixture = Fixture::new();
    let root = fixture.root();
    let yaml = std::fs::read_to_string(root.join("lasagna.yaml")).expect("yaml");
    let anchor = "  forbidden_targets:";
    assert!(yaml.contains(anchor), "fixture yaml declares forbidden_targets");
    let patched = yaml.replace(
        anchor,
        &format!(
            "{anchor}\n    - {{ source: \"plugins/probe-unit/**\", pattern: \"**/adapters/fakes/**\", severity: error }}"
        ),
    );
    std::fs::write(root.join("lasagna.yaml"), patched).expect("patch yaml");
    fixture.write_unit(
        "probe-unit",
        "P3",
        "pub fn fold(limit: i32) -> i32 {\n    limit.saturating_add(1)\n}\n",
    );
    // The flow layer imports the fakes adapter: the flat flow file sits at
    // the unit root (flat_pattern), the fake lives under adapters/fakes/.
    std::fs::write(
        root.join("plugins").join("probe-unit").join("probe-unit.flow.rs"),
        "use crate::adapters::fakes::fake_store;\n\npub fn run(limit: i32) -> i32 {\n    let staged = fake_store::fake_fetch(limit);\n    staged.saturating_add(1)\n}\n",
    )
    .expect("flow file");
    let fakes = root.join("plugins").join("probe-unit").join("adapters").join("fakes");
    std::fs::create_dir_all(&fakes).expect("fakes dir");
    std::fs::write(
        fakes.join("fake_store.rs"),
        "pub fn fake_fetch(limit: i32) -> i32 {\n    limit.saturating_add(1)\n}\n",
    )
    .expect("forbidden file");
    fixture.commit_all();
    let (code, stdout, stderr) = fixture.run(&["check", "--scope", "global"]);
    let output = format!("{stdout}{stderr}");
    assert_eq!(code, 1, "error-severity forbidden target exits 1: {output}");
    assert!(
        output.contains("FORBIDDEN_TARGET") || output.contains("forbidden-targets"),
        "diagnostic names the forbidden target: {output}"
    );
}

