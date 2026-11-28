use kernel_ir::idl::telemetry::{Diagnostic, Severity};
use kernel_ir::idl::workspace::UnitState;
use kernel_ir::idl::lifecycle::PhaseId;
use plugin_abi::idl::hooks::SemanticEvalInput;
use plugin_abi::idl::workspace_index::semantic_diag;
use super::delegate::module_in_unit;
use super::toml_text::{array_string_items, gather_value, pyproject_of, strip_env_marker, table_field, unquote_toml_key, unquote_value, strip_toml_comment};

#[derive(Debug, Clone)]
struct DepRow {
    section: String,
    name: String,
    req: String,
    table: Option<String>,
}

fn dep_name_of(req: &str) -> String {
    let trimmed = strip_env_marker(req).trim();
    let len = trimmed
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-'))
        .unwrap_or(trimmed.len());
    trimmed[..len].to_string()
}

fn is_dep_table_section(section: &str) -> bool {
    section == "tool.poetry.dependencies"
        || section == "tool.poetry.dev-dependencies"
        || section == "dependencies"
        || section == "dev-dependencies"
        || (section.starts_with("tool.poetry.group.") && section.ends_with(".dependencies"))
}

fn pyproject_dep_rows(text: &str) -> Vec<DepRow> {
    let lines: Vec<&str> = text.lines().collect();
    let mut rows: Vec<DepRow> = Vec::new();
    let mut section = String::new();
    let mut idx = 0usize;
    while idx < lines.len() {
        let line = strip_toml_comment(lines[idx]).trim();
        idx += 1;
        if let Some(header) = line.strip_prefix('[') {
            section = unquote_toml_key(header.strip_suffix(']').unwrap_or(header));
            continue;
        }
        if line.is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let (value, idx_after) = gather_value(&lines, idx, value);
        idx = idx_after;
        let key = unquote_toml_key(key);
        if section == "project" && key == "dependencies" {
            for req in array_string_items(&value) {
                rows.push(DepRow {
                    section: "project.dependencies".to_string(),
                    name: dep_name_of(&req),
                    req,
                    table: None,
                });
            }
        } else if section == "project.optional-dependencies" {
            for req in array_string_items(&value) {
                rows.push(DepRow {
                    section: format!("project.optional-dependencies.{key}"),
                    name: dep_name_of(&req),
                    req,
                    table: None,
                });
            }
        } else if is_dep_table_section(&section) && key != "python" {
            if value.trim_start().starts_with('{') {
                let table = value
                    .trim()
                    .strip_prefix('{')
                    .and_then(|s| s.strip_suffix('}'))
                    .unwrap_or(&value)
                    .to_string();
                let version = table_field(&table, "version").unwrap_or_default();
                rows.push(DepRow { section: section.clone(), name: key, req: version, table: Some(table) });
            } else {
                rows.push(DepRow { section: section.clone(), name: key, req: unquote_value(&value), table: None });
            }
        }
    }
    rows
}

fn has_version_specifier(spec: &str) -> bool {
    ["==", ">=", "<=", "~=", "!="].iter().any(|op| spec.contains(op))
        || spec.contains('<')
        || spec.contains('>')
}

fn pep508_unpinned(req: &str) -> Option<&'static str> {
    let s = strip_env_marker(req).trim();
    let lowered = s.to_ascii_lowercase();
    if ["@ master", "@master", "@ main", "@main", "@ head", "@head"]
        .iter()
        .any(|marker| lowered.contains(marker))
    {
        return Some("VCS branch ref");
    }
    if has_version_specifier(s) {
        return None;
    }
    let name_len = s
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-'))
        .unwrap_or(s.len());
    let mut rest = s[name_len..].trim();
    if rest.starts_with('[') {
        if let Some(close) = rest.find(']') {
            rest = rest[close + 1..].trim();
        }
    }
    if rest.is_empty() {
        return Some("no version specifier");
    }
    if rest.starts_with('@') {
        return Some("direct reference without a version pin");
    }
    None
}

