use std::path::{Path, PathBuf};
use kernel_ir::idl::lifecycle::ApprovalPolicy;
use kernel_ir::idl::telemetry::{ExecutionScope, UnitScopeSpec};
use crate::core::scope_guard::{
    matches_glob_pattern, normalize_lexical, out_of_scope, path_starts_with_os, scope_allowed_roots,
};
const LEGACY_ROOT: &str = "legacy";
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
) -> SweepPlan {
    let allowed_roots = scope_allowed_roots(scope, units);
    let legacy_roots: Vec<PathBuf> = if legacy_paths.is_empty() {
        vec![normalize_lexical(Path::new(LEGACY_ROOT))]
    } else {
        legacy_paths.iter().map(|p| normalize_lexical(p)).collect()
    };
    let mut targets: Vec<PathBuf> = Vec::new();
    for path in dirty {
        let rel_path = normalize_lexical(path);
        if rel_path == Path::new("REPO_MAP.md") {
            continue;
        }
        let residue = auto_purge_patterns
            .iter()
            .any(|pattern| matches_glob_pattern(pattern, &rel_path));
        let legacy = legacy_roots.iter().any(|root| path_starts_with_os(&rel_path, root));
        let stray = out_of_scope(&rel_path, &allowed_roots);
        let tamper = hard_control_locks
            .iter()
            .any(|lock| matches_glob_pattern(lock, &rel_path));
        if (residue || legacy || stray || tamper) && !targets.contains(&rel_path) {
            targets.push(rel_path);
        }
    }
    SweepPlan { quarantine_targets: targets }
}
pub fn classify_quarantine_reason(rel_path: &Path, legacy_paths: &[PathBuf]) -> &'static str {
    let rel_path = normalize_lexical(rel_path);
    if is_kernel_hard_lock(&rel_path) {
        return "HARD_LOCK_TAMPER";
    }
    if is_legacy_path(&rel_path, legacy_paths) {
        return "LEGACY_EXPANSION_FORBIDDEN";
    }
    if is_residue_stem(&rel_path) {
        return "AUTO_PURGE_STEM";
    }
    "OUT_OF_SCOPE_WRITE_FORBIDDEN"
}
fn is_legacy_path(rel_path: &Path, legacy_paths: &[PathBuf]) -> bool {
    if legacy_paths.is_empty() {
        let legacy_root = normalize_lexical(Path::new(LEGACY_ROOT));
        return path_starts_with_os(rel_path, &legacy_root);
    }
    legacy_paths.iter().any(|legacy| {
        let legacy_glob = legacy.to_string_lossy();
        let trimmed = legacy_glob.trim_end_matches("/**").trim_end_matches("/*");
        let prefix = normalize_lexical(Path::new(trimmed));
        path_starts_with_os(rel_path, &prefix) || matches_glob_pattern(&legacy_glob, rel_path)
    })
}
fn is_kernel_hard_lock(rel_path: &Path) -> bool {
    let first = rel_path
        .components()
        .next()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .unwrap_or_default();
    if first == ".git" || first == ".lasagna" {
        return true;
    }
    let path_str = rel_path.to_string_lossy();
    path_str == "lasagna.yaml" || path_str == "lasagna.lock" || path_str == "AGENTS.md"
}
fn is_residue_stem(rel_path: &Path) -> bool {
    let name = rel_path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    if name.is_empty() {
        return false;
    }
    if name.ends_with(".bak") || name.ends_with(".tmp") {
        return true;
    }
    let stem = match name.rsplit_once('.') {
        Some((stem, _extension)) => stem.to_string(),
        None => name.clone(),
    };
    if stem.eq_ignore_ascii_case("scratch") || stem.eq_ignore_ascii_case("temp") {
        return true;
    }
    if stem.ends_with("_old") || stem.ends_with("_copy") {
        return true;
    }
    stem.rsplit_once("_v")
        .map(|(_prefix, digits)| !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()))
        .unwrap_or(false)
}
