
// lasagna-ignore: ctx-bpe/token-budget (reason: scope guard helpers; split by guard family at P4, until: P4, approved_by: p3-boot-slice)
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use globset::GlobBuilder;
use kernel_ir::idl::lifecycle::{ApprovalEscalationTrigger, PhaseId, PhaseSpec, WriteAccess};
use kernel_ir::idl::module_ir::hex_encode;
use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, PipelineLayer, Severity, UnitScopeSpec};
use kernel_ir::idl::workspace::{ContractId, ContractState, DomainId, UnitKind, UnitState};

/// Repo-map locations whose only legal mutation is the kernel's own
/// `write_repo_map_atomic` write, recognized by the BLAKE3 stamp at
/// `.lasagna/cache/repo_map.blake3` (see `repo_map_digest_matches`). The two
/// entries are the two values of `kernel_ir::repo_map_rel_for_branch`,
/// derived from the contract via `crate::repo_map_paths` — no literal
/// pair lives in this module.
pub fn repo_map_paths() -> [PathBuf; 2] {
    let [main, other] = crate::repo_map_paths();
    [PathBuf::from(main), PathBuf::from(other)]
}

/// Verdict of comparing a hard-control artifact's on-disk state against
/// its ledger entry (pure decision — adapters produce the state, flow turns
/// the verdict into diagnostics).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HardLockVerdict {
    /// Digest matches the ledger: kernel state, nothing to report.
    Clean,
    /// Byte length grew beyond the ledgered prefix: an append-only kernel
    /// log (`.jsonl` audit log) may only grow — a kernel append, not a
    /// rewrite. Recorded digests adopt the new state at the next record
    /// point.
    Appended,
    /// Anything else: the artifact changed outside a stamped transaction.
    Tampered,
}

/// Compare one inspected artifact against its recorded ledger entry.
/// A missing ledger entry (`None`) is `Clean` (first-seen adoption — a
/// fresh repo has no ledger yet and adoption happens at the next record
/// point).
pub fn hard_lock_verdict(
    ledgered: Option<&crate::ports::git_containment::HardLockLedgerEntry>,
    current: &crate::ports::git_containment::HardLockArtifactState,
) -> HardLockVerdict {
    let Some(ledgered) = ledgered else {
        return HardLockVerdict::Clean;
    };
    if ledgered.digest == current.digest {
        return HardLockVerdict::Clean;
    }
    let append_only_log = current
        .path
        .extension()
        .map(|ext| ext.eq_ignore_ascii_case("jsonl"))
        .unwrap_or(false);
    if append_only_log && current.bytes > ledgered.bytes {
        return HardLockVerdict::Appended;
    }
    HardLockVerdict::Tampered
}

/// Kernel-produced repo-map digest check: the working-tree bytes of a repo
/// map match the stamp only when the map was written by the kernel in the
/// active execution; any hand edit changes the digest and fails closed.
pub fn repo_map_digest_matches(work_bytes: &[u8], stamp_hex: &str) -> bool {
    let digest = blake3::hash(work_bytes);
    hex_encode(digest.as_bytes()) == stamp_hex.trim()
}

const KERNEL_SYNC_EXEMPT: &str = "AGENTS.md";
/// Kernel-synced control files whose only legal mutation is the fenced
/// harness write (L0 `fence_update_only` tolerates exactly that shape and
/// hard-fails anything else). L6 must not re-deny their unowned dirty state.
/// A repo map is exempt only when its path is in `exempt_repo_maps` — the
/// flow layer admits a path there iff its working-tree BLAKE3 digest matches
/// the `.lasagna/cache/repo_map.blake3` stamp; a hand-edited map is never
/// exempt and trips `REPO_MAP_TAMPER` (Exit 6) instead.
fn is_kernel_sync_exempt(rel_path: &Path, exempt_repo_maps: &[PathBuf]) -> bool {
    rel_path == Path::new(KERNEL_SYNC_EXEMPT)
        || exempt_repo_maps.iter().any(|exempt| rel_path == exempt)
}

