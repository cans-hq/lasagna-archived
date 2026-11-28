//! Real-binary E2E invariants (WO-3.3.5, part 2): phase_overrides union
//! merge, SARIF taxonomy emission, L0 control-file lock verification.
mod harness;

use harness::*;

/// p3 Agent 4 D3: `docs/examples/lasagna.yaml` parses cleanly under the
/// strict `ResolvedGlobalConfig` schema (`deny_unknown_fields` + strict
/// YAML) — the retired keys (`plugins.index_cache`, `plugins.remote`,
/// `codegen-idl`, `topology.exemptions.codegen`) are gone.
/// p3 finish: the sdd-5 preset owns the phase matrix (lasagna.yaml is
/// preset-driven, `phase_overrides: {}`); the former kernel-ir contract
/// assertions on quarantine floors, the mount ladder and P3 test globs
/// live here because only the app layer can bind the lifecycle plugin
/// (kernel-ir cannot depend on plugins — DAG law).
#[test]
fn sdd5_preset_phase_matrix() {
    let raw = std::fs::read_to_string(repo_root().join("lasagna.yaml")).expect("repo lasagna.yaml");
    let cfg: kernel_ir::idl::config::ResolvedGlobalConfig =
        serde_yml::from_str(&raw).expect("lasagna.yaml parses");
    let cfg_value = serde_json::to_value(&cfg).expect("config serialize");
    let schema = plugin_abi::idl::hooks::LifecyclePlugin::describe(
        &plugin_lifecycle_sdd::LifecycleSddPlugin,
        &cfg_value,
    )
    .expect("sdd-5 preset describes");
    let phase = |id: &str| {
        schema
            .phases
            .iter()
            .find(|p| p.id.0 == id)
            .unwrap_or_else(|| panic!("preset must declare phase {id}"))
    };
    // Quarantine floors: P3/P4 forbid fake fallback and gate on their own
    // upstream phase.
    for (id, floor) in [("P3", "P3"), ("P4", "P4")] {
        let spec = phase(id);
        assert_eq!(
            spec.quarantine.min_upstream_phase,
            Some(kernel_ir::idl::lifecycle::PhaseId(floor.into())),
            "{id} quarantine floor"
        );
        assert!(!spec.quarantine.allow_fake_fallback, "{id} forbids fake fallback");
    }
    // Mount ladder is monotonic: Forbidden -> Forbidden -> DevFlagged ->
    // Staging -> Production, P4 CI strict and drops stage-0.
    use kernel_ir::idl::lifecycle::MountPolicy::*;
    let ladder = [
        (phase("P0").ci_plan.app_mount_policy, Forbidden),
        (phase("P1").ci_plan.app_mount_policy, Forbidden),
        (phase("P2").ci_plan.app_mount_policy, DevFlagged),
        (phase("P3").ci_plan.app_mount_policy, Staging),
        (phase("P4").ci_plan.app_mount_policy, Production),
    ];
    for (actual, expected) in ladder {
        assert_eq!(actual, expected, "app mount policy ladder");
    }
    assert!(phase("P4").ci_plan.strict, "P4 CI must be strict");
    assert!(!phase("P4").ci_plan.stages.contains(&0), "P4 drops stage-0");
    // P3 unlocks contract tests: stage-5 runs and the globs cover them.
    assert!(
        phase("P3").ci_plan.test_globs.iter().any(|g| g == "contracts/*/tests/**"),
        "P3 test globs unlock contract tests"
    );
    assert!(phase("P3").ci_plan.stages.contains(&5), "P3 CI includes stage-5 tests");
}

#[test]
fn docs_example_control_plane_parses_strictly() {
    let raw = std::fs::read_to_string(repo_root().join("docs/examples/lasagna.yaml"))
        .expect("docs/examples/lasagna.yaml must be readable");
    domain_pipeline::adapters::fs_snapshot::enforce_yaml_strict(&raw, "docs/examples/lasagna.yaml")
        .expect("example yaml must pass strict YAML rules");
    serde_yml::from_str::<kernel_ir::idl::config::ResolvedGlobalConfig>(&raw)
        .expect("example control plane must satisfy the ResolvedGlobalConfig schema");
}

