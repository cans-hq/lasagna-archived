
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

fn rule_of_three_clones(batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let rank = cfg
        .get("units")
        .and_then(Value::as_object)
        .map(|units| {
            units
                .values()
                .filter_map(|unit| {
                    unit.get("manifest")
                        .and_then(|m| m.get("phase"))
                        .and_then(Value::as_str)
                        .and_then(kernel_ir::idl::lifecycle::phase_rank_of)
                })
                .max()
        })
        .unwrap_or(None);
    if rank.is_none_or(|r| r < 4) {
        return diags;
    }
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
    if first.is_empty() {
        return None;
    }
    Some(first)
}

pub fn evaluate_batch(batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let topo = topology_of(cfg);
    // UNMAPPED_FILE_ERROR (ARCH §9.3 Exit 1): tracked files outside every unit
    // and the root allowlist fail L1 immediately (kernel-ir §workspace: "Immediate
    // Layer 1 failure if non-empty"). Population lives in assemble_snapshot.
    let unmapped: Vec<String> = cfg
        .get("unmapped_files")
        .and_then(Value::as_array)
        .map(|files| {
            files
                .iter()
                .filter_map(|f| f.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    for rel in &unmapped {
        diags.push(diagnostic(
            "rule-topology/strict-single-file-dir",
            "UNMAPPED_FILE_ERROR",
            format!("tracked file {rel} is outside every unit root and the root allowlist"),
            "move the file into a unit, a unit_root glob, or extend root_allowlist",
            &std::path::PathBuf::from(rel),
            None,
        ));
    }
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
    let dir_layer_min: Option<u32> = file_limits
        .and_then(|f| f.get("dir_layer"))
        .and_then(|d| u32_of(d.get("min")));
    let min_exempt_layers: Vec<String> = file_limits
        .and_then(|f| f.get("dir_layer"))
        .and_then(|d| d.get("min_exempt_layers"))
        .map(|v| str_list(Some(v)))
        .unwrap_or_default();
    let contract_max: Option<u32> = file_limits.and_then(|f| u32_of(f.get("contract_max")));
    let tests_max: Option<u32> = file_limits.and_then(|f| u32_of(f.get("tests_max")));
    let barrel_policy: String = topo
        .and_then(|t| t.get("barrel_policy"))
        .and_then(Value::as_str)
        .unwrap_or("domain_root_only")
        .to_string();
    let barrel_root_only = barrel_policy == "domain_root_only";
    let codegen_bypass_depth: Vec<String> = topo
        .and_then(|t| t.get("exemptions"))
        .and_then(|e| e.get("codegen"))
        .and_then(|c| c.get("paths"))
        .map(|v| str_list(Some(v)))
        .unwrap_or_default();
    let reject_phantom_claims: bool = cfg
        .get("namespaces")
        .and_then(|n| n.get("locks"))
        .and_then(|l| l.get("reject_phantom_claims"))
        .and_then(Value::as_bool)
        .unwrap_or(false);

    for m in batch {
        let path_str = m.path.to_string_lossy().into_owned();
        let rel = path_str.trim_start_matches("./").to_string();

        if reject_zero_loc {
            let loc = m.bpe_tokens as usize
                + m.exports.len()
                + m.raw_imports.len()
                + usize::from(m.has_impl_bodies);
            if loc == 0 {
                diags.push(diagnostic(
                    "rule-topology/strict-single-file-dir",
                    "ZERO_LOC_FILE_FORBIDDEN",
                    format!("module {} carries no lexical content", rel),
                    "delete the empty file (0-LOC files are banned)",
                    &m.path,
                    m.domain.as_ref(),
                ));
            }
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

        diags.extend(semantic_stem_evasion(m, &banned_stems, &banned_patterns));

        for pat in &banned_patterns {
            let regex_like = pat.trim_start_matches('^').trim_end_matches('$');
            let suffix = regex_like.strip_prefix("^.*").or_else(|| regex_like.strip_prefix(".*")).unwrap_or(regex_like);
            let suffix = suffix.strip_suffix('$').unwrap_or(suffix);
            if suffix.starts_with('.') || suffix.starts_with('_') {
                let name = rel.rsplit('/').next().unwrap_or(&rel);
                if name.ends_with(suffix) {
                    diags.push(diagnostic(
                        "rule-topology/semantic-stem-evasion",
                        "SEMANTIC_STEM_EVASION",
                        format!("file name {} matches banned pattern {}", name, pat),
                        "drop the duplicate/versioned copy",
                        &m.path,
                        m.domain.as_ref(),
                    ));
                }
            }
        }

        if let Some(legacy_globs) = topo.and_then(|t| t.get("legacy_paths")).map(|v| str_list(Some(v))) {
            let in_legacy = legacy_globs.iter().any(|g| {
                let stem = g.trim_matches('*').trim_matches('/');
                !stem.is_empty() && rel.starts_with(stem)
            });
            if in_legacy {
                diags.push(diagnostic(
                    "rule-topology/legacy-expansion-forbidden",
                    "LEGACY_EXPANSION_FORBIDDEN",
                    format!("module {} lives under a legacy path", rel),
                    "migrate the file into a unit root",
                    &m.path,
                    m.domain.as_ref(),
                ));
            }
        }

        let codegen_exempt = codegen_bypass_depth
            .iter()
            .any(|g| glob_match(g, &rel) || glob_match(g, &path_str));

        if let Some(max) = max_depth {
            if let Some(root) = macro_root(&rel) {
                let depth = rel.split('/').count().saturating_sub(2);
                let allowed_extra = if root == "apps" || root == "frontend" { 2 } else { 0 };
                if depth > (max as usize + allowed_extra) && !codegen_exempt {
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

        if !root_allowlist.is_empty() {
            let in_unit_root = macro_root(&rel).is_some();
            let whitelisted = root_allowlist
                .iter()
                .any(|g| glob_match(g, &rel) || glob_match(g, &path_str));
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

        if let Some(min) = dir_layer_min {
            let in_layer_dir = rel.split('/').count() > 3;
            if let (true, Some(layer_seg)) = (in_layer_dir, layer_segment_of(&rel)) {
                let exempt = min_exempt_layers.iter().any(|l| *l == layer_seg);
                let mut parent = m.path.clone();
                parent.pop();
                let siblings = batch
                    .iter()
                    .filter(|other| {
                        let mut op = other.path.clone();
                        op.pop();
                        op == parent
                    })
                    .count();
                if !exempt && siblings < min as usize {
                    diags.push(warning_diagnostic(
                        "rule-topology/strict-single-file-dir",
                        "TOPOLOGY_SINGLE_FILE_DIR",
                        format!("layer directory holds {} file(s) (min {} for dir layout)", siblings, min),
                        "flatten the layer file (naming.flat_pattern) or merge siblings",
                        &m.path,
                        m.domain.as_ref(),
                    ));
                }
            }
        }

    }

    for (contract_root, count) in layer_file_counts(batch, "idl") {
        if let Some(max) = contract_max {
            if count > max as usize {
                diags.push(diagnostic(
                    "rule-topology/strict-single-file-dir",
                    "CONTRACT_FILE_LIMIT",
                    format!("contract idl {} holds {} files (max {})", contract_root, count, max),
                    "split the contract surface",
                    &Path::new(&contract_root).join("manifest.yaml"),
                    None,
                ));
            }
        }
    }
    for (unit, count) in layer_file_counts(batch, "tests") {
        if let Some(max) = tests_max {
            if count > max as usize {
                diags.push(diagnostic(
                    "rule-topology/strict-single-file-dir",
                    "TESTS_FILE_LIMIT",
                    format!("tests layer {} holds {} files (max {})", unit, count, max),
                    "split the test suite into tiers",
                    &Path::new(&unit).join("manifest.yaml"),
                    None,
                ));
            }
        }
    }

    if barrel_root_only {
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
                    format!("re-export barrel {} outside the unit root (barrel_policy {})", rel, barrel_policy),
                    "hoist the barrel to the unit root or import the concrete module",
                    &m.path,
                    m.domain.as_ref(),
                ));
            }
        }
    }

    if reject_phantom_claims {
        diags.extend(phantom_ownership_claims(batch, cfg));
    }

    diags.extend(agent_md_rules(cfg));

    let pragma_max: u32 = cfg
        .get("max_pragmas_per_unit")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(3);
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

fn layer_segment_of(rel: &str) -> Option<String> {
    let mut segs = rel.split('/');
    let _root = segs.next()?;
    let _unit = segs.next()?;
    segs.next().map(|s| s.to_string())
}

fn layer_file_counts(batch: &[ParsedModule], layer: &str) -> Vec<(String, usize)> {
    let mut totals: BTreeMap<String, usize> = BTreeMap::new();
    for m in batch {
        let path_str = m.path.to_string_lossy().trim_start_matches("./").to_string();
        if layer_segment_of(&path_str).as_deref() != Some(layer) {
            continue;
        }
        let unit: String = path_str.split('/').take(2).collect::<Vec<_>>().join("/");
        *totals.entry(unit).or_insert(0) += 1;
    }
    totals.into_iter().collect()
}

fn phantom_ownership_claims(batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let Some(units) = cfg.get("units").and_then(Value::as_object) else {
        return diags;
    };
    for (unit_id, unit) in units {
        let Some(manifest) = unit.get("manifest") else { continue };
        for field in ["owns_tables", "owns_events", "owns_routes", "owns_env"] {
            let Some(claims) = manifest.get(field).and_then(Value::as_array) else { continue };
            for claim in claims {
                let Some(claim) = claim.as_str() else { continue };
                let prefix = format!("{unit_id}/");
                let consumed = batch
                    .iter()
                    .filter(|m| {
                        m.path
                            .to_string_lossy()
                            .trim_start_matches("./")
                            .starts_with(&prefix)
                    })
                    .any(|m| {
                        let text_hits = m
                            .captures
                            .values()
                            .flatten()
                            .any(|hit| {
                                hit.payload
                                    .as_deref()
                                    .unwrap_or_default()
                                    .to_ascii_lowercase()
                                    .contains(&claim.to_ascii_lowercase())
                            });
                        let import_hits = m
                            .raw_imports
                            .iter()
                            .any(|imp| imp.specifier.to_ascii_lowercase().contains(&claim.to_ascii_lowercase()));
                        text_hits || import_hits
                    });
                if !consumed {
                    diags.push(diagnostic(
                        "rule-topology/zero-phantom-ownership",
                        "PHANTOM_OWNERSHIP_CLAIM",
                        format!("unit {unit_id} declares {field} `{claim}` with no AST consumer or emitter"),
                        "drop the claim or wire a real sink for the resource",
                        &Path::new(&format!("{unit_id}/manifest.yaml")),
                        None,
                    ));
                }
            }
        }
    }
    diags
}

fn agent_md_rules(cfg: &Value) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let agent_spec_cap: u64 = cfg
        .get("token_budget")
        .and_then(|t| t.get("caps"))
        .and_then(|c| c.get("agent_spec"))
        .and_then(Value::as_u64)
        .unwrap_or(600);
    let required: bool = cfg
        .get("containment")
        .and_then(|c| c.get("negative_invariants"))
        .and_then(|n| n.get("required"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let Some(units) = cfg.get("units").and_then(Value::as_object) else {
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
        if approx_tokens > agent_spec_cap {
            diags.push(warning_diagnostic(
                "rule-topology/agent-md-policy",
                "AGENT_SPEC_BUDGET",
                format!("AGENT.md for {unit_id} is ~{approx_tokens} tokens (cap {agent_spec_cap})"),
                "split the spec; keep the core under the cap",
                Path::new(path),
                None,
            ));
        }
    }
    diags
}