fn is_repo_map_path(rel_path: &Path) -> bool {
    repo_map_paths()
        .iter()
        .any(|candidate| rel_path == candidate)
}

#[derive(Debug, Clone, Default)]
pub struct ScopeEvalResult {
    pub diagnostics: Vec<Diagnostic>,
    pub violating_paths: Vec<PathBuf>,
}


pub fn normalize_lexical(path: &Path) -> PathBuf {
    // Windows separators normalize to `/` first so a `C:\repo\...` or
    // `domains\foo\...` path compares equal to its `/` form on every host.
    // A `\` inside a Unix filename is not a separator there, but repo paths
    // never contain one; the kernel always emits `/`-separated rel paths.
    let slashy = path.to_string_lossy().replace('\\', "/");
    let path = Path::new(&slashy);
    let mut normalized = PathBuf::new();
    let is_absolute = path.is_absolute();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() && !is_absolute && normalized.as_os_str().is_empty() {
                    normalized.push("..");
                }
            }
            Component::Normal(segment) => normalized.push(segment),
        }
    }
    if normalized.as_os_str().is_empty() {
        normalized.push(".");
    }
    normalized
}

pub fn path_starts_with_os(path: &Path, prefix: &Path) -> bool {
    let normalized_path = normalize_lexical(path);
    let path_components: Vec<Component<'_>> = normalized_path
        .components()
        .filter(|component| !matches!(component, Component::CurDir))
        .collect();
    let normalized_prefix = normalize_lexical(prefix);
    let prefix_components: Vec<Component<'_>> = normalized_prefix
        .components()
        .filter(|component| !matches!(component, Component::CurDir))
        .collect();
    if prefix_components.is_empty() {
        return true;
    }
    if prefix_components.len() > path_components.len() {
        return false;
    }
    path_components[..prefix_components.len()]
        .iter()
        .zip(prefix_components.iter())
        .all(|(path_component, prefix_component)| {
            if cfg!(windows) {
                path_component
                    .as_os_str()
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&prefix_component.as_os_str().to_string_lossy())
            } else {
                path_component.as_os_str() == prefix_component.as_os_str()
            }
        })
}


pub(crate) fn matches_glob_pattern(pattern: &str, rel_path: &Path) -> bool {
    match GlobBuilder::new(pattern).literal_separator(true).build() {
        Ok(glob) => glob.compile_matcher().is_match(rel_path),
        Err(_) => false,
    }
}

fn contains_glob_meta(pattern: &str) -> bool {
    pattern.contains('*') || pattern.contains('?') || pattern.contains('[') || pattern.contains('{')
}

pub(crate) fn matches_hard_lock(rel_path: &Path, lock: &str) -> bool {
    let lock = lock.trim();
    if let Some(prefix) = lock.strip_suffix("/**") {
        let prefix = normalize_lexical(Path::new(prefix));
        return path_starts_with_os(rel_path, &prefix);
    }
    if matches_glob_pattern(lock, rel_path) {
        return true;
    }
    if contains_glob_meta(lock) {
        return false;
    }
    let prefix = normalize_lexical(Path::new(lock));
    path_starts_with_os(rel_path, &prefix)
}


/// Top-level repo segments that own units, derived from the snapshot's unit
/// roots (e.g. `domains`, `contracts`, `apps`). A write-rule target starting
/// with one of these is repo-rooted; anything else is unit-relative. The
/// list comes from live unit metadata — never a hardcoded macro-root table.
pub(crate) fn macro_roots_for_units(units: &[UnitScopeSpec]) -> Vec<String> {
    let mut roots: Vec<String> = units
        .iter()
        .filter_map(|unit| {
            normalize_lexical(&unit.root_dir)
                .components()
                .next()
                .map(|component| component.as_os_str().to_string_lossy().into_owned())
        })
        .collect();
    roots.sort();
    roots.dedup();
    roots
}

