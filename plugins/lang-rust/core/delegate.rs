use std::collections::BTreeMap;
use std::path::PathBuf;
use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::{AstCaptureHit, LineColSpan, ParsedModule};
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer, Severity};
use kernel_ir::idl::workspace::{ContractState, LayerKind, UnitState};
use plugin_abi::idl::hooks::{CompilerSpec, SemanticEvalInput};
const EXIT_LANG: u8 = 5;
const PURITY_BANNED_IN_CORE: &[&str] = &[
    "std::fs", "std::net", "std::time", "std::env", "unwrap(", "expect(", "static mut",
];
const LOOP_IO_MARKERS: &[&str] = &[
    "std::fs", "std::net", "std::env", "fs::read", "fs::write", "io::", "TcpStream",
    "UdpSocket", "Command::new",
];
fn base_env() -> BTreeMap<String, String> {
    BTreeMap::from([
        ("CARGO_INCREMENTAL".to_string(), "0".to_string()),
        ("CARGO_NET_OFFLINE".to_string(), "true".to_string()),
    ])
}
fn is_rust(unit: &UnitState) -> bool {
    unit.manifest.language == "rust"
}
fn phase_rank(id: &PhaseId) -> u32 {
    id.0.strip_prefix('P').and_then(|digits| digits.parse().ok()).unwrap_or(0)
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
pub fn cargo_unit_test_spec(unit: &UnitState, _globs: &[String]) -> Option<CompilerSpec> {
    if !is_rust(unit) {
        return None;
    }
    Some(CompilerSpec {
        program: "cargo".to_string(),
        args: vec![
            "test".to_string(),
            "--profile".to_string(),
            "min-res".to_string(),
        ],
        env: base_env(),
        cwd: unit.root_dir.clone(),
    })
}
fn module_in_unit(module: &ParsedModule, unit: &UnitState) -> bool {
    module.domain.as_ref() == Some(&unit.manifest.id)
        || module.path.strip_prefix(&unit.root_dir).is_ok()
}
fn hit_text(hit: &AstCaptureHit) -> String {
    let mut text = String::new();
    if let Some(symbol) = &hit.symbol {
        text.push_str(symbol);
        text.push(' ');
    }
    if let Some(payload) = &hit.payload {
        text.push_str(payload);
    }
    text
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
fn purity_severity(rank: u32) -> Severity {
    if rank >= 3 {
        Severity::Error
    } else if rank == 2 {
        Severity::Warning
    } else {
        Severity::Info
    }
}
fn stub_severity(rank: u32, layer: Option<LayerKind>) -> Severity {
    match layer {
        Some(LayerKind::Flow) if rank >= 2 => Severity::Error,
        Some(LayerKind::Flow) => Severity::Info,
        _ if rank >= 3 => Severity::Error,
        _ if rank == 2 => Severity::Warning,
        _ => Severity::Info,
    }
}
fn loop_io_severity(rank: u32) -> Severity {
    if rank >= 2 {
        Severity::Error
    } else {
        Severity::Info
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
            for hit in module.captures.get("purity").into_iter().flatten() {
                let text = hit_text(hit);
                let matched = PURITY_BANNED_IN_CORE.iter().find(|banned| text.contains(*banned));
                if matched.is_none() && !text.trim().is_empty() {
                    continue;
                }
                let message = match matched {
                    Some(banned) => {
                        format!("core purity violation: `{banned}` used in {}", module.path.display())
                    }
                    None => format!("unsafe block in core layer {}", module.path.display()),
                };
                diags.push(semantic_diag(
                    "lang-rust/core-impure-call",
                    purity_severity(rank),
                    unit,
                    phase,
                    &module.path,
                    Some(hit.span),
                    message,
                    "move IO/impure surface behind a ports/ trait and keep core/ pure",
                ));
            }
        }
        for hit in module.captures.get("stubs").into_iter().flatten() {
            diags.push(semantic_diag(
                "lang-rust/stub-sentinel",
                stub_severity(rank, layer),
                unit,
                phase,
                &module.path,
                Some(hit.span),
                format!(
                    "stub sentinel in {} (target phase {})",
                    module.path.display(),
                    phase.0
                ),
                "replace the loud stub macro / Err(NotImplemented) sentinel with real logic",
            ));
        }
        for hit in module.captures.get("loop_io").into_iter().flatten() {
            let text = hit_text(hit);
            if !LOOP_IO_MARKERS.iter().any(|marker| text.contains(marker)) {
                continue;
            }
            diags.push(semantic_diag(
                "lang-rust/io-in-loop",
                loop_io_severity(rank),
                unit,
                phase,
                &module.path,
                Some(hit.span),
                format!("IO inside loop body in {}", module.path.display()),
                "batch the IO through the port before/after the loop",
            ));
        }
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
    diags
}
