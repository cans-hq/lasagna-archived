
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
    // codegendrop: the plugin registry crate is unwired from the app —
    // `lasagna plugin ...` is no longer a subcommand. The external-
    // subcommand catch-all owns unknown verbs, so the refusal surfaces as
    // the usage error (`unknown command`, EXIT 1) instead of clap's
    // exit-2 subcommand error.
    // The codegen verb and the `x` dispatch stub retired with the
    // codegen-idl / plugin-registry crates; every retired surface must
    // fail as usage (exit 1), never silently no-op.
    let retired: [&[&str]; 3] = [
        &["plugin", "doctor"],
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