fn resolve_rule_alternatives(
    target: &str,
    unit_root: Option<&Path>,
    macro_roots: &[String],
) -> Vec<String> {
    target
        .split('|')
        .filter_map(|alternative| {
            let alternative = alternative.trim();
            if alternative.is_empty() {
                return None;
            }
            let mut pattern = alternative.to_string();
            match unit_root {
                Some(root) => {
                    pattern = pattern.replace("{unit_root}", &root.to_string_lossy());
                    if pattern.contains("{unit}") {
                        let short_unit = root
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .unwrap_or_else(|| "*".to_string());
                        pattern = pattern.replace("{unit}", &short_unit);
                    }
                }
                None => {
                    pattern = pattern.replace("{unit_root}", "**");
                    pattern = pattern.replace("{unit}", "*");
                }
            }
            let rooted = pattern.starts_with('/')
                || pattern.starts_with("./")
                || pattern.starts_with("**")
                || pattern.starts_with(".git")
                || pattern.starts_with(".lasagna")
                || macro_roots.iter().any(|root| {
                    pattern == *root || pattern.starts_with(&format!("{root}/"))
                });
            let resolved = if rooted {
                pattern
            } else {
                match unit_root {
                    Some(root) => {
                        format!("{}/{}", root.to_string_lossy().trim_end_matches('/'), pattern)
                    }
                    None => format!("**/{pattern}"),
                }
            };
            Some(resolved)
        })
        .collect()
}

fn unit_write_access(
    unit: &UnitScopeSpec,
    rel_path: &Path,
    macro_roots: &[String],
) -> Option<WriteAccess> {
    for rule in &unit.phase.write_rules {
        let matches = resolve_rule_alternatives(&rule.target, Some(&unit.root_dir), macro_roots)
            .iter()
            .any(|pattern| matches_glob_pattern(pattern, rel_path));
        if matches {
            return Some(rule.access);
        }
    }
    None
}

fn phase_write_access(
    phase: &PhaseSpec,
    rel_path: &Path,
    macro_roots: &[String],
) -> Option<WriteAccess> {
    for rule in &phase.write_rules {
        let matches = resolve_rule_alternatives(&rule.target, None, macro_roots)
            .iter()
            .any(|pattern| matches_glob_pattern(pattern, rel_path));
        if matches {
            return Some(rule.access);
        }
    }
    None
}


pub(crate) fn scope_allowed_roots(scope: &ExecutionScope, units: &[UnitScopeSpec]) -> Vec<PathBuf> {
    let macro_roots = macro_roots_for_units(units);
    scope_allowed_roots_with_roots(scope, units, &macro_roots)
}

fn scope_allowed_roots_with_roots(
    scope: &ExecutionScope,
    units: &[UnitScopeSpec],
    macro_roots: &[String],
) -> Vec<PathBuf> {
    let target = match scope {
        ExecutionScope::Global => return Vec::new(),
        ExecutionScope::Wave { target } => {
            let wave_roots: Vec<PathBuf> = units
                .iter()
                .filter(|unit| unit.phase.id.0 == *target)
                .map(|unit| normalize_lexical(&unit.root_dir))
                .collect();
            return wave_roots;
        }
        ExecutionScope::Domain { target } | ExecutionScope::App { target } => target,
    };
    let scoped: Vec<&UnitScopeSpec> = units
        .iter()
        .filter(|unit| unit.unit.0 == *target)
        .collect();
    if !scoped.is_empty() {
        let mut roots: Vec<PathBuf> = scoped
            .iter()
            .map(|unit| normalize_lexical(&unit.root_dir))
            .collect();
        for unit in scoped {
            roots.extend(writable_rule_roots(unit, macro_roots));
        }
        return roots;
    }
    // No static category table: derive the candidate roots from the actual
    // workspace topology (the top segments of the mapped unit roots), so a
    // scope naming an unmapped unit still resolves against real roots.
    macro_roots
        .iter()
        .map(|segment| PathBuf::from(segment).join(target))
        .collect()
}

