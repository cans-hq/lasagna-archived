
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};

use super::mod_edges;
use kernel_ir::idl::workspace::{DomainId, LayerKind};

#[derive(Debug, Clone, Default)]
pub struct WorkspaceIndex {
    pub unit_ids: BTreeMap<PathBuf, String>,
    pub contract_ids: BTreeMap<PathBuf, String>,
    pub external_roots: BTreeMap<String, PathBuf>,
}

impl WorkspaceIndex {
    pub fn is_external_dir(&self, dir: &Path) -> bool {
        self.external_roots
            .values()
            .any(|root| dir.strip_prefix(root).is_ok())
    }

    pub fn domain_of(&self, dir: &Path) -> Option<String> {
        if let Some(contract_id) = self.contract_ids.get(dir) {
            return Some(contract_id.clone());
        }
        self.unit_ids.get(dir).cloned()
    }
}

#[derive(Debug, Clone)]
struct CrateEntry {
    dir: PathBuf,
    package_name: String,
    domain: Option<String>,
}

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

fn normalize_crate(name: &str) -> String {
    name.replace('-', "_")
}

fn split_group_body(body: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, ch) in body.char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                out.push(&body[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    out.push(&body[start..]);
    out
}

fn expand_group_specifier(spec: &str) -> Vec<String> {
    let trimmed = spec.trim().trim_end_matches(';').trim();
    let Some(open) = trimmed.find('{') else {
        return vec![trimmed.to_string()];
    };
    let bytes = trimmed.as_bytes();
    let mut depth = 0usize;
    let mut close = None;
    for (idx, &byte) in bytes.iter().enumerate().skip(open) {
        if byte == b'{' {
            depth += 1;
        } else if byte == b'}' {
            depth -= 1;
            if depth == 0 {
                close = Some(idx);
                break;
            }
        }
    }
    let Some(close) = close else {
        return vec![trimmed.to_string()];
    };
    let prefix = trimmed[..open]
        .trim()
        .trim_end_matches("::")
        .trim()
        .to_string();
    let mut out = Vec::new();
    for part in split_group_body(&trimmed[open + 1..close]) {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        for sub in expand_group_specifier(part) {
            if sub == "self" {
                if !prefix.is_empty() {
                    out.push(prefix.clone());
                }
            } else if prefix.is_empty() {
                out.push(sub);
            } else {
                out.push(format!("{prefix}::{sub}"));
            }
        }
    }
    out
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

pub(crate) fn layer_for_file(crate_dir: &Path, file: &Path) -> Option<LayerKind> {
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

fn is_symbol_segment(segment: &str) -> bool {
    segment.chars().next().is_some_and(|c| c.is_uppercase())
}

fn module_file(dir: &Path, segments: &[&str]) -> PathBuf {
    let mut segs: Vec<&str> = segments.to_vec();
    while segs.last().is_some_and(|s| is_symbol_segment(s)) {
        segs.pop();
    }
    if segs.is_empty() {
        return dir.join("lib.rs");
    }
    if segs.len() == 1 && layer_of_segment(segs[0]).is_some() {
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

/// Extract the target path from an `#[path = "..."]` attribute text.
pub(crate) fn path_of_attr(attr_text: &str) -> Option<PathBuf> {
    let start = attr_text.find('"')? + 1;
    let rest = &attr_text[start..];
    let end = rest.find('"')?;
    let raw = rest[..end].trim();
    if raw.is_empty() {
        None
    } else {
        Some(PathBuf::from(raw))
    }
}

fn resolve_specifier(
    by_name: &BTreeMap<String, CrateEntry>,
    src_entry: &CrateEntry,
    src_file: &Path,
    spec: &str,
) -> Option<Resolved> {
    let crate_dir = src_entry.dir.clone();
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
            return None;
        }
        let segments: Vec<&str> = rest.split("::").collect();
        let dst = module_file(&dir, &segments);
        let layer = layer_for_file(&crate_dir, &dst);
        return Some((dst, None, layer));
    }

    let mut parts = spec.split("::");
    let first = parts.next()?;
    if first.is_empty() {
        return None;
    }
    let rest: Vec<&str> = parts.collect();
    let first_norm = normalize_crate(first);
    if first_norm == normalize_crate(&src_entry.package_name) {
        if rest.is_empty() {
            return None;
        }
        let dst = module_file(&crate_dir, &rest);
        let layer = layer_for_file(&crate_dir, &dst);
        return Some((dst, None, layer));
    }
    let entry = by_name.get(&first_norm)?;
    let dst = module_file(&entry.dir, &rest);
    let domain = entry.domain.clone().map(DomainId);
    let layer = rest.first().and_then(|seg| layer_of_segment(seg));
    Some((dst, domain, layer))
}

pub fn resolve_cargo_imports(
    manifests: &[(PathBuf, String)],
    modules: &[ParsedModule],
    index: &WorkspaceIndex,
) -> Vec<ImportEdge> {
    let mut by_name: BTreeMap<String, CrateEntry> = BTreeMap::new();
    for (manifest_path, contents) in manifests {
        let Some(package_name) = package_name_of(contents) else { continue };
        let dir = manifest_path.parent().unwrap_or(Path::new("")).to_path_buf();
        let domain = if index.is_external_dir(&dir) {
            None
        } else {
            index
                .domain_of(&dir)
                .or_else(|| {
                    dir.file_name()
                        .and_then(|name| name.to_str())
                        .filter(|name| !name.is_empty())
                        .map(str::to_string)
                })
        };
        by_name.insert(normalize_crate(&package_name), CrateEntry { dir, package_name, domain });
    }

    let mut edges: Vec<ImportEdge> = Vec::new();
    let known: std::collections::BTreeSet<std::path::PathBuf> = modules
        .iter()
        .map(|module| module.path.clone())
        .collect();
    for module in modules {
        let Some(src_entry) = crate_entry_for(&by_name, &module.path) else { continue };
        for import in &module.raw_imports {
            for spec in expand_group_specifier(&import.specifier) {
                let spec = spec
                    .trim()
                    .trim_end_matches('*')
                    .trim();
                if spec.is_empty() {
                    continue;
                }
                let Some((dst_file, dst_domain, dst_layer)) =
                    resolve_specifier(&by_name, src_entry, &module.path, &spec)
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
        // `mod foo;` module-tree edges are resolved by core::mod_edges.
        edges.extend(mod_edges::resolve_mod_edges(module, &known, index, src_entry.dir.as_path()));
    }

    edges.sort_by(|a, b| {
        a.src_file.cmp(&b.src_file).then_with(|| a.dst_file.cmp(&b.dst_file))
    });
    edges.dedup_by(|a, b| a.src_file == b.src_file && a.dst_file == b.dst_file);
    edges
}
