
// lasagna-ignore: ctx-bpe/token-budget (reason: scope guard helpers; split by guard family at P4, until: P4, approved_by: p3-boot-slice)
use std::path::{Component, Path, PathBuf};

use globset::GlobBuilder;
use kernel_ir::idl::lifecycle::{ApprovalEscalationTrigger, PhaseId, PhaseSpec, WriteAccess};
use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, PipelineLayer, Severity, UnitScopeSpec};
use kernel_ir::idl::workspace::{DomainId, UnitKind, UnitState};

const MACRO_UNIT_ROOTS: [&str; 9] = [
    "contracts", "apps", "domains", "plugins", "crates", "packages", "platform", "infra", "frontend",
];


const KERNEL_SYNC_EXEMPT: &str = "REPO_MAP.md";
/// Kernel-synced control files whose only legal mutation is the fenced
/// harness write (L0 `fence_update_only` tolerates exactly that shape and
/// hard-fails anything else). L6 must not re-deny their unowned dirty state.
fn is_kernel_sync_exempt(rel_path: &Path) -> bool {
    rel_path == Path::new(KERNEL_SYNC_EXEMPT) || rel_path == Path::new("AGENTS.md")
}

const ALLOWED_TEMPLATE_VARS: [&str; 6] =
    ["command", "scope", "trace_id", "phase", "timestamp", "ext"];

#[derive(Debug, Clone, Default)]
pub struct ScopeEvalResult {
    pub diagnostics: Vec<Diagnostic>,
    pub violating_paths: Vec<PathBuf>,
}


