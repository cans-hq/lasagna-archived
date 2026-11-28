
use std::path::PathBuf;
use std::process::Command;

fn binary() -> Command {
    Command::new(env!("CARGO_BIN_EXE_lasagna"))
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("repo root")
}

#[test]
fn unknown_subcommand_exits_usage() {
    let out = binary().arg("definitely-not-a-subcommand").output().expect("spawn lasagna");
    let code = out.status.code().unwrap_or(-1);
    assert_eq!(code, 1, "unknown subcommand must exit 1 (usage), got {code}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("lasagna"), "stderr carries the lasagna prefix: {stderr}");
}

#[test]
fn no_args_exits_usage_with_hint() {
    let out = binary().output().expect("spawn lasagna");
    let code = out.status.code().unwrap_or(-1);
    assert_eq!(code, 2, "bare invocation must exit 2 (missing subcommand), got {code}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Usage:"), "bare invocation prints the usage block: {stderr}");
    assert!(stderr.contains("check"), "usage lists the check command: {stderr}");
}

#[test]
fn plugin_command_retired() {
    // codegendrop: the codegen verb and the `x` dispatch stub retired with
    // the codegen-idl / plugin-registry crates; every retired surface must
    // fail as usage (exit 1), never silently no-op. `lasagna plugin` itself
    // is wired again (p3stab A4-T4: list|doctor|fetch|add|update|remove) —
    // only the still-retired verbs stay pinned here.
    let retired: [&[&str]; 2] = [
        &["contract", "codegen", "kernel-ir"],
        &["x", "scaffold"],
    ];
    for args in retired {
        let out = binary()
            .current_dir(repo_root())
            .args(args)
            .output()
            .expect("spawn lasagna with a retired command");
        let code = out.status.code().unwrap_or(-1);
        assert_eq!(code, 1, "{args:?} must exit 1 as retired usage, got {code}");
    }
}

#[test]
fn plugin_list_and_doctor_are_wired() {
    // p3stab A4-T4: `lasagna plugin list|doctor` runs against the self-host
    // control plane — built-ins list as statically linked and the doctor is
    // green (no plugin ledger on this lockfile, so no pin faults).
    let (code, stdout, stderr) = run_repo(&["plugin", "list"]);
    assert_eq!(code, 0, "plugin list must exit 0: {stderr}");
    assert!(
        stdout.contains("lang-rust") && stdout.contains("builtin"),
        "plugin list names the built-ins: {stdout}"
    );
    let (code, _stdout, stderr) = run_repo(&["plugin", "doctor"]);
    assert_eq!(code, 0, "plugin doctor must exit 0 on the self-host repo: {stderr}");
}

#[test]
fn plugin_remote_verb_enforces_offline_pins() {
    // p3stab A4-T4: the remote verbs refuse networked mutation offline
    // (Exit 7), and a floating `--source` / zero `--sha256` is a pin fault
    // (Exit 7) reported before the refusal.
    let (code, _stdout, stderr) = run_repo(&["plugin", "fetch", "--source", "github:org/repo"]);
    assert_eq!(code, 7, "floating source must exit 7: {stderr}");
    assert!(
        stderr.contains("floating") || stderr.contains("immutable"),
        "floating source fault names the pin rule: {stderr}"
    );
    let (code, _stdout, stderr) = run_repo(&[
        "plugin", "add", "probe",
        "--source", "github:org/repo#0000000000000000000000000000000000000000",
    ]);
    assert_eq!(code, 7, "add without --sha256 must exit 7: {stderr}");
}

fn run_repo(args: &[&str]) -> (i32, String, String) {
    let out = binary()
        .current_dir(repo_root())
        .args(args)
        .output()
        .expect("spawn lasagna");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn self_host_check_is_green() {
    let out = binary()
        .current_dir(repo_root())
        .arg("check")
        .env("LASAGNA_RES", "min")
        .output()
        .expect("spawn lasagna check");
    let code = out.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        code, 0,
        "self-host check must be green; stdout tail: {}stderr tail: {}",
        stdout.lines().rev().take(5).collect::<Vec<_>>().join(" | "),
        stderr.lines().rev().take(5).collect::<Vec<_>>().join(" | ")
    );
    assert!(
        stdout.contains("EXIT 0") || stderr.contains("EXIT 0"),
        "self-host run ends with the deterministic footer"
    );
}
