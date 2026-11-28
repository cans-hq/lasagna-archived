// lasagna-ignore: ctx-bpe/token-budget (reason: scope/write guard flow: L0 hard locks + unit write-rule evaluation + output containment in one flow module; core/ split blocked until the P4 flow rework, until: P4, approved_by: p3-remediation)
use std::path::{Path, PathBuf};
use kernel_ir::idl::lifecycle::PhaseSpec;
use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, UnitScopeSpec};
use plugin_abi::idl::hooks::{DemotionPlan, TransitionPlan};
use crate::core::scope_guard::{
    evaluate_hard_locks, evaluate_scope_and_write_rules, evaluate_scope_and_write_rules_units,
    hard_lock_verdict, is_live_unit_target, normalize_lexical, path_starts_with_os,
    repo_map_digest_matches, repo_map_paths, HardLockVerdict,
};
use crate::core::template_gate::validate_filename_template;
use crate::ports::git_containment::{
    ContainmentFault, HardLockArtifactState, HardLockLedgerEntry, SignerVerifyPort, WorktreePort,
};
#[derive(Debug, Clone)]
pub enum ContainmentError {
    NotImplemented,
    HardLockTamper(PathBuf),
    ScopeViolation(PathBuf),
    InvalidFilenameTemplate(String),
    LiveSourceOutputTarget(PathBuf),
    DirtyTreeRequiresForce,
    GateBlocked(Vec<Diagnostic>),
    PromoteGateBlocked { plan: Box<TransitionPlan>, blockers: Vec<Diagnostic>, exit_code: u8 },
    PromoteSignatureDenied { plan: Box<TransitionPlan>, reason: String },
    DemoteGateBlocked { plan: Box<DemotionPlan>, blockers: Vec<Diagnostic>, exit_code: u8 },
    DemoteSignatureDenied { plan: Box<DemotionPlan>, reason: String },
    SignatureRequired(String),
    SignatureInvalid(String),
    GitFault(String),
    LockBusy,
}
impl From<ContainmentFault> for ContainmentError {
    fn from(err: ContainmentFault) -> Self {
        match err {
            ContainmentFault::NotImplemented => Self::NotImplemented,
            ContainmentFault::HardLockTamper(p) => Self::HardLockTamper(p),
            ContainmentFault::ScopeViolation(p) => Self::ScopeViolation(p),
            ContainmentFault::DirtyTreeRequiresForce => Self::DirtyTreeRequiresForce,
            ContainmentFault::GateBlocked(d) => Self::GateBlocked(d),
            ContainmentFault::SignatureRequired(reason) => Self::SignatureRequired(reason),
            ContainmentFault::SignatureInvalid(s) => Self::SignatureInvalid(s),
            ContainmentFault::GitFault(s) => Self::GitFault(s),
            ContainmentFault::LockBusy => Self::LockBusy,
        }
    }
}
pub struct ContainmentPorts<'a> {
    pub(crate) worktree: &'a dyn WorktreePort,
    pub(crate) signer: &'a dyn SignerVerifyPort,
}
impl<'a> ContainmentPorts<'a> {
    pub fn new(worktree: &'a dyn WorktreePort, signer: &'a dyn SignerVerifyPort) -> Self {
        Self { worktree, signer }
    }
}
fn expand_unit_specs(units: &[UnitScopeSpec]) -> Vec<UnitScopeSpec> {
    units
        .iter()
        .map(|u| {
            let mut spec = u.clone();
            let root_s = u.root_dir.to_string_lossy();
            let short_unit = u.root_dir.file_name().and_then(|s| s.to_str()).unwrap_or(&u.unit.0);
            for wr in &mut spec.phase.write_rules {
                wr.target = wr.target.replace("{unit_root}", &root_s).replace("{unit}", short_unit);
            }
            spec
        })
        .collect()
}
fn repo_relative_lexical(target: &Path, root: &Path) -> PathBuf {
    let norm_target = normalize_lexical(target);
    let norm_root = normalize_lexical(root);
    norm_target.strip_prefix(&norm_root).map(PathBuf::from).unwrap_or(norm_target)
}
pub fn check_out_of_scope_output(
    root: &Path,
    target: &Path,
    output_dir: &Path,
    hard_locks: &[String],
    live_unit_files: &[PathBuf],
    filename_template: &str,
    allow_out_of_scope: bool,
) -> Result<(), ContainmentError> {
    validate_filename_template(filename_template)
        .map_err(ContainmentError::InvalidFilenameTemplate)?;
    let rel_target = repo_relative_lexical(target, root);
    let rel_out = repo_relative_lexical(output_dir, root);
    let guarded_roots: Vec<PathBuf> =
        live_unit_files.iter().map(|f| repo_relative_lexical(f, root)).collect();
    if is_live_unit_target(&rel_target, &guarded_roots) {
        return Err(ContainmentError::LiveSourceOutputTarget(rel_target));
    }
    if hard_locks.iter().any(|l| {
        let prefix = normalize_lexical(Path::new(l.trim_end_matches("/**")));
        path_starts_with_os(&rel_target, &prefix)
    }) && !path_starts_with_os(&rel_target, &rel_out)
    {
        return Err(ContainmentError::HardLockTamper(rel_target));
    }
    if path_starts_with_os(&rel_target, &rel_out) || allow_out_of_scope {
        return Ok(());
    }
    Err(ContainmentError::ScopeViolation(rel_target))
}
/// Repo-map paths whose working-tree bytes match the kernel BLAKE3 stamp.
/// Only these paths are exempt from L6 scope/sweep treatment; a dirty repo
/// map that does not match is a hand edit and trips `REPO_MAP_TAMPER`.
/// Any read failure fails closed to "not exempt".
pub fn exempt_repo_maps(
    root: &Path,
    ports: &ContainmentPorts<'_>,
) -> Vec<PathBuf> {
    let Ok(Some(stamp)) = ports.worktree.repo_map_stamp(root) else {
        return Vec::new();
    };
    repo_map_paths()
        .iter()
        .filter_map(|rel| {
            let path = PathBuf::from(rel);
            match ports.worktree.read_worktree_blob(root, &path) {
                Ok(bytes) if repo_map_digest_matches(&bytes, &stamp) => Some(path),
                _ => None,
            }
        })
        .collect()
}
/// Gitignored hard-control artifacts (`telemetry.baseline_ratchet`,
/// `telemetry.allowed_signers`, `telemetry.audit_log`) under `.lasagna/**`
/// that git status can never report as dirty: `.lasagna/` is gitignored, so
/// `GixWorktreeAdapter::collect_dirty` is blind to them. The digest ledger
/// (`HARD_LOCK_LEDGER_REL`) is their only tamper baseline (WO Agent 2,
/// `.lasagna/` tamper bypass).
pub fn hard_lock_ledger_diagnostics(
    root: &Path,
    ports: &ContainmentPorts<'_>,
) -> Result<Vec<Diagnostic>, ContainmentError> {
    let paths = match ports.worktree.read_control_artifact_paths(root) {
        Ok(paths) => paths.under_lasagna(),
        // No readable control plane (fresh init, pre-config repo): there are
        // no config-declared control artifacts to inspect — the same
        // degrade `sync_config` applies. Never a tamper verdict.
        Err(_) => Vec::new(),
    };
    hard_lock_ledger_diagnostics_for(root, &paths, ports)
}

