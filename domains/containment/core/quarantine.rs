//! Pure quarantine & sweep planning for the containment domain.
//!
//! Non-destructive by construction: planning only *classifies* paths; the
//! actual byte-preserving moves into `.lasagna/quarantine/<id>/` live in the
//! worktree adapter. Reason strings embed the canonical violation tags
//! (`HARD_LOCK_TAMPER`, `LEGACY_EXPANSION_FORBIDDEN`, `AUTO_PURGE_STEM`,
//! `OUT_OF_SCOPE_WRITE_FORBIDDEN`) that `flow::guard_scope` matches on when
//! rendering `SweepReport` rows.

use std::path::{Path, PathBuf};

use kernel_ir::idl::lifecycle::ApprovalPolicy;
use kernel_ir::idl::telemetry::ExecutionScope;

use crate::core::scope_guard::{
    matches_glob_pattern, normalize_lexical, out_of_scope, path_starts_with_os, scope_allowed_roots,
};

/// Canonical strangler freeze root used by the sweep planner when the flow
/// hands it no `legacy_paths` table (`legacy/**` in the canonical preset).
const LEGACY_ROOT: &str = "legacy";

#[derive(Debug, Clone)]
pub struct SweepPlan {
    pub quarantine_targets: Vec<PathBuf>,
}

/// Approval policy required for a demotion: the strictest of the current and
/// target phase policies (`Signed` dominates `Auto`, ARCH §8.3 demotion
/// mechanics "max(current, target)").
pub fn required_demote_approval(current: ApprovalPolicy, target: ApprovalPolicy) -> ApprovalPolicy {
    if matches!(current, ApprovalPolicy::Signed) || matches!(target, ApprovalPolicy::Signed) {
        ApprovalPolicy::Signed
    } else {
        ApprovalPolicy::Auto
    }
}

/// Classify dirty/untracked paths into sweep targets:
/// * debris matching `auto_purge_patterns` (`*_v2.*`, `*.bak`, ...) is always
///   swept — residue cleanup is scope-independent;
/// * paths under the canonical `legacy/` freeze root are always swept
///   (LEGACY_EXPANSION);
/// * under a `Domain`/`App` scope, paths outside the scoped roots are swept;
///   `Global`/`Wave` scopes add no out-of-scope class;
/// * `REPO_MAP.md` is exempt from the out-of-scope class (kernel-stamped).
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

/// Classify a quarantined repo-relative path into a canonical violation tag
/// used as the `QuarantineEntry::reason`. Shared by the gix adapter and its
/// fakes so manifest reasons stay byte-identical.
///
/// The classification uses the kernel's *canonical* lock and residue set
/// (`.git/**`, `.lasagna/**`, `lasagna.yaml`, `lasagna.lock`, `AGENTS.md`,
/// the strangler `legacy/` root, and the standard auto-purge stems) — these
/// labels feed the audit trail only; enforcement decisions always come from
/// the config tables handed to the flow.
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

/// Canonical hard-control lock set (the governance files every preset locks;
/// mirrors `containment.hard_control_locks` defaults from the spec).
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

/// Residue stems matching the canonical auto-purge conventions:
/// `*_v<N>`, `*_old`, `*_copy`, `*.bak`, `*.tmp`, and `scratch`/`temp` stems.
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
    // `*_v<digits>` versioned-duplicate stems (e.g. `ledger_v2.rs`).
    stem.rsplit_once("_v")
        .map(|(_prefix, digits)| !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()))
        .unwrap_or(false)
}