fn writable_rule_roots(unit: &UnitScopeSpec, macro_roots: &[String]) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    for rule in &unit.phase.write_rules {
        if !matches!(rule.access, WriteAccess::Writable | WriteAccess::AdditiveContractOnly) {
            continue;
        }
        for pattern in resolve_rule_alternatives(&rule.target, Some(&unit.root_dir), macro_roots) {
            let root = pattern
                .trim_end_matches("/**")
                .trim_end_matches("/*")
                .to_string();
            if root.is_empty() || root == "**" || contains_glob_meta(&root) {
                continue;
            }
            let normalized = normalize_lexical(Path::new(&root));
            if !roots.contains(&normalized) {
                roots.push(normalized);
            }
        }
    }
    roots
}

pub(crate) fn out_of_scope(
    rel_path: &Path,
    allowed_roots: &[PathBuf],
    exempt_repo_maps: &[PathBuf],
) -> bool {
    if allowed_roots.is_empty() {
        return false;
    }
    if is_kernel_sync_exempt(rel_path, exempt_repo_maps) {
        return false;
    }
    !allowed_roots.iter().any(|root| path_starts_with_os(rel_path, root))
}

fn is_newly_added(rel_path: &Path, added: &[PathBuf]) -> bool {
    added.iter().any(|path| normalize_lexical(path) == rel_path)
}

fn is_legacy_expansion(rel_path: &Path, legacy_paths: &[PathBuf]) -> bool {
    legacy_paths.iter().any(|legacy| {
        let legacy_glob = legacy.to_string_lossy();
        let trimmed = legacy_glob.trim_end_matches("/**").trim_end_matches("/*");
        let prefix = normalize_lexical(Path::new(trimmed));
        path_starts_with_os(rel_path, &prefix) || matches_glob_pattern(&legacy_glob, rel_path)
    })
}


fn diagnostic(
    rule_id: &str,
    layer: PipelineLayer,
    exit_code: u8,
    file: PathBuf,
    message: String,
    fix_hint: String,
    unit: Option<&UnitScopeSpec>,
    phase: Option<PhaseId>,
) -> Diagnostic {
    Diagnostic {
        rule_id: rule_id.to_string(),
        severity: Severity::Error,
        domain: unit.map(|unit| DomainId(unit.unit.0.clone())),
        file,
        span: None,
        message,
        agent_fix_hint: fix_hint,
        exit_code,
        pipeline_layer: layer,
        unit: unit.map(|unit| unit.unit.0.clone()),
        phase,
        symbol: None,
        snippet: None,
        actions: Vec::new(),
    }
}


pub const SYNC_FENCE_BEGIN: &str = "<!-- lasagna:begin -->";
pub const SYNC_FENCE_END: &str = "<!-- lasagna:end -->";

pub fn fence_update_only(head: &[u8], work: &[u8], fence_begin: &str, fence_end: &str) -> bool {
    if head == work {
        return true;
    }
    let split_outside = |bytes: &[u8]| -> Option<Vec<u8>> {
        let begin = find_marker(bytes, fence_begin)?;
        let end = find_marker(bytes, fence_end)?;
        if end < begin {
            return None;
        }
        let mut out = Vec::with_capacity(bytes.len());
        out.extend_from_slice(&bytes[..begin]);
        out.extend_from_slice(&bytes[end + fence_end.len()..]);
        Some(out)
    };
    match (split_outside(head), split_outside(work)) {
        (Some(head_out), Some(work_out)) => head_out == work_out,
        _ => false,
    }
}

fn find_marker(bytes: &[u8], marker: &str) -> Option<usize> {
    bytes
        .windows(marker.len())
        .position(|window| window == marker.as_bytes())
}

/// The fenced region of a harness file (between the begin and end markers,
/// exclusive): the bytes the kernel owns. `None` when the file carries no
/// valid fence pair.
pub fn fence_body<'a>(bytes: &'a [u8], fence_begin: &str, fence_end: &str) -> Option<&'a [u8]> {
    let begin = find_marker(bytes, fence_begin)?;
    let end = find_marker(bytes, fence_end)?;
    if end < begin {
        return None;
    }
    let body_start = (begin + fence_begin.len()).min(end);
    let body_end = end.max(body_start);
    Some(&bytes[body_start..body_end])
}

