
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};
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
struct PackageEntry {
    dir: PathBuf,
    domain: Option<String>,
}

pub fn package_name_of(manifest: &str) -> Option<String> {
    let mut section = String::new();
    for raw_line in manifest.lines() {
        let line = raw_line.trim();
        if let Some(header) = line.strip_prefix('[') {
            let header = header.strip_suffix(']').unwrap_or(header);
            section = header.trim().to_string();
            continue;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if section != "project" && section != "tool.poetry" {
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

fn normalize_package(name: &str) -> String {
    name.trim().to_ascii_lowercase().replace('-', "_")
}

fn module_path_of(specifier: &str) -> Option<String> {
    let text = specifier.trim().trim_end_matches(';');
    if text.is_empty() {
        return None;
    }
    let head = text
        .split(" import ")
        .next()
        .unwrap_or(text)
        .trim();
    if head.is_empty() {
        None
    } else {
        Some(head.to_string())
    }
}

fn strip_alias(part: &str) -> &str {
    match part.find(" as ") {
        Some(idx) => part[..idx].trim(),
        None => part.trim(),
    }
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
        return dir.join("__init__.py");
    }
    let mut path = dir.to_path_buf();
    for seg in &segs[..segs.len() - 1] {
        path = path.join(seg);
    }
    path.join(format!("{}.py", segs[segs.len() - 1]))
}

fn layer_of_segment(segment: &str) -> Option<LayerKind> {
    let layer = match segment {
        "flow" => LayerKind::Flow,
        "core" => LayerKind::Core,
        "ports" => LayerKind::Ports,
        "adapters" => LayerKind::Adapters,
        "assets" => LayerKind::Assets,
        "tests" => LayerKind::Tests,
        _ => return None,
    };
    Some(layer)
}

fn layer_for_file(package_dir: &Path, file: &Path) -> Option<LayerKind> {
    let rel = file.strip_prefix(package_dir).ok()?;
    let first = rel.components().next()?;
    layer_of_segment(first.as_os_str().to_str()?)
}

fn resolve_relative(dir: &Path, dots: usize, rest: &str) -> PathBuf {
    let mut base = dir.to_path_buf();
    for _ in 0..dots.saturating_sub(1) {
        base = base.parent().map(Path::to_path_buf).unwrap_or(base);
    }
    let segments: Vec<&str> = rest.split('.').filter(|s| !s.is_empty()).collect();
    module_file(&base, &segments)
}

fn package_entry_for<'a>(
    by_name: &'a BTreeMap<String, PackageEntry>,
    module_path: &Path,
) -> Option<&'a PackageEntry> {
    let mut best: Option<&'a PackageEntry> = None;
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

fn resolve_absolute(
    by_name: &BTreeMap<String, PackageEntry>,
    spec: &str,
) -> Option<(PathBuf, Option<DomainId>, Option<LayerKind>)> {
    let segments: Vec<&str> = spec.split('.').filter(|s| !s.is_empty()).collect();
    let first = segments.first().copied()?;
    let (entry, consumed) = if let Some(entry) = by_name.get(&normalize_package(first)) {
        (entry, 1)
    } else if segments.len() >= 2 {
        let namespaced = format!("{}.{}", first, segments[1]);
        let entry = by_name.get(&normalize_package(&namespaced))?;
        (entry, 2)
    } else {
        return None;
    };
    let rest = &segments[consumed..];
    let dst_file = module_file(&entry.dir, rest);
    let dst_domain = entry.domain.clone().map(DomainId);
    let dst_layer = rest.first().and_then(|seg| layer_of_segment(seg));
    Some((dst_file, dst_domain, dst_layer))
}

pub fn resolve_pyproject_imports(
    pyprojects: &[(PathBuf, String)],
    modules: &[ParsedModule],
    index: &WorkspaceIndex,
) -> Vec<ImportEdge> {
    let mut by_name: BTreeMap<String, PackageEntry> = BTreeMap::new();
    for (manifest_path, contents) in pyprojects {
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
        by_name.insert(normalize_package(&package_name), PackageEntry { dir, domain });
    }

    let mut edges: Vec<ImportEdge> = Vec::new();
    for module in modules {
        let src_entry = package_entry_for(&by_name, &module.path);
        let Some(dir) = module.path.parent().map(Path::to_path_buf) else { continue };
        for import in &module.raw_imports {
            let Some(path) = module_path_of(&import.specifier) else { continue };
            for part in path.split(',') {
                let part = strip_alias(part);
                if part.is_empty() {
                    continue;
                }
                let dots = part.len() - part.trim_start_matches('.').len();
                let rest = part.trim_start_matches('.');
                let (dst_file, dst_domain, dst_layer) = if dots > 0 {
                    let dst = resolve_relative(&dir, dots, rest);
                    let layer = src_entry.and_then(|entry| layer_for_file(&entry.dir, &dst));
                    (dst, None, layer)
                } else {
                    let Some(resolved) = resolve_absolute(&by_name, part) else { continue };
                    resolved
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
    }

    edges.sort_by(|a, b| {
        a.src_file.cmp(&b.src_file).then_with(|| a.dst_file.cmp(&b.dst_file))
    });
    edges.dedup_by(|a, b| a.src_file == b.src_file && a.dst_file == b.dst_file);
    edges
}
