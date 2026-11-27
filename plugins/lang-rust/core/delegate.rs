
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

fn is_rust(unit: &UnitState) -> bool {
    unit.manifest.language == "rust"
}

fn phase_rank(id: &PhaseId) -> u32 {
    u32::from(id.rank_or_zero())
}

pub fn cargo_check_spec(unit: &UnitState, package_name: &str) -> Option<CompilerSpec> {
    if !is_rust(unit) {
        return None;
    }
    Some(CompilerSpec {
        program: "cargo".to_string(),
        args: vec![
            "check".to_string(),
            "--message-format=json".to_string(),
            "--profile".to_string(),
            "min-res".to_string(),
            "-p".to_string(),
            package_name.to_string(),
        ],
        env: base_env(),
        cwd: unit.root_dir.clone(),
    })
}

pub fn cargo_clippy_spec(unit: &UnitState, package_name: &str) -> Option<CompilerSpec> {
    if !is_rust(unit) {
        return None;
    }
    Some(CompilerSpec {
        program: "cargo".to_string(),
        args: vec![
            "clippy".to_string(),
            "--message-format=json".to_string(),
            "--profile".to_string(),
            "min-res".to_string(),
            "-p".to_string(),
            package_name.to_string(),
        ],
        env: base_env(),
        cwd: unit.root_dir.clone(),
    })
}

pub fn cargo_contract_test_spec(contract: &ContractState) -> Option<CompilerSpec> {
    let short = contract.id.0.strip_prefix("contracts.")?;
    if short.is_empty() || short.contains('/') || short.contains("..") {
        return None;
    }
    Some(CompilerSpec {
        program: "cargo".to_string(),
        args: vec![
            "test".to_string(),
            "--profile".to_string(),
            "min-res".to_string(),
            "-p".to_string(),
            short.to_string(),
        ],
        env: base_env(),
        cwd: PathBuf::from("contracts").join(short),
    })
}

pub fn cargo_unit_test_spec(unit: &UnitState, globs: &[String]) -> Option<CompilerSpec> {
    if !is_rust(unit) {
        return None;
    }
    let mut args = vec![
        "test".to_string(),
        "--profile".to_string(),
        "min-res".to_string(),
    ];
    if let Some(tier) = globs.iter().find_map(|glob| tier_filter(glob)) {
        args.push(tier);
    }
    Some(CompilerSpec {
        program: "cargo".to_string(),
        args,
        env: base_env(),
        cwd: unit.root_dir.clone(),
    })
}