/// Inside-fence digest check (unstamped-fence-rewrite bypass, WO Agent 2):
/// the working-tree fence body must hash to the kernel-written sync-fence
/// stamp (`.lasagna/cache/sync_fence.blake3`). Outside-fence parity alone
/// tolerates an arbitrary rewrite of the fenced region; this check closes
/// that hole. A file without a fence pair never matches (fail closed).
pub fn fence_body_digest_matches(
    work: &[u8],
    stamp_hex: &str,
    fence_begin: &str,
    fence_end: &str,
) -> bool {
    match fence_body(work, fence_begin, fence_end) {
        Some(body) => {
            let digest = blake3::hash(body);
            hex_encode(digest.as_bytes()) == stamp_hex.trim()
        }
        None => false,
    }
}

/// Fresh-fenced target shape for a repo with no `HEAD` commit yet: there is
/// no HEAD blob to compare against, so the kernel fence markers themselves
/// are the evidence of a kernel `init`/scaffold write (`lasagna init` writes
/// the fenced sync target before the first commit exists). A work-tree file
/// without a valid fence pair is not a kernel write and stays a tamper.
pub fn fence_fresh_target(work: &[u8], fence_begin: &str, fence_end: &str) -> bool {
    match (
        find_marker(work, fence_begin),
        find_marker(work, fence_end),
    ) {
        (Some(begin), Some(end)) => end >= begin,
        _ => false,
    }
}

pub fn evaluate_hard_locks(dirty: &[PathBuf], locks: &[String]) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for path in dirty {
        let rel_path = normalize_lexical(path);
        let tripped = locks.iter().find(|lock| matches_hard_lock(&rel_path, lock));
        if let Some(lock) = tripped {
            diagnostics.push(diagnostic(
                "HARD_LOCK_TAMPER",
                PipelineLayer::L0,
                6,
                rel_path.clone(),
                format!(
                    "kernel hard-control lock `{lock}` mutated outside a stamped transaction: `{}`",
                    rel_path.display()
                ),
                format!(
                    "restore with `git checkout -- {}` or `lasagna sweep` (quarantine + `sweep --restore <id>`)",
                    rel_path.display()
                ),
                None,
                None,
            ));
        }
    }
    diagnostics
}

pub fn evaluate_scope_and_write_rules(
    dirty: &[PathBuf],
    added: &[PathBuf],
    scope: &ExecutionScope,
    phase: &PhaseSpec,
    legacy_paths: &[PathBuf],
    exempt_repo_maps: &[PathBuf],
) -> ScopeEvalResult {
    let mut result = ScopeEvalResult::default();
    let allowed_roots = scope_allowed_roots(scope, &[]);
    let phase_id = phase.id.clone();
    for path in dirty {
        let rel_path = normalize_lexical(path);
        if is_repo_map_path(&rel_path) && !is_kernel_sync_exempt(&rel_path, exempt_repo_maps) {
            result.diagnostics.push(repo_map_tamper_diagnostic(&rel_path, None));
            result.violating_paths.push(rel_path.clone());
            continue;
        }
        if is_newly_added(&rel_path, added) && is_legacy_expansion(&rel_path, legacy_paths) {
            result.diagnostics.push(legacy_diagnostic(&rel_path, None));
            result.violating_paths.push(rel_path.clone());
        }
        if out_of_scope(&rel_path, &allowed_roots, exempt_repo_maps) {
            result.diagnostics.push(scope_diagnostic(&rel_path, scope, None));
            result.violating_paths.push(rel_path.clone());
        }
        match phase_write_access(phase, &rel_path, &[]) {
            Some(WriteAccess::Writable | WriteAccess::AdditiveContractOnly) => {}
            Some(access) => {
                result.diagnostics.push(boundary_diagnostic(
                    &rel_path,
                    &phase_id,
                    Some(access),
                    None,
                ));
                result.violating_paths.push(rel_path.clone());
            }
            None => {
                result.diagnostics.push(boundary_diagnostic(
                    &rel_path,
                    &phase_id,
                    None,
                    None,
                ));
                result.violating_paths.push(rel_path.clone());
            }
        }
    }
    result
}

