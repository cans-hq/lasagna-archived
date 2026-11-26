
use std::collections::BTreeMap;
use std::path::Path;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use serde_json::Value;

use plugin_abi::idl::hooks::glob_match;

use crate::core::layout_rules;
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

pub(crate) fn topology_of(cfg: &Value) -> Option<&Value> {
    section(cfg, "topology")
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

fn rule_of_three_clones(batch: &[ParsedModule], cfg: &Value) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let unit_phase = |unit: &str| -> Option<u8> {
        cfg.get("units")
            .and_then(Value::as_object)?
            .get(unit)
            .and_then(|u| u.get("manifest"))
            .and_then(|m| m.get("phase"))
            .and_then(Value::as_str)
            .and_then(kernel_ir::idl::lifecycle::phase_rank_of)
    };
    let mut bodies: std::collections::BTreeMap<String, (std::collections::BTreeSet<String>, std::collections::BTreeSet<String>, std::path::PathBuf, String)> =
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
        // Gate per unit: only core bodies of units whose own PhaseSpec has
        // reached P4 are eligible for clone detection (workspace-wide max
        // gating let a single P4 unit switch the rule on for every unit).
        let Some(rank) = unit_phase(&unit) else { continue };
        if rank < 4 {
            continue;
        }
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
                .or_insert_with(|| (std::collections::BTreeSet::new(), std::collections::BTreeSet::new(), m.path.clone(), hit.symbol.clone().unwrap_or_default()));
            entry.0.insert(unit.clone());
            entry.1.insert(
                m.path
                    .components()
                    .next()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .unwrap_or_default(),
            );
        }
    }
    for (body, (units, roots, file, symbol)) in bodies {
        if units.len() < 3 {
            continue;
        }
        let _ = roots;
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
    let pragma_max: u32 = cfg
        .get("max_pragmas_per_unit")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(3);
    let mut totals: BTreeMap<String, usize> = BTreeMap::new();
    for m in batch {
        if m.pragmas.is_empty() {
            continue;
        }
        let rel = normalize_rel(&m.path);
        let owner = units
            .iter()
            .find(|u| rel == u.root.as_str() || rel.starts_with(&format!("{}/", u.root)));
        let (root, p4) = match owner {
            Some(u) => (u.root.clone(), u.phase_rank == 4),
            None => (rel.split('/').take(2).collect::<Vec<_>>().join("/"), false),
        };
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
    let limits = spatial_units::spatial_limits(topo);
    let reject_phantom_claims = spatial_units::reject_phantom_claims(cfg);

    for m in batch {
        let rel = normalize_rel(&m.path);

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

        diags.extend(semantic_stem_evasion(m, &banned_stems, &banned_regexes));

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

        if !limits.legacy_paths.is_empty() {
            let in_legacy = limits.legacy_paths.iter().any(|g| {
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

    if limits.barrel_policy == "domain_root_only" {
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
    }

    if reject_phantom_claims {
        diags.extend(phantom_ownership_claims(batch, cfg));
    }

    diags.extend(agent_md_rules(cfg));
    diags.extend(rule_of_three_clones(batch, cfg));

    diags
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
                // Only sink-shaped files count as consumption evidence:
                // adapters/ (DB/HTTP/route/env emitters) and contracts/
                // (owned IDL literals). A bare substring grep across every
                // capture and import of the unit lets core/ business text
                // (comments, variable names, doc strings) launder claims.
                let consumed = batch
                    .iter()
                    .filter(|m| {
                        let path = m.path.to_string_lossy().trim_start_matches("./").to_string();
                        path.starts_with(&prefix)
                            && (path.contains("/adapters/") || path.starts_with("contracts/"))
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