fn tier_filter(glob: &str) -> Option<String> {
    let tier = glob
        .strip_prefix("*.")
        .and_then(|g| g.strip_suffix(".*"))?;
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
    // Manifest parity with lang-go: declared [dependencies] cross-checked
    // against the unit's real import roots, not only compiler noise.
    let Some((manifest_name, text)) = input
        .package_manifests
        .iter()
        .find(|(n, _)| n.ends_with("Cargo.toml"))
    else {
        return Vec::new();
    };
    let Ok(manifest) = cargo_toml::Manifest::from_str(text) else {
        return Vec::new();
    };
    let mut declared: Vec<String> = manifest
        .dependencies
        .keys()
        .map(|dep| dep.replace('-', "_"))
        .collect();
    declared.sort();
    declared.dedup();
    if declared.is_empty() {
        return Vec::new();
    }
    let mut used: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for module in input.modules {
        if !module_in_unit(module, unit) {
            continue;
        }
        for import in &module.raw_imports {
            let first = import
                .specifier
                .split("::")
                .next()
                .unwrap_or("")
                .trim();
            if !first.is_empty() {
                used.insert(first.replace('-', "_"));
            }
        }
    }
    let mut diags = Vec::new();
    for dep in declared {
        if used.contains(&dep) {
            continue;
        }
        // Compiler diagnostics keep the final word: a dependency referenced
        // only through macros is flagged by cargo, not duplicated here.
        if input.compiler_diagnostics.iter().any(|d| d.message.contains(&dep)) {
            continue;
        }
        diags.push(semantic_diag_exit(
            "rule-dag-purity/zero-unused-deps",
            Severity::Error,
            3,
            unit,
            phase,
            &unit.root_dir.join(manifest_name),
            None,
            format!("UNUSED_DEPENDENCY ({dep})"),
            "drop the dependency from Cargo.toml or use it",
        ));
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
        if !name.ends_with("Cargo.toml") {
            continue;
        }
        let Ok(manifest) = cargo_toml::Manifest::from_str(text) else {
            continue;
        };
        let sections = [
            ("dependencies", &manifest.dependencies),
            ("dev-dependencies", &manifest.dev_dependencies),
            ("build-dependencies", &manifest.build_dependencies),
        ];
        for (section, deps) in sections {
            for (crate_name, dep) in deps {
                let version = match dep {
                    cargo_toml::Dependency::Simple(req) => req.to_string(),
                    cargo_toml::Dependency::Detailed(spec) => match &spec.version {
                        Some(req) => req.to_string(),
                        None => {
                            if spec.path.is_some() {
                                continue;
                            }
                            String::new()
                        }
                    },
                    cargo_toml::Dependency::Inherited(_) => continue,
                };
                let floating = version.is_empty()
                    || version == "*"
                    || version == "latest"
                    || (!version.starts_with('=') && (version.contains('^') || version.contains('~')));
                if !floating {
                    continue;
                }
                diags.push(semantic_diag_exit(
                    "rule-dag-purity/require-pinned-dependencies",
                    Severity::Error,
                    1,
                    unit,
                    phase,
                    &unit.root_dir.join(name),
                    None,
                    format!(
                        "UNPINNED_DEPENDENCY_ERROR: `{crate_name}` pinned as `{version}` in [{section}]"
                    ),
                    "pin the exact version (=x.y.z) or a content-addressed ref",
                ));
            }
        }
    }
    diags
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
    let Some((_, text)) = input.package_manifests.iter().find(|(n, _)| n.ends_with("Cargo.toml")) else {
        return Vec::new();
    };
    let Ok(manifest) = cargo_toml::Manifest::from_str(text) else {
        return Vec::new();
    };
    let declared: Vec<String> = manifest.features.keys().cloned().collect();
    if declared.is_empty() {
        return Vec::new();
    }
    let mut used: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for module in input.modules {
        if !module_in_unit(module, unit) {
            continue;
        }
        for hit in module.captures.get("purity").into_iter().flatten() {
            if let Some(cfg) = hit.metadata.get("purity_cfg") {
                for feature in &declared {
                    if cfg.contains(&format!("feature = \"{feature}\"")) || cfg.contains(&format!("feature=\"{feature}\"")) {
                        used.insert(feature.clone());
                    }
                }
            }
        }
    }
    for (feature, enables) in &manifest.features {
        if enables.iter().any(|dep| dep == &format!("dep:{feature}")) {
            used.insert(feature.clone());
        }
    }
    declared
        .iter()
        .filter(|f| f.as_str() != "default" && !used.contains(*f))
        .map(|feature| {
            semantic_diag_exit(
                "rule-dag-purity/no-stale-feature-flags",
                Severity::Error,
                3,
                unit,
                phase,
                &unit.root_dir.join("Cargo.toml"),
                None,
                format!("STALE_FEATURE_FLAG: `{feature}` is declared but never referenced"),
                "wire the feature to a cfg gate or delete the declaration",
            )
        })
        .collect()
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

fn import_root(specifier: &str) -> &str {
    let mut s = specifier.trim();
    loop {
        if let Some(rest) = s.strip_prefix("crate::") {
            s = rest;
        } else if let Some(rest) = s.strip_prefix("self::") {
            s = rest;
        } else if let Some(rest) = s.strip_prefix("super::") {
            s = rest;
        } else {
            return s;
        }
    }
}

pub fn eval_rust_semantics(input: &SemanticEvalInput<'_>) -> Vec<Diagnostic> {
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
                let root = import_root(&import.specifier);
                let first = root.split("::").next().unwrap_or("");
                if first == "adapters" {
                    diags.push(semantic_diag(
                        "lang-rust/port-boundary-bypass",
                        port_boundary_severity(rank),
                        unit,
                        phase,
                        &module.path,
                        Some(import.span),
                        format!(
                            "core module imports adapters directly: `{}`",
                            import.specifier
                        ),
                        "depend on a ports/ trait; adapters bind it in wiring",
                    ));
                }
            }
        }
    }

    if rank >= 3 {
        for pin in &unit.manifest.depends_on {
            if !input.published_contracts.contains(&pin.contract_id) {
                diags.push(semantic_diag(
                    "lang-rust/require-behavioral-contract-pass",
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
            escalated.message = format!("{} [escalated: zero-stubs at {}]", escalated.message, phase.0);
            diags.push(escalated);
        }
    }

    diags
}