pub fn evaluate_scope_and_write_rules_units(
    dirty: &[PathBuf],
    added: &[PathBuf],
    scope: &ExecutionScope,
    units: &[UnitScopeSpec],
    legacy_paths: &[PathBuf],
    exempt_repo_maps: &[PathBuf],
) -> ScopeEvalResult {
    let mut result = ScopeEvalResult::default();
    let macro_roots = macro_roots_for_units(units);
    let allowed_roots = scope_allowed_roots(scope, units);
    for path in dirty {
        let rel_path = normalize_lexical(path);
        let owning_unit = units
            .iter()
            .find(|unit| path_starts_with_os(&rel_path, &normalize_lexical(&unit.root_dir)));
        if is_repo_map_path(&rel_path) && !is_kernel_sync_exempt(&rel_path, exempt_repo_maps) {
            result.diagnostics.push(repo_map_tamper_diagnostic(&rel_path, owning_unit));
            result.violating_paths.push(rel_path.clone());
            continue;
        }
        if is_newly_added(&rel_path, added) && is_legacy_expansion(&rel_path, legacy_paths) {
            result.diagnostics.push(legacy_diagnostic(&rel_path, owning_unit));
            result.violating_paths.push(rel_path.clone());
        }
        if out_of_scope(&rel_path, &allowed_roots, exempt_repo_maps) {
            result.diagnostics.push(scope_diagnostic(&rel_path, scope, owning_unit));
            result.violating_paths.push(rel_path.clone());
        }
        if let Some(unit) = owning_unit {
            match unit_write_access(unit, &rel_path, &macro_roots) {
                Some(WriteAccess::Writable | WriteAccess::AdditiveContractOnly) => {}
                Some(access) => {
                    result.diagnostics.push(boundary_diagnostic(
                        &rel_path,
                        &unit.phase.id,
                        Some(access),
                        Some(unit),
                    ));
                    result.violating_paths.push(rel_path.clone());
                }
                None => {
                    result.diagnostics.push(boundary_diagnostic(
                        &rel_path,
                        &unit.phase.id,
                        None,
                        Some(unit),
                    ));
                    result.violating_paths.push(rel_path.clone());
                }
            }
        } else if !is_kernel_sync_exempt(&rel_path, exempt_repo_maps) {
            let mut granted = false;
            let mut denied: Option<(&UnitScopeSpec, Option<WriteAccess>)> = None;
            for unit in units {
                match phase_write_access(&unit.phase, &rel_path, &macro_roots) {
                    Some(WriteAccess::Writable | WriteAccess::AdditiveContractOnly) => {
                        granted = true;
                    }
                    Some(access) => {
                        denied = denied.or(Some((unit, Some(access))));
                    }
                    None => {}
                }
            }
            if !granted {
                if let Some((unit, access)) = denied {
                    result.diagnostics.push(boundary_diagnostic(
                        &rel_path,
                        &unit.phase.id,
                        access,
                        Some(unit),
                    ));
                    result.violating_paths.push(rel_path.clone());
                }
            }
        }
    }
    result
}

fn repo_map_tamper_diagnostic(rel_path: &Path, unit: Option<&UnitScopeSpec>) -> Diagnostic {
    diagnostic(
        "REPO_MAP_TAMPER",
        PipelineLayer::L6,
        6,
        rel_path.to_path_buf(),
        format!(
            "hand-edited `{}`: working-tree BLAKE3 digest does not match \
             `.lasagna/cache/repo_map.blake3` (only a kernel `write_repo_map_atomic` \
             write is legal)",
            rel_path.display()
        ),
        "restore with `git checkout -- REPO_MAP.md` or re-run the transition that \
         owns the repo map so the kernel rewrites it"
            .to_string(),
        unit,
        unit.map(|unit| unit.phase.id.clone()),
    )
}

