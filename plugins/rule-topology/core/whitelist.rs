
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::{Diagnostic, Severity};
use serde_json::Value;

use plugin_abi::idl::hooks::glob_match;

use crate::core::layout_rules;
use crate::core::spatial_limits;
use crate::core::spatial_units::{self, UnitCtx};

pub(crate) const EXIT_TOPOLOGY: u8 = 1;

pub(crate) fn str_list(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|list| list.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default()
}

pub(crate) fn u32_of(v: Option<&Value>) -> Option<u32> {
    v.and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok())
}

pub(crate) fn section<'a>(cfg: &'a Value, key: &str) -> Option<&'a Value> {
    let direct = cfg.get(key).filter(|v| !v.is_null());
    direct
        .or_else(|| cfg.get("config").and_then(|c| c.get(key)).filter(|v| !v.is_null()))
        .or_else(|| cfg.get("snapshot").and_then(|s| s.get(key)).filter(|v| !v.is_null()))
        .or_else(|| cfg.get("snapshot").and_then(|s| s.get("config")).and_then(|c| c.get(key)).filter(|v| !v.is_null()))
}

/// Per-plugin config lookup: `global_rule_config` serializes
/// `ResolvedGlobalConfig` under `cfg["config"]`, so a root-level
/// `cfg.get("plugins_config")` silently misses. Both spellings
/// (`plugins_config` and `plugin_configs`) are honored.
pub(crate) fn plugin_section<'a>(cfg: &'a Value, plugin: &str) -> Option<&'a Value> {
    section(cfg, "plugins_config")
        .and_then(|pc| pc.get(plugin))
        .or_else(|| section(cfg, "plugin_configs").and_then(|pc| pc.get(plugin)))
        .filter(|v| !v.is_null())
}

pub(crate) fn topology_of(cfg: &Value) -> Option<&Value> {
    section(cfg, "topology")
}

