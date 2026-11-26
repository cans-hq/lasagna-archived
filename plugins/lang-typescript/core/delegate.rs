
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::{LineColSpan, ParsedModule};
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer, Severity};
use kernel_ir::idl::workspace::{ContractState, LayerKind, UnitState};
use plugin_abi::idl::hooks::{CompilerSpec, SemanticEvalInput};

use crate::core::resolver::module_path_of;

const EXIT_LANG: u8 = 5;

fn base_env() -> BTreeMap<String, String> {
    BTreeMap::from([("CI".to_string(), "1".to_string())])
}

pub(super) fn is_ts(unit: &UnitState) -> bool {
    unit.manifest.language == "typescript"
}

pub(super) fn phase_rank(id: &PhaseId) -> u32 {
    u32::from(id.rank_or_zero())
}

pub fn tsc_spec(unit: &UnitState) -> Option<CompilerSpec> {
    if !is_ts(unit) {
        return None;
    }
    Some(CompilerSpec {
        program: "tsc".to_string(),
        args: vec!["--noEmit".to_string(), "--pretty".to_string(), "false".to_string()],
        env: base_env(),
        cwd: unit.root_dir.clone(),
    })
}

pub fn eslint_spec(unit: &UnitState) -> Option<CompilerSpec> {
    if !is_ts(unit) {
        return None;
    }
    Some(CompilerSpec {
        program: "eslint".to_string(),
        args: vec![
            "--format".to_string(),
            "json".to_string(),
            ".".to_string(),
        ],
        env: base_env(),
        cwd: unit.root_dir.clone(),
    })
}

pub fn vitest_contract_spec(contract: &ContractState) -> Option<CompilerSpec> {
    let short = contract.id.0.strip_prefix("contracts.")?;
    if short.is_empty() || short.contains('/') || short.contains("..") {
        return None;
    }
    Some(CompilerSpec {
        program: "vitest".to_string(),
        args: vec!["run".to_string(), "--reporter=json".to_string()],
        env: base_env(),
        cwd: PathBuf::from("contracts").join(short),
    })
}

pub fn vitest_unit_test_spec(unit: &UnitState, globs: &[String]) -> Option<CompilerSpec> {
    if !is_ts(unit) {
        return None;
    }
    let mut args = vec!["run".to_string(), "--reporter=json".to_string()];
    if let Some(tier) = globs.iter().find_map(|g| tier_filter(g)) {
        args.push("--grep".to_string());
        args.push(tier);
    }
    Some(CompilerSpec {
        program: "vitest".to_string(),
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

pub(super) fn module_in_unit(module: &ParsedModule, unit: &UnitState) -> bool {
    module.domain.as_ref() == Some(&unit.manifest.id)
        || module.path.strip_prefix(&unit.root_dir).is_ok()
}

pub(super) fn semantic_diag(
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
pub(super) fn semantic_diag_exit(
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

fn port_boundary_severity(rank: u32) -> Severity {
    if rank >= 3 {
        Severity::Error
    } else if rank == 2 {
        Severity::Warning
    } else {
        Severity::Info
    }
}

fn adapters_relative(spec: &str) -> bool {
    if !spec.starts_with("./") && !spec.starts_with("../") {
        return false;
    }
    let mut rest = spec;
    while let Some(stripped) = rest.strip_prefix("./").or_else(|| rest.strip_prefix("../")) {
        rest = stripped;
    }
    rest.split('/').next() == Some("adapters")
}

pub fn eval_typescript_semantics(input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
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
                let Some(spec) = module_path_of(&import.specifier) else { continue };
                if adapters_relative(&spec) {
                    diags.push(semantic_diag(
                        "lang-typescript/port-boundary-bypass",
                        port_boundary_severity(rank),
                        unit,
                        phase,
                        &module.path,
                        Some(import.span),
                        format!("core module imports adapters directly: `{spec}`"),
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
                    "lang-typescript/require-behavioral-contract-pass",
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

    diags.extend(super::dep_gates::unused_dependency_gate(input, unit, phase, rank));
    diags.extend(super::dep_gates::unpinned_dependency_gate(input, unit, phase, rank));
    diags.extend(super::dep_gates::stale_feature_flag_gate(input, unit, phase, rank));

    diags
}
