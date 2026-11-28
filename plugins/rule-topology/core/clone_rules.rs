//! Rule-of-three clone detection (`rule-topology/rule-of-three-clones`,
//! gate `at_least:4`, exit 3): the same non-trivial normalized
//! declaration/capture shape appearing across three or more distinct
//! units is a copy-paste clone cluster. Shapes normalize identifiers
//! away (`process_payment` == `process_invoice` at the AST shape
//! level), a subtree must span at least `MIN_SUBTREE_NODES` captured
//! AST nodes to count as non-trivial, and matches are keyed by unit —
//! two clones inside one unit never trip the rule of three.

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::WorkspaceSnapshot;

use crate::core::whitelist::{diagnostic, normalize_rel};

/// Minimum captured AST nodes a subtree window must span to be a
/// non-trivial clone candidate.
const MIN_SUBTREE_NODES: usize = 40;
/// Distinct units that must share one shape for the rule of three.
const MIN_DISTINCT_UNITS: usize = 3;
/// Cap on windows hashed per unit (bounding the O(files x windows) work).
const MAX_WINDOWS_PER_UNIT: usize = 512;

/// Normalized capture shape of one module: a stable sequence of
/// `(query id, payload shape)` tokens — symbol identifiers are
/// deliberately absent, so identical structures under different names
/// hash equal.
fn module_shape_tokens(module: &ParsedModule) -> Vec<(String, String)> {
    let mut tokens: Vec<(String, String)> = Vec::new();
    for (query_id, hits) in &module.captures {
        for hit in hits {
            let payload_shape = shape_of(hit.payload.as_deref().unwrap_or(""));
            tokens.push((query_id.clone(), payload_shape));
        }
    }
    for export in &module.exports {
        tokens.push((
            "export".to_string(),
            format!("kind:{:?}", export.kind),
        ));
    }
    tokens.sort();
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
    // Registry gate `at_least:4` (RULE_OF_THREE_CLONE is a P4 rule):
    // the clone sweep only runs once the workspace itself carries a
    // P4+ unit — the same workspace-rank gate `rule-dag-purity` applies
    // to its P4-gated family.
    let workspace_rank = snap
        .units
        .values()
        .filter_map(|unit| snap.lifecycle_schema.phase_rank(&unit.manifest.phase))
        .max()
        .unwrap_or(0);
    if workspace_rank < 4 {
        return Vec::new();
    }
    // Owner unit id of a module path (longest unit-root prefix).
    let owner_of = |path: &std::path::Path| -> Option<String> {
        let rel = normalize_rel(path);
        units
            .iter()
            .filter(|u| rel == u.root.as_str() || rel.starts_with(&format!("{}/", u.root)))
            .max_by_key(|u| u.root.len())
            .map(|u| u.id.0.clone())
    };
    // Window hashes per unit: a window is `MIN_SUBTREE_NODES` consecutive
    // normalized capture nodes (stride 8 bounds the window count).
    const STRIDE: usize = 8;
    let mut by_unit: std::collections::BTreeMap<String, std::collections::BTreeSet<String>> =
        std::collections::BTreeMap::new();
    for module in batch {
        let Some(owner) = owner_of(&module.path) else { continue };
        let tokens = module_shape_tokens(module);
        if tokens.len() < MIN_SUBTREE_NODES {
            continue;
        }
        let mut count = 0usize;
        let mut start = 0usize;
        while start + MIN_SUBTREE_NODES <= tokens.len() && count < MAX_WINDOWS_PER_UNIT {
            let window = &tokens[start..start + MIN_SUBTREE_NODES];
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
    if by_unit.len() < MIN_DISTINCT_UNITS {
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
        if owners.len() < MIN_DISTINCT_UNITS {
            continue;
        }
        let sample = owners.iter().take(4).cloned().collect::<Vec<_>>().join(", ");
        diags.push(diagnostic(
            "rule-topology/rule-of-three-clones",
            "RULE_OF_THREE_CLONE",
            format!(
                "identical ~{}-node declaration shape `{}` duplicated across {}+ units (e.g. {sample})",
                MIN_SUBTREE_NODES,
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