fn legacy_diagnostic(rel_path: &Path, unit: Option<&UnitScopeSpec>) -> Diagnostic {
    diagnostic(
        "LEGACY_EXPANSION_FORBIDDEN",
        PipelineLayer::L1,
        1,
        rel_path.to_path_buf(),
        format!(
            "net-new mutation inside strangler freeze path: `{}` (legacy paths accept edits to \
             existing files only)",
            rel_path.display()
        ),
        "move the change out of `legacy/**` (declare a `ports/` shim in `adapters/`) or \
         `lasagna sweep` to quarantine it"
            .to_string(),
        unit,
        unit.map(|unit| unit.phase.id.clone()),
    )
}

fn scope_diagnostic(rel_path: &Path, scope: &ExecutionScope, unit: Option<&UnitScopeSpec>) -> Diagnostic {
    diagnostic(
        "CONTAINMENT_VIOLATION",
        PipelineLayer::L6,
        6,
        rel_path.to_path_buf(),
        format!("mutation outside active `--scope` ({scope:?}): `{}`", rel_path.display()),
        "re-run with the owning `--scope <unit>`, or `lasagna sweep` to quarantine the stray \
         mutation"
            .to_string(),
        unit,
        unit.map(|unit| unit.phase.id.clone()),
    )
}

fn boundary_diagnostic(
    rel_path: &Path,
    phase: &PhaseId,
    access: Option<WriteAccess>,
    unit: Option<&UnitScopeSpec>,
) -> Diagnostic {
    let detail = match access {
        Some(WriteAccess::Forbidden) => {
            format!("created code inside {} (`access: Forbidden`)", phase.0)
        }
        Some(WriteAccess::Locked) => {
            format!("locked surface at {} (`access: Locked`)", phase.0)
        }
        Some(WriteAccess::AdditiveContractOnly | WriteAccess::Writable) => {
            format!("write denied at {}", phase.0)
        }
        None => format!("no write rule covers this path at {}", phase.0),
    };
    diagnostic(
        "BOUNDARY_LOCK_VIOLATION",
        PipelineLayer::L6,
        6,
        rel_path.to_path_buf(),
        format!("dirty path `{}`: {detail}", rel_path.display()),
        "restrict edits to the phase's writable targets, or `lasagna demote` to reopen them"
            .to_string(),
        unit,
        Some(phase.clone()),
    )
}




pub fn is_live_unit_target(target: &Path, unit_roots: &[PathBuf]) -> bool {
    let target = normalize_lexical(target);
    unit_roots
        .iter()
        .any(|root| path_starts_with_os(&target, &normalize_lexical(root)))
}



pub fn build_sign_payload(
    unit_id: &str,
    from_phase: &PhaseId,
    to_phase: &PhaseId,
    head_sha: &str,
) -> Vec<u8> {
    let mut payload = String::new();
    payload.push_str("lasagna-transition-v1\n");
    payload.push_str("unit: ");
    payload.push_str(unit_id);
    payload.push('\n');
    payload.push_str("from-phase: ");
    payload.push_str(&from_phase.0);
    payload.push('\n');
    payload.push_str("to-phase: ");
    payload.push_str(&to_phase.0);
    payload.push('\n');
    payload.push_str("head-sha: ");
    payload.push_str(head_sha);
    payload.push('\n');
    payload.into_bytes()
}



/// Signed wave payload: one signature covers every signed unit in the wave,
/// so a wave promotion cannot smuggle an unsigned unit behind the first
/// signed unit's signature. Units arrive in snapshot order (deterministic);
/// the payload lists each unit's transition explicitly.
pub fn build_wave_sign_payload(
    units: &[(&str, &PhaseId, &PhaseId)],
    head_sha: &str,
) -> Vec<u8> {
    let mut payload = String::new();
    payload.push_str("lasagna-transition-wave-v1\n");
    for (unit_id, from_phase, to_phase) in units {
        payload.push_str("unit: ");
        payload.push_str(unit_id);
        payload.push('\n');
        payload.push_str("from-phase: ");
        payload.push_str(&from_phase.0);
        payload.push('\n');
        payload.push_str("to-phase: ");
        payload.push_str(&to_phase.0);
        payload.push('\n');
    }
    payload.push_str("head-sha: ");
    payload.push_str(head_sha);
    payload.push('\n');
    payload.into_bytes()
}

