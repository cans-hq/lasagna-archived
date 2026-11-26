//! Pure Cargo import resolution.
//!
//! Given the workspace manifests supplied by `RustWorkspacePort::read_manifests`
//! (path + raw `Cargo.toml` text — never disk reads) and the CST pool's
//! `ParsedModule`s, resolve `raw_imports` specifiers into canonical
//! `ImportEdge`s.
//!
//! Resolution rules (LASAGNA DAG law, ARCH §2.2 / §3.1):
//! * `crate::`, `self::`, `super::` prefixes resolve inside the module's own
//!   crate (`dst_domain: None`, layer derived from the resolved path).
//! * Specifiers rooted at a **contract crate** (`contracts/*`) resolve to the
//!   contract surface file with `dst_domain: Some("contracts.<pkg>")` — this is
//!   the only cross-unit binding allowed by the DAG law.
//! * Specifiers rooted at another `domains/*` / `plugins/*` / `apps/*` crate
//!   are cross-domain imports and deliberately resolve to **no edge** here;
//!   flagging them is the job of the AST purity rules (`CROSS_DOMAIN_IMPORT`).
//! * External crates (`std`, `serde`, …) resolve to nothing.
//!
//! File mapping is lexical (the pure core cannot stat files): the module path
//! after the crate name maps to `<dir>/<seg…>/<last>.rs`, a trailing
//! UpperCamelCase segment is treated as an imported symbol and dropped, and a
//! bare final layer segment (`crate::core`) maps to `<layer>/mod.rs` matching
//! the repo's dir-layout convention.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};
use kernel_ir::idl::workspace::{DomainId, LayerKind};

/// One indexed workspace crate (a `Cargo.toml` with a `[package]` table).
#[derive(Debug, Clone)]
struct CrateEntry {
    /// Directory containing the manifest (repo-relative by port contract).
    dir: PathBuf,
    /// `[package].name` verbatim (hyphenated form).
    package_name: String,
}

/// Extract `[package].name` from raw `Cargo.toml` text (pure line scan; the
/// adapters hand over manifest *strings*, so no TOML dependency is needed).
pub fn package_name_of(manifest: &str) -> Option<String> {
    let mut in_package_table = false;
    for raw_line in manifest.lines() {
        let line = raw_line.trim();
        if let Some(header) = line.strip_prefix('[') {
            let header = header.strip_suffix(']').unwrap_or(header);
            in_package_table = header.trim() == "package";
            continue;
        }
        if !in_package_table || line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        if key.trim() == "name" {
            return unquote(value);
        }
    }
    None
}

fn unquote(value: &str) -> Option<String> {
    let trimmed = value.trim();
    let inner = trimmed.strip_prefix('"').unwrap_or(trimmed);
    let inner = inner.strip_suffix('"').unwrap_or(inner);
    if inner.is_empty() {
        None
    } else {
        Some(inner.to_string())
    }
}

/// Cargo treats `-` and `_` in crate names as equivalent.
fn normalize_crate(name: &str) -> String {
    name.replace('-', "_")
}

fn is_contract_dir(dir: &Path) -> bool {
    dir.components()
        .next()
        .and_then(|c| c.as_os_str().to_str())
        .is_some_and(|seg| seg == "contracts")
}

fn layer_of_segment(segment: &str) -> Option<LayerKind> {
    let layer = match segment {
        "flow" => LayerKind::Flow,
        "core" => LayerKind::Core,
        "ports" => LayerKind::Ports,
        "adapters" => LayerKind::Adapters,
        "assets" => LayerKind::Assets,
        "tests" => LayerKind::Tests,
        "idl" => LayerKind::Idl,
        "gen" => LayerKind::Gen,
        "routes" => LayerKind::Routes,
        "workers" => LayerKind::Workers,
        "wiring" => LayerKind::Wiring,
        "components" => LayerKind::Components,
        "hooks" => LayerKind::Hooks,
        "manifests" => LayerKind::Manifests,
        "charts" => LayerKind::Charts,
        _ => return None,
    };
    Some(layer)
}

/// Layer of a resolved destination file: first path segment under the crate
/// root, or — for flat-layout roots (`<unit>.<layer>.rs`) — the second dot
/// segment of the file name.
fn layer_for_file(crate_dir: &Path, file: &Path) -> Option<LayerKind> {
    if let Ok(rel) = file.strip_prefix(crate_dir) {
        if let Some(first) = rel.components().next() {
            if let Some(seg) = first.as_os_str().to_str() {
                if let Some(layer) = layer_of_segment(seg) {
                    return Some(layer);
                }
            }
        }
    }
    let name = file.file_name().and_then(|n| n.to_str())?;
    let mut parts = name.split('.');
    let _unit = parts.next()?;
    let layer_seg = parts.next()?;
    layer_of_segment(layer_seg)
}

/// UpperCamelCase trailing segments are imported symbols, not modules.
fn is_symbol_segment(segment: &str) -> bool {
    segment.chars().next().is_some_and(|c| c.is_uppercase())
}