pub fn normalize_lexical(path: &Path) -> PathBuf {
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

fn matches_hard_lock(rel_path: &Path, lock: &str) -> bool {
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


fn resolve_rule_alternatives(target: &str, unit_root: Option<&Path>) -> Vec<String> {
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
                || MACRO_UNIT_ROOTS.iter().any(|root| {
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

fn unit_write_access(unit: &UnitScopeSpec, rel_path: &Path) -> Option<WriteAccess> {
    for rule in &unit.phase.write_rules {
        let matches = resolve_rule_alternatives(&rule.target, Some(&unit.root_dir))
            .iter()
            .any(|pattern| matches_glob_pattern(pattern, rel_path));
        if matches {
            return Some(rule.access);
        }
    }
    None
}

fn phase_write_access(phase: &PhaseSpec, rel_path: &Path) -> Option<WriteAccess> {
    for rule in &phase.write_rules {
        let matches = resolve_rule_alternatives(&rule.target, None)
            .iter()
            .any(|pattern| matches_glob_pattern(pattern, rel_path));
        if matches {
            return Some(rule.access);
        }
    }
    None
}


pub(crate) fn scope_allowed_roots(scope: &ExecutionScope, units: &[UnitScopeSpec]) -> Vec<PathBuf> {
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
            roots.extend(writable_rule_roots(unit));
        }
        return roots;
    }
    // No static category table: derive the candidate roots from the actual
    // workspace topology (the top segments of the mapped unit roots), so a
    // scope naming an unmapped unit still resolves against real roots.
    let mut top_segments: Vec<String> = units
        .iter()
        .filter_map(|unit| {
            normalize_lexical(&unit.root_dir)
                .components()
                .next()
                .map(|component| component.as_os_str().to_string_lossy().into_owned())
        })
        .collect();
    top_segments.sort();
    top_segments.dedup();
    top_segments
        .into_iter()
        .map(|segment| PathBuf::from(segment).join(target))
        .collect()
}

fn writable_rule_roots(unit: &UnitScopeSpec) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    for rule in &unit.phase.write_rules {
        if !matches!(rule.access, WriteAccess::Writable | WriteAccess::AdditiveContractOnly) {
            continue;
        }
        for pattern in resolve_rule_alternatives(&rule.target, Some(&unit.root_dir)) {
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

pub(crate) fn out_of_scope(rel_path: &Path, allowed_roots: &[PathBuf]) -> bool {
    if allowed_roots.is_empty() {
        return false;
    }
    if is_kernel_sync_exempt(rel_path) {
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
) -> ScopeEvalResult {
    let mut result = ScopeEvalResult::default();
    let allowed_roots = scope_allowed_roots(scope, &[]);
    let phase_id = phase.id.clone();
    for path in dirty {
        let rel_path = normalize_lexical(path);
        if is_newly_added(&rel_path, added) && is_legacy_expansion(&rel_path, legacy_paths) {
            result.diagnostics.push(legacy_diagnostic(&rel_path, None));
            result.violating_paths.push(rel_path.clone());
        }
        if out_of_scope(&rel_path, &allowed_roots) {
            result.diagnostics.push(scope_diagnostic(&rel_path, scope, None));
            result.violating_paths.push(rel_path.clone());
        }
        match phase_write_access(phase, &rel_path) {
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
) -> ScopeEvalResult {
    let mut result = ScopeEvalResult::default();
    let allowed_roots = scope_allowed_roots(scope, units);
    for path in dirty {
        let rel_path = normalize_lexical(path);
        let owning_unit = units
            .iter()
            .find(|unit| path_starts_with_os(&rel_path, &normalize_lexical(&unit.root_dir)));
        if is_newly_added(&rel_path, added) && is_legacy_expansion(&rel_path, legacy_paths) {
            result.diagnostics.push(legacy_diagnostic(&rel_path, owning_unit));
            result.violating_paths.push(rel_path.clone());
        }
        if out_of_scope(&rel_path, &allowed_roots) {
            result.diagnostics.push(scope_diagnostic(&rel_path, scope, owning_unit));
            result.violating_paths.push(rel_path.clone());
        }
        if let Some(unit) = owning_unit {
            match unit_write_access(unit, &rel_path) {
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
        } else if !is_kernel_sync_exempt(&rel_path) {
            let mut granted = false;
            let mut denied: Option<(&UnitScopeSpec, Option<WriteAccess>)> = None;
            for unit in units {
                match phase_write_access(&unit.phase, &rel_path) {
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



pub fn validate_filename_template(template: &str) -> Result<(), String> {
    let allowed = ALLOWED_TEMPLATE_VARS.join(", ");
    let mut inside_variable = false;
    let mut variable = String::new();
    for character in template.chars() {
        match character {
            '{' => {
                if inside_variable {
                    return Err(format!(
                        "invalid filename_template `{template}`: nested `{{` in `{{{variable}}}`"
                    ));
                }
                inside_variable = true;
                variable.clear();
            }
            '}' => {
                if !inside_variable {
                    return Err(format!(
                        "invalid filename_template `{template}`: unmatched `}}`"
                    ));
                }
                inside_variable = false;
                if variable.is_empty() {
                    return Err(format!(
                        "invalid filename_template `{template}`: empty variable `{{}}`"
                    ));
                }
                if !ALLOWED_TEMPLATE_VARS.contains(&variable.as_str()) {
                    return Err(format!(
                        "unknown filename_template variable `{{{variable}}}` (allowed: {allowed})"
                    ));
                }
                variable.clear();
            }
            character if inside_variable => variable.push(character),
            _ => {}
        }
    }
    if inside_variable {
        return Err(format!("invalid filename_template `{template}`: unterminated `{{`"));
    }
    Ok(())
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



pub fn has_signed_escalation(
    triggers: &[ApprovalEscalationTrigger],
    dirty: &[PathBuf],
    unit_root: &Path,
) -> bool {
    let unit_root = normalize_lexical(unit_root);
    triggers.iter().any(|trigger| {
        dirty.iter().any(|path| {
            let rel_path = normalize_lexical(path);
            let in_unit = path_starts_with_os(&rel_path, &unit_root);
            match trigger {
                ApprovalEscalationTrigger::ContractsChanged => {
                    has_path_component(&rel_path, "contracts")
                }
                ApprovalEscalationTrigger::SchemaChanged => {
                    has_path_component(&rel_path, "idl")
                        || file_name_contains(&rel_path, "schema")
                        || has_extension(&rel_path, "sql")
                        || under_infra_root(&rel_path)
                        || file_name_eq(&rel_path, "manifest.yaml")
                }
                ApprovalEscalationTrigger::PublicApiChanged => {
                    in_unit && (is_unit_layer(&rel_path, &unit_root, "ports")
                        || is_unit_layer(&rel_path, &unit_root, "contracts"))
                }
            }
        })
    })
}

fn has_path_component(path: &Path, component: &str) -> bool {
    path.components().any(|candidate| {
        candidate
            .as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(component)
    })
}

fn file_name_contains(path: &Path, needle: &str) -> bool {
    path.file_name()
        .map(|name| name.to_string_lossy().to_lowercase().contains(needle))
        .unwrap_or(false)
}

fn has_extension(path: &Path, ext: &str) -> bool {
    path.extension()
        .map(|candidate| candidate.to_string_lossy().eq_ignore_ascii_case(ext))
        .unwrap_or(false)
}

fn under_infra_root(path: &Path) -> bool {
    path.components()
        .next()
        .map(|component| {
            component
                .as_os_str()
                .to_string_lossy()
                .eq_ignore_ascii_case("infra")
        })
        .unwrap_or(false)
}

fn file_name_eq(path: &Path, name: &str) -> bool {
    path.file_name()
        .map(|candidate| candidate.to_string_lossy().eq_ignore_ascii_case(name))
        .unwrap_or(false)
}



fn is_unit_layer(rel_path: &Path, unit_root: &Path, layer: &str) -> bool {
    let relative = rel_path.as_os_str();
    let root_bytes = unit_root.as_os_str();
    let prefix: &str = &root_bytes.to_string_lossy();
    if let Some(stripped) = relative.to_string_lossy().strip_prefix(prefix) {
        let stripped = stripped.trim_start_matches('/');
        return Path::new(stripped)
            .components()
            .next()
            .map(|component| component.as_os_str().to_string_lossy().into_owned())
            .unwrap_or_default()
            .eq_ignore_ascii_case(layer);
    }
    let first_segment = Path::new(relative)
        .components()
        .next()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .unwrap_or_default();
    first_segment.eq_ignore_ascii_case(layer)
}




pub fn resolve_unit_contract_dir(unit: &UnitState) -> Option<PathBuf> {
    if matches!(unit.manifest.kind, Some(UnitKind::Contract)) {
        return None;
    }
    let repo_root = unit.root_dir.ancestors().nth(2)?;
    Some(repo_root.join("contracts").join(unit.manifest.id.0.clone()))
}