/// `hard_lock_ledger_diagnostics` over an EXPLICIT artifact path set (the
/// config resolution lives in the public wrapper): compare each on-disk
/// artifact against its ledger entry and emit `HARD_LOCK_TAMPER` (Exit 6)
/// for every rewritten artifact. Split so tests can drive the comparison
/// without a full control-plane fixture.
pub fn hard_lock_ledger_diagnostics_for(
    root: &Path,
    paths: &[PathBuf],
    ports: &ContainmentPorts<'_>,
) -> Result<Vec<Diagnostic>, ContainmentError> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let current: Vec<HardLockArtifactState> =
        ports.worktree.inspect_hard_lock_artifacts(root, paths)?;
    if current.is_empty() {
        return Ok(Vec::new());
    }
    let ledger = ports.worktree.read_hard_lock_ledger(root)?;
    let mut diagnostics = Vec::new();
    for artifact in &current {
        let ledgered = ledger
            .iter()
            .find(|entry| entry.path == artifact.path);
        if matches!(hard_lock_verdict(ledgered, artifact), HardLockVerdict::Tampered) {
            diagnostics.push(diagnostic(
                "HARD_LOCK_TAMPER",
                kernel_ir::idl::telemetry::PipelineLayer::L0,
                6,
                artifact.path.clone(),
                format!(
                    "gitignored hard-control artifact `{}` changed outside a stamped transaction: \
                     ledgered BLAKE3 {} does not match on-disk {}",
                    artifact.path.display(),
                    ledgered.map(|entry| entry.digest.as_str()).unwrap_or("-"),
                    artifact.digest,
                ),
                format!(
                    "restore `{}` from the last kernel-verified state or `git checkout -- {}`",
                    artifact.path.display(),
                    artifact.path.display(),
                ),
            ));
        }
    }
    Ok(diagnostics)
}

