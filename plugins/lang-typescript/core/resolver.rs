
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};
use kernel_ir::idl::workspace::{DomainId, LayerKind};
use super::tsconfig_parse::{Tsconfig, alias_base_dir, alias_resolve, import_target_of, subpath_resolve, tsconfig_of, unquote};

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

#[derive(Debug, Clone, Default)]
pub(crate) struct PackageEntry {
    pub(crate) dir: PathBuf,
    pub(crate) domain: Option<String>,
    pub(crate) tsconfig: Tsconfig,
    pub(crate) imports: BTreeMap<String, String>,
}

pub fn module_path_of(specifier: &str) -> Option<String> {
    let text = specifier.trim().trim_end_matches(';');
    if text.is_empty() {
        return None;
    }
    if let Some(idx) = text.rfind(" from ") {
        let tail = text[idx + " from ".len()..].trim();
        return unquote(tail);
    }
    unquote(text)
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

fn layer_for_file(unit_dir: &Path, file: &Path) -> Option<LayerKind> {
    if let Ok(rel) = file.strip_prefix(unit_dir) {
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
    layer_of_segment(parts.next()?)
}

fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

pub(crate) fn with_ts_extension(path: &str) -> String {
    if path.ends_with(".ts") || path.ends_with(".tsx") {
        return path.to_string();
    }
    let tsx = path.ends_with(".jsx");
    let stem = path
        .strip_suffix(".jsx")
        .or_else(|| path.strip_suffix(".js"))
        .or_else(|| path.strip_suffix(".mjs"))
        .or_else(|| path.strip_suffix(".cjs"))
        .unwrap_or(path);
    if tsx {
        format!("{stem}.tsx")
    } else {
        format!("{stem}.ts")
    }
}

fn entry_domain(index: &WorkspaceIndex, dir: &Path) -> Option<String> {
    if index.is_external_dir(dir) {
        return None;
    }
    index.domain_of(dir).or_else(|| {
        dir.file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
            .map(str::to_string)
    })
}

fn package_entry_for<'a>(
    by_name: &'a BTreeMap<String, PackageEntry>,
    path: &Path,
) -> Option<&'a PackageEntry> {
    let mut best: Option<&'a PackageEntry> = None;
    let mut best_depth = 0usize;
    for entry in by_name.values() {
        if path.strip_prefix(&entry.dir).is_ok() {
            let depth = entry.dir.components().count();
            if best.is_none() || depth > best_depth {
                best = Some(entry);
                best_depth = depth;
            }
        }
    }
    best
}

fn workspace_match<'a>(
    by_name: &'a BTreeMap<String, PackageEntry>,
    spec: &str,
) -> Option<(&'a str, &'a PackageEntry)> {
    let mut best: Option<(&'a str, &'a PackageEntry)> = None;
    for (name, entry) in by_name {
        let hit = spec == name.as_str()
            || (spec.len() > name.len()
                && spec.starts_with(name.as_str())
                && spec.as_bytes()[name.len()] == b'/');
        if hit && best.is_none_or(|(other, _)| name.len() > other.len()) {
            best = Some((name.as_str(), entry));
        }
    }
    best
}

fn unit_dir_hint(index: &WorkspaceIndex, path: &Path) -> Option<PathBuf> {
    let mut dirs: Vec<&Path> = index
        .unit_ids
        .keys()
        .chain(index.contract_ids.keys())
        .map(|dir| dir.as_path())
        .collect();
    dirs.sort_by_key(|dir| dir.components().count());
    dirs.into_iter()
        .rev()
        .find(|dir| path.strip_prefix(dir).is_ok())
        .map(Path::to_path_buf)
}

type Resolved = (PathBuf, Option<DomainId>, Option<LayerKind>);

fn contextual_target(
    by_name: &BTreeMap<String, PackageEntry>,
    src_dir: &Path,
    dst: &Path,
) -> (Option<DomainId>, Option<LayerKind>) {
    match package_entry_for(by_name, dst) {
        Some(entry) if entry.dir != src_dir => (
            entry.domain.clone().map(DomainId),
            layer_for_file(&entry.dir, dst),
        ),
        _ => (None, layer_for_file(src_dir, dst)),
    }
}

