use std::path::{Path, PathBuf};
use kernel_ir::idl::lifecycle::ApprovalPolicy;
use kernel_ir::idl::telemetry::{ExecutionScope, UnitScopeSpec};
use crate::core::scope_guard::{
    matches_glob_pattern, matches_hard_lock, normalize_lexical, out_of_scope, path_starts_with_os,
    scope_allowed_roots,
};
#[derive(Debug, Clone)]
pub struct SweepPlan {
    pub quarantine_targets: Vec<PathBuf>,
}
pub fn required_demote_approval(current: ApprovalPolicy, target: ApprovalPolicy) -> ApprovalPolicy {
    if matches!(current, ApprovalPolicy::Signed) || matches!(target, ApprovalPolicy::Signed) {
        ApprovalPolicy::Signed
    } else {
        ApprovalPolicy::Auto
    }
}
pub fn plan_sweep_targets(
    dirty: &[PathBuf],
    scope: &ExecutionScope,
    auto_purge_patterns: &[String],
    legacy_paths: &[PathBuf],
    hard_control_locks: &[String],
    units: &[UnitScopeSpec],
    exempt_repo_maps: &[PathBuf],
) -> SweepPlan {
    let allowed_roots = scope_allowed_roots(scope, units);
    let legacy_roots: Vec<PathBuf> =
        legacy_paths.iter().map(|p| normalize_lexical(p)).collect();
    let mut targets: Vec<PathBuf> = Vec::new();
    for path in dirty {
        let rel_path = normalize_lexical(path);
        // A kernel-stamped repo map is never sweepable; a hand-edited one is
        // a tamper finding for L6, not a sweep candidate.
        if crate::core::scope_guard::REPO_MAP_PATHS
            .iter()
            .any(|candidate| rel_path == Path::new(candidate))
            && exempt_repo_maps.iter().any(|exempt| rel_path == *exempt)
        {
            continue;
        }
        let residue = auto_purge_patterns
            .iter()
            .any(|pattern| matches_glob_pattern(pattern, &rel_path));
        let legacy = legacy_roots.iter().any(|root| path_starts_with_os(&rel_path, root));
        let stray = out_of_scope(&rel_path, &allowed_roots, exempt_repo_maps);
        let tamper = hard_control_locks
            .iter()
            .any(|lock| matches_hard_lock(&rel_path, lock));
        if (residue || legacy || stray || tamper) && !targets.contains(&rel_path) {
            targets.push(rel_path);
        }
    }
    SweepPlan { quarantine_targets: targets }
}
pub fn classify_quarantine_reason(
    rel_path: &Path,
    legacy_paths: &[PathBuf],
    auto_purge_patterns: &[String],
    hard_control_locks: &[String],
) -> &'static str {
    let rel_path = normalize_lexical(rel_path);
    if is_kernel_hard_lock(&rel_path, hard_control_locks) {
        return "HARD_LOCK_TAMPER";
    }
    if is_legacy_path(&rel_path, legacy_paths) {
        return "LEGACY_EXPANSION_FORBIDDEN";
    }
    if is_residue_stem(&rel_path, auto_purge_patterns) {
        return "AUTO_PURGE_STEM";
    }
    "OUT_OF_SCOPE_WRITE_FORBIDDEN"
}
fn is_legacy_path(rel_path: &Path, legacy_paths: &[PathBuf]) -> bool {
    // Configured `topology.legacy_paths` only: an empty list means no legacy
    // freeze is configured, so nothing classifies as a legacy expansion.
    // (Live `lasagna.yaml` ships `legacy_paths: []`; see the P3 report —
    // set `topology.legacy_paths: ["legacy/**"]` to restore the arch §8.3
    // default instead of re-hardcoding it here.)
    legacy_paths.iter().any(|legacy| {
        let legacy_glob = legacy.to_string_lossy();
        let trimmed = legacy_glob.trim_end_matches("/**").trim_end_matches("/*");
        let prefix = normalize_lexical(Path::new(trimmed));
        path_starts_with_os(rel_path, &prefix) || matches_glob_pattern(&legacy_glob, rel_path)
    })
}
fn is_kernel_hard_lock(rel_path: &Path, hard_control_locks: &[String]) -> bool {
    hard_control_locks
        .iter()
        .any(|lock| matches_hard_lock(rel_path, lock))
}
fn is_residue_stem(rel_path: &Path, auto_purge_patterns: &[String]) -> bool {
    // Residue is whatever `containment.sweep.auto_purge_patterns` configures;
    // the same globs drive `plan_sweep_targets`, so classification and
    // selection can never disagree about a stem.
    auto_purge_patterns
        .iter()
        .any(|pattern| matches_glob_pattern(pattern, rel_path))
}
