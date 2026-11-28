
use std::collections::BTreeSet;
use std::path::PathBuf;

use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::telemetry::{Diagnostic, Severity};
use kernel_ir::idl::workspace::{ContractState, LayerKind, UnitState};
use plugin_abi::idl::hooks::{CompilerSpec, SemanticEvalInput};
use plugin_abi::idl::lang_shared::{base_env, tier_filter, module_in_unit, phase_schedules};
use plugin_abi::idl::workspace_index::semantic_diag;

use crate::core::gomod_parse::{import_paths_of, require_entries};

const EXIT_LANG: u8 = 5;


fn is_go(unit: &UnitState) -> bool {
    unit.manifest.language == "go"
}

pub fn go_vet_spec(unit: &UnitState) -> Option<CompilerSpec> {
    if !is_go(unit) {
        return None;
    }
    Some(CompilerSpec {
        program: "go".to_string(),
        args: vec!["vet".to_string(), "./...".to_string()],
        env: base_env(),
        cwd: unit.root_dir.clone(),
    })
}

pub fn golangci_lint_spec(unit: &UnitState) -> Option<CompilerSpec> {
    if !is_go(unit) {
        return None;
    }
    Some(CompilerSpec {
        program: "staticcheck".to_string(),
        args: vec!["-f".to_string(), "json".to_string(), "./...".to_string()],
        env: base_env(),
        cwd: unit.root_dir.clone(),
    })
}

pub fn go_test_contract_spec(contract: &ContractState) -> Option<CompilerSpec> {
    let short = contract.id.0.strip_prefix("contracts.")?;
    if short.is_empty() || short.contains('/') || short.contains("..") {
        return None;
    }
    Some(CompilerSpec {
        program: "go".to_string(),
        args: vec!["test".to_string(), "./...".to_string(), "-json".to_string()],
        env: base_env(),
        cwd: PathBuf::from("contracts").join(short),
    })
}

pub fn go_unit_test_spec(unit: &UnitState, globs: &[String]) -> Option<CompilerSpec> {
    if !is_go(unit) {
        return None;
    }
    let mut args = vec!["test".to_string(), "./...".to_string(), "-json".to_string()];
    if let Some(tier) = globs.iter().find_map(|g| tier_filter(g)) {
        args.push("-run".to_string());
        args.push(format!("(?i){tier}"));
    }
    Some(CompilerSpec {
        program: "go".to_string(),
        args,
        env: base_env(),
        cwd: unit.root_dir.clone(),
    })
}


fn unused_dependency_gate(
    input: &SemanticEvalInput<'_>,
    unit: &UnitState,
    phase: &PhaseId,
) -> Vec<Diagnostic> {
    if !phase_schedules(input, "rule-dag-purity/zero-unused-deps") {
        return Vec::new();
    }
    let mut diags = Vec::new();
    for (name, text) in input.package_manifests {
        if !name.ends_with("go.mod") {
            continue;
        }
        let entries = require_entries(text);
        let required: Vec<&str> = entries
            .iter()
            .filter(|req| !req.indirect)
            .map(|req| req.path.as_str())
            .collect();
        if required.is_empty() {
            continue;
        }
        let mut used: BTreeSet<&str> = BTreeSet::new();
        for module in input.modules {
            if !module_in_unit(module, unit) {
                continue;
            }
            for import in &module.raw_imports {
                for spec in import_paths_of(&import.specifier) {
                    for path in &required {
                        if spec.as_str() == *path || spec.starts_with(&format!("{path}/")) {
                            used.insert(path);
                        }
                    }
                }
            }
        }
        for path in required {
            if used.contains(path) {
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
                format!("UNUSED_DEPENDENCY ({path})"),
                "drop the dependency from the unit manifest or use it",
            ));
        }
    }
    diags
}

