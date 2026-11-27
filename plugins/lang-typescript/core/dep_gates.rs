use std::collections::BTreeSet;
use kernel_ir::idl::telemetry::{Diagnostic, Severity};
use kernel_ir::idl::workspace::UnitState;
use kernel_ir::idl::lifecycle::PhaseId;
use plugin_abi::idl::hooks::SemanticEvalInput;
use plugin_abi::idl::workspace_index::semantic_diag;
use super::delegate::module_in_unit;
use super::resolver::module_path_of;

fn imports_package(spec: &str, dep: &str) -> bool {
    spec == dep || (spec.len() > dep.len() && spec.starts_with(dep) && spec.as_bytes()[dep.len()] == b'/')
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
    let mut diags = Vec::new();
    for (name, text) in input.package_manifests {
        if !name.ends_with("package.json") {
            continue;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else { continue };
        let mut declared: Vec<String> = Vec::new();
        for section in ["dependencies", "optionalDependencies", "peerDependencies"] {
            if let Some(deps) = value.get(section).and_then(|d| d.as_object()) {
                declared.extend(deps.keys().cloned());
            }
        }
        declared.sort();
        declared.dedup();
        let mut used: BTreeSet<String> = BTreeSet::new();
        for module in input.modules {
            if !module_in_unit(module, unit) {
                continue;
            }
            for import in &module.raw_imports {
                let Some(spec) = module_path_of(&import.specifier) else { continue };
                if spec.starts_with("./") || spec.starts_with("../") || spec.starts_with('#') {
                    continue;
                }
                for dep in &declared {
                    if imports_package(&spec, dep) {
                        used.insert(dep.clone());
                    }
                }
            }
        }
        for dep in &declared {
            if used.contains(dep) {
                continue;
            }
            diags.push(semantic_diag(
                "rule-dag-purity/zero-unused-deps",
                Severity::Error,
                3,
                unit,
                phase,
                &unit.root_dir.join(name),
                None,
                format!("UNUSED_DEPENDENCY: `{dep}` is declared in package.json but never imported"),
                "drop the dependency from package.json or import it",
            ));
        }
    }
    diags
}

fn dependency_version(spec: &serde_json::Value) -> String {
    match spec {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Object(map) => map
            .get("version")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        _ => String::new(),
    }
}

fn version_unpinned(version: &str) -> bool {
    if version.starts_with("workspace:") {
        return false;
    }
    if version.is_empty() || version == "*" || version == "latest" {
        return true;
    }
    if version.starts_with("github:") || version.starts_with("git+") || version.starts_with("git@") {
        return !version.contains('#');
    }
    if let Some(path) = version.strip_prefix("file:") {
        return path == ".." || path.starts_with("../") || path.starts_with('/');
    }
    if !version.starts_with('.') && version.contains('/') && !version.contains('#') {
        return true;
    }
    version.contains('^') || version.contains('~') || version.contains(" >= ")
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
    let mut diags = Vec::new();
    for (name, text) in input.package_manifests {
        if !name.ends_with("package.json") {
            continue;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else { continue };
        for section in ["dependencies", "devDependencies", "peerDependencies", "optionalDependencies"] {
            let Some(deps) = value.get(section).and_then(|d| d.as_object()) else { continue };
            for (dep, spec) in deps {
                let version = dependency_version(spec);
                if !version_unpinned(&version) {
                    continue;
                }
                diags.push(semantic_diag(
                    "rule-dag-purity/require-pinned-dependencies",
                    Severity::Error,
                    1,
                    unit,
                    phase,
                    &unit.root_dir.join(name),
                    None,
                    format!("UNPINNED_DEPENDENCY_ERROR: `{dep}` pinned as `{version}` in [{section}]"),
                    "pin the exact version (x.y.z), a commit ref, or an in-repo file: path",
                ));
            }
        }
    }
    diags
}

fn declared_feature_flags(value: &serde_json::Value) -> Vec<String> {
    let mut flags: Vec<String> = Vec::new();
    let holders = [value.get("featureFlags"), value.get("lasagna").and_then(|l| l.get("featureFlags"))];
    for node in holders.into_iter().flatten() {
        match node {
            serde_json::Value::Array(items) => {
                flags.extend(items.iter().filter_map(|i| i.as_str()).map(str::to_string))
            }
            serde_json::Value::Object(map) => flags.extend(map.keys().cloned()),
            _ => {}
        }
    }
    flags.sort();
    flags.dedup();
    flags
}

fn contains_whole(haystack: &str, needle: &str) -> bool {
    let mut start = 0;
    while let Some(found) = haystack[start..].find(needle) {
        let at = start + found;
        let end = at + needle.len();
        let before_ok = haystack[..at]
            .chars()
            .next_back()
            .is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
        let after_ok = haystack[end..]
            .chars()
            .next()
            .is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
        if before_ok && after_ok {
            return true;
        }
        start = end;
    }
    false
}

fn flag_used_in(text: &str, flag: &str) -> bool {
    let norm = flag.to_ascii_uppercase().replace('-', "_");
    [
        flag.to_string(),
        norm.clone(),
        format!("LASAGNA_{norm}"),
        format!("FEATURE_{norm}"),
    ]
    .iter()
    .any(|needle| contains_whole(text, needle))
}

pub(super) fn stale_feature_flag_gate(
    input: &SemanticEvalInput<'_>,
    unit: &UnitState,
    phase: &PhaseId,
) -> Vec<Diagnostic> {
    if !phase_schedules(input, "rule-dag-purity/no-stale-feature-flags") {
        return Vec::new();
    }
    let Some((_, text)) = input.package_manifests.iter().find(|(n, _)| n.ends_with("package.json")) else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else { return Vec::new() };
    let declared = declared_feature_flags(&value);
    if declared.is_empty() {
        return Vec::new();
    }
    let mut used: BTreeSet<String> = BTreeSet::new();
    for module in input.modules {
        if !module_in_unit(module, unit) {
            continue;
        }
        for hits in module.captures.values() {
            for hit in hits {
                for text in hit.symbol.iter().chain(hit.payload.iter()).chain(hit.metadata.values()) {
                    for flag in &declared {
                        if !used.contains(flag) && flag_used_in(text, flag) {
                            used.insert(flag.clone());
                        }
                    }
                }
            }
        }
    }
    declared
        .iter()
        .filter(|flag| !used.contains(*flag))
        .map(|flag| {
            semantic_diag(
                "rule-dag-purity/no-stale-feature-flags",
                Severity::Error,
                3,
                unit,
                phase,
                &unit.root_dir.join("package.json"),
                None,
                format!("STALE_FEATURE_FLAG: `{flag}` is declared but never referenced"),
                "wire the flag to a process.env gate or delete the declaration",
            )
        })
        .collect()
}