fn diagnostic(
    rule_id: &str,
    layer: kernel_ir::idl::telemetry::PipelineLayer,
    exit_code: u8,
    file: PathBuf,
    message: String,
    fix_hint: String,
) -> Diagnostic {
    Diagnostic {
        rule_id: rule_id.to_string(),
        severity: kernel_ir::idl::telemetry::Severity::Error,
        domain: None,
        file,
        span: None,
        message,
        agent_fix_hint: fix_hint,
        exit_code,
        pipeline_layer: layer,
        unit: None,
        phase: None,
        symbol: None,
        snippet: None,
        actions: Vec::new(),
    }
}

/// Record the hard-lock ledger from the artifacts' current on-disk state:
/// the only sanctioned record point, called after a clean L0/L6 verification.
/// A repo whose control plane parses but declares no `.lasagna/**` control
/// artifacts records an empty ledger (the file's presence is what makes the
/// "no ledger yet" adoption window one-shot).
fn record_hard_lock_ledger(root: &Path, ports: &ContainmentPorts<'_>) {
    let record = || -> Result<(), ContainmentError> {
        let paths = ports
            .worktree
            .read_control_artifact_paths(root)?
            .under_lasagna();
        let current = ports.worktree.inspect_hard_lock_artifacts(root, &paths)?;
        let entries: Vec<HardLockLedgerEntry> = current
            .into_iter()
            .map(|artifact| HardLockLedgerEntry {
                path: artifact.path,
                digest: artifact.digest,
                bytes: artifact.bytes,
            })
            .collect();
        Ok(ports.worktree.record_hard_lock_ledger(root, &entries)?)
    };
    if let Err(err) = record() {
        // Recording is best-effort by design: the ledger is a tripwire, and
        // a repo without it simply keeps the first-seen adoption window
        // open (never a false tamper). The fault is surfaced nowhere else, so
        // it must not be swallowed silently either.
        eprintln!(
            "lasagna: hard-lock ledger refresh failed (tamper detection degrades to adoption): {err:?}"
        );
    }
}

/// A dirty sync target is a kernel harness write, not tamper, when its
/// HEAD↔worktree diff lives strictly inside the sync fence AND the fenced
/// region hashes to the kernel-written sync-fence stamp. A repo with no
/// `HEAD` commit yet (fresh `lasagna init`, nothing committed) has no HEAD
/// blob to diff against: a target carrying a valid fence pair is then a
/// kernel-written fresh file, not `HARD_LOCK_TAMPER`. Any read failure
/// other than the unborn-HEAD case still fails closed.
fn target_is_fence_only_update(
    ports: &ContainmentPorts<'_>,
    root: &Path,
    dirty: &[PathBuf],
    target: &Path,
    fence_begin: &str,
    fence_end: &str,
) -> bool {
    if !dirty.iter().any(|p| normalize_lexical(p) == *target) {
        return false;
    }
    let Ok(work) = ports.worktree.read_worktree_blob(root, target) else {
        return false;
    };
    match ports.worktree.read_head_blob(root, target) {
        Ok(head) => {
            crate::core::scope_guard::fence_update_only(&head, &work, fence_begin, fence_end)
                && fence_stamp_matches(ports, root, &work, fence_begin, fence_end)
        }
        Err(_) => {
            // Unborn HEAD: with no commit there is no tamper baseline — a
            // fence pair proves the kernel wrote this file. Repos WITH a
            // `HEAD` commit but no such blob in it still fail closed below.
            match ports.worktree.head_sha(root) {
                Err(_) => crate::core::scope_guard::fence_fresh_target(
                    &work,
                    fence_begin,
                    fence_end,
                ) && fence_stamp_matches(ports, root, &work, fence_begin, fence_end),
                Ok(_) => false,
            }
        }
    }
}

