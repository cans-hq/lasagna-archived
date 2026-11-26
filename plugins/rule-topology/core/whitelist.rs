//! L1 topology rule evaluation for `rule-topology` (P3).
//!
//! Enforces whitelist membership, depth, dir-layer file limits, banned
//! stems/patterns, and zero-loc modules from the serialized topology config.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use serde_json::Value;

const EXIT_TOPOLOGY: u8 = 1;

fn str_list(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|list| list.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default()
}

fn u32_of(v: Option<&Value>) -> Option<u32> {
    v.and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok())
}

fn section<'a>(cfg: &'a Value, key: &str) -> Option<&'a Value> {
    let direct = cfg.get(key).filter(|v| !v.is_null());
    direct
        .or_else(|| cfg.get("config").and_then(|c| c.get(key)).filter(|v| !v.is_null()))
        .or_else(|| cfg.get("snapshot").and_then(|s| s.get(key)).filter(|v| !v.is_null()))
        .or_else(|| cfg.get("snapshot").and_then(|s| s.get("config")).and_then(|c| c.get(key)).filter(|v| !v.is_null()))
}

fn topology_of(cfg: &Value) -> Option<&Value> {
    section(cfg, "topology")
}

// Canonical `**`-aware glob matcher: `plugin_abi::idl::hooks::glob_match`
// (§4 dedup — one matcher shared by both rule plugins; `globset` dropped).
use plugin_abi::idl::hooks::glob_match;

fn diagnostic(
    rule_id: &str,
    code: &str,
    message: String,
    hint: &str,
    file: &Path,
    domain: Option<&kernel_ir::idl::workspace::DomainId>,
) -> Diagnostic {
    Diagnostic {
        rule_id: rule_id.to_string(),
        severity: kernel_ir::idl::telemetry::Severity::Error,
        domain: domain.cloned(),
        file: file.to_path_buf(),
        span: None,
        message: format!("{} ({})", code, message),
        agent_fix_hint: hint.to_string(),
        exit_code: EXIT_TOPOLOGY,
        pipeline_layer: kernel_ir::idl::telemetry::PipelineLayer::L1,
        unit: None,
        phase: None,
        symbol: None,
        snippet: None,
        actions: Vec::new(),
    }
}

/// Word parts of a declaration identifier (`SessionManager` →
/// `["session", "manager"]`, `shared_state` → `["shared", "state"]`).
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

