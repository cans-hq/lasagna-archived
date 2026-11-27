//! Real-binary E2E invariants (WO-3.3.5, part 2): phase_overrides union
//! merge, SARIF taxonomy emission, plugin doctor lock verification.
mod harness;

use harness::*;
/// `merged_phase_spec` union semantics: a phase override whose `rules` list
/// carries only one rule must MERGE with (not overwrite) the preset defaults,
/// so `zero-stubs` still fires on P3 cores.
#[test]
fn phase_overrides_merge_union_keeps_default_rules() {
    let fixture = Fixture::new();
    let root = fixture.root();
    let yaml = std::fs::read_to_string(root.join("lasagna.yaml")).expect("yaml");
    let start_marker = "        - { rule_id: \"rule-dag-purity/zero-stubs\", target: \"flow/**|core/**|adapters/**|routes/**|workers/**|wiring/**\" }\n";
    let end_marker = "        - { rule_id: \"rule-topology/freeze-baseline\", target: \"**\" }\n";
    let start = yaml.find(start_marker).expect("P3 rules head");
    let end = yaml.find(end_marker).expect("P3 rules tail") + end_marker.len();
    let patched = format!(
        "{}        - {{ rule_id: \"rule-topology/rule-of-three-clones\", target: \"core/**\" }}\n{}",
        &yaml[..start],
        &yaml[end..]
    );
    std::fs::write(root.join("lasagna.yaml"), patched).expect("patch yaml");
    fixture.write_unit("merge-probe", "P3", "pub fn later() -> i32 {\n    todo!()\n}\n");
    fixture.commit_all();
    let (code, stdout, stderr) = fixture.run(&["check", "--scope", "global"]);
    let output = format!("{stdout}{stderr}");
    assert_eq!(code, 2, "union merge keeps the P3 stub gate active (exit 2): {output}");
    assert!(
        output.contains("stub sentinel") || output.contains("zero-stubs"),
        "the surviving default rule is reported: {output}"
    );
}

/// SARIF output carries the configured CWE/SOC2/ISO27001 taxonomies.
#[test]
fn sarif_output_carries_taxonomies() {
    let fixture = Fixture::new();
    fixture.commit_all();
    let report = fixture.0.path().join("sarif-out").join("check.sarif");
    std::fs::create_dir_all(report.parent().unwrap()).expect("report dir");
    let (code, _stdout, stderr) = fixture.run(&[
        "check", "--scope", "global", "--format", "sarif",
        "--output", &report.to_string_lossy(),
        "--allow-out-of-scope-write",
    ]);
    assert_eq!(code, 0, "clean repo sarif run exits 0: {stderr}");
    let sarif = std::fs::read_to_string(&report).expect("sarif file written");
    for taxonomy in ["CWE", "SOC2", "ISO27001"] {
        assert!(sarif.contains(taxonomy), "sarif emits the {taxonomy} taxonomy");
    }
}

/// `plugin doctor` verifies the lockfile/index (exit 0 clean; exit 7 on a
/// plugin pin without a verifiable artifact).
#[test]
fn plugin_doctor_verifies_lockfile() {
    let fixture = Fixture::new();
    let (code, _stdout, stderr) = fixture.run(&["plugin", "doctor"]);
    assert_eq!(code, 0, "clean lock doctor passes: {stderr}");
    let lock = fixture.root().join("lasagna.lock");
    let patched = std::fs::read_to_string(&lock)
        .expect("lock")
        .replace(
            "plugins: {}",
            "plugins:\n  bogus-plugin:\n    source: \"local:builtin/bogus-plugin\"\n    runtime: rust\n    sha256: \"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"\n    hooks: [RulePlugin]\n",
        );
    std::fs::write(&lock, patched).expect("tamper lock");
    fixture.commit_all();
    let (code, _stdout, stderr) = fixture.run(&["plugin", "doctor"]);
    assert_eq!(code, 7, "unverifiable plugin pin exits 7: {stderr}");
}
