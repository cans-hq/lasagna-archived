//! Real-binary E2E invariants (WO-3.3.5, part 2): phase_overrides union
//! merge, SARIF taxonomy emission, L0 control-file lock verification.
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

/// L0 hard-control verification (codegendrop: the plugin-registry doctor
/// flow is unwired; the kernel lockfile-presence gate stays): a missing
/// `lasagna.lock` faults the run, and a readable one passes.
#[test]
fn l0_lockfile_presence_gate() {
    let fixture = Fixture::new();
    let (code, _stdout, stderr) = fixture.run(&["check", "--scope", "global"]);
    assert_eq!(code, 0, "clean lockfile run passes: {stderr}");
    std::fs::remove_file(fixture.root().join("lasagna.lock")).expect("remove lock");
    fixture.commit_all();
    let (code, _stdout, stderr) = fixture.run(&["check", "--scope", "global"]);
    assert_ne!(code, 0, "missing kernel lockfile faults the run: {stderr}");
    assert!(
        stderr.contains("lasagna.lock") || stderr.contains("lockfile"),
        "the L0 fault names the missing control file: {stderr}"
    );
}

/// The lockfile is presets-only now (codegendrop A1): a stale `plugins:`
/// ledger from the removed plugin registry must fail strict YAML parsing
/// honestly instead of being silently ignored.
#[test]
fn lockfile_rejects_the_removed_plugins_ledger() {
    let fixture = Fixture::new();
    let (code, _stdout, _stderr) = fixture.run(&["check", "--strict"]);
    assert_eq!(code, 0, "clean lockfile passes: strict check must be green");
    let lock = fixture.root().join("lasagna.lock");
    let patched = std::fs::read_to_string(&lock)
        .expect("lock")
        .replace("presets:", "plugins: {}\npresets:");
    std::fs::write(&lock, patched).expect("tamper lock");
    fixture.commit_all();
    let (code, _stdout, stderr) = fixture.run(&["check", "--strict"]);
    assert_ne!(code, 0, "stale plugins ledger must fail the parse: {stderr}");
}
