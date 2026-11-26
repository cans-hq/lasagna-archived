
use std::collections::BTreeMap;
use std::path::PathBuf;

use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::{LineColSpan, ParsedModule};
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer, Severity};
use kernel_ir::idl::workspace::{ContractState, LayerKind, UnitState};
use plugin_abi::idl::hooks::{CompilerSpec, SemanticEvalInput};

const EXIT_LANG: u8 = 5;

fn base_env() -> BTreeMap<String, String> {
    BTreeMap::from([("CI".to_string(), "1".to_string())])
}

fn is_python(unit: &UnitState) -> bool {
    unit.manifest.language == "python"
}

fn phase_rank(id: &PhaseId) -> u32 {
    u32::from(id.rank_or_zero())
}

pub fn ruff_spec(unit: &UnitState) -> Option<CompilerSpec> {
    if !is_python(unit) {
        return None;
    }
    Some(CompilerSpec {
        program: "ruff".to_string(),
        args: vec![
            "check".to_string(),
            "--output-format".to_string(),
            "json".to_string(),
            ".".to_string(),
        ],
        env: base_env(),
        cwd: unit.root_dir.clone(),
    })
}

pub fn mypy_spec(unit: &UnitState) -> Option<CompilerSpec> {
    if !is_python(unit) {
        return None;
    }
    Some(CompilerSpec {
        program: "mypy".to_string(),
        args: vec!["--no-error-summary".to_string(), ".".to_string()],
        env: base_env(),
        cwd: unit.root_dir.clone(),
    })
}

pub fn pytest_contract_spec(contract: &ContractState) -> Option<CompilerSpec> {
    let short = contract.id.0.strip_prefix("contracts.")?;
    if short.is_empty() || short.contains('/') || short.contains("..") {
        return None;
    }
    Some(CompilerSpec {
        program: "pytest".to_string(),
        args: vec!["-q".to_string()],
        env: base_env(),
        cwd: PathBuf::from("contracts").join(short),
    })
}

pub fn pytest_unit_test_spec(unit: &UnitState, globs: &[String]) -> Option<CompilerSpec> {
    if !is_python(unit) {
        return None;
    }
    let mut args = vec!["-q".to_string()];
    if let Some(tier) = globs.iter().find_map(|g| tier_filter(g)) {
        args.push("-k".to_string());
        args.push(tier);
    }
    Some(CompilerSpec {
        program: "pytest".to_string(),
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

fn unpinned_dependency_gate(
    input: &SemanticEvalInput<'_>,
    unit: &UnitState,
    phase: &PhaseId,
    rank: u32,
) -> Vec<Diagnostic> {
    if rank < 4 {
        return Vec::new();
    }
    let Some((_, text)) = input.package_manifests.iter().find(|(n, _)| n == "pyproject.toml") else {
        return Vec::new();
    };
    let mut diags = Vec::new();
    // Only dependency tables carry version pins: `name = "pkg"` inside
    // [project] metadata is not a dependency and must not be flagged.
    let mut in_dep_section = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            let section = trimmed.trim_matches(|c| c == '[' || c == ']');
            in_dep_section = matches!(
                section,
                "project.dependencies"
                    | "project.optional-dependencies"
                    | "tool.poetry.dependencies"
                    | "dependencies"
                    | "dev-dependencies"
            );
            continue;
        }
        if !in_dep_section {
            continue;
        }
        let Some((name, rest)) = trimmed.split_once('=') else { continue };
        let rest = rest.trim().trim_start_matches('[');
        let Some(spec) = rest.strip_prefix('"').and_then(|r| r.split('"').next()) else {
            continue;
        };
        let floating = spec.is_empty()
            || spec == "*"
            || spec.starts_with('^')
            || spec.starts_with(">=")
            || spec.starts_with('~')
            || spec.starts_with('>');
        if !floating {
            continue;
        }
        let mut diag = semantic_diag(
            "rule-dag-purity/require-pinned-dependencies",
            Severity::Error,
            unit,
            phase,
            &unit.root_dir.join("pyproject.toml"),
            None,
            format!("UNPINNED_DEPENDENCY_ERROR: `{}` pinned as `{}`", name.trim(), spec),
            "pin the exact version (==x.y.z)",
        );
        diag.exit_code = 1;
        diags.push(diag);
    }
    diags
}

pub fn eval_python_semantics(input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
    let unit = input.unit;
    let phase = &input.target_phase;
    let rank = phase_rank(phase);
    let mut diags: Vec<Diagnostic> = Vec::new();
    diags.extend(unpinned_dependency_gate(input, unit, phase, rank));

    for module in input.modules {
        if !module_in_unit(module, unit) {
            continue;
        }
        let layer = module.layer;

        if layer == Some(LayerKind::Core) {
            for import in &module.raw_imports {
                let spec = import.specifier.trim();
                if spec.starts_with('.') && !spec.starts_with("..") {
                    continue;
                }
                if spec.starts_with("..") {
                    diags.push(semantic_diag(
                        "lang-python/port-boundary-bypass",
                        Severity::Warning,
                        unit,
                        phase,
                        &module.path,
                        Some(import.span),
                        format!("core module imports parent path `{spec}` directly"),
                        "depend on a ports/ protocol; adapters bind it in wiring",
                    ));
                }
            }
        }
    }

    if rank >= 3 {
        for pin in &unit.manifest.depends_on {
            if !input.published_contracts.contains(&pin.contract_id) {
                diags.push(semantic_diag(
                    "lang-python/require-behavioral-contract-pass",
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

    diags
}