/// Inside-fence digest check against the kernel sync-fence stamp: when a
/// stamp exists, a tolerated fence update must hash the fenced region to
/// exactly the kernel-rendered body. No stamp → outside-parity only
/// (bootstrap: the stamp appears with the first kernel harness write).
fn fence_stamp_matches(
    ports: &ContainmentPorts<'_>,
    root: &Path,
    work: &[u8],
    fence_begin: &str,
    fence_end: &str,
) -> bool {
    match ports.worktree.sync_fence_stamp(root) {
        Ok(Some(stamp)) => crate::core::scope_guard::fence_body_digest_matches(
            work,
            &stamp,
            fence_begin,
            fence_end,
        ),
        _ => true,
    }
}
pub fn verify_l0_hard_locks(
    root: &Path,
    hard_locks: &[String],
    sync_targets: &[PathBuf],
    fence_begin: &str,
    fence_end: &str,
    ports: &ContainmentPorts<'_>,
) -> Result<Vec<Diagnostic>, ContainmentError> {
    let mut state = ports.worktree.dirty_state(root)?;
    // Gitignored `.lasagna/**` control artifacts are invisible to git dirty
    // state — inspect them explicitly against the digest ledger before the
    // glob evaluation sees anything (WO Agent 2, tamper bypass).
    let mut ledger_diags = hard_lock_ledger_diagnostics(root, ports)?;
    // Every configured `containment.sync.targets` file gets the fenced-only
    // tolerance: a dirty sync target whose HEAD↔worktree diff lives strictly
    // inside the sync fence AND matches the fence stamp is a kernel harness
    // write, not tamper. The target list comes from config — no hardcoded
    // `AGENTS.md` special case.
    for target in sync_targets {
        let target = normalize_lexical(target);
        if target_is_fence_only_update(ports, root, &state.dirty, &target, fence_begin, fence_end) {
            state.dirty.retain(|p| normalize_lexical(p) != target);
        }
    }
    let mut glob_diags = evaluate_hard_locks(&state.dirty, hard_locks);
    glob_diags.append(&mut ledger_diags);
    if glob_diags.is_empty() {
        // Clean L0: record the ledger so the next run has a baseline for
        // the gitignored control artifacts (single record point for L0).
        record_hard_lock_ledger(root, ports);
    }
    Ok(glob_diags)
}
pub fn verify_l6_scope_and_locks(
    root: &Path,
    scope: &ExecutionScope,
    phase: &PhaseSpec,
    legacy_paths: &[PathBuf],
    ports: &ContainmentPorts<'_>,
) -> Result<Vec<Diagnostic>, ContainmentError> {
    let state = ports.worktree.dirty_state(root)?;
    let exempt = exempt_repo_maps(root, ports);
    Ok(evaluate_scope_and_write_rules(&state.dirty, &state.added, scope, phase, legacy_paths, &exempt).diagnostics)
}
pub fn verify_l6_scope_and_locks_batch(
    root: &Path,
    scope: &ExecutionScope,
    units: &[UnitScopeSpec],
    legacy_paths: &[PathBuf],
    ports: &ContainmentPorts<'_>,
) -> Result<Vec<Diagnostic>, ContainmentError> {
    let state = ports.worktree.dirty_state(root)?;
    let expanded = expand_unit_specs(units);
    let exempt = exempt_repo_maps(root, ports);
    let diags = evaluate_scope_and_write_rules_units(&state.dirty, &state.added, scope, &expanded, legacy_paths, &exempt).diagnostics;
    if diags.is_empty() {
        // End-of-run record point: refresh the hard-lock ledger AFTER a
        // clean L6 so same-run kernel writes to `.lasagna/**` control
        // artifacts (audit appends, harness fences) are the baseline the
        // next L0 compares against.
        record_hard_lock_ledger(root, ports);
    }
    Ok(diags)
}
pub fn read_dirty_paths(
    root: &Path,
    ports: &ContainmentPorts<'_>,
) -> Result<Vec<String>, ContainmentError> {
    let state = ports.worktree.dirty_state(root)?;
    Ok(state.dirty.into_iter().map(|p| p.to_string_lossy().into_owned()).collect())
}
pub fn read_head_sha(root: &Path, ports: &ContainmentPorts<'_>) -> Result<String, ContainmentError> {
    Ok(ports.worktree.head_sha(root)?)
}
/// Sweep execution lives in `flow::sweep`; re-exported here so existing
/// `flow::guard_scope::run_sweep_*` call sites keep working.
pub use super::sweep::{run_sweep_batch, run_sweep_report};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::fakes::fake_containment::{FakeSignerAdapter, FakeWorktreeAdapter};
    use crate::core::scope_guard::{fence_body, fence_body_digest_matches, fence_update_only};
    use crate::ports::git_containment::HardLockLedgerEntry;

    const FENCE_BEGIN: &str = "<!-- lasagna:begin -->";
    const FENCE_END: &str = "<!-- lasagna:end -->";

    fn ports<'a>(fake: &'a FakeWorktreeAdapter, signer: &'a FakeSignerAdapter) -> ContainmentPorts<'a> {
        ContainmentPorts::new(fake, signer)
    }

    /// WO Agent 2 (`.lasagna/` tamper bypass): the ledger round-trips on a
    /// real temp dir through the gix adapter — record, re-read, tamper,
    /// verdict flips; an append-only `.jsonl` audit log grows without a
    /// verdict flip.
    #[test]
    fn hard_lock_ledger_roundtrip_on_disk() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        std::fs::create_dir_all(root.join(".lasagna/cache")).expect("mkdir");
        std::fs::create_dir_all(root.join(".lasagna/audit")).expect("mkdir");
        std::fs::write(root.join(".lasagna/baseline.json"), b"v1").expect("write");
        std::fs::write(root.join(".lasagna/audit/events.jsonl"), b"e1\n").expect("write");
        let adapter = crate::adapters::gix_worktree::GixWorktreeAdapter;
        let artifacts = [".lasagna/baseline.json", ".lasagna/audit/events.jsonl"];
        let inspected = adapter
            .inspect_hard_lock_artifacts(root, &artifacts.iter().map(PathBuf::from).collect::<Vec<_>>())
            .expect("inspect");
        assert_eq!(inspected.len(), 2);
        // Record → ledger parses back with the same digests.
        let entries: Vec<HardLockLedgerEntry> = inspected
            .into_iter()
            .map(|state| HardLockLedgerEntry {
                path: state.path,
                digest: state.digest,
                bytes: state.bytes,
            })
            .collect();
        adapter.record_hard_lock_ledger(root, &entries).expect("record");
        let reloaded = adapter.read_hard_lock_ledger(root).expect("read ledger");
        assert_eq!(reloaded, entries);
        // Tamper the baseline: digest flips, verdict is Tampered.
        std::fs::write(root.join(".lasagna/baseline.json"), b"tampered").expect("write");
        let re_inspected = adapter
            .inspect_hard_lock_artifacts(root, &artifacts.iter().map(PathBuf::from).collect::<Vec<_>>())
            .expect("re-inspect");
        let baseline = re_inspected
            .iter()
            .find(|state| state.path == Path::new(".lasagna/baseline.json"))
            .expect("baseline state");
        let ledgered = reloaded
            .iter()
            .find(|entry| entry.path == Path::new(".lasagna/baseline.json"));
        assert!(matches!(
            crate::core::scope_guard::hard_lock_verdict(ledgered, baseline),
            crate::core::scope_guard::HardLockVerdict::Tampered
        ));
        // Append to the audit log: growth is tolerated (kernel append).
        std::fs::write(root.join(".lasagna/audit/events.jsonl"), b"e1\ne2\n").expect("append");
        let re_inspected = adapter
            .inspect_hard_lock_artifacts(root, &artifacts.iter().map(PathBuf::from).collect::<Vec<_>>())
            .expect("re-inspect audit");
        let audit = re_inspected
            .iter()
            .find(|state| state.path == Path::new(".lasagna/audit/events.jsonl"))
            .expect("audit state");
        let ledgered_audit = reloaded
            .iter()
            .find(|entry| entry.path == Path::new(".lasagna/audit/events.jsonl"));
        assert!(matches!(
            crate::core::scope_guard::hard_lock_verdict(ledgered_audit, audit),
            crate::core::scope_guard::HardLockVerdict::Appended
        ));
    }

    /// WO Agent 2: a tampered gitignored control artifact surfaces
    /// `HARD_LOCK_TAMPER` with Exit 6 through the L0 diagnostic path.
    #[test]
    fn hard_lock_ledger_diagnostics_flag_tamper() {
        let fake = FakeWorktreeAdapter {
            dirty: vec![PathBuf::from(".lasagna/baseline.json")],
            ..FakeWorktreeAdapter::default()
        };
        let signer = FakeSignerAdapter::default();
        // Pre-load a ledger entry whose digest cannot match the fake's
        // path-derived state → the artifact "changed" since the last
        // kernel-verified state.
        *fake.hard_lock_ledger.lock().expect("ledger") = vec![HardLockLedgerEntry {
            path: PathBuf::from(".lasagna/baseline.json"),
            digest: "deadbeef".to_string(),
            bytes: 1,
        }];
        let ports = ports(&fake, &signer);
        let diags = hard_lock_ledger_diagnostics_for(
            Path::new("/repo"),
            &[PathBuf::from(".lasagna/baseline.json")],
            &ports,
        )
        .expect("diagnostics");
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].rule_id, "HARD_LOCK_TAMPER");
        assert_eq!(diags[0].exit_code, 6);
        // First-seen adoption: no ledger entry → no diagnostics.
        *fake.hard_lock_ledger.lock().expect("ledger") = vec![];
        let clean = hard_lock_ledger_diagnostics_for(
            Path::new("/repo"),
            &[PathBuf::from(".lasagna/baseline.json")],
            &ports,
        )
        .expect("clean");
        assert!(clean.is_empty());
    }

    /// WO Agent 2 (unstamped fence-rewrite bypass): outside-fence parity
    /// alone tolerates ANY fenced-region rewrite; the inside-fence digest
    /// stamp closes it, and the fake worktree stamps kernel harness writes.
    #[test]
    fn fence_stamp_closes_the_unstamped_rewrite_bypass() {
        let head = b"intro\n<!-- lasagna:begin -->\nOLD BODY\n<!-- lasagna:end -->\ntail";
        let attacked = b"intro\n<!-- lasagna:begin -->\nREWRITTEN BY AGENT\n<!-- lasagna:end -->\ntail";
        let kernel_write = format!(
            "intro\n{FENCE_BEGIN}\nKERNEL BODY\n{FENCE_END}\ntail"
        );
        // Outside parity holds for both — the old check tolerated both.
        assert!(fence_update_only(head, attacked, FENCE_BEGIN, FENCE_END));
        assert!(fence_update_only(head, kernel_write.as_bytes(), FENCE_BEGIN, FENCE_END));
        // Kernel write stamps the fence body...
        let fake = FakeWorktreeAdapter::default();
        fake.sync_harnesses_batch(&[(PathBuf::from("AGENTS.md"), kernel_write.clone())])
            .expect("harness write");
        let stamp = fake.sync_fence_stamp(Path::new("/repo")).expect("stamp");
        let stamped = stamp.expect("kernel write must stamp the fence body");
        // ...and only the kernel-rendered body matches the stamp.
        assert!(fence_body_digest_matches(kernel_write.as_bytes(), &stamped, FENCE_BEGIN, FENCE_END));
        assert!(!fence_body_digest_matches(attacked, &stamped, FENCE_BEGIN, FENCE_END));
        // The fence body is exactly the kernel-owned region.
        assert_eq!(fence_body(kernel_write.as_bytes(), FENCE_BEGIN, FENCE_END), Some(b"\nKERNEL BODY\n".as_slice()));
    }

    /// WO Agent 2 (lockfile race): distinct lock paths hold independently;
    /// the same path held twice is `LockBusy`; releasing an unheld path is
    /// an idempotent no-op.
    #[test]
    fn transition_locks_are_keyed_by_path() {
        let adapter = crate::adapters::gix_worktree::GixWorktreeAdapter;
        let dir = tempfile::tempdir().expect("tempdir");
        let first = dir.path().join("a.lock");
        let second = dir.path().join("b.lock");
        adapter.acquire_lock(&first).expect("acquire a");
        adapter.acquire_lock(&second).expect("acquire b (independent path)");
        assert!(matches!(adapter.acquire_lock(&first), Err(crate::ports::git_containment::ContainmentFault::LockBusy)));
        // Releasing one lock must not release the other.
        adapter.release_lock(&first).expect("release a");
        assert!(matches!(adapter.acquire_lock(&second), Err(crate::ports::git_containment::ContainmentFault::LockBusy)));
        adapter.release_lock(&second).expect("release b");
        // Unheld release is a no-op, never a foreign release.
        adapter.release_lock(&second).expect("idempotent release");
    }
}