fn unpinned_dependency_gate(
    input: &SemanticEvalInput<'_>,
    unit: &UnitState,
    phase: &PhaseId,
) -> Vec<Diagnostic> {
    if !phase_schedules(input, "rule-dag-purity/require-pinned-dependencies") {
        return Vec::new();
    }
    let mut diags = Vec::new();
    for (name, text) in input.package_manifests {
        if !name.ends_with("go.mod") {
            continue;
        }
        for req in require_entries(text) {
            // Transitive `// indirect` requirements are go's bookkeeping for
            // the module graph, not a pin this unit chose: consistent with
            // unused_dependency_gate, they are exempt from the pin audit.
            if req.indirect {
                continue;
            }
            if req.version == "master" || req.version == "main" || req.version == "latest" {
                diags.push(semantic_diag(
                    "rule-dag-purity/require-pinned-dependencies",
                    Severity::Error,
                    1,
                    unit,
                    phase,
                    &unit.root_dir.join(name),
                    None,
                    format!("UNPINNED_DEPENDENCY_ERROR: branch ref `{}`", req.version),
                    "require the immutable tag / pseudo-version instead of a branch",
                ));
            } else if req.version.is_empty() {
                diags.push(semantic_diag(
                    "rule-dag-purity/require-pinned-dependencies",
                    Severity::Error,
                    1,
                    unit,
                    phase,
                    &unit.root_dir.join(name),
                    None,
                    format!("UNPINNED_DEPENDENCY_ERROR: versionless require `{}`", req.path),
                    "require an immutable tag or pseudo-version instead of a floating ref",
                ));
            }
        }
    }
    diags
}

/// Runtime/architecture build tags (Go's own reserved vocabulary) that a
/// user feature flag must never be confused with.
const RUNTIME_BUILD_TAGS: &[&str] = &[
    "aix", "android", "darwin", "dragonfly", "freebsd", "illumos", "ios", "js", "linux",
    "netbsd", "openbsd", "plan9", "solaris", "wasip1", "windows", "unix", "386", "amd64",
    "arm", "arm64", "loong64", "mips", "mips64", "mips64le", "mipsle", "ppc64", "ppc64le",
    "riscv64", "s390x", "wasm", "cgo", "ignore", "race", "msan", "asan", "netgo", "purego",
];

/// A build-constraint comment split into (modern `//go:build`?, user
/// tags): the tag tokens minus Go's reserved runtime vocabulary.
fn build_tag_comment(comment: &str) -> Option<(bool, Vec<String>)> {
    let trimmed = comment.trim_start();
    let (modern, body) = if let Some(rest) = trimmed.strip_prefix("//go:build") {
        (true, rest)
    } else {
        let rest = trimmed.strip_prefix("//")?.trim_start();
        (false, rest.strip_prefix("+build")?)
    };
    let tags = body
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-'))
        .filter(|tag| {
            !tag.is_empty()
                && !tag.starts_with('.')
                && !tag.starts_with('-')
                && !tag.chars().next().is_some_and(|c| c.is_ascii_digit())
                && !tag.starts_with("go1.")
                && !RUNTIME_BUILD_TAGS.contains(&tag)
        })
        .map(str::to_string)
        .collect();
    Some((modern, tags))
}

/// Stale feature-flag gate (P3 WO A1 task 5, restored with the
/// PhaseSpec-schedule gate the TypeScript/Python twins carry): a user
/// build tag that appears ONLY in legacy `// +build` lines and never in a
/// modern `//go:build` constraint is stale — the flag's migration never
/// landed. Scheduled phases only (the rule id matches the schema's
/// `no-stale-feature-flags` PhaseSpec rule); Go's reserved runtime tags
/// are never user flags.
fn stale_feature_flag_gate(
    input: &SemanticEvalInput<'_>,
    unit: &UnitState,
    phase: &PhaseId,
) -> Vec<Diagnostic> {
    if !phase_schedules(input, "rule-dag-purity/no-stale-feature-flags") {
        return Vec::new();
    }
    let mut declared: BTreeSet<String> = BTreeSet::new();
    let mut used: BTreeSet<String> = BTreeSet::new();
    for module in input.modules {
        if !module_in_unit(module, unit) {
            continue;
        }
        for hit in module.captures.get("purity").into_iter().flatten() {
            let comment: &str = match hit.metadata.get("purity_build") {
                Some(text) => text.as_str(),
                None => match hit.payload.as_deref() {
                    Some(text) => text,
                    None => continue,
                },
            };
            let Some((modern, tags)) = build_tag_comment(comment) else {
                continue;
            };
            for tag in tags {
                if modern {
                    used.insert(tag.clone());
                }
                declared.insert(tag);
            }
        }
    }
    declared
        .difference(&used)
        .map(|tag| {
            semantic_diag(
                "rule-dag-purity/no-stale-feature-flags",
                Severity::Error,
                3,
                unit,
                phase,
                &unit.root_dir.join("go.mod"),
                None,
                format!(
                    "STALE_FEATURE_FLAG: `{tag}` is declared but never referenced by a `//go:build` constraint"
                ),
                "port the `// +build` line to `//go:build` or delete the stale flag",
            )
        })
        .collect()
}