/// (kebab id, code) pairs from this plugin's own rules registry, loaded
/// once. Used to recognize pragmas that target rule-topology rules whether
/// they spell the kebab id (`rule-topology/freeze-baseline`) or the code
/// (`BASELINE_RATCHET_VIOLATION`).
fn topology_registry_codes() -> &'static [(String, String)] {
    static REGISTRY: std::sync::OnceLock<Vec<(String, String)>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        let doc: Value = serde_json::from_str(crate::RULES_REGISTRY_JSON).unwrap_or(Value::Null);
        doc.get("rules")
            .and_then(Value::as_array)
            .map(|rules| {
                rules
                    .iter()
                    .filter_map(|r| {
                        let kebab = r.get("id")?.as_str()?.to_string();
                        let code = r.get("code")?.as_str()?.to_string();
                        Some((kebab, code))
                    })
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// If `rule_id` targets a rule-topology rule (kebab with prefix, bare kebab
/// suffix, or CODE spelling), return its canonical (kebab, code) pair.
fn topology_rule_of(rule_id: &str, registry: &[(String, String)]) -> Option<(String, String)> {
    let lowered = rule_id.to_ascii_lowercase();
    if let Some(kebab) = lowered
        .strip_prefix("rule-topology/")
        .map(str::to_string)
    {
        let canonical = registry
            .iter()
            .find(|(k, _)| *k == kebab)
            .cloned()
            .unwrap_or((kebab, String::new()));
        return Some(canonical);
    }
    registry
        .iter()
        .find(|(kebab, code)| {
            rule_id.ends_with(&format!("/{kebab}"))
                || rule_id.eq_ignore_ascii_case(code)
        })
        .cloned()
}

pub(crate) fn normalize_rel(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    raw.trim_start_matches("./").to_string()
}

pub(crate) fn diagnostic(
    rule_id: &str,
    code: &str,
    message: String,
    hint: &str,
    file: &Path,
    domain: Option<&kernel_ir::idl::workspace::DomainId>,
) -> Diagnostic {
    diagnostic_exit(rule_id, code, kernel_ir::idl::telemetry::Severity::Error, EXIT_TOPOLOGY, message, hint, file, domain, None)
}

pub(crate) fn diagnostic_exit(
    rule_id: &str,
    code: &str,
    severity: kernel_ir::idl::telemetry::Severity,
    exit_code: u8,
    message: String,
    hint: &str,
    file: &Path,
    domain: Option<&kernel_ir::idl::workspace::DomainId>,
    unit: Option<String>,
) -> Diagnostic {
    Diagnostic {
        rule_id: rule_id.to_string(),
        severity,
        domain: domain.cloned(),
        file: file.to_path_buf(),
        span: None,
        message: format!("{} ({})", code, message),
        agent_fix_hint: hint.to_string(),
        exit_code,
        pipeline_layer: kernel_ir::idl::telemetry::PipelineLayer::L1,
        unit,
        phase: None,
        symbol: None,
        snippet: None,
        actions: Vec::new(),
    }
}

fn stem_words(name: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut prev_lower = false;
    for ch in name.chars() {
        if ch == '_' || ch == '-' {
            if !current.is_empty() {
                out.push(current.to_lowercase());
                current = String::new();
            }
            prev_lower = false;
            continue;
        }
        if ch.is_uppercase() && prev_lower && !current.is_empty() {
            out.push(current.to_lowercase());
            current = String::new();
        }
        prev_lower = ch.is_lowercase() || ch.is_ascii_digit();
        current.push(ch);
    }
    if !current.is_empty() {
        out.push(current.to_lowercase());
    }
    out
}

fn semantic_stem_evasion(
    m: &ParsedModule,
    banned_stems: &[String],
    banned_regexes: &[regex::Regex],
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    if banned_stems.is_empty() && banned_regexes.is_empty() {
        return diags;
    }
    for hit in m.captures.get("stems").into_iter().flatten() {
        let Some(name) = &hit.symbol else { continue };
        if name.is_empty() {
            continue;
        }
        let words = stem_words(name);
        let stem_hit = banned_stems
            .iter()
            .any(|b| words.iter().any(|w| w == &b.to_lowercase()));
        let lowered = name.to_lowercase();
        let pattern_hit = banned_regexes.iter().any(|re| re.is_match(&lowered));
        if !stem_hit && !pattern_hit {
            continue;
        }
        diags.push(diagnostic(
            "rule-topology/semantic-stem-evasion",
            "SEMANTIC_STEM_EVASION",
            format!("declaration identifier `{name}` matches a banned stem/pattern"),
            "rename to a domain-owned concept",
            &m.path,
            m.domain.as_ref(),
        ));
    }
    diags
}

fn warning_diagnostic(
    rule_id: &str,
    code: &str,
    message: String,
    hint: &str,
    file: &Path,
    domain: Option<&kernel_ir::idl::workspace::DomainId>,
) -> Diagnostic {
    Diagnostic {
        rule_id: rule_id.to_string(),
        severity: kernel_ir::idl::telemetry::Severity::Warning,
        domain: domain.cloned(),
        file: file.to_path_buf(),
        span: None,
        message: format!("{} ({})", code, message),
        agent_fix_hint: hint.to_string(),
        exit_code: 0,
        pipeline_layer: kernel_ir::idl::telemetry::PipelineLayer::L1,
        unit: None,
        phase: None,
        symbol: None,
        snippet: None,
        actions: Vec::new(),
    }
}

fn rule_of_three_cfg(cfg: &Value) -> (bool, usize, usize) {
    // Route through `section` (root -> config -> snapshot): a bare root
    // read missed the nested `config.plugins_config` entirely, so
    // `rule_of_three` overrides were silently ignored.
    let section = plugin_section(cfg, "rule-topology").and_then(|rt| rt.get("rule_of_three"));
    let enabled = section
        .and_then(|r| r.get("enabled"))
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let min_domains = section
        .and_then(|r| r.get("min_domains"))
        .and_then(Value::as_u64)
        .and_then(|v| usize::try_from(v).ok())
        .unwrap_or(3);
    let min_ast_nodes = section
        .and_then(|r| r.get("min_ast_nodes"))
        .and_then(Value::as_u64)
        .and_then(|v| usize::try_from(v).ok())
        .unwrap_or(40);
    (enabled, min_domains, min_ast_nodes)
}

fn strip_body_comments(body: &str) -> String {
    // Strip `#`, `//`, and `/* */` comments before comparing bodies so
    // comment noise cannot make two clones look distinct (or hide one).
    let mut out = String::with_capacity(body.len());
    let mut in_block = false;
    for line in body.lines() {
        let mut clean = String::new();
        let mut rest = line;
        if in_block {
            match rest.find("*/") {
                Some(end) => {
                    rest = &rest[end + 2..];
                    in_block = false;
                }
                None => continue,
            }
        }
        loop {
            let line_comment = rest.find("//");
            let block_comment = rest.find("/*");
            let hash_comment = rest.find(" #");
            let next = [line_comment, block_comment, hash_comment]
                .into_iter()
                .flatten()
                .min();
            match next {
                Some(idx) if Some(idx) == line_comment => {
                    clean.push_str(&rest[..idx]);
                    break;
                }
                Some(idx) if Some(idx) == block_comment => {
                    clean.push_str(&rest[..idx]);
                    match rest[idx + 2..].find("*/") {
                        Some(end) => {
                            rest = &rest[idx + 2 + end + 2..];
                        }
                        None => {
                            in_block = true;
                            break;
                        }
                    }
                }
                Some(idx) if Some(idx) == hash_comment => {
                    clean.push_str(&rest[..idx]);
                    break;
                }
                _ => {
                    clean.push_str(rest);
                    break;
                }
            }
        }
        let trimmed = clean.trim();
        if !trimmed.is_empty() {
            out.push_str(trimmed);
            out.push(' ');
        }
    }
    out
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn trivial_body(body: &str, symbol: &str) -> bool {
    // Exclude trivial constructors and error propagation one-liners: their
    // normalized bodies are structurally identical by design.
    let lowered = symbol.rsplit("::").next().unwrap_or(symbol).to_lowercase();
    if matches!(lowered.as_str(), "new" | "default" | "from_str" | "from") {
        return true;
    }
    let statements: Vec<&str> = body
        .split(';')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    if statements.is_empty() {
        return true;
    }
    statements.iter().all(|stmt| {
        let s = stmt.trim();
        s == "?"
            || s.ends_with("?")
            || s.starts_with("return ")
            || s.starts_with("Self {")
            || s.starts_with("Ok(")
            || s.starts_with("Err(")
            || s.contains(".clone()")
            || s.contains("self.")
    })
}

/// Alpha-normalize a comment-stripped body into a structural hash plus a
/// real node count: tokenize, map each distinct identifier to `v{n}` by
/// first-seen order (so renames do not break clone identity), keep
/// keywords and operators as-is, collapse every numeric literal to
/// `<num>`. Two bodies hash equal only when their token structure matches,
/// not when their whitespace matches.
/// Flush one pending identifier word into the token stream, alpha-renamed
/// by first-seen order. Takes and returns its state by value (core/ must
/// not pass `&mut` through call expressions).
fn flush_word(
    current: String,
    mut tokens: Vec<String>,
    mut renames: std::collections::BTreeMap<String, String>,
) -> (String, Vec<String>, std::collections::BTreeMap<String, String>) {
    if current.is_empty() {
        return (current, tokens, renames);
    }
    if current.chars().all(|c| c.is_ascii_digit()) {
        tokens.push("<num>".to_string());
    } else if ALPHA_KEYWORDS.contains(&current.as_str()) {
        tokens.push(current);
    } else {
        let n = renames.len();
        let alpha = renames
            .entry(current)
            .or_insert_with(|| format!("v{n}"))
            .clone();
        tokens.push(alpha);
    }
    (String::new(), tokens, renames)
}

const ALPHA_KEYWORDS: [&str; 70] = [
    "fn", "let", "mut", "const", "struct", "enum", "impl", "trait", "pub", "mod", "use",
    "if", "else", "match", "for", "while", "loop", "return", "break", "continue", "in",
    "where", "type", "async", "await", "move", "ref", "self", "Self", "super", "crate",
    "function", "class", "extends", "import", "export", "default", "new", "this", "switch",
    "case", "catch", "try", "throw", "typeof", "void", "null", "undefined", "true", "false",
    "func", "package", "go", "defer", "select", "chan", "map", "interface", "def", "pass",
    "elif", "except", "finally", "lambda", "yield", "and", "or", "not", "is", "None",
];

fn alpha_normalize(stripped: &str) -> (u64, usize) {
    let mut renames: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    let mut tokens: Vec<String> = Vec::new();
    let mut current = String::new();
    for c in stripped.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            current.push(c);
        } else {
            (current, tokens, renames) = flush_word(current, tokens, renames);
            if !c.is_whitespace() {
                tokens.push(c.to_string());
            }
        }
    }
    let (_, tokens, _) = flush_word(current, tokens, renames);
    let count = tokens.len();
    // FNV-1a over the normalized token stream (0x1f separates tokens):
    // equal structure hashes equal, renames do not break identity.
    let mut hash: u64 = 0xcbf29ce484222325;
    for token in &tokens {
        for b in token.as_bytes() {
            hash ^= *b as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash ^= 0x1f;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    (hash, count)
}

fn rule_of_three_clones(batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let (enabled, min_domains, min_ast_nodes) = rule_of_three_cfg(cfg);
    if !enabled {
        return diags;
    }
    let unit_phase = |unit: &str| -> Option<u8> {
        section(cfg, "units")
            .and_then(Value::as_object)?
            .get(unit)
            .and_then(|u| u.get("manifest"))
            .and_then(|m| m.get("phase"))
            .and_then(Value::as_str)
            .and_then(|phase| kernel_ir::idl::lifecycle::schema_phase_rank(cfg, phase))
    };
    let mut bodies: std::collections::BTreeMap<
        u64,
        (
            std::collections::BTreeSet<String>,
            std::path::PathBuf,
            String,
            String,
        ),
    > = std::collections::BTreeMap::new();
    for m in batch {
        let is_core = m.layer == Some(kernel_ir::idl::workspace::LayerKind::Core);
        if !is_core {
            continue;
        }
        let unit = m
            .path
            .components()
            .take(2)
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        // Gate per unit: only core bodies of units whose own PhaseSpec has
        // reached P4 are eligible for clone detection (workspace-wide max
        // gating let a single P4 unit switch the rule on for every unit).
        let Some(rank) = unit_phase(&unit) else { continue };
        if rank < 4 {
            continue;
        }
        for hit in m.captures.get("exports").into_iter().flatten() {
            let Some(body) = hit.metadata.get("body") else { continue };
            let symbol = hit.symbol.clone().unwrap_or_default();
            let stripped = strip_body_comments(body);
            if trivial_body(&stripped, &symbol) {
                continue;
            }
            let (hash, node_count) = alpha_normalize(&stripped);
            if node_count < min_ast_nodes {
                continue;
            }
            let entry = bodies
                .entry(hash)
                .or_insert_with(|| (std::collections::BTreeSet::new(), m.path.clone(), symbol, stripped));
            entry.0.insert(unit.clone());
        }
    }
    for (_hash, (units, file, symbol, body)) in bodies {
        if units.len() < min_domains {
            continue;
        }
        diags.push(diagnostic(
            "rule-topology/rule-of-three-clones",
            "RULE_OF_THREE_CLONE",
            format!(
                "function `{}` duplicated across {} units ({}…)",
                symbol,
                units.len(),
                body.chars().take(60).collect::<String>()
            ),
            "extract the shared utility into the owning unit or a contract",
            &file,
            None,
        ));
    }
    diags
}

pub(crate) fn macro_roots(topo: Option<&Value>) -> Vec<String> {
    let mut roots: Vec<String> = topo
        .and_then(|t| t.get("units"))
        .and_then(|u| u.get("unit_roots"))
        .and_then(Value::as_object)
        .map(|map| {
            map.keys()
                .map(|k| k.trim_end_matches('*').trim_end_matches('/').to_string())
                .filter(|r| !r.is_empty() && !r.contains('*'))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if roots.is_empty() {
        roots = ["domains", "plugins", "apps", "contracts", "platform", "frontend", "infra"]
            .iter()
            .map(|r| r.to_string())
            .collect();
    }
    roots
}

pub(crate) fn macro_root_for(rel: &str, roots: &[String]) -> Option<String> {
    roots
        .iter()
        .find(|r| rel == r.as_str() || rel.starts_with(&format!("{}/", r)))
        .cloned()
}

pub(crate) fn codegen_paths(topo: Option<&Value>) -> Option<Vec<String>> {
    let exemptions = topo.and_then(|t| t.get("exemptions")).and_then(|e| e.get("codegen"))?;
    let bypass = exemptions.get("bypass_depth").and_then(Value::as_bool).unwrap_or(false);
    if !bypass {
        return None;
    }
    Some(str_list(exemptions.get("paths")))
}

fn depth_diagnostics(
    batch: &[ParsedModule],
    topo: Option<&Value>,
    units: &[UnitCtx],
    roots: &[String],
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let global_max = topo.and_then(|t| u32_of(t.get("max_depth")));
    let Some(global_max) = global_max else { return diags };
    let codegen = codegen_paths(topo);
    for m in batch {
        let rel = normalize_rel(&m.path);
        if let Some(pats) = &codegen {
            if pats.iter().any(|p| glob_match(p, &rel)) {
                continue;
            }
        }
        if macro_root_for(&rel, roots).is_none() {
            continue;
        }
        let owner = units
            .iter()
            .find(|u| rel == u.root.as_str() || rel.starts_with(&format!("{}/", u.root)));
        let allowed = owner.and_then(|u| u.kind_max_depth).unwrap_or(global_max);
        let depth = rel.split('/').count().saturating_sub(2);
        if depth > allowed as usize {
            diags.push(diagnostic(
                "rule-topology/strict-single-file-dir",
                "MAX_DEPTH_EXCEEDED",
                format!("module {} nests {} layers below its unit root (max {})", rel, depth, allowed),
                "flatten the directory or split the unit",
                &m.path,
                m.domain.as_ref(),
            ));
        }
    }
    diags
}

fn pragma_diagnostics(batch: &[ParsedModule], cfg: &Value, units: &[UnitCtx]) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let pragma_max: u32 = section(cfg, "max_pragmas_per_unit")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(3);
    // Full inline-pragma validation for pragmas targeting rule-topology/*
    // rules (rule-dag-purity validates only its own): non-empty `reason`,
    // `until` expiry, horizon, and the non-suppressible list — all at any
    // phase, not just P4 attribution.
    let horizon: u32 = plugin_section(cfg, "rule-topology")
        .and_then(|rt| rt.get("max_pragma_horizon_phases"))
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(1)
        .clamp(1, u32::from(u8::MAX));
    let non_suppressible: Vec<String> = plugin_section(cfg, "rule-topology")
        .and_then(|rt| rt.get("non_suppressible_rules"))
        .map(|v| str_list(Some(v)))
        .unwrap_or_default();
    let registry_codes = topology_registry_codes();
    let mut totals: BTreeMap<String, usize> = BTreeMap::new();
    for m in batch {
        if m.pragmas.is_empty() {
            continue;
        }
        let rel = normalize_rel(&m.path);
        let owner = units
            .iter()
            .find(|u| rel == u.root.as_str() || rel.starts_with(&format!("{}/", u.root)));
        let (root, rank, p4) = match owner {
            Some(u) => (u.root.clone(), u.phase_rank, u.phase_rank == 4),
            None => (rel.split('/').take(2).collect::<Vec<_>>().join("/"), 0, false),
        };
        for p in &m.pragmas {
            let Some((kebab, code)) = topology_rule_of(&p.rule_id, &registry_codes) else {
                continue;
            };
            let invalid = |detail: String| {
                diagnostic_exit(
                    "rule-topology/max-pragmas-per-unit",
                    "INVALID_PRAGMA",
                    kernel_ir::idl::telemetry::Severity::Error,
                    4,
                    format!("pragma for {kebab} at {} {detail}", rel),
                    "delete the pragma or re-scope it within the allowed horizon",
                    &m.path,
                    m.domain.as_ref(),
                    None,
                )
            };
            if p.reason.trim().is_empty() {
                diags.push(invalid("carries an empty `reason:`".to_string()));
                continue;
            }
            if non_suppressible
                .iter()
                .any(|c| {
                    c.eq_ignore_ascii_case(&p.rule_id)
                        || c.eq_ignore_ascii_case(&code)
                        || c.eq_ignore_ascii_case(&kebab.rsplit('/').next().unwrap_or(&kebab).replace('-', "_").to_uppercase())
                })
            {
                diags.push(invalid(format!(
                    "targets non-suppressible rule `{}`",
                    code
                )));
                continue;
            }
            let until_rank = kernel_ir::idl::lifecycle::schema_phase_rank(cfg, &p.until.0);
            match until_rank {
                Some(until) if rank as u8 >= until => {
                    diags.push(invalid(format!(
                        "expired: current phase rank {} >= until rank {}",
                        rank, until
                    )));
                }
                Some(until) if until > rank as u8 + horizon as u8 => {
                    diags.push(invalid(format!(
                        "exceeds max_pragma_horizon_phases: until rank {} > current {} + {}",
                        until, rank, horizon
                    )));
                }
                None => {
                    diags.push(invalid(format!(
                        "carries an unparseable `until: {}`",
                        p.until.0
                    )));
                }
                _ => {}
            }
        }
        if !p4 {
            continue;
        }
        *totals.entry(root.clone()).or_insert(0) += m.pragmas.len();
        for p in &m.pragmas {
            if p.approved_by.as_deref().is_none_or(|a| a.trim().is_empty()) {
                diags.push(diagnostic_exit(
                    "rule-topology/max-pragmas-per-unit",
                    "INVALID_PRAGMA",
                    kernel_ir::idl::telemetry::Severity::Error,
                    4,
                    format!("pragma for {} at {} survives at P4 without approved_by attribution", p.rule_id, rel),
                    "add approved_by: to the pragma or let it expire before P4",
                    &m.path,
                    m.domain.as_ref(),
                    None,
                ));
            }
        }
    }
    for (root, count) in totals {
        if count > pragma_max as usize {
            diags.push(diagnostic_exit(
                "rule-topology/max-pragmas-per-unit",
                "MAX_PRAGMAS_PER_UNIT",
                kernel_ir::idl::telemetry::Severity::Error,
                EXIT_TOPOLOGY,
                format!("unit {} carries {} pragmas (max {})", root, count, pragma_max),
                "fix the violations instead of waiving more rules",
                &Path::new(&root).join("manifest.yaml"),
                None,
                None,
            ));
        }
    }
    diags
}

pub fn evaluate_path_batch(batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let topo = topology_of(cfg);
    let root_allowlist: Vec<String> = topo
        .and_then(|t| t.get("root_allowlist"))
        .map(|v| str_list(Some(v)))
        .unwrap_or_default();
    let banned_stems: Vec<String> = topo
        .and_then(|t| t.get("banned_stems"))
        .map(|v| str_list(Some(v)))
        .unwrap_or_default();
    let banned_patterns: Vec<String> = topo
        .and_then(|t| t.get("banned_patterns"))
        .map(|v| str_list(Some(v)))
        .unwrap_or_default();
    // Compile the banned patterns as the regexes they are: a literal
    // suffix hack silently misses `_v\d+`-style patterns on both file
    // names and AST identifiers.
    let banned_regexes: Vec<regex::Regex> = banned_patterns
        .iter()
        .filter_map(|p| regex::Regex::new(&p.to_lowercase()).ok())
        .collect();
    let reject_zero_loc: bool = topo
        .and_then(|t| t.get("reject_zero_loc_files"))
        .and_then(Value::as_bool)
        .unwrap_or(true);

    let units = spatial_units::collect_units(cfg);
    let roots = macro_roots(topo);

    for m in batch {
        let rel = normalize_rel(&m.path);

        if reject_zero_loc && m.bpe_tokens == 0 {
            diags.push(zero_loc_diagnostic(
                &m,
                "file is empty and carries no lexical content",
            ));
        }

        if !banned_stems.is_empty() {
            let stems: Vec<&str> = rel
                .split('/')
                .last()
                .map(|f| f.split('.').collect::<Vec<_>>())
                .unwrap_or_default();
            if let Some(hit) = stems.iter().find(|s| banned_stems.iter().any(|b| b == *s)) {
                diags.push(diagnostic(
                    "rule-topology/semantic-stem-evasion",
                    "SEMANTIC_STEM_EVASION",
                    format!("banned stem `{}` in {}", hit, rel),
                    "rename to a domain-owned concept",
                    &m.path,
                    m.domain.as_ref(),
                ));
            }
        }

        {
            let name = rel.rsplit('/').next().unwrap_or(&rel);
            if let Some(re) = banned_regexes.iter().find(|re| re.is_match(name)) {
                diags.push(diagnostic(
                    "rule-topology/semantic-stem-evasion",
                    "SEMANTIC_STEM_EVASION",
                    format!("file name {} matches banned pattern {}", name, re.as_str()),
                    "drop the duplicate/versioned copy",
                    &m.path,
                    m.domain.as_ref(),
                ));
            }
        }

        // Brownfield `legacy_paths` allow existing files: edits to files
        // already living under a legacy path stay legal, and only net-new
        // additions are blocked — by the containment scope guard (L1/L6,
        // `LEGACY_EXPANSION_FORBIDDEN` on net-new mutations). The old
        // blanket module-level error here flagged every pre-existing
        // brownfield module on every run.

        if !root_allowlist.is_empty() {
            let in_unit_root = macro_root_for(&rel, &roots).is_some();
            let whitelisted = root_allowlist
                .iter()
                .any(|g| glob_match(g, &rel) || glob_match(g, &m.path.to_string_lossy()));
            if !in_unit_root && !whitelisted {
                diags.push(diagnostic(
                    "rule-topology/strict-single-file-dir",
                    "OUT_OF_ALLOWLIST",
                    format!("file {} is outside unit roots and the root allowlist", rel),
                    "move the file into a unit or extend root_allowlist",
                    &m.path,
                    m.domain.as_ref(),
                ));
            }
        }
    }

    diags.extend(depth_diagnostics(batch, topo, &units, &roots));
    diags.extend(layout_rules::spatial_diagnostics(batch, cfg, &units, &roots));
    diags.extend(pragma_diagnostics(batch, cfg, &units));
    diags.extend(case_collision_diagnostics(batch));
    diags.extend(agent_md_rules(cfg));

    diags
}

fn zero_loc_diagnostic(m: &ParsedModule, detail: &str) -> Diagnostic {
    diagnostic(
        "rule-topology/zero-loc-files",
        "ZERO_LOC_FILE_FORBIDDEN",
        format!("module {} {}", normalize_rel(&m.path), detail),
        "delete the empty file (0-LOC files are banned)",
        &m.path,
        m.domain.as_ref(),
    )
}

/// L1 file-path check: two mapped files whose lowercased paths collide are a
/// portability hazard and a review blind spot (`case_insensitive_collision_check`).
fn case_collision_diagnostics(batch: &[ParsedModule]) -> Vec<Diagnostic> {
    let mut seen: std::collections::BTreeMap<String, &ParsedModule> = std::collections::BTreeMap::new();
    let mut diags = Vec::new();
    for m in batch {
        let lowered = m.path.to_string_lossy().to_lowercase();
        match seen.get(&lowered) {
            Some(first) => {
                diags.push(diagnostic(
                    "rule-topology/anti-link-vectors",
                    "CASE_COLLISION_FORBIDDEN",
                    format!(
                        "file {} collides case-insensitively with {}",
                        normalize_rel(&m.path),
                        normalize_rel(&first.path)
                    ),
                    "rename one of the colliding files",
                    &m.path,
                    m.domain.as_ref(),
                ));
            }
            None => {
                seen.insert(lowered, m);
            }
        }
    }
    diags
}

/// Arch §4.6 namespace enforcement: a module living under a `source` glob
/// must not target paths matching `pattern`, unless an `except` glob covers
/// either side. Import edges come from the CST pass (post-parse), so this
/// evaluator runs at L3.
fn forbidden_targets_diagnostics(batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let targets = section(cfg, "namespaces")
        .and_then(|n| n.get("forbidden_targets"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if targets.is_empty() {
        return diags;
    }
    let edges = cfg.get("import_edges").and_then(Value::as_array).cloned().unwrap_or_default();
    if edges.is_empty() {
        return diags;
    }
    let module_paths: std::collections::BTreeSet<String> = batch
        .iter()
        .map(|m| normalize_rel(&m.path))
        .collect();
    let severity_of = |value: Option<&Value>, default: Severity| -> Severity {
        match value.and_then(Value::as_str) {
            Some("error") => Severity::Error,
            Some("warning") | Some("warn") => Severity::Warning,
            Some("info") => Severity::Info,
            _ => default,
        }
    };
    for (index, target) in targets.iter().enumerate() {
        let source_globs: Vec<&str> = target
            .get("source")
            .and_then(Value::as_str)
            .map(|s| s.split('|').map(str::trim).collect())
            .unwrap_or_default();
        let pattern = target.get("pattern").and_then(Value::as_str).unwrap_or_default();
        let except: Vec<&str> = target
            .get("except")
            .and_then(Value::as_array)
            .map(|list| list.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let severity = severity_of(target.get("severity"), Severity::Error);
        if source_globs.is_empty() || pattern.is_empty() {
            continue;
        }
        for edge in &edges {
            let src = edge.get("src_file").and_then(Value::as_str).unwrap_or_default().replace('\\', "/").trim_start_matches("./").to_string();
            let dst = edge.get("dst_file").and_then(Value::as_str).unwrap_or_default().replace('\\', "/").trim_start_matches("./").to_string();
            if !module_paths.contains(&src) && !module_paths.contains(&dst) {
                // Edges from staged files only; unmapped paths are not owned.
                continue;
            }
            let src_hits = source_globs.iter().any(|g| glob_match(g, &src));
            if !src_hits {
                continue;
            }
            if !glob_match(pattern, &dst) {
                continue;
            }
            if except.iter().any(|g| glob_match(g, &src) || glob_match(g, &dst)) {
                continue;
            }
            diags.push(Diagnostic {
                rule_id: "rule-topology/forbidden-targets".to_string(),
                severity,
                domain: None,
                file: PathBuf::from(&src),
                span: None,
                message: format!(
                    "FORBIDDEN_TARGET ({}) imports forbidden target {} (namespace rule #{})",
                    src, dst, index
                ),
                agent_fix_hint: "reroute the import through the owning contract or port".to_string(),
                exit_code: if severity == Severity::Warning { 0 } else { EXIT_TOPOLOGY },
                pipeline_layer: kernel_ir::idl::telemetry::PipelineLayer::L3,
                unit: None,
                phase: None,
                symbol: None,
                snippet: None,
                actions: Vec::new(),
            });
        }
    }
    diags
}

pub fn evaluate_cst_batch(batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let topo = topology_of(cfg);
    let banned_stems: Vec<String> = topo
        .and_then(|t| t.get("banned_stems"))
        .map(|v| str_list(Some(v)))
        .unwrap_or_default();
    let banned_patterns: Vec<String> = topo
        .and_then(|t| t.get("banned_patterns"))
        .map(|v| str_list(Some(v)))
        .unwrap_or_default();
    let banned_regexes: Vec<regex::Regex> = banned_patterns
        .iter()
        .filter_map(|p| regex::Regex::new(&p.to_lowercase()).ok())
        .collect();
    let reject_zero_loc: bool = topo
        .and_then(|t| t.get("reject_zero_loc_files"))
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let units = spatial_units::collect_units(cfg);
    let reject_phantom_claims = spatial_units::reject_phantom_claims(cfg);
    const CODE_EXTENSIONS: [&str; 5] = ["rs", "ts", "tsx", "go", "py"];

    for m in batch {
        let rel = normalize_rel(&m.path);

        diags.extend(semantic_stem_evasion(m, &banned_stems, &banned_regexes));

        // Comment-only files parse to zero captures, zero exports, zero
        // imports: exactly the 0-LOC files the topology bans.
        if reject_zero_loc
            && CODE_EXTENSIONS
                .iter()
                .any(|ext| rel.rsplit('.').next().is_some_and(|file_ext| file_ext == *ext))
            && m.exports.is_empty()
            && m.raw_imports.is_empty()
            && !m.has_impl_bodies
            && m.captures.values().all(|hits| hits.is_empty())
        {
            diags.push(zero_loc_diagnostic(
                m,
                "carries no executable code (comment-only file)",
            ));
        }
    }

    diags.extend(barrel_policy_diagnostics(batch, &limits_for(cfg)));
    diags.extend(layout_rules::nested_barrel_diagnostics(batch, &units));
    if reject_phantom_claims {
        diags.extend(phantom_ownership_claims(batch, &units));
    }
    diags.extend(rule_of_three_clones(batch, cfg));
    diags.extend(forbidden_targets_diagnostics(batch, cfg));

    diags
}

fn limits_for(cfg: &Value) -> spatial_limits::SpatialLimits {
    spatial_limits::spatial_limits(topology_of(cfg))
}

fn barrel_policy_diagnostics(
    batch: &[ParsedModule],
    limits: &spatial_limits::SpatialLimits,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    if limits.barrel_policy != "domain_root_only" {
        return diags;
    }
    for m in batch {
        let rel = m.path.to_string_lossy().trim_start_matches("./").to_string();
        let name = rel.rsplit('/').next().unwrap_or(&rel);
        let is_barrel = matches!(name, "mod.rs" | "index.ts" | "index.js" | "__init__.py");
        if !is_barrel {
            continue;
        }
        let segments: Vec<&str> = rel.split('/').collect();
        let at_unit_root = segments.len() == 2;
        let pure_reexport = m
            .exports
            .iter()
            .all(|e| e.kind == kernel_ir::idl::module_ir::SymbolKind::Type)
            && !m.has_impl_bodies
            && m.exports.len() as usize == m.raw_imports.len().max(1);
        if !at_unit_root && pure_reexport {
            diags.push(diagnostic(
                "rule-topology/strict-single-file-dir",
                "BARREL_POLICY_VIOLATED",
                format!("re-export barrel {} outside the unit root (barrel_policy {})", rel, limits.barrel_policy),
                "hoist the barrel to the unit root or import the concrete module",
                &m.path,
                m.domain.as_ref(),
            ));
        }
    }
    diags
}

/// Does `claim` occur in `text` as a token, not as a substring of a
/// longer word? The char before the match must not be a word char, and
/// the char after must not be a word char — unless the claim itself ends
/// in a non-word char (`payment:`, `/v1/payments`, `pay.*`), in which case
/// the trailing boundary is implied by the claim.
fn claim_occurs(text: &str, claim: &str) -> bool {
    let hay = text.to_ascii_lowercase();
    let needle = claim.to_ascii_lowercase();
    if needle.is_empty() {
        return false;
    }
    let bytes = hay.as_bytes();
    let trailing_ok = !needle
        .chars()
        .last()
        .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
    let mut start = 0usize;
    while let Some(rel) = hay[start..].find(&needle) {
        let at = start + rel;
        let before_ok = at == 0
            || !bytes[at - 1].is_ascii_alphanumeric() && bytes[at - 1] != b'_';
        let end = at + needle.len();
        let after_ok = trailing_ok
            || end >= bytes.len()
            || !bytes[end].is_ascii_alphanumeric() && bytes[end] != b'_';
        if before_ok && after_ok {
            return true;
        }
        start = at + 1;
    }
    false
}

fn phantom_ownership_claims(
    batch: &[ParsedModule],
    units: &[spatial_units::UnitCtx],
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for unit in units {
        if unit.phantom_claims.is_empty() {
            continue;
        }
        let claims = &unit.phantom_claims;
        let prefix = format!("{}/", unit.root);
        for (field, claim) in claims {
            // Only sink-shaped files count as consumption evidence:
            // adapters/ (DB/HTTP/route/env emitters, dir or flat layout) and
            // contracts/ (owned IDL literals). A bare substring grep across
            // every capture and import of the unit lets core/ business text
            // (comments, variable names, doc strings) launder claims.
            let consumed = batch
                .iter()
                .filter(|m| {
                    let path = m.path.to_string_lossy().trim_start_matches("./").to_string();
                    let file_name = path.rsplit('/').next().unwrap_or(&path);
                    path.starts_with(&prefix)
                        && (path.contains("/adapters/")
                            || file_name.contains(".adapters.")
                            || path.starts_with("contracts/"))
                })
                .any(|m| {
                    // Token-boundary matching over structured hit fields
                    // (symbol, payload, full metadata values): a claim
                    // `payments` must not match `payments_db`, and a claim
                    // `payment:` must not match `payment:pending`'s prefix
                    // by accident — the char after the claim must be a
                    // non-word char, unless the claim itself ends in one.
                    let text_hits = m.captures.values().flatten().any(|hit| {
                        let mut fields: Vec<&str> = Vec::new();
                        if let Some(payload) = &hit.payload {
                            fields.push(payload.as_str());
                        }
                        if let Some(symbol) = &hit.symbol {
                            fields.push(symbol.as_str());
                        }
                        for value in hit.metadata.values() {
                            fields.push(value.as_str());
                        }
                        fields.iter().any(|field| claim_occurs(field, claim))
                    });
                    let import_hits = m
                        .raw_imports
                        .iter()
                        .any(|imp| claim_occurs(&imp.specifier, claim));
                    text_hits || import_hits
                });
            if !consumed {
                diags.push(diagnostic(
                    "rule-topology/zero-phantom-ownership",
                    "PHANTOM_OWNERSHIP_CLAIM",
                    format!("unit {} declares {} `{}` with no AST consumer or emitter", unit.id.0, field, claim),
                    "drop the claim or wire a real sink for the resource",
                    // Anchor at the unit's real root (macro root included):
                    // `Path::new(&unit.id.0)` dropped it and produced paths
                    // like `billing/manifest.yaml` for `domains/billing`.
                    &Path::new(&unit.root).join("manifest.yaml"),
                    None,
                ));
            }
        }
    }
    diags
}

fn agent_md_rules(cfg: &Value) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    // `token_budget` / `containment` live inside the nested
    // `ResolvedGlobalConfig` (`cfg["config"]`): root-level reads silently
    // evaluated to their defaults, so containment.negative_invariants
    // .required was always false and token caps never came from config.
    let agent_spec_cap: u64 = section(cfg, "token_budget")
        .and_then(|t| t.get("caps"))
        .and_then(|c| c.get("agent_spec"))
        .and_then(Value::as_u64)
        .unwrap_or(600);
    // The slim cap applies to app/plugin/platform units, whose AGENT.md
    // must stay lean; any other kind uses the full agent_spec cap unless
    // the manifest overrides it.
    let agent_spec_slim: u64 = section(cfg, "token_budget")
        .and_then(|t| t.get("caps"))
        .and_then(|c| c.get("agent_spec_slim"))
        .and_then(Value::as_u64)
        .unwrap_or(300);
    let required: bool = section(cfg, "containment")
        .and_then(|c| c.get("negative_invariants"))
        .and_then(|n| n.get("required"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let Some(units) = section(cfg, "units").and_then(Value::as_object) else {
        return diags;
    };
    for (unit_id, unit) in units {
        let kind = unit
            .get("manifest")
            .and_then(|m| m.get("kind"))
            .and_then(Value::as_str)
            .unwrap_or("domain");
        let Some(control) = unit.get("control_files").filter(|c| !c.is_null()) else { continue };
        let path = control
            .get("agent_md_path")
            .and_then(Value::as_str)
            .unwrap_or("AGENT.md");
        if matches!(kind, "contract" | "package" | "infra") {
            diags.push(diagnostic(
                "rule-topology/agent-md-policy",
                "REDUNDANT_AGENT_SPEC",
                format!("{kind} unit {unit_id} carries AGENT.md (only domains/apps/plugins need one)"),
                "delete the AGENT.md; the manifest and ARCH govern contract units",
                Path::new(path),
                None,
            ));
            continue;
        }
        if required {
            let has_negative = control
                .get("has_negative_invariants")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if !has_negative {
                diags.push(diagnostic(
                    "rule-topology/agent-md-policy",
                    "AGENT_MD_NEGATIVE_INVARIANTS_MISSING",
                    format!("AGENT.md for {unit_id} lacks the mandatory `## Negative Invariants` section"),
                    "add the section listing the unit's hard prohibitions",
                    Path::new(path),
                    None,
                ));
            }
        }
        let bytes = control.get("agent_md_bytes").and_then(Value::as_u64).unwrap_or(0);
        let approx_tokens = bytes / 4;
        let cap = unit
            .get("manifest")
            .and_then(|m| m.get("token_budget"))
            .and_then(|t| t.get("agent_spec"))
            .and_then(Value::as_u64)
            .unwrap_or_else(|| {
                if matches!(kind, "app" | "plugin" | "platform") {
                    agent_spec_slim
                } else {
                    agent_spec_cap
                }
            });
        if approx_tokens > cap {
            diags.push(warning_diagnostic(
                "rule-topology/agent-md-policy",
                "AGENT_SPEC_BUDGET",
                format!("AGENT.md for {unit_id} is ~{approx_tokens} tokens (cap {cap})"),
                "split the spec; keep the core under the cap",
                Path::new(path),
                None,
            ));
        }
    }
    diags
}
