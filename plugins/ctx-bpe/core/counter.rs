use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer, Severity};
use serde_json::Value;
const RULE_ID: &str = "ctx-bpe/token-budget";
const EXIT_TOKEN_BUDGET: u8 = 4;
const EXIT_CONFIG_RELAXATION: u8 = 1;
const DEFAULT_PER_FILE: u32 = 3000;
const DEFAULT_WARN_THRESHOLD: f64 = 0.8;
const DEFAULT_LANG_MULTIPLIER: f64 = 1.0;
fn bpe_for(tokenizer: &str) -> Result<tiktoken_rs::CoreBPE, String> {
    match tokenizer {
        "o200k_base" => tiktoken_rs::o200k_base().map_err(|err| err.to_string()),
        _ => tiktoken_rs::cl100k_base().map_err(|err| err.to_string()),
    }
}
pub fn count_bpe_tokens(tokenizer: &str, text: &str) -> u32 {
    match bpe_for(tokenizer) {
        Ok(bpe) => u32::try_from(bpe.encode_ordinary(text).len()).unwrap_or(u32::MAX),
        Err(_) => 0,
    }
}
fn cfg_section<'a>(cfg: &'a Value, key: &str) -> Option<&'a Value> {
    cfg.get(key)
        .or_else(|| cfg.get("config").and_then(|nested| nested.get(key)))
}
fn as_f32(value: Option<&Value>, default: f64) -> f32 {
    value.and_then(Value::as_f64).map(|v| v as f32).unwrap_or(default as f32)
}
pub fn evaluate_token_budgets(batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
    let token_budget = cfg_section(cfg, "token_budget");
    let caps = token_budget.and_then(|tb| tb.get("caps"));
    let per_file = caps
        .and_then(|c| c.get("per_file"))
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or(DEFAULT_PER_FILE);
    let warn_threshold = as_f32(
        token_budget.and_then(|tb| tb.get("warn_threshold")),
        DEFAULT_WARN_THRESHOLD,
    );
    let lang_multiplier = |ext: &str| -> f64 {
        let plugin_id = match ext {
            "rs" => "lang-rust",
            "ts" | "tsx" => "lang-typescript",
            "go" => "lang-go",
            "py" => "lang-python",
            _ => return 1.0,
        };
        cfg_section(cfg, "plugins_config")
            .and_then(|pc| pc.get(plugin_id))
            .and_then(|lr| lr.get("token_multiplier"))
            .and_then(Value::as_f64)
            .filter(|m| *m >= 0.1)
            .unwrap_or(1.0)
    };
    let mut diags = Vec::new();
    for module in batch {
        if is_waived(module, cfg) {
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
        if let Some(override_per_file) = manifest_per_file_override(module, cfg) {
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
fn manifest_per_file_override(module: &ParsedModule, cfg: &Value) -> Option<u32> {
    let path = module.path.to_string_lossy();
    cfg.get("units")
        .and_then(Value::as_object)
        .and_then(|units| {
            units
                .iter()
                .filter(|(_, unit)| {
                    let root = unit
                        .get("root_dir")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    !root.is_empty() && path.starts_with(root)
                })
                .max_by_key(|(_, unit)| {
                    unit.get("root_dir")
                        .and_then(Value::as_str)
                        .map(str::len)
                        .unwrap_or(0)
                })
                .and_then(|(_, unit)| unit.get("manifest"))
                .and_then(|m| m.get("token_budget"))
                .and_then(|tb| tb.get("per_file"))
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
        })
}

fn is_waived(module: &ParsedModule, cfg: &Value) -> bool {
    let current = cfg
        .get("units")
        .and_then(Value::as_object)
        .and_then(|units| {
            let path = module.path.to_string_lossy();
            units
                .iter()
                .filter(|(_, unit)| {
                    let root = unit
                        .get("root_dir")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    !root.is_empty() && path.starts_with(root)
                })
                .max_by_key(|(_, unit)| {
                    unit.get("root_dir")
                        .and_then(Value::as_str)
                        .map(str::len)
                        .unwrap_or(0)
                })
                .and_then(|(_, unit)| unit.get("manifest"))
                .and_then(|m| m.get("phase"))
                .and_then(Value::as_str)
                .and_then(|phase| kernel_ir::idl::lifecycle::schema_phase_rank(cfg, phase))
        })
        .or_else(|| {
            cfg.get("current_phase")
                .or_else(|| cfg.get("phase"))
                .and_then(Value::as_str)
                .and_then(|phase| kernel_ir::idl::lifecycle::schema_phase_rank(cfg, phase))
        });
    module.pragmas.iter().any(|pragma| {
        if pragma.rule_id != "ctx-bpe/token-budget" {
            return false;
        }
        let until = kernel_ir::idl::lifecycle::schema_phase_rank(cfg, &pragma.until.0);
        match (current, until) {
            (Some(cur), Some(until)) => cur < until,
            _ => true,
        }
    })
}
