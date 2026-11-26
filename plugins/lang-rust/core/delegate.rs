//! Pure cargo delegate specs + Rust semantic evaluation.
//!
//! All functions are pure: they build `CompilerSpec` descriptions for the
//! pipeline's `DelegateRunner` (which owns process spawning) and inspect
//! `ParsedModule` captures for P2/P3 semantic-purity signals. Diagnostics
//! follow the lang-* exit family (`5` = compiler / semantic failure, ARCH
//! §5.6) and are emitted from pipeline stage L4.

use std::collections::BTreeMap;
use std::path::PathBuf;

use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::{LineColSpan, ParsedModule};
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer, Severity};
use kernel_ir::idl::workspace::{ContractState, LayerKind, UnitState};
use plugin_abi::idl::hooks::{CompilerSpec, SemanticEvalInput};

/// Exit family for lang-* compiler/semantic faults (ARCH §5.6 precedence ladder).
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

/// `cargo check` (fast compile gate) for one workspace unit.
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

/// `cargo clippy` (semantic analyzer delegate) for one workspace unit.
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

/// Behavioral contract suite for a `contracts/*` crate: only contract-shaped
/// ids (`contracts.<pkg>`) get a spec; the suite lives in
/// `contracts/<pkg>/tests/**` and is discovered by cargo itself.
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

/// Tiered unit/app test suite for one workspace unit. Tier-shaped globs
/// (`*.smoke.*` → `*.flow.*` → …) map to a single cargo test-name filter;
/// path-shaped globs (`contracts/*/tests/**`) describe file locations and are
/// left to cargo's target discovery.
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

/// `semantic_diag` with a rule-owned exit code (registry-driven rules
/// emitted from the L4 language pass carry their §9.3 exit family).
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

/// `rule-dag-purity/zero-unused-deps` (P4): the workspace already compiles
/// with `cargo::unused_dependencies`; surface the compiler's findings as
/// governed diagnostics instead of loose build noise.
fn unused_dependency_gate(
    input: &SemanticEvalInput<'_>,
    unit: &UnitState,
    phase: &PhaseId,
    rank: u32,
) -> Vec<Diagnostic> {
    if rank < 4 {
        return Vec::new();
    }
    input
        .compiler_diagnostics
        .iter()
        .filter(|d| {
            let lowered = d.message.to_ascii_lowercase();
            lowered.contains("unused dependency") || lowered.contains("unused crate dependency")
        })
        .map(|d| {
            semantic_diag_exit(
                "rule-dag-purity/zero-unused-deps",
                Severity::Error,
                3, // EXIT_PURITY per the rule registry
                unit,
                phase,
                &d.file,
                d.span,
                format!("UNUSED_DEPENDENCY ({})", d.message.trim()),
                "drop the dependency from the unit manifest or use it",
            )
        })
        .collect()
}

/// `rule-dag-purity/require-pinned-dependencies` (P4): SemVer wildcards and
/// caret/tilde ranges are floating supply-chain surfaces; only `=x.y.z`
/// (or path/git-with-`#sha`) pins are exact.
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
        let mut in_deps = false;
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') {
                in_deps = trimmed.starts_with("[dependencies")
                    || trimmed.starts_with("[dev-dependencies")
                    || trimmed.starts_with("[build-dependencies");
                continue;
            }
            if !in_deps {
                continue;
            }
            // `crate = "ver"` / `crate = { version = "ver", ... }`
            let Some((crate_name, rest)) = trimmed.split_once('=') else { continue };
            let rest = rest.trim();
            let version = if let Some(v) = rest.strip_prefix('"') {
                v.split('"').next().unwrap_or("")
            } else if rest.starts_with('{') {
                let inner = rest.trim_start_matches('{');
                inner
                    .find("version")
                    .and_then(|at| inner[at..].split('"').nth(1))
                    .unwrap_or("")
            } else {
                // `.workspace = true` inherits the pinned workspace table;
                // git/path deps without versions carry their own pins.
                continue;
            };
            let floating = version.is_empty()
                || version == "*"
                || version == "latest"
                || (!version.starts_with('=') && version.chars().any(|c| c == '^' || c == '~'));
            if !floating {
                continue;
            }
            diags.push(semantic_diag_exit(
                "rule-dag-purity/require-pinned-dependencies",
                Severity::Error,
                1, // EXIT_MANIFEST per the rule registry
                unit,
                phase,
                &unit.root_dir.join(name),
                None,
                format!("UNPINNED_DEPENDENCY_ERROR: `{}` pinned as `{}`", crate_name.trim(), version),
                "pin the exact version (=x.y.z) or a content-addressed ref",
            ));
        }
    }
    diags
}

/// `rule-dag-purity/no-stale-feature-flags` (P4): cargo features declared in
/// `[features]` that nothing references — not the manifest body, not a
/// `cfg(feature = ...)` gate on any captured declaration.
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
    // declared features
    let mut declared: Vec<String> = Vec::new();
    let mut in_features = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_features = trimmed == "[features]";
            continue;
        }
        if !in_features {
            continue;
        }
        if let Some((key, _)) = trimmed.split_once('=') {
            declared.push(key.trim().to_string());
        }
    }
    if declared.is_empty() {
        return Vec::new();
    }
    // usage: cfg feature gates ride on `stems` capture metadata (stems_cfg)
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
    // manifest-internal references (dep feature wiring) also count as used
    for feature in &declared {
        if text.matches(&format!("\"{feature}\"")).count() > 1 {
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
                3, // EXIT_PURITY per the rule registry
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
        Severity::Error // require-valid-port-boundaries on ports/** at P3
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

/// Evaluate Rust semantic purity, loop IO, and port boundaries for one unit.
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

        // 4. Port boundaries: core/ reaching straight into adapters/.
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

    // 5. Behavioral contract posture at P3+ (`require-behavioral-contract-pass`):
    //    pinned deps should reference published contracts.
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

    // 5b. Manifest gates (P4): unused deps, unpinned versions, stale features.
    diags.extend(unused_dependency_gate(input, unit, phase, rank));
    diags.extend(unpinned_dependency_gate(input, unit, phase, rank));
    diags.extend(stale_feature_flag_gate(input, unit, phase, rank));

    // 6. Compiler diagnostics: escalate stub-shaped findings to Error for P3+
    //    units (P2 tolerates loud sentinels). Pass-through diagnostics are
    //    already owned by the L4 compiler stage and are not re-emitted.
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