/// p3 Agent 4 D2 (URI validation parity): the strict local pin grammar
/// rejects empty, rooted and parent-escaping `local:` sources exactly
/// like the MCP reader — a floating pin faults the lockfile parse.
#[test]
fn local_lockfile_pin_grammar_is_strict() {
    let fixture = Fixture::new();
    let lock = fixture.root().join("lasagna.lock");
    let base = std::fs::read_to_string(&lock).expect("lock");
    for floating in ["local:../../plugins/probe", "local:/abs/path", "local:"] {
        let bad = format!(
            "{base}\nplugins:\n  probe-plugin:\n    source: \"{floating}\"\n    sha256: \"{}\"\n",
            "a".repeat(64)
        );
        std::fs::write(&lock, bad).expect("write floating ledger");
        fixture.commit_all();
        let (code, _stdout, stderr) = fixture.run(&["plugin", "list"]);
        assert_ne!(
            code, 0,
            "floating local pin `{floating}` must fault the lockfile parse: {stderr}"
        );
        assert!(
            stderr.contains("floating") || stderr.contains("unparsable"),
            "the fault names the pin grammar: {stderr}"
        );
    }
}
/// `merged_phase_spec` union semantics, preset-only form (p3stab A4-T5):
/// root `lasagna.yaml` carries `phase_overrides: {}`, so the sdd-5 preset's
/// P3 rules are authoritative directly — a P3 stub core still fires
/// `zero-stubs` without any override to merge on top.
#[test]
fn preset_rules_stay_active_without_overrides() {
    let fixture = Fixture::new();
    fixture.write_unit("merge-probe", "P3", "pub fn later() -> i32 {\n    todo!()\n}\n");
    fixture.commit_all();
    let (code, stdout, stderr) = fixture.run(&["check", "--scope", "global"]);
    let output = format!("{stdout}{stderr}");
    // `rule-dag-purity/zero-stubs` is a purity violation (ARCH §9.3:
    // exit 3), and `lifecycle-sdd/phase-incomplete` (exit 2) rides under
    // it — the precedence ladder keeps 3 on top.
    assert_eq!(code, 3, "preset P3 stub gate active (exit 3, purity precedence): {output}");
    assert!(
        output.contains("stub sentinel") || output.contains("zero-stubs"),
        "the preset's P3 rules are reported: {output}"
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

/// The lockfile plugin ledger is wired again (p3stab A4-T4): a valid
/// `plugins:` entry parses into locked state (check stays green), while a
/// malformed entry (bad sha256 pin) still fails the strict parse loudly.
/// p3 Agent 4 D2: the local pin grammar is strict in BOTH apps (parity
/// with mcp-server.wiring.rs) — repo-relative paths only, `..` escapes
/// are floating/unparsable.
#[test]
fn lockfile_plugin_ledger_parses_and_faults() {
    let fixture = Fixture::new();
    let lock = fixture.root().join("lasagna.lock");
    let base = std::fs::read_to_string(&lock).expect("lock");
    let with_ledger = format!(
        "{base}\nplugins:\n  probe-plugin:\n    source: \"local:plugins/probe\"\n    sha256: \"{}\"\n    hooks:\n      - RulePlugin\n",
        "a".repeat(64)
    );
    std::fs::write(&lock, with_ledger).expect("write ledger lock");
    fixture.commit_all();
    let (code, _stdout, stderr) = fixture.run(&["check", "--strict"]);
    assert_eq!(code, 0, "valid plugins ledger must parse: {stderr}");
    let (code, _stdout, stderr) = fixture.run(&["plugin", "list"]);
    assert_eq!(code, 0, "plugin list reads the ledger: {stderr}");
    let (_, stdout, _stderr) = fixture.run(&["plugin", "list"]);
    assert!(stdout.contains("probe-plugin"), "ledger entry is listed: {stdout}");

    let bad = format!(
        "{base}\nplugins:\n  probe-plugin:\n    source: \"local:plugins/probe\"\n    sha256: \"not-hex\"\n"
    );
    std::fs::write(&lock, bad).expect("write malformed ledger");
    fixture.commit_all();
    let (code, _stdout, stderr) = fixture.run(&["check", "--strict"]);
    assert_ne!(code, 0, "malformed plugin entry must fail the parse: {stderr}");
}

/// `demote --restore` unlock (p3stab A4-T1): a target phase with no
/// recorded anchor is ANCHOR_MISSING (exit 2, lifecycle); a target phase
/// the manifest carries an anchor for proceeds past the restore gate (the
/// plan carries that phase's anchor SHA).
#[test]
fn demote_restore_anchor_gate() {
    let fixture = Fixture::new();
    fixture.write_unit("restore-probe", "P3", "pub fn pure() -> i32 {\n    7\n}\n");
    let manifest = fixture.root().join("plugins/restore-probe/manifest.yaml");
    let (code, _stdout, stderr) = fixture.run(&[
        "demote", "restore-probe", "P2", "--reason", "probe", "--restore",
    ]);
    let output = stderr.to_lowercase();
    assert_eq!(code, 2, "unanchored restore must exit 2 (lifecycle): {stderr}");
    assert!(
        output.contains("anchor_missing"),
        "the unanchored restore names ANCHOR_MISSING: {stderr}"
    );

    // Same unit, anchored target: the manifest records a P2 anchor, so the
    // restore request passes the gate (the planner carries the SHA on the
    // plan; any downstream exit is not an ANCHOR_MISSING refusal).
    let mut yaml = std::fs::read_to_string(&manifest).expect("manifest");
    yaml.push_str("phase_anchors:\n  P2: \"3450c8da7d4124852db86bd42a0a898811323223\"\n");
    std::fs::write(&manifest, yaml).expect("anchored manifest");
    fixture.commit_all();
    let (code, _stdout, stderr) = fixture.run(&[
        "demote", "restore-probe", "P2", "--reason", "probe", "--restore",
    ]);
    let output = stderr.to_lowercase();
    assert_ne!(
        output.contains("anchor_missing"),
        true,
        "anchored target proceeds past the restore gate: {stderr} (exit {code})"
    );
}
