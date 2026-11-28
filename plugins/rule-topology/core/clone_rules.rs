//! Rule-of-three clone detection (`rule-topology/rule-of-three-clones`,
//! gate `at_least:4`, exit 3): the same non-trivial normalized
//! declaration/capture shape appearing across three or more distinct
//! units is a copy-paste clone cluster. Shapes normalize identifiers
//! away (`process_payment` == `process_invoice` at the AST shape
//! level), a subtree must span a configurable minimum of captured AST
//! nodes (`rule_of_three.min_ast_nodes`, default 40) to count as
//! non-trivial, and matches are keyed by unit — two clones inside one
//! unit never trip the rule of three. Only units actually AT P4 (or
//! beyond) contribute modules: the clone sweep is a P4 rule, so it is
//! gated per-unit on the owning unit's phase, never globally on the
//! workspace's max rank (a lone P4 unit in a P2 workspace is still
//! held to the clone law; P2 units are not).

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use serde_json::Value;

use crate::core::whitelist::{diagnostic, normalize_rel, plugin_section};

/// Distinct units that must share one shape for the rule of three
/// (`rule_of_three.min_domains` default).
const MIN_DISTINCT_UNITS: usize = 3;
/// Captured AST nodes a subtree window must span to be non-trivial
/// (`rule_of_three.min_ast_nodes` default).
const MIN_SUBTREE_NODES: usize = 40;
/// Cap on windows hashed per unit (bounding the O(files x windows) work).
const MAX_WINDOWS_PER_UNIT: usize = 512;

/// Typed `plugins_config.rule-topology.rule_of_three` (p3 workorder
/// Agent 3, D2): `enabled` (default true), `min_domains` (default 3),
/// `min_ast_nodes` (default 40) — the retired hardcoded constants.
fn rule_of_three_config(snap: &WorkspaceSnapshot) -> (bool, usize, usize) {
    let section = plugin_section(&snap.config, "rule-topology")
        .and_then(|rt| rt.get("rule_of_three"));
    let enabled = section
        .and_then(|cfg| cfg.get("enabled"))
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let min_domains = section
        .and_then(|cfg| cfg.get("min_domains"))
        .and_then(Value::as_u64)
        .map(|n| n.max(2) as usize)
        .unwrap_or(MIN_DISTINCT_UNITS);
    let min_ast_nodes = section
        .and_then(|cfg| cfg.get("min_ast_nodes"))
        .and_then(Value::as_u64)
        .map(|n| n.max(1) as usize)
        .unwrap_or(MIN_SUBTREE_NODES);
    (enabled, min_domains, min_ast_nodes)
}

/// Normalized capture shape of one module: a stable sequence of
/// `(query id, payload shape)` tokens — symbol identifiers are
/// deliberately absent, so identical structures under different names
/// hash equal. Tokens keep SOURCE order (span-sorted capture hits, then
/// the parser-ordered export kinds): the retired `tokens.sort()`
/// alphabetized the (query, shape) pairs and destroyed the statement
/// structure the windows are supposed to fingerprint.
fn module_shape_tokens(module: &ParsedModule) -> Vec<(String, String)> {
    let mut ordered_hits: Vec<&kernel_ir::idl::module_ir::AstCaptureHit> =
        module.captures.values().flatten().collect();
    ordered_hits.sort_by_key(|hit| {
        (hit.span.start_line, hit.span.start_col, hit.span.end_line, hit.span.end_col)
    });
    let mut tokens: Vec<(String, String)> = ordered_hits
        .into_iter()
        .map(|hit| {
            (
                hit.query_id.clone(),
                shape_of(hit.payload.as_deref().unwrap_or("")),
            )
        })
        .collect();
    for export in &module.exports {
        tokens.push((
            "export".to_string(),
            format!("kind:{:?}", export.kind),
        ));
    }
    tokens
}

/// Identifier-free shape of one captured payload: every alphanumeric
/// identifier run collapses to `_`, keeping operators, separators, and
/// structural characters verbatim.
fn shape_of(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_ident = false;
    for ch in text.chars() {
        let ident_char = ch.is_alphanumeric() || ch == '_';
        if ident_char {
            if !in_ident {
                out.push('_');
                in_ident = true;
            }
        } else {
            in_ident = false;
            out.push(ch);
        }
    }
    out
}

pub(crate) fn rule_of_three_clones(
    batch: &[ParsedModule],
    units: &[crate::core::spatial_units::UnitCtx],
    snap: &WorkspaceSnapshot,
) -> Vec<Diagnostic> {
    let (enabled, min_domains, min_ast_nodes) = rule_of_three_config(snap);
    if !enabled {
        return Vec::new();
    }
    // Owner unit id of a module path (longest unit-root prefix).
    let owner_of = |path: &std::path::Path| -> Option<(String, u32)> {
        let rel = normalize_rel(path);
        units
            .iter()
            .filter(|u| rel == u.root.as_str() || rel.starts_with(&format!("{}/", u.root)))
            .max_by_key(|u| u.root.len())
            .map(|u| (u.id.0.clone(), u.phase_rank))
    };
    // Window hashes per unit: a window is `min_ast_nodes` consecutive
    // normalized capture nodes (stride 8 bounds the window count). Only
    // units AT P4 (or beyond) contribute — per-unit gating, never the
    // global workspace max rank.
    const STRIDE: usize = 8;
    let mut by_unit: std::collections::BTreeMap<String, std::collections::BTreeSet<String>> =
        std::collections::BTreeMap::new();
    for module in batch {
        let Some((owner, phase_rank)) = owner_of(&module.path) else { continue };
        if phase_rank < 4 {
            continue;
        }
        let tokens = module_shape_tokens(module);
        if tokens.len() < min_ast_nodes {
            continue;
        }
        let mut count = 0usize;
        let mut start = 0usize;
        while start + min_ast_nodes <= tokens.len() && count < MAX_WINDOWS_PER_UNIT {
            let window = &tokens[start..start + min_ast_nodes];
            let mut hasher = blake3::Hasher::new();
            for (query, shape) in window {
                hasher.update(query.as_bytes());
                hasher.update(&[0]);
                hasher.update(shape.as_bytes());
                hasher.update(&[0]);
            }
            by_unit
                .entry(owner.clone())
                .or_default()
                .insert(kernel_ir::idl::module_ir::hex_encode(
                    hasher.finalize().as_bytes(),
                ));
            count += 1;
            start += STRIDE;
        }
    }
    if by_unit.len() < min_domains {
        return Vec::new();
    }
    // Shape -> units that contain it.
    let mut shape_units: std::collections::BTreeMap<String, std::collections::BTreeSet<String>> =
        std::collections::BTreeMap::new();
    for (unit, shapes) in &by_unit {
        for shape in shapes {
            shape_units
                .entry(shape.clone())
                .or_default()
                .insert(unit.clone());
        }
    }
    let mut diags = Vec::new();
    for (shape, owners) in &shape_units {
        if owners.len() < min_domains {
            continue;
        }
        let sample = owners.iter().take(4).cloned().collect::<Vec<_>>().join(", ");
        diags.push(diagnostic(
            "rule-topology/rule-of-three-clones",
            "RULE_OF_THREE_CLONE",
            format!(
                "identical ~{}-node declaration shape `{}` duplicated across {}+ units (e.g. {sample})",
                min_ast_nodes,
                &shape[..shape.len().min(12)],
                owners.len()
            ),
            "extract the shared shape into a contract or a common helper unit",
            std::path::Path::new("lasagna.yaml"),
            None,
        ));
    }
    diags
}
