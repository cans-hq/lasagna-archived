//! Pure TS delegate specs + TypeScript semantic evaluation (ARCH §5.6).
//!
//! Specs describe work for the pipeline `DelegateRunner` (which owns process
//! spawning); semantic evaluation inspects `ParsedModule` captures. The core
//! is pure: no IO, all inputs arrive as data.

use std::collections::BTreeMap;
use std::path::PathBuf;

use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::{LineColSpan, ParsedModule};
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer, Severity};
use kernel_ir::idl::workspace::{ContractState, LayerKind, UnitState};
use plugin_abi::idl::hooks::{CompilerSpec, SemanticEvalInput};

/// Exit family for lang-* compiler/semantic faults (ARCH §5.6).
const EXIT_LANG: u8 = 5;

fn base_env() -> BTreeMap<String, String> {
    BTreeMap::from([("CI".to_string(), "1".to_string())])
}

fn is_ts(unit: &UnitState) -> bool {
    unit.manifest.language == "typescript"
}

fn phase_rank(id: &PhaseId) -> u32 {
    u32::from(id.rank_or_zero())
}

/// `tsc --noEmit` compile gate for one unit.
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

/// ESLint semantic analyzer delegate (JSON reporter for machine parsing).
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

/// Behavioral contract suite for TS-shaped contract units: vitest drives
/// `contracts/<id>/tests/**`.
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

/// Tiered unit/app tests; tier-shaped globs (`*.smoke.*`) map to vitest
/// `--grep` filters, path-shaped globs fall through to default discovery.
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

fn port_boundary_severity(rank: u32) -> Severity {
    if rank >= 3 {
        Severity::Error
    } else if rank == 2 {
        Severity::Warning
    } else {
        Severity::Info
    }
}

/// Evaluate TypeScript L4 semantics for one unit: core port-boundary
/// bypass, behavioral-contract posture, and compiler-diagnostic escalation
/// (purity/stub/loop-IO detection is owned by rule-dag-purity at L3).
/// `rule-dag-purity/require-pinned-dependencies` (P4): `package.json`
/// ranges (`^`, `~`, `*`, `latest`) are floating supply-chain surfaces.
fn unpinned_dependency_gate(
    input: &SemanticEvalInput<'_>,
    unit: &UnitState,
    phase: &PhaseId,
    rank: u32,
) -> Vec<Diagnostic> {
    if rank < 4 {
        return Vec::new();
    }
    let Some((_, text)) = input.package_manifests.iter().find(|(n, _)| n == "package.json") else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else { return Vec::new() };
    let mut diags = Vec::new();
    for section in ["dependencies", "devDependencies", "optionalDependencies"] {
        let Some(deps) = value.get(section).and_then(|d| d.as_object()) else { continue };
        for (name, spec) in deps {
            let version = spec.as_str().unwrap_or("");
            let floating = version.is_empty()
                || version == "*"
                || version == "latest"
                || version.starts_with('^')
                || version.starts_with('~')
                || version.contains(" >= ");
            if !floating {
                continue;
            }
            let mut diag = semantic_diag(
                "rule-dag-purity/require-pinned-dependencies",
                Severity::Error,
                unit,
                phase,
                &unit.root_dir.join("package.json"),
                None,
                format!("UNPINNED_DEPENDENCY_ERROR: `{name}` pinned as `{version}`"),
                "pin the exact version (x.y.z) or a content-addressed ref",
            );
            diag.exit_code = 1; // EXIT_MANIFEST per the rule registry
            diags.push(diag);
        }
    }
    diags
}

pub fn eval_ts_semantics(input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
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
                let spec = import.specifier.trim_start_matches(['{', ' ']).trim();
                // `... from "./x"` — the module path is the quoted tail.
                if let Some(idx) = spec.rfind(" from ") {
                    let tail = spec[idx + " from ".len()..].trim().trim_matches(['"', '\'']);
                    if tail.starts_with("./") || tail.starts_with("../") {
                        diags.push(semantic_diag(
                            "lang-typescript/port-boundary-bypass",
                            port_boundary_severity(rank),
                            unit,
                            phase,
                            &module.path,
                            Some(import.span),
                            format!("core module imports relative path `{tail}` directly", ),
                            "depend on a ports/ interface; adapters bind it in wiring",
                        ));
                    }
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

    diags
}