/// Escalation inputs, built by the flow layer from snapshot unit metadata —
/// never from hardcoded topology names. The core only compares paths against
/// these caller-supplied roots.
#[derive(Debug, Clone, Default)]
pub struct EscalationInputs {
    /// Root dirs of `Contract`-kind units plus the demoted unit's resolved
    /// contract dir: any dirty path under one is a contract change.
    pub contract_roots: Vec<PathBuf>,
    /// Schema-bearing dirs: `Idl`-layer dirs of every unit plus `Infra`-kind
    /// unit roots. Any dirty path under one is a schema change.
    pub schema_dirs: Vec<PathBuf>,
    /// Exact unit manifest files (from each unit's snapshot `root_files`).
    /// A dirty manifest is a schema change.
    pub manifest_paths: Vec<PathBuf>,
    /// Public-API dirs of the transitioning unit, derived from its snapshot
    /// `Ports`-layer files. A dirty path under one is a public-API change.
    pub public_api_dirs: Vec<PathBuf>,
}

pub fn has_signed_escalation(
    triggers: &[ApprovalEscalationTrigger],
    dirty: &[PathBuf],
    unit_root: &Path,
    inputs: &EscalationInputs,
) -> bool {
    let unit_root = normalize_lexical(unit_root);
    let under_any = |rel_path: &Path, roots: &[PathBuf]| {
        roots.iter().any(|root| {
            path_starts_with_os(rel_path, &normalize_lexical(root))
        })
    };
    triggers.iter().any(|trigger| {
        dirty.iter().any(|path| {
            let rel_path = normalize_lexical(path);
            let in_unit = path_starts_with_os(&rel_path, &unit_root);
            match trigger {
                ApprovalEscalationTrigger::ContractsChanged => {
                    under_any(&rel_path, &inputs.contract_roots)
                }
                ApprovalEscalationTrigger::SchemaChanged => {
                    under_any(&rel_path, &inputs.schema_dirs)
                        || inputs.manifest_paths.iter().any(|manifest| {
                            normalize_lexical(manifest) == rel_path
                        })
                }
                ApprovalEscalationTrigger::PublicApiChanged => {
                    in_unit && under_any(&rel_path, &inputs.public_api_dirs)
                }
            }
        })
    })
}




/// Resolves the contract dir owned by `unit` purely from snapshot metadata:
/// the `ContractState` owned by the unit names the contract id, whose last
/// `.`-segment is the contract unit's manifest id; the contract unit's
/// `root_dir` is the dir. Falls back to a `Contract`-kind unit whose root
/// dir is named after the unit (same convention, metadata-only). Returns
/// `None` when no contract unit exists — the caller's `checkout_restore`
/// then has nothing to restore, exactly as the old always-`Some` path did
/// when the anchor tree had no such dir.
pub fn resolve_unit_contract_dir(
    unit: &UnitState,
    contracts: &BTreeMap<ContractId, ContractState>,
    units: &[UnitState],
) -> Option<PathBuf> {
    if matches!(unit.manifest.kind, Some(UnitKind::Contract)) {
        return None;
    }
    if let Some(owned) = contracts
        .values()
        .find(|contract| contract.owner_domain.0 == unit.manifest.id.0)
    {
        if let Some(short) = owned.id.0.rsplit('.').next() {
            if let Some(dir) = units.iter().find(|candidate| {
                matches!(candidate.manifest.kind, Some(UnitKind::Contract))
                    && candidate.manifest.id.0 == short
            }) {
                return Some(dir.root_dir.clone());
            }
        }
    }
    units
        .iter()
        .find(|candidate| {
            matches!(candidate.manifest.kind, Some(UnitKind::Contract))
                && candidate
                    .root_dir
                    .file_name()
                    .map(|name| name.to_string_lossy() == unit.manifest.id.0)
                    .unwrap_or(false)
        })
        .map(|candidate| candidate.root_dir.clone())
}
