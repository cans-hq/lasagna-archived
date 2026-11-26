//! Delivery smoke suite (`apps/**` permitted at P3, ARCH §10.3 L5).
//!
//! Exercises the compiled `lasagna` binary end to end: usage surfaces that
//! need no workspace state, and the self-host check against the repository
//! itself (the ARCH §10.3 dogfood loop).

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
    // clap's missing-subcommand exit code is 2; the usage block must land
    // on stderr so agents never scrape prose to guess what broke.
    let out = binary().output().expect("spawn lasagna");
    let code = out.status.code().unwrap_or(-1);
    assert_eq!(code, 2, "bare invocation must exit 2 (missing subcommand), got {code}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Usage:"), "bare invocation prints the usage block: {stderr}");
    assert!(stderr.contains("check"), "usage lists the check command: {stderr}");
}

#[test]
fn offline_plugin_add_refused_honestly() {
    let out = binary()
        .current_dir(repo_root())
        .args(["plugin", "add", "some-remote-plugin"])
        .output()
        .expect("spawn lasagna plugin add");
    let code = out.status.code().unwrap_or(-1);
    assert_eq!(code, 7, "plugin add must refuse offline (exit 7), got {code}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("offline") || stderr.contains("network"),
        "refusal names the offline constraint: {stderr}"
    );
}

#[test]
fn self_host_check_is_green() {
    // ARCH §10.3: the kernel eats its own dogfood — the compiled binary
    // checks the repository itself and exits 0 with a pass footer.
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
