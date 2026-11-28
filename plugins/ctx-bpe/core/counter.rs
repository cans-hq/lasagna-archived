use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer, Severity};
const RULE_ID: &str = "ctx-bpe/token-budget";
const EXIT_TOKEN_BUDGET: u8 = 4;
const EXIT_CONFIG_RELAXATION: u8 = 1;
/// Tokenizer singleton per spelling: the BPE rank table is expensive to
/// build (multi-MB merge walks), so one process-global instance per
/// tokenizer serves every count — the packer counts dozens of texts per
/// run and previously rebuilt the table per call.
fn bpe_for(tokenizer: &str) -> Option<&'static tiktoken_rs::CoreBPE> {
    static CL100K: std::sync::OnceLock<Result<tiktoken_rs::CoreBPE, String>> = std::sync::OnceLock::new();
    static O200K: std::sync::OnceLock<Result<tiktoken_rs::CoreBPE, String>> = std::sync::OnceLock::new();
    let cell = match tokenizer {
        "o200k_base" => &O200K,
        _ => &CL100K,
    };
    cell.get_or_init(|| match tokenizer {
        "o200k_base" => tiktoken_rs::o200k_base().map_err(|err| err.to_string()),
        _ => tiktoken_rs::cl100k_base().map_err(|err| err.to_string()),
    })
    .as_ref()
    .ok()
}
pub fn count_bpe_tokens(tokenizer: &str, text: &str) -> u32 {
    match bpe_for(tokenizer) {
        Some(bpe) => u32::try_from(bpe.encode_ordinary(text).len()).unwrap_or(u32::MAX),
        None => 0,
    }
}
pub fn evaluate_token_budgets(
    batch: &[ParsedModule],
    input: &plugin_abi::idl::hooks::RuleEvalInput<'_>,
) -> Vec<Diagnostic> {
    // Typed rule input (WO A2 task 1): token caps, warn threshold, and
    // language multipliers read straight off `ResolvedGlobalConfig` — no
    // JSON carrier, no `cfg_section` fallbacks.
    let snap = input.snapshot;
    let per_file = snap.config.token_budget.caps.per_file.max(1);
    let warn_threshold = snap.config.token_budget.warn_threshold.max(0.0);
    let lang_multiplier = |ext: &str| -> f64 {
        let plugin_id = match ext {
            "rs" => "lang-rust",
            "ts" | "tsx" => "lang-typescript",
            "go" => "lang-go",
            "py" => "lang-python",
            _ => return 1.0,
        };
        snap.config
            .plugin_configs
            .get(plugin_id)
            .and_then(|lr| lr.get("token_multiplier"))
            .and_then(serde_json::Value::as_f64)
            .filter(|m| *m >= 0.1)
            .unwrap_or(1.0)
    };
    let mut diags = Vec::new();
    for module in batch {
        if is_waived(snap, module) {
            continue;
        }
        let multiplier = module
            .path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(lang_multiplier)
            .unwrap_or(1.0);
        // CONFIG_RELAXATION_DENIED: a manifest may not loosen the global
        // per-file cap beyond its language multiplier. The override is
        // rejected outright (Exit 1) — a usage verdict against a loosened
        // cap would be meaningless.
        if let Some(override_per_file) = manifest_per_file_override(snap, module) {
            let ceiling = ((per_file as f64) * multiplier).floor().max(1.0) as u32;
            if override_per_file > ceiling {
                diags.push(Diagnostic {
                    rule_id: RULE_ID.to_string(),
                    severity: Severity::Error,
                    domain: module.domain.clone(),
                    file: module.path.clone(),
                    span: None,
                    message: format!(
                        "CONFIG_RELAXATION_DENIED: manifest.token_budget.per_file {override_per_file} exceeds the global per-file cap {per_file} x language multiplier {multiplier} (= {ceiling})",
                    ),
                    agent_fix_hint: "lower manifest.token_budget.per_file to at most the global cap times the language multiplier"
                        .to_string(),
                    exit_code: EXIT_CONFIG_RELAXATION,
                    pipeline_layer: PipelineLayer::L2,
                    unit: None,
                    phase: None,
                    symbol: None,
                    snippet: None,
                    actions: Vec::new(),
                });
                continue;
            }
        }
        let cap = ((per_file as f64) * multiplier).floor().max(1.0) as u32;
        let tokens = module.bpe_tokens;
        let severity = if tokens > cap {
            Severity::Error
        } else if cap > 0 && (tokens as f32) >= (cap as f32) * warn_threshold {
            Severity::Warning
        } else {
            continue;
        };
        let pct = if cap > 0 {
            ((tokens as f64 / cap as f64) * 100.0).round() as u32
        } else {
            0
        };
        diags.push(Diagnostic {
            rule_id: RULE_ID.to_string(),
            severity,
            domain: module.domain.clone(),
            file: module.path.clone(),
            span: None,
            message: format!(
                "file holds {} BPE tokens against per-file cap {} ({}%)",
                tokens, cap, pct
            ),
            agent_fix_hint: "split the module or move code down a layer to fit the per-file cap"
                .to_string(),
            exit_code: EXIT_TOKEN_BUDGET,
            pipeline_layer: PipelineLayer::L2,
            unit: None,
            phase: None,
            symbol: None,
            snippet: None,
            actions: Vec::new(),
        });
    }
    diags
}
/// `manifest.token_budget.per_file` of the unit owning `module` (longest
/// `root_dir` match, same unit resolution as `is_waived`), if declared.
fn manifest_per_file_override(snap: &kernel_ir::idl::workspace::WorkspaceSnapshot, module: &ParsedModule) -> Option<u32> {
    let unit = owning_unit(snap, module)?;
    unit.manifest.token_budget.as_ref().and_then(|tb| tb.per_file)
}

fn is_waived(snap: &kernel_ir::idl::workspace::WorkspaceSnapshot, module: &ParsedModule) -> bool {
    // Waiver horizon from the snapshot's own lifecycle schema; a module
    // outside every unit has no phase and never waivers (the legacy
    // `current_phase`/`phase` root-key fallback soup is gone).
    let rank_of = |phase: &str| -> Option<u8> {
        snap.lifecycle_schema
            .phases
            .iter()
            .find(|spec| spec.id.0 == phase)
            .map(|spec| spec.rank.min(u8::MAX as u32) as u8)
    };
    let current = owning_unit(snap, module)
        .and_then(|unit| rank_of(&unit.manifest.phase.0));
    module.pragmas.iter().any(|pragma| {
        if pragma.rule_id != "ctx-bpe/token-budget" {
            return false;
        }
        let until = rank_of(&pragma.until.0);
        match (current, until) {
            (Some(cur), Some(until)) => cur < until,
            _ => true,
        }
    })
}

/// The unit owning `module` (longest `root_dir` prefix match).
fn owning_unit<'a>(
    snap: &'a kernel_ir::idl::workspace::WorkspaceSnapshot,
    module: &ParsedModule,
) -> Option<&'a kernel_ir::idl::workspace::UnitState> {
    let path = module.path.to_string_lossy();
    snap.units
        .values()
        .filter(|unit| {
            let root = unit.root_dir.to_string_lossy();
            !root.is_empty() && path.starts_with(root.as_ref())
        })
        .max_by_key(|unit| unit.root_dir.to_string_lossy().len())
}