pub fn eval_go_semantics(input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
    let unit = input.unit;
    let phase = &input.target_phase;
    let rank = input.lifecycle_schema.phase_rank(phase).unwrap_or(0);
    let mut diags: Vec<Diagnostic> = Vec::new();

    for module in input.modules {
        if !module_in_unit(module, unit) {
            continue;
        }
        let layer = module.layer;

        if layer == Some(LayerKind::Core) {
            for import in &module.raw_imports {
                for spec in import_paths_of(&import.specifier) {
                    if !(spec.starts_with("./") || spec.starts_with("../")) {
                        continue;
                    }
                    diags.push(semantic_diag(
                        "lang-go/port-boundary-bypass",
                        Severity::Warning,
                        EXIT_LANG,
                        unit,
                        phase,
                        &module.path,
                        Some(import.span),
                        format!("core module imports relative path `{spec}` directly"),
                        "depend on a ports/ interface; adapters bind it in wiring",
                    ));
                }
            }
        }
    }

    if rank >= 3 {
        for pin in &unit.manifest.depends_on {
            if !input.published_contracts.contains(&pin.contract_id) {
                diags.push(semantic_diag(
                    "lang-go/require-behavioral-contract-pass",
                    Severity::Warning,
                    EXIT_LANG,
                    unit,
                    phase,
                    &unit.root_dir.join("manifest.yaml"),
                    None,
                    format!("dependency {} is not a published contract", pin.contract_id.0),
                    "publish the contract anchor before promoting (lasagna contract pin)",
                ));
            }
        }
    }

    diags.extend(unused_dependency_gate(input, unit, phase));
    diags.extend(unpinned_dependency_gate(input, unit, phase));
    diags.extend(stale_feature_flag_gate(input, unit, phase));

    for diag in input.compiler_diagnostics {
        let stub_shaped = diag.message.contains("todo")
            || diag.message.contains("unimplemented")
            || diag.message.contains("stub")
            || diag.rule_id.contains("stub");
        if rank >= 3 && stub_shaped && diag.severity != Severity::Error {
            let mut escalated = diag.clone();
            escalated.severity = Severity::Error;
            escalated.exit_code = EXIT_LANG;
            escalated.unit = Some(unit.manifest.id.0.clone());
            escalated.domain = Some(unit.manifest.id.clone());
            escalated.phase = Some(phase.clone());
            escalated.message =
                format!("{} [escalated: zero-stubs at {}]", escalated.message, phase.0);
            diags.push(escalated);
        }
    }

    diags
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modern_go_build_tags_parse_without_runtime_noise() {
        let (modern, tags) = build_tag_comment("//go:build linux && feature_x").unwrap();
        assert!(modern);
        assert_eq!(tags, vec!["feature_x".to_string()]);
    }

    #[test]
    fn legacy_build_tags_marked_not_modern() {
        let (modern, tags) = build_tag_comment("// +build feature_x, go1.21").unwrap();
        assert!(!modern);
        assert_eq!(tags, vec!["feature_x".to_string()]);
    }

    #[test]
    fn non_build_comments_do_not_parse() {
        assert!(build_tag_comment("// just a comment").is_none());
        assert!(build_tag_comment("fn f() {}").is_none());
    }
}