fn resolve_specifier(
    by_name: &BTreeMap<String, PackageEntry>,
    src_entry: &PackageEntry,
    src_file: &Path,
    spec: &str,
) -> Option<Resolved> {
    let pkg_dir = src_entry.dir.clone();
    if spec.starts_with("./") || spec.starts_with("../") {
        let dir = src_file.parent().unwrap_or(Path::new(""));
        let dst = normalize(&dir.join(with_ts_extension(spec)));
        let (dst_domain, dst_layer) = contextual_target(by_name, &pkg_dir, &dst);
        return Some((dst, dst_domain, dst_layer));
    }
    if spec.starts_with('#') {
        let mapped = subpath_resolve(&src_entry.imports, spec)?;
        let dst = normalize(&pkg_dir.join(with_ts_extension(mapped.trim_start_matches("./"))));
        let (dst_domain, dst_layer) = contextual_target(by_name, &pkg_dir, &dst);
        return Some((dst, dst_domain, dst_layer));
    }
    if let Some(dst) = alias_resolve(&src_entry.tsconfig, &alias_base_dir(src_entry), spec) {
        let dst = normalize(&dst);
        let (dst_domain, dst_layer) = contextual_target(by_name, &pkg_dir, &dst);
        return Some((dst, dst_domain, dst_layer));
    }
    let (name, entry) = workspace_match(by_name, spec)?;
    let rest = spec
        .strip_prefix(name)
        .unwrap_or("")
        .trim_start_matches('/');
    let self_ref = entry.dir == pkg_dir;
    if self_ref && rest.is_empty() {
        return None;
    }
    if !self_ref {
        if let Some(dst) = alias_resolve(&src_entry.tsconfig, &alias_base_dir(src_entry), rest) {
            let dst = normalize(&dst);
            let (dst_domain, dst_layer) = contextual_target(by_name, &pkg_dir, &dst);
            return Some((dst, dst_domain, dst_layer));
        }
    }
    let dst = if rest.is_empty() {
        entry.dir.join("index.ts")
    } else {
        normalize(&entry.dir.join(with_ts_extension(rest)))
    };
    if self_ref {
        let layer = layer_for_file(&pkg_dir, &dst);
        return Some((dst, None, layer));
    }
    let (dst_domain, dst_layer) = contextual_target(by_name, &pkg_dir, &dst);
    Some((dst, dst_domain, dst_layer))
}

pub fn resolve_tsconfig_imports(
    manifests: &[(PathBuf, String)],
    modules: &[ParsedModule],
    index: &WorkspaceIndex,
) -> Vec<ImportEdge> {
    let mut by_name: BTreeMap<String, PackageEntry> = BTreeMap::new();
    for (manifest_path, contents) in manifests {
        let dir = manifest_path.parent().unwrap_or(Path::new("")).to_path_buf();
        match manifest_path.file_name().and_then(|n| n.to_str()) {
            Some("package.json") => {
                let Ok(value) = serde_json::from_str::<serde_json::Value>(contents) else {
                    continue;
                };
                let Some(name) = value
                    .get("name")
                    .and_then(|n| n.as_str())
                    .filter(|n| !n.is_empty())
                else {
                    continue;
                };
                let mut entry = PackageEntry {
                    dir: dir.clone(),
                    domain: entry_domain(index, &dir),
                    tsconfig: Tsconfig::default(),
                    imports: BTreeMap::new(),
                };
                if let Some(imports) = value.get("imports").and_then(|i| i.as_object()) {
                    for (key, spec) in imports {
                        if let Some(target) = import_target_of(spec) {
                            entry.imports.insert(key.clone(), target);
                        }
                    }
                }
                by_name.insert(name.to_string(), entry);
            }
            Some("tsconfig.json") => {
                let tsconfig = tsconfig_of(contents);
                match by_name.values_mut().find(|entry| entry.dir == dir) {
                    Some(entry) => entry.tsconfig = tsconfig,
                    None => {
                        let Some(key) = dir
                            .file_name()
                            .and_then(|n| n.to_str())
                            .filter(|n| !n.is_empty())
                        else {
                            continue;
                        };
                        if !by_name.contains_key(key) {
                            let domain = entry_domain(index, &dir);
                            by_name.insert(
                                key.to_string(),
                                PackageEntry {
                                    dir,
                                    domain,
                                    tsconfig,
                                    imports: BTreeMap::new(),
                                },
                            );
                        }
                    }
                }
            }
            _ => {}
        }
    }

    let mut edges: Vec<ImportEdge> = Vec::new();
    for module in modules {
        let src_entry = match package_entry_for(&by_name, &module.path) {
            Some(entry) => entry.clone(),
            None => PackageEntry {
                dir: unit_dir_hint(index, &module.path)
                    .or_else(|| module.path.parent().map(Path::to_path_buf))
                    .unwrap_or_default(),
                domain: None,
                tsconfig: Tsconfig::default(),
                imports: BTreeMap::new(),
            },
        };
        for import in &module.raw_imports {
            let Some(spec) = module_path_of(&import.specifier) else {
                continue;
            };
            let Some((dst_file, dst_domain, dst_layer)) =
                resolve_specifier(&by_name, &src_entry, &module.path, &spec)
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
