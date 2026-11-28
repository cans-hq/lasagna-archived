
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::{Diagnostic, Severity};
use kernel_ir::idl::workspace::{ContractState, LayerKind, UnitState};
use plugin_abi::idl::hooks::{CompilerSpec, SemanticEvalInput};
use plugin_abi::idl::workspace_index::semantic_diag;

use crate::core::gomod_parse::{import_paths_of, require_entries};

const EXIT_LANG: u8 = 5;

fn base_env() -> BTreeMap<String, String> {
    BTreeMap::from([("CI".to_string(), "1".to_string())])
}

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

fn tier_filter(glob: &str) -> Option<String> {
    let tier = glob.strip_prefix("*.").and_then(|g| g.strip_suffix(".*"))?;
    if tier.is_empty() || tier.contains('*') || tier.contains('.') || tier.contains('/') {
        return None;
    }
    Some(tier.to_string())
}

fn module_in_unit(module: &ParsedModule, unit: &UnitState) -> bool {
    module.domain.as_ref() == Some(&unit.manifest.id)
        || module.path.strip_prefix(&unit.root_dir).is_ok()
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

// Go has no feature-flag declaration site: a `//go:build` / `// +build`
// line is a build constraint, not a declared flag, so there is nothing
// to go stale. The previous heuristic treated a tag seen only in a
// legacy `// +build` line as "declared but never used", which fired
// STALE_FEATURE_FLAG on every file that had not yet migrated its build
// lines to `//go:build` syntax. Removed rather than repaired: staleness
// needs a declaration site, and build tags do not have one.
fn stale_feature_flag_gate() -> Vec<Diagnostic> {
    Vec::new()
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
    diags.extend(stale_feature_flag_gate());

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
