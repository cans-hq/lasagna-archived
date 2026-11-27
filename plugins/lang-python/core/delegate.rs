
use std::collections::BTreeMap;
use std::path::PathBuf;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::{Diagnostic, Severity};
use kernel_ir::idl::workspace::{ContractState, LayerKind, UnitState};
use plugin_abi::idl::hooks::{CompilerSpec, SemanticEvalInput};
use plugin_abi::idl::workspace_index::semantic_diag;

const EXIT_LANG: u8 = 5;

pub(super) fn base_env() -> BTreeMap<String, String> {
    BTreeMap::from([("CI".to_string(), "1".to_string())])
}

pub(super) fn is_python(unit: &UnitState) -> bool {
    unit.manifest.language == "python"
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

pub(super) fn tier_filter(glob: &str) -> Option<String> {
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

pub fn eval_python_semantics(input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
    let unit = input.unit;
    let phase = &input.target_phase;
    let rank = input.lifecycle_schema.rank_of(phase).unwrap_or(0);
    let mut diags: Vec<Diagnostic> = Vec::new();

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
                        EXIT_LANG,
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

    diags.extend(super::dep_gates::unused_dependency_gate(input, unit, phase, rank));
    diags.extend(super::dep_gates::unpinned_dependency_gate(input, unit, phase, rank));
    diags.extend(super::dep_gates::stale_feature_flag_gate(input, unit, phase, rank));

    diags
}
