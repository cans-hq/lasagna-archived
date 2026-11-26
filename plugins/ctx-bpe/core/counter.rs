//! BPE token counting (tiktoken-rs) and L2 token-budget rule evaluation.
//!
//! Exit family: token budget / stub ceiling / slop -> exit `4` (ARCH §5.6),
//! emitted from pipeline stage L2 (`CtxBpePlugin: RulePlugin<L2>`).

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer, Severity};
use serde_json::Value;

const RULE_ID: &str = "ctx-bpe/token-budget";
const EXIT_TOKEN_BUDGET: u8 = 4;
const DEFAULT_PER_FILE: u32 = 3000;
const DEFAULT_WARN_THRESHOLD: f64 = 0.8;
const DEFAULT_LANG_MULTIPLIER: f64 = 1.0;

fn bpe_for(tokenizer: &str) -> Result<tiktoken_rs::CoreBPE, String> {
    match tokenizer {
        "o200k_base" => tiktoken_rs::o200k_base().map_err(|err| err.to_string()),
        _ => tiktoken_rs::cl100k_base().map_err(|err| err.to_string()),
    }
}

/// Count BPE tokens of `text` with the named tokenizer (`cl100k_base` or
/// `o200k_base`; anything else falls back to `cl100k_base`). Per-call encoder
/// construction — no global mutable state (`static mut` / `OnceLock` caches
/// are banned by the core-purity rules). Unbuildable encoders count as 0.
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

/// Emit per-file token budget diagnostics against `token_budget.caps
/// .per_file` (scaled by `plugins_config.lang-rust.token_multiplier` for
/// `.rs` files): warning at `warn_threshold`, error (exit 4) at the cap.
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
    let lang_multiplier = cfg_section(cfg, "plugins_config")
        .and_then(|pc| pc.get("lang-rust"))
        .and_then(|lr| lr.get("token_multiplier"))
        .and_then(Value::as_f64)
        .unwrap_or(DEFAULT_LANG_MULTIPLIER);

    let mut diags = Vec::new();
    for module in batch {
        if is_waived(module, cfg) {
            continue;
        }
        let is_rust = module
            .path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext == "rs")
            .unwrap_or(false);
        let cap = if is_rust {
            ((per_file as f64) * lang_multiplier).floor().max(1.0) as u32
        } else {
            per_file
        };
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

/// Inline-pragma waiver for the token-budget rule: suppressed while the
/// owning unit's phase rank is below the waiver horizon.
/// The budget rule is suppressible (not on the non-suppressible list).
fn is_waived(module: &ParsedModule, cfg: &Value) -> bool {
    fn rank_of(phase: &str) -> Option<u8> {
        let digits = phase.strip_prefix('P')?;
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        digits.parse::<u8>().ok()
    }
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
                .and_then(rank_of)
        })
        .or_else(|| {
            cfg.get("current_phase")
                .or_else(|| cfg.get("phase"))
                .and_then(Value::as_str)
                .and_then(rank_of)
        });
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