fn module_file(dir: &Path, segments: &[&str]) -> PathBuf {
    let mut segs: Vec<&str> = segments.to_vec();
    while segs.last().is_some_and(|s| is_symbol_segment(s)) {
        segs.pop();
    }
    if segs.is_empty() {
        // Bare crate import: the crate surface is `lib.rs`.
        return dir.join("lib.rs");
    }
    if segs.len() == 1 && layer_of_segment(segs[0]).is_some() {
        // `crate::core` etc. — dir-layout layer modules live in `<layer>/mod.rs`.
        return dir.join(segs[0]).join("mod.rs");
    }
    let mut path = dir.to_path_buf();
    for seg in &segs[..segs.len() - 1] {
        path = path.join(seg);
    }
    path.join(format!("{}.rs", segs[segs.len() - 1]))
}

fn super_dir(dir: &Path, crate_dir: &Path) -> PathBuf {
    match dir.parent() {
        Some(parent) if parent.starts_with(crate_dir) => parent.to_path_buf(),
        _ => crate_dir.to_path_buf(),
    }
}

fn crate_entry_for<'a>(
    by_name: &'a BTreeMap<String, CrateEntry>,
    module_path: &Path,
) -> Option<&'a CrateEntry> {
    let mut best: Option<&'a CrateEntry> = None;
    let mut best_depth = 0usize;
    for entry in by_name.values() {
        if module_path.strip_prefix(&entry.dir).is_ok() {
            let depth = entry.dir.components().count();
            if best.is_none() || depth > best_depth {
                best = Some(entry);
                best_depth = depth;
            }
        }
    }
    best
}

type Resolved = (PathBuf, Option<DomainId>, Option<LayerKind>);

fn resolve_specifier(
    by_name: &BTreeMap<String, CrateEntry>,
    src_entry: &CrateEntry,
    src_file: &Path,
    spec: &str,
) -> Option<Resolved> {
    let crate_dir = src_entry.dir.clone();
    // Relative prefixes: `crate::` re-roots at the crate, `self::` keeps the
    // module dir, `super::` walks up (clamped at the crate root).
    let mut dir = src_file.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut rest = spec;
    let mut relative = false;
    loop {
        if let Some(r) = rest.strip_prefix("crate::") {
            rest = r;
            dir = crate_dir.clone();
            relative = true;
        } else if let Some(r) = rest.strip_prefix("self::") {
            rest = r;
            relative = true;
        } else if let Some(r) = rest.strip_prefix("super::") {
            rest = r;
            dir = super_dir(&dir, &crate_dir);
            relative = true;
        } else {
            break;
        }
    }
    if relative {
        if rest.is_empty() {
            return None; // `use crate;` / `use super;` — not module edges.
        }
        let segments: Vec<&str> = rest.split("::").collect();
        let dst = module_file(&dir, &segments);
        let layer = layer_for_file(&crate_dir, &dst);
        return Some((dst, None, layer));
    }

    // Crate-qualified specifier: first segment is a crate name.
    let mut parts = spec.split("::");
    let first = parts.next()?;
    if first.is_empty() {
        return None;
    }
    let rest: Vec<&str> = parts.collect();
    let first_norm = normalize_crate(first);
    if first_norm == normalize_crate(&src_entry.package_name) {
        // Fully-qualified same-crate import (`plugin_lang_rust::core::x`).
        if rest.is_empty() {
            return None;
        }
        let dst = module_file(&crate_dir, &rest);
        let layer = layer_for_file(&crate_dir, &dst);
        return Some((dst, None, layer));
    }
    let entry = by_name.get(&first_norm)?;
    if !is_contract_dir(&entry.dir) {
        // DAG law: domains/plugins/apps crates never resolve as import edges.
        return None;
    }
    let dst = module_file(&entry.dir, &rest);
    let domain = Some(DomainId(format!("contracts.{}", entry.package_name)));
    let layer = rest.first().and_then(|seg| layer_of_segment(seg));
    Some((dst, domain, layer))
}

/// Resolve every module's `raw_imports` against the workspace crate index.
pub fn resolve_cargo_imports(
    manifests: &[(PathBuf, String)],
    modules: &[ParsedModule],
) -> Vec<ImportEdge> {
    let mut by_name: BTreeMap<String, CrateEntry> = BTreeMap::new();
    for (manifest_path, contents) in manifests {
        let Some(package_name) = package_name_of(contents) else { continue };
        let dir = manifest_path.parent().unwrap_or(Path::new("")).to_path_buf();
        by_name.insert(normalize_crate(&package_name), CrateEntry { dir, package_name });
    }

    let mut edges: Vec<ImportEdge> = Vec::new();
    for module in modules {
        let Some(src_entry) = crate_entry_for(&by_name, &module.path) else { continue };
        for import in &module.raw_imports {
            let spec = import
                .specifier
                .split('{')
                .next()
                .unwrap_or(import.specifier.as_str())
                .trim()
                .trim_end_matches('*')
                .trim();
            if spec.is_empty() {
                continue;
            }
            let Some((dst_file, dst_domain, dst_layer)) =
                resolve_specifier(&by_name, src_entry, &module.path, spec)
            else {
                continue;
            };
            if dst_file == module.path {
                continue;
            }
            edges.push(ImportEdge {
                src_file: module.path.clone(),
                dst_file,
                dst_domain,
                dst_layer,
            });
        }
    }

    edges.sort_by(|a, b| {
        a.src_file.cmp(&b.src_file).then_with(|| a.dst_file.cmp(&b.dst_file))
    });
    edges.dedup_by(|a, b| a.src_file == b.src_file && a.dst_file == b.dst_file);
    edges
}