/// `SEMANTIC_STEM_EVASION` on AST declaration identifiers (ARCH §5.1:
/// file stems AND identifiers — `SessionManager`, `FooConstants`, and
/// versioned copies are dumping-ground names wherever they appear).
fn semantic_stem_evasion(
    m: &ParsedModule,
    banned_stems: &[String],
    banned_patterns: &[String],
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    if banned_stems.is_empty() && banned_patterns.is_empty() {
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
        let pattern_hit = banned_patterns.iter().any(|p| {
            let pat = p
                .trim_start_matches('^')
                .trim_start_matches(".*")
                .trim_end_matches('$')
                .to_lowercase();
            (!pat.is_empty() && pat.starts_with('_') && lowered.ends_with(&pat))
                || (pat.starts_with('.') && lowered.ends_with(&pat))
        });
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

/// `rule-topology/rule-of-three-clones` (P4): structurally identical
/// function bodies across >= 3 units with a non-trivial subtree
/// (>= 40 tokens of body). Trivial constructors and error propagation are
/// naturally below the size floor.
fn rule_of_three_clones(batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    // Scaffolded strictly at P4 (ARCH §5.4): the workspace phase gates it.
    let rank = cfg
        .get("current_phase")
        .or_else(|| cfg.get("phase"))
        .and_then(Value::as_str)
        .and_then(kernel_ir::idl::lifecycle::phase_rank_of);
    if rank.is_none_or(|r| r < 4) {
        return diags;
    }
    // normalized body -> (unit set, sample file)
    let mut bodies: std::collections::BTreeMap<String, (std::collections::BTreeSet<String>, std::path::PathBuf, String)> =
        std::collections::BTreeMap::new();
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
        for hit in m.captures.get("exports").into_iter().flatten() {
            let Some(body) = hit.metadata.get("body") else { continue };
            let normalized: String = body
                .lines()
                .map(|l| l.split("//").next().unwrap_or(""))
                .collect::<Vec<_>>()
                .join(" ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            // non-trivial subtree floor: >= 40 tokens of normalized body
            if normalized.split_whitespace().count() < 40 {
                continue;
            }
            let entry = bodies
                .entry(normalized)
                .or_insert_with(|| (std::collections::BTreeSet::new(), m.path.clone(), hit.symbol.clone().unwrap_or_default()));
            entry.0.insert(unit.clone());
        }
    }
    for (body, (units, file, symbol)) in bodies {
        if units.len() < 3 {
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

fn macro_root(path: &str) -> Option<&str> {
    let first = path.split('/').next()?;
    match first {
        "domains" | "plugins" | "apps" | "contracts" | "platform" | "frontend" | "infra" => Some(first),
        _ => None,
    }
}

pub fn evaluate_batch(batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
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
    let max_depth: Option<u32> = topo.and_then(|t| u32_of(t.get("max_depth")));
    let reject_zero_loc: bool = topo
        .and_then(|t| t.get("reject_zero_loc_files"))
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let file_limits = topo.and_then(|t| t.get("file_limits"));
    let dir_layer_max: Option<u32> = file_limits
        .and_then(|f| f.get("dir_layer"))
        .and_then(|d| u32_of(d.get("max")));

    for m in batch {
        let path_str = m.path.to_string_lossy().into_owned();
        let rel = path_str.trim_start_matches("./").to_string();

        // zero-loc: modules with zero staged content are structural refuse.
        // (bpe_tokens is the staged content size proxy — CST-less staging
        // still sizes the file; AST-carrying modules keep their real count.)
        if reject_zero_loc {
            let loc = m.bpe_tokens as usize
                + m.exports.len()
                + m.raw_imports.len()
                + usize::from(m.has_impl_bodies);
            if loc == 0 {
                diags.push(diagnostic(
                    "rule-topology/strict-single-file-dir",
                    "ZERO_LOC_FILE",
                    format!("module {} carries no lexical content", rel),
                    "delete the empty file (0-LOC files are banned)",
                    &m.path,
                    m.domain.as_ref(),
                ));
            }
        }

        // banned stems: utils/helpers/common/misc/shared/temp/scratch/debug.
        if !banned_stems.is_empty() {
            let stems: Vec<&str> = rel
                .split('/')
                .last()
                .map(|f| f.split('.').collect::<Vec<_>>())
                .unwrap_or_default();
            if let Some(hit) = stems.iter().find(|s| banned_stems.iter().any(|b| b == *s)) {
                diags.push(diagnostic(
                    "rule-topology/zero-phantom-ownership",
                    "BANNED_STEM",
                    format!("banned stem `{}` in {}", hit, rel),
                    "rename to a domain-owned concept",
                    &m.path,
                    m.domain.as_ref(),
                ));
            }
        }

        // SEMANTIC_STEM_EVASION: AST declaration identifiers (§5.1) — the
        // filename check above cannot see `SessionManager` in a well-named
        // file; the `stems` capture closes the evasion.
        diags.extend(semantic_stem_evasion(m, &banned_stems, &banned_patterns));

        // banned patterns: _v2, _old, _copy, .bak, .tmp.
        for pat in &banned_patterns {
            let regex_like = pat.trim_start_matches('^').trim_end_matches('$');
            let suffix = regex_like.strip_prefix("^.*").or_else(|| regex_like.strip_prefix(".*")).unwrap_or(regex_like);
            let suffix = suffix.strip_suffix('$').unwrap_or(suffix);
            if suffix.starts_with('.') || suffix.starts_with('_') {
                let name = rel.rsplit('/').next().unwrap_or(&rel);
                if name.ends_with(suffix) {
                    diags.push(diagnostic(
                        "rule-topology/zero-baselined-debt",
                        "BANNED_PATTERN",
                        format!("file name {} matches banned pattern {}", name, pat),
                        "drop the duplicate/versioned copy",
                        &m.path,
                        m.domain.as_ref(),
                    ));
                }
            }
        }

        // depth: paths deeper than max_depth inside a unit root are illegal.
        if let Some(max) = max_depth {
            if let Some(root) = macro_root(&rel) {
                let depth = rel.split('/').count().saturating_sub(2);
                let allowed_extra = if root == "apps" || root == "frontend" { 2 } else { 0 };
                if depth > (max as usize + allowed_extra) {
                    diags.push(diagnostic(
                        "rule-topology/strict-single-file-dir",
                        "MAX_DEPTH_EXCEEDED",
                        format!("module {} nests {} layers below its unit root (max {})", rel, depth, max),
                        "flatten the directory or split the unit",
                        &m.path,
                        m.domain.as_ref(),
                    ));
                }
            }
        }

        // dir-layer file limits: more files than dir_layer.max in one layer dir.
        if let Some(max_files) = dir_layer_max {
            let mut parent = m.path.clone();
            parent.pop();
            let in_unit = batch
                .iter()
                .filter(|other| {
                    let mut op = other.path.clone();
                    op.pop();
                    op == parent
                })
                .count();
            if in_unit > max_files as usize {
                diags.push(diagnostic(
                    "rule-topology/strict-single-file-dir",
                    "DIR_LAYER_FILE_LIMIT",
                    format!("{} files in one layer directory (max {})", in_unit, max_files),
                    "split the layer directory into units",
                    &m.path,
                    m.domain.as_ref(),
                ));
            }
        }

        // whitelist: files outside unit roots must match root_allowlist.
        if !root_allowlist.is_empty() {
            let in_unit_root = macro_root(&rel).is_some();
            let whitelisted = root_allowlist
                .iter()
                .any(|g| glob_match(g, &rel) || glob_match(g, &path_str));
            if !in_unit_root && !whitelisted {
                diags.push(diagnostic(
                    "rule-topology/zero-phantom-ownership",
                    "OUT_OF_ALLOWLIST",
                    format!("file {} is outside unit roots and the root allowlist", rel),
                    "move the file into a unit or extend root_allowlist",
                    &m.path,
                    m.domain.as_ref(),
                ));
            }
        }
    }

    // max-pragmas-per-unit: waiver pressure per unit.
    let pragma_max: u32 = cfg
        .get("max_pragmas_per_unit")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(3);
    // rule-of-three clones (P4-only, batch level)
    diags.extend(rule_of_three_clones(batch, cfg));

    let mut per_unit: BTreeSet<(String, String)> = BTreeSet::new();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for m in batch {
        for p in &m.pragmas {
            let path_str = m.path.to_string_lossy().into_owned();
            let unit = path_str.split('/').take(2).collect::<Vec<_>>().join("/");
            if per_unit.insert((unit.clone(), p.rule_id.clone())) {
                *counts.entry(unit).or_insert(0) += 1;
            }
        }
    }
    for (unit, count) in counts {
        if count > pragma_max as usize {
            diags.push(diagnostic(
                "rule-topology/max-pragmas-per-unit",
                "MAX_PRAGMAS_PER_UNIT",
                format!("unit {} carries {} distinct waived rules (max {})", unit, count, pragma_max),
                "fix the violations instead of waiving more rules",
                &Path::new(&unit).join("manifest.yaml"),
                None,
            ));
        }
    }

    diags
}
