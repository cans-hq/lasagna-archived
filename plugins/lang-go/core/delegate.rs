
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::{LineColSpan, ParsedModule};
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer, Severity};
use kernel_ir::idl::workspace::{ContractState, LayerKind, UnitState};
use plugin_abi::idl::hooks::{CompilerSpec, SemanticEvalInput};

use crate::core::gomod_parse::{import_paths_of, require_entries};

const EXIT_LANG: u8 = 5;

fn base_env() -> BTreeMap<String, String> {
    BTreeMap::from([("CI".to_string(), "1".to_string())])
}

fn is_go(unit: &UnitState) -> bool {
    unit.manifest.language == "go"
}

fn phase_rank(id: &PhaseId) -> u32 {
    u32::from(id.rank_or_zero())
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

fn semantic_diag(
    rule_id: &str,
    severity: Severity,
    unit: &UnitState,
    phase: &PhaseId,
    file: &PathBuf,
    span: Option<LineColSpan>,
    message: String,
    hint: &str,
) -> Diagnostic {
    Diagnostic {
        rule_id: rule_id.to_string(),
        severity,
        domain: Some(unit.manifest.id.clone()),
        file: file.clone(),
        span,
        message,
        agent_fix_hint: hint.to_string(),
        exit_code: EXIT_LANG,
        pipeline_layer: PipelineLayer::L4,
        unit: Some(unit.manifest.id.0.clone()),
        phase: Some(phase.clone()),
        symbol: None,
        snippet: None,
        actions: Vec::new(),
    }
}

#[allow(clippy::too_many_arguments)]
fn semantic_diag_exit(
    rule_id: &str,
    severity: Severity,
    exit: u8,
    unit: &UnitState,
    phase: &PhaseId,
    file: &PathBuf,
    span: Option<LineColSpan>,
    message: String,
    hint: &str,
) -> Diagnostic {
    let mut diag = semantic_diag(rule_id, severity, unit, phase, file, span, message, hint);
    diag.exit_code = exit;
    diag
}

fn unused_dependency_gate(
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
            diags.push(semantic_diag_exit(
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
    rank: u32,
) -> Vec<Diagnostic> {
    if rank < 4 {
        return Vec::new();
    }
    let mut diags = Vec::new();
    for (name, text) in input.package_manifests {
        if !name.ends_with("go.mod") {
            continue;
        }
        for req in require_entries(text) {
            if req.version == "master" || req.version == "main" || req.version == "latest" {
                diags.push(semantic_diag_exit(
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
                diags.push(semantic_diag_exit(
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

const RUNTIME_BUILD_TAGS: &[&str] = &[
    "aix", "android", "darwin", "dragonfly", "freebsd", "illumos", "ios", "js", "linux",
    "netbsd", "openbsd", "plan9", "solaris", "wasip1", "windows", "unix", "386", "amd64",
    "arm", "arm64", "loong64", "mips", "mips64", "mips64le", "mipsle", "ppc64", "ppc64le",
    "riscv64", "s390x", "wasm", "cgo", "ignore", "race", "msan", "asan", "netgo", "purego",
];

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

fn stale_feature_flag_gate(
    input: &SemanticEvalInput<'_>,
    unit: &UnitState,
    phase: &PhaseId,
    rank: u32,
) -> Vec<Diagnostic> {
    if rank < 4 {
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
            semantic_diag_exit(
                "rule-dag-purity/no-stale-feature-flags",
                Severity::Error,
                3,
                unit,
                phase,
                &unit.root_dir.join("go.mod"),
                None,
                format!("STALE_FEATURE_FLAG: `{tag}` is declared but never referenced by a `//go:build` constraint"),
                "port the `// +build` line to `//go:build` or delete the stale flag",
            )
        })
        .collect()
}

pub fn eval_go_semantics(input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
    let unit = input.unit;
    let phase = &input.target_phase;
    let rank = phase_rank(phase);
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

    diags.extend(unused_dependency_gate(input, unit, phase, rank));
    diags.extend(unpinned_dependency_gate(input, unit, phase, rank));
    diags.extend(stale_feature_flag_gate(input, unit, phase, rank));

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
