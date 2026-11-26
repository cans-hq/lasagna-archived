use std::path::{Path, PathBuf};
use kernel_ir::idl::lifecycle::ApprovalPolicy;
use kernel_ir::idl::telemetry::ExecutionScope;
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
) -> SweepPlan {
    let allowed_roots = scope_allowed_roots(scope, &[]);
    let legacy_root = normalize_lexical(Path::new(LEGACY_ROOT));
    let mut targets: Vec<PathBuf> = Vec::new();
    for path in dirty {
        let rel_path = normalize_lexical(path);
        if rel_path == Path::new("REPO_MAP.md") {
            continue;
        }
        let residue = auto_purge_patterns
            .iter()
            .any(|pattern| matches_glob_pattern(pattern, &rel_path));
        let legacy = path_starts_with_os(&rel_path, &legacy_root);
        let stray = out_of_scope(&rel_path, &allowed_roots);
        if (residue || legacy || stray) && !targets.contains(&rel_path) {
            targets.push(rel_path);
        }
    }
    SweepPlan { quarantine_targets: targets }
}
pub fn classify_quarantine_reason(rel_path: &Path) -> &'static str {
    let rel_path = normalize_lexical(rel_path);
    if is_kernel_hard_lock(&rel_path) {
        return "HARD_LOCK_TAMPER";
    }
    let legacy_root = normalize_lexical(Path::new(LEGACY_ROOT));
    if path_starts_with_os(&rel_path, &legacy_root) {
        return "LEGACY_EXPANSION_FORBIDDEN";
    }
    if is_residue_stem(&rel_path) {
        return "AUTO_PURGE_STEM";
    }
    "OUT_OF_SCOPE_WRITE_FORBIDDEN"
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