fn poetry_version_unpinned(version: &str) -> bool {
    let v = version.trim();
    if has_version_specifier(v) {
        return false;
    }
    if v.is_empty() || v == "*" || v == "latest" {
        return true;
    }
    if v.starts_with('^') || v.starts_with('~') {
        return true;
    }
    !v.chars().next().is_some_and(|c| c.is_ascii_digit())
}

fn is_float_branch(branch: &str) -> bool {
    matches!(branch.trim().to_ascii_lowercase().as_str(), "master" | "main" | "head")
}

fn row_unpin_reason(row: &DepRow) -> Option<String> {
    if row.section.starts_with("project.") {
        return pep508_unpinned(&row.req).map(str::to_string);
    }
    let Some(table) = row.table.as_deref() else {
        return poetry_version_unpinned(&row.req).then(|| "no exact version pin".to_string());
    };
    if row.req.is_empty() && table_field(table, "path").is_some() {
        return None; // local path dependency: not a floating registry pin
    }
    if let Some(branch) = table_field(table, "branch") {
        if is_float_branch(&branch) {
            return Some(format!("floating VCS branch `{branch}`"));
        }
    }
    poetry_version_unpinned(&row.req).then(|| "no exact version pin".to_string())
}

/// Is `rule_id` scheduled by the target phase's `PhaseSpec.rules` in the
/// workspace lifecycle schema? The schema (merged with the yaml
/// `phase_overrides` by `LifecyclePlugin::describe`) is the only rule
/// activation authority — never a hardcoded rank threshold.
fn phase_schedules(input: &SemanticEvalInput<'_>, rule_id: &str) -> bool {
    input
        .lifecycle_schema
        .phases
        .iter()
        .find(|spec| spec.id == input.target_phase)
        .is_some_and(|spec| {
            spec.rules
                .iter()
                .any(|configured| configured.rule_id.0 == rule_id)
        })
}

pub(super) fn unused_dependency_gate(
    input: &SemanticEvalInput<'_>,
    unit: &UnitState,
    phase: &PhaseId,
) -> Vec<Diagnostic> {
    if !phase_schedules(input, "rule-dag-purity/zero-unused-deps") {
        return Vec::new();
    }
    let Some(text) = pyproject_of(input) else {
        return Vec::new();
    };
    let rows = pyproject_dep_rows(text);
    if rows.is_empty() {
        return Vec::new();
    }
    let mut imported: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for module in input.modules {
        if !module_in_unit(module, unit) {
            continue;
        }
        for import in &module.raw_imports {
            imported.extend(import_roots(&import.specifier));
        }
    }
    rows.iter()
        .filter(|row| !row.name.is_empty() && !imported.contains(&normalize_dep_name(&row.name)))
        .map(|row| {
            semantic_diag(
                "rule-dag-purity/zero-unused-deps",
                Severity::Error,
                3,
                unit,
                phase,
                &unit.root_dir.join("pyproject.toml"),
                None,
                format!(
                    "UNUSED_DEPENDENCY ({}) declared in [{}] but never imported by the unit's modules",
                    row.name, row.section
                ),
                "drop the dependency from pyproject.toml or import it",
            )
        })
        .collect()
}

fn normalize_dep_name(name: &str) -> String {
    name.trim().to_ascii_lowercase().replace(['-', '.'], "_")
}

fn import_roots(specifier: &str) -> Vec<String> {
    let text = specifier.trim().trim_end_matches(';');
    let head = text.split(" import ").next().unwrap_or(text).trim();
    let mut roots: Vec<String> = Vec::new();
    for part in head.split(',') {
        let part = match part.find(" as ") {
            Some(idx) => part[..idx].trim(),
            None => part.trim(),
        };
        if part.is_empty() || part.starts_with('.') {
            continue;
        }
        let mut segments = part.split('.').filter(|seg| !seg.is_empty());
        let Some(first) = segments.next() else { continue };
        roots.push(normalize_dep_name(first));
        if let Some(second) = segments.next() {
            roots.push(normalize_dep_name(&format!("{first}_{second}")));
        }
    }
    roots
}

