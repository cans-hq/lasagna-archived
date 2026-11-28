
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use kernel_ir::idl::config::ResolvedGlobalConfig;
use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::{Diagnostic, Severity};
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use plugin_abi::idl::hooks::{glob_match, RuleEvalInput};
use serde_json::Value;

use crate::core::clone_rules;
use crate::core::layout_rules;
use crate::core::spatial_limits;
use crate::core::spatial_units::{self, UnitCtx};

pub(crate) const EXIT_TOPOLOGY: u8 = 1;

pub(crate) fn str_list(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|list| list.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default()
}


/// Per-plugin config lookup: `global_rule_config` serializes
/// `ResolvedGlobalConfig` under `cfg["config"]`, so a root-level
/// `cfg.get("plugins_config")` silently misses. Both spellings
/// (`plugins_config` and `plugin_configs`) are honored.
pub(crate) fn plugin_section<'a>(config: &'a ResolvedGlobalConfig, plugin: &str) -> Option<&'a Value> {
    config.plugin_configs.get(plugin).filter(|v| !v.is_null())
}

pub(crate) fn topology_of<'a>(input: &'a RuleEvalInput<'_>) -> &'a kernel_ir::idl::config::TopologyConfig {
    &input.snapshot.config.topology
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

pub(crate) fn macro_roots(topo: &kernel_ir::idl::config::TopologyConfig) -> Vec<String> {
    let mut roots: Vec<String> = topo
        .units
        .unit_roots
        .keys()
        .map(|k| k.trim_end_matches('*').trim_end_matches('/').to_string())
        .filter(|r| !r.is_empty() && !r.contains('*'))
        .collect();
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



fn depth_diagnostics(
    batch: &[ParsedModule],
    topo: &kernel_ir::idl::config::TopologyConfig,
    units: &[UnitCtx],
    roots: &[String],
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let global_max = Some(topo.max_depth);
    let Some(global_max) = global_max else { return diags };
    for m in batch {
        let rel = normalize_rel(&m.path);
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

fn pragma_diagnostics(
    batch: &[ParsedModule],
    input: &RuleEvalInput<'_>,
    units: &[UnitCtx],
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    // Ranks come straight off the snapshot's lifecycle schema (the only
    // rank authority — the old `typed.rs` JSON carrier is gone).
    let ranks: BTreeMap<String, u8> = input
        .snapshot
        .lifecycle_schema
        .phases
        .iter()
        .map(|spec| (spec.id.0.clone(), spec.rank.min(u8::MAX as u32) as u8))
        .collect();
    // Max pragmas per unit rides the plugin's own config section (the old
    // root-level `max_pragmas_per_unit` key never existed on the strict
    // config schema — it always read the default).
    let pragma_max: u32 = plugin_section(&input.snapshot.config, "rule-topology")
        .and_then(|rt| rt.get("max_pragmas_per_unit"))
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(3);
    // Full inline-pragma validation for pragmas targeting rule-topology/*
    // rules (rule-dag-purity validates only its own): non-empty `reason`,
    // `until` expiry, horizon, and the non-suppressible list — all at any
    // phase, not just P4 attribution.
    let horizon: u32 = plugin_section(&input.snapshot.config, "rule-topology")
        .and_then(|rt| rt.get("max_pragma_horizon_phases"))
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(1)
        .clamp(1, u32::from(u8::MAX));
    let non_suppressible: Vec<String> = plugin_section(&input.snapshot.config, "rule-topology")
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
            let until_rank = ranks.get(&p.until.0).copied();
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

pub fn evaluate_path_batch(batch: &[ParsedModule], input: &RuleEvalInput<'_>) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let topo = topology_of(input);
    let root_allowlist: Vec<String> = topo.root_allowlist.clone();
    let banned_stems: Vec<String> = topo.banned_stems.clone();
    let banned_patterns: Vec<String> = topo.banned_patterns.clone();
    // Compile the banned patterns as the regexes they are: a literal
    // suffix hack silently misses `_v\d+`-style patterns on both file
    // names and AST identifiers.
    let banned_regexes: Vec<regex::Regex> = banned_patterns
        .iter()
        .filter_map(|p| regex::Regex::new(&p.to_lowercase()).ok())
        .collect();
    let reject_zero_loc: bool = topo.reject_zero_loc_files;

    let units = spatial_units::collect_units(input);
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
    diags.extend(unmapped_file_diagnostics(input));
    diags.extend(layout_rules::spatial_diagnostics(batch, input, &units, &roots));
    diags.extend(pragma_diagnostics(batch, input, &units));
    diags.extend(case_collision_diagnostics(batch, input.snapshot));
    diags.extend(agent_md_rules(input.snapshot));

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

/// Snapshot unmapped files (git-tracked paths under no unit root, outside
/// `root_allowlist`, `legacy_paths`, and `hard_control_locks`) never ride
/// the parsed batch — `evaluate_path_batch` only loops over `batch`, so
/// they were silently ignored. Each one is an `UNMAPPED_FILE_ERROR`
/// against the snapshot's own unmapped inventory (p3 workorder Agent 3,
/// D2).
fn unmapped_file_diagnostics(input: &RuleEvalInput<'_>) -> Vec<Diagnostic> {
    input
        .snapshot
        .unmapped_files
        .iter()
        .map(|path| {
            diagnostic(
                "rule-topology/unmapped-files",
                "UNMAPPED_FILE_ERROR",
                format!(
                    "file {} is under no unit root and outside the root allowlist",
                    normalize_rel(path)
                ),
                "move the file into a unit, extend root_allowlist, or add it to legacy_paths",
                path,
                None,
            )
        })
        .collect()
}

/// L1 file-path check: two workspace files whose lowercased paths collide
/// are a portability hazard and a review blind spot
/// (`case_insensitive_collision_check`). The path set is the WHOLE
/// workspace snapshot (`unmapped_files`, every unit's `root_files` and
/// layer files) — not just the batch's parsed code modules, so two
/// non-code control files that collide are caught too.
fn case_collision_diagnostics(batch: &[ParsedModule], snap: &WorkspaceSnapshot) -> Vec<Diagnostic> {
    let mut paths: Vec<std::path::PathBuf> = Vec::new();
    for unit in snap.units.values() {
        paths.extend(unit.root_files.iter().cloned());
        for files in unit.layers.values() {
            paths.extend(files.iter().cloned());
        }
    }
    paths.extend(snap.unmapped_files.iter().cloned());
    // Parsed modules ride the same set (their paths are the snapshot's);
    // the domain attribution below uses whichever batch module matches.
    let by_path: std::collections::BTreeMap<std::path::PathBuf, &ParsedModule> =
        batch.iter().map(|m| (m.path.clone(), m)).collect();
    let mut seen: std::collections::BTreeMap<String, std::path::PathBuf> =
        std::collections::BTreeMap::new();
    let mut diags = Vec::new();
    for path in &paths {
        let lowered = path.to_string_lossy().to_lowercase();
        match seen.get(&lowered) {
            Some(first) => {
                let domain = by_path.get(path).and_then(|m| m.domain.as_ref());
                diags.push(diagnostic(
                    "rule-topology/anti-link-vectors",
                    "CASE_COLLISION_FORBIDDEN",
                    format!(
                        "file {} collides case-insensitively with {}",
                        normalize_rel(path),
                        normalize_rel(first)
                    ),
                    "rename one of the colliding files",
                    path,
                    domain,
                ));
            }
            None => {
                seen.insert(lowered, path.clone());
            }
        }
    }
    diags
}

/// Arch §4.6 namespace enforcement: a module living under a `source` glob
/// must not target paths matching `pattern`, unless an `except` glob covers
/// either side. Import edges come from the CST pass (post-parse), so this
/// evaluator runs at L3.
fn forbidden_targets_diagnostics(
    batch: &[ParsedModule],
    input: &RuleEvalInput<'_>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let targets = &input.snapshot.config.namespaces.forbidden_targets;
    if targets.is_empty() {
        return diags;
    }
    let edges: Vec<(String, String)> = input
        .import_edges
        .iter()
        .map(|edge| {
            (
                edge.src_file.to_string_lossy().replace('\\', "/").trim_start_matches("./").to_string(),
                edge.dst_file.to_string_lossy().replace('\\', "/").trim_start_matches("./").to_string(),
            )
        })
        .collect();
    if edges.is_empty() {
        return diags;
    }
    let module_paths: std::collections::BTreeSet<String> = batch
        .iter()
        .map(|m| normalize_rel(&m.path))
        .collect();
    for (index, target) in targets.iter().enumerate() {
        let source_globs: Vec<&str> = target
            .source
            .split('|')
            .map(str::trim)
            .collect();
        let pattern = target.pattern.as_str();
        let except: Vec<&str> = target.except.iter().map(String::as_str).collect();
        let severity = target.severity;
        if source_globs.is_empty() || pattern.is_empty() {
            continue;
        }
        for (src, dst) in &edges {
            let src = src.replace('\\', "/").trim_start_matches("./").to_string();
            let dst = dst.replace('\\', "/").trim_start_matches("./").to_string();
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

pub fn evaluate_cst_batch(batch: &[ParsedModule], input: &RuleEvalInput<'_>) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let topo = topology_of(input);
    let banned_stems: Vec<String> = topo.banned_stems.clone();
    let banned_patterns: Vec<String> = topo.banned_patterns.clone();
    let banned_regexes: Vec<regex::Regex> = banned_patterns
        .iter()
        .filter_map(|p| regex::Regex::new(&p.to_lowercase()).ok())
        .collect();
    let reject_zero_loc: bool = topo.reject_zero_loc_files;
    let units = spatial_units::collect_units(input);
    let reject_phantom_claims = spatial_units::reject_phantom_claims(&input.snapshot.config);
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

    diags.extend(barrel_policy_diagnostics(batch, &limits_for(input)));
    diags.extend(layout_rules::nested_barrel_diagnostics(batch, &units));
    if reject_phantom_claims {
        diags.extend(phantom_ownership_claims(batch, &units));
    }
    diags.extend(clone_rules::rule_of_three_clones(batch, units.as_slice(), input.snapshot));
    diags.extend(forbidden_targets_diagnostics(batch, input));

    diags
}

fn limits_for(input: &RuleEvalInput<'_>) -> spatial_limits::SpatialLimits {
    spatial_limits::spatial_limits(topology_of(input))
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
            // Table claims need SQL-statement evidence (WO A2 task 4):
            // `owns_tables` requires a mutation/DDL sink on the table in
            // adapters/, `reads_tables` a SELECT in adapters/. A bare
            // substring grep across every capture and import of the unit
            // let core/ business text (comments, variable names, doc
            // strings) launder claims. Other claim families keep the
            // token-boundary capture matching below.
            let consumed = match field.as_str() {
                "owns_tables" => sql_table_sink(batch, &prefix, claim, SqlSink::Mutation),
                "reads_tables" => sql_table_sink(batch, &prefix, claim, SqlSink::Select),
                _ => {
                    // Only sink-shaped files count as consumption evidence:
                    // adapters/ (DB/HTTP/route/env emitters, dir or flat
                    // layout) and contracts/ (owned IDL literals).
                    batch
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
                        })
                }
            };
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


/// SQL sink verb class for table-ownership evidence.
enum SqlSink {
    /// `owns_tables`: INSERT/UPDATE/DELETE/CREATE/DROP/ALTER on the table.
    Mutation,
    /// `reads_tables`: SELECT on the table.
    Select,
}

/// Table-ownership evidence from REAL SQL statements only (`sql_tables`
/// captures in the unit's adapters/ files): the statement must carry the
/// owning verb class AND name the claimed table as a token. Comments and
/// arbitrary identifier substrings in other captures never satisfy a
/// sink claim.
fn sql_table_sink(batch: &[ParsedModule], unit_prefix: &str, table: &str, sink: SqlSink) -> bool {
    batch
        .iter()
        .filter(|m| {
            let path = m.path.to_string_lossy().trim_start_matches("./").to_string();
            let file_name = path.rsplit('/').next().unwrap_or(&path);
            path.starts_with(unit_prefix)
                && (path.contains("/adapters/") || file_name.contains(".adapters."))
        })
        .filter_map(|m| m.captures.get("sql_tables"))
        .flatten()
        .any(|hit| {
            let sql = hit
                .metadata
                .get("sql_stmt")
                .map(String::as_str)
                .unwrap_or_else(|| hit.payload.as_deref().unwrap_or(""));
            let lowered = sql.to_ascii_lowercase();
            let verb_hit = match sink {
                SqlSink::Mutation => [
                    "insert into",
                    "update",
                    "delete from",
                    "create table",
                    "drop table",
                    "alter table",
                ]
                .iter()
                .any(|verb| lowered.contains(verb)),
                SqlSink::Select => lowered.trim_start().starts_with("select")
                    || lowered.contains(" select "),
            };
            verb_hit && claim_occurs(&lowered, table)
        })
}

fn agent_md_rules(snap: &WorkspaceSnapshot) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    // Typed config reads (WO A2 task 1): the token caps and the
    // negative-invariants gate come straight off `ResolvedGlobalConfig`.
    let agent_spec_cap: u64 = u64::from(snap.config.token_budget.caps.agent_spec);
    // The slim cap applies to app/plugin/platform units, whose AGENT.md
    // must stay lean; any other kind uses the full agent_spec cap unless
    // the manifest overrides it.
    let agent_spec_slim: u64 = u64::from(snap.config.token_budget.caps.agent_spec_slim);
    let required: bool = snap.config.containment.negative_invariants.required;
    for (unit_id, unit) in &snap.units {
        let kind = unit.manifest.kind.unwrap_or(kernel_ir::idl::workspace::UnitKind::Domain);
        let kind = match kind {
            kernel_ir::idl::workspace::UnitKind::Domain => "domain",
            kernel_ir::idl::workspace::UnitKind::Kernel => "kernel",
            kernel_ir::idl::workspace::UnitKind::Plugin => "plugin",
            kernel_ir::idl::workspace::UnitKind::Contract => "contract",
            kernel_ir::idl::workspace::UnitKind::App => "app",
            kernel_ir::idl::workspace::UnitKind::Frontend => "frontend",
            kernel_ir::idl::workspace::UnitKind::Platform => "platform",
            kernel_ir::idl::workspace::UnitKind::Package => "package",
            kernel_ir::idl::workspace::UnitKind::Infra => "infra",
        };
        let Some(control) = &unit.control_files else {
            // Domains and kernels own a mandatory AGENT.md (bootstrap
            // requires it); a `None` control-file scan is not "no AGENT.md
            // checks apply" but a missing control surface — the old loop
            // silently skipped these units entirely (p3 workorder Agent
            // 3, D2).
            if matches!(kind, "domain" | "kernel") {
                diags.push(diagnostic(
                    "rule-topology/agent-md-policy",
                    "AGENT_MD_CONTROL_FILES_MISSING",
                    format!("{kind} unit {} carries no control-file scan (AGENT.md unverified)", unit_id.0),
                    "add the unit's AGENT.md and re-run the snapshot (control_files must resolve)",
                    &unit.root_dir.join("manifest.yaml"),
                    None,
                ));
            }
            continue;
        };
        let path = control.agent_md_path.to_string_lossy().into_owned();
        if matches!(kind, "contract" | "package" | "infra") {
            diags.push(diagnostic(
                "rule-topology/agent-md-policy",
                "REDUNDANT_AGENT_SPEC",
                format!("{kind} unit {} carries AGENT.md (only domains/apps/plugins need one)", unit_id.0),
                "delete the AGENT.md; the manifest and ARCH govern contract units",
                Path::new(&path),
                None,
            ));
            continue;
        }
        if required {
            let has_negative = control.has_negative_invariants;
            if !has_negative {
                diags.push(diagnostic(
                    "rule-topology/agent-md-policy",
                    "AGENT_MD_NEGATIVE_INVARIANTS_MISSING",
                    format!("AGENT.md for {} lacks the mandatory `## Negative Invariants` section", unit_id.0),
                    "add the section listing the unit's hard prohibitions",
                    Path::new(&path),
                    None,
                ));
            }
        }
        let bytes = u64::from(control.agent_md_bytes);
        let approx_tokens = bytes / 4;
        let cap = unit
            .manifest
            .token_budget
            .as_ref()
            .and_then(|budget| budget.agent_spec.map(u64::from))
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
                format!("AGENT.md for {} is ~{approx_tokens} tokens (cap {cap})", unit_id.0),
                "split the spec; keep the core under the cap",
                Path::new(&path),
                None,
            ));
        }
    }
    diags
}