pub(super) fn unpinned_dependency_gate(
    input: &SemanticEvalInput<'_>,
    unit: &UnitState,
    phase: &PhaseId,
    rank: u32,
) -> Vec<Diagnostic> {
    if rank < 4 {
        return Vec::new();
    }
    let Some(text) = pyproject_of(input) else {
        return Vec::new();
    };
    let mut diags = Vec::new();
    for row in pyproject_dep_rows(text) {
        if row.name.is_empty() {
            continue;
        }
        let Some(reason) = row_unpin_reason(&row) else { continue };
        diags.push(semantic_diag(
            "rule-dag-purity/require-pinned-dependencies",
            Severity::Error,
            1,
            unit,
            phase,
            &unit.root_dir.join("pyproject.toml"),
            None,
            format!(
                "UNPINNED_DEPENDENCY_ERROR: `{}` pinned as `{}` in [{}] ({})",
                row.name, row.req, row.section, reason
            ),
            "pin the exact version (==x.y.z) or a content-addressed ref",
        ));
    }
    diags
}

fn declared_feature_flags(text: &str) -> Vec<(String, String)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut declared: Vec<(String, String)> = Vec::new();
    let mut in_table = false;
    let mut idx = 0usize;
    while idx < lines.len() {
        let line = strip_toml_comment(lines[idx]).trim();
        idx += 1;
        if let Some(header) = line.strip_prefix('[') {
            in_table = header.strip_suffix(']').unwrap_or(header).trim() == "tool.lasagna.features";
            continue;
        }
        if !in_table || line.is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let (value, idx_after) = gather_value(&lines, idx, value);
        idx = idx_after;
        let name = unquote_toml_key(key);
        if name.is_empty() {
            continue;
        }
        declared.push((name, value));
    }
    declared
}

pub(super) fn stale_feature_flag_gate(
    input: &SemanticEvalInput<'_>,
    unit: &UnitState,
    phase: &PhaseId,
) -> Vec<Diagnostic> {
    if !phase_schedules(input, "rule-dag-purity/no-stale-feature-flags") {
        return Vec::new();
    }
    let Some(text) = pyproject_of(input) else {
        return Vec::new();
    };
    let declared = declared_feature_flags(text);
    if declared.is_empty() {
        return Vec::new();
    }
    let mut used: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for module in input.modules {
        if !module_in_unit(module, unit) {
            continue;
        }
        for hit in module.captures.get("purity").into_iter().flatten() {
            let mut texts: Vec<String> = hit.metadata.values().cloned().collect();
            if let Some(symbol) = &hit.symbol {
                texts.push(symbol.clone());
            }
            if let Some(payload) = &hit.payload {
                texts.push(payload.clone());
            }
            for (flag, _) in &declared {
                if used.contains(flag) {
                    continue;
                }
                let env = flag.to_ascii_uppercase().replace('-', "_");
                if texts
                    .iter()
                    .any(|t| t.contains(&format!("LASAGNA_{env}")) || t.contains(&format!("FEATURE_{env}")))
                {
                    used.insert(flag.clone());
                }
            }
        }
    }
    for (flag, value) in &declared {
        let env = flag.to_ascii_uppercase().replace('-', "_");
        if value.contains(&format!("LASAGNA_{env}")) || value.contains(&format!("FEATURE_{env}")) {
            used.insert(flag.clone());
        }
    }
    declared
        .iter()
        .filter(|(flag, _)| flag.as_str() != "default" && !used.contains(flag))
        .map(|(flag, _)| {
            semantic_diag(
                "rule-dag-purity/no-stale-feature-flags",
                Severity::Error,
                3,
                unit,
                phase,
                &unit.root_dir.join("pyproject.toml"),
                None,
                format!("STALE_FEATURE_FLAG: `{flag}` is declared but never referenced"),
                "wire the flag to a LASAGNA_*/FEATURE_* env gate or delete the declaration",
            )
        })
        .collect()
}
