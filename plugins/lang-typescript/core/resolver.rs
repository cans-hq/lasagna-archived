
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};
use kernel_ir::idl::workspace::{DomainId, LayerKind};
use plugin_abi::idl::workspace_index::{layer_for_file, WorkspaceIndex};
use super::tsconfig_parse::{
    Tsconfig, alias_base_dir, alias_capture, alias_expand, alias_resolve, export_target_of,
    import_target_of, resolve_extends, subpath_resolve, tsconfig_of, unquote,
};
use super::ts_paths::ts_path_for;

#[derive(Debug, Clone, Default)]
pub(crate) struct PackageEntry {
    pub(crate) dir: PathBuf,
    pub(crate) domain: Option<String>,
    pub(crate) tsconfig: Tsconfig,
    pub(crate) imports: BTreeMap<String, String>,
    pub(crate) exports: BTreeMap<String, String>,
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

/// Map an import subpath through a package's `exports` map: the exact
/// subpath first, the root `.` entry for bare names, then star patterns.
fn exports_resolve(exports: &BTreeMap<String, String>, subpath: &str) -> Option<String> {
    if subpath.is_empty() {
        return exports.get(".").cloned();
    }
    let key = format!("./{subpath}");
    if let Some(target) = exports.get(&key) {
        return Some(target.clone());
    }
    for (pattern, target) in exports {
        if let Some(star) = alias_capture(pattern, &key) {
            return Some(alias_expand(target, &star));
        }
    }
    None
}

fn resolve_specifier(
    by_name: &BTreeMap<String, PackageEntry>,
    src_entry: &PackageEntry,
    src_file: &Path,
    spec: &str,
    known: &BTreeSet<PathBuf>,
) -> Option<Resolved> {
    let pkg_dir = src_entry.dir.clone();
    if spec.starts_with("./") || spec.starts_with("../") {
        let dir = src_file.parent().unwrap_or(Path::new(""));
        let dst = ts_path_for(dir, spec, known);
        let (dst_domain, dst_layer) = contextual_target(by_name, &pkg_dir, &dst);
        return Some((dst, dst_domain, dst_layer));
    }
    if spec.starts_with('#') {
        let mapped = subpath_resolve(&src_entry.imports, spec)?;
        let dst = ts_path_for(&pkg_dir, &mapped, known);
        let (dst_domain, dst_layer) = contextual_target(by_name, &pkg_dir, &dst);
        return Some((dst, dst_domain, dst_layer));
    }
    let base_dir = alias_base_dir(src_entry);
    if let Some(rel) = alias_resolve(&src_entry.tsconfig, spec) {
        let dst = ts_path_for(&base_dir, &rel, known);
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
        if let Some(rel) = alias_resolve(&src_entry.tsconfig, rest) {
            let dst = ts_path_for(&base_dir, &rel, known);
            let (dst_domain, dst_layer) = contextual_target(by_name, &pkg_dir, &dst);
            return Some((dst, dst_domain, dst_layer));
        }
    }
    // The owning package's `exports` map is the authoritative boundary for
    // subpath imports: `pkg/internal` resolves where `exports` says, not
    // where a sibling file happens to sit.
    if let Some(target) = exports_resolve(&entry.exports, rest) {
        let dst = ts_path_for(&entry.dir, target.trim_start_matches("./"), known);
        if self_ref {
            let layer = layer_for_file(&pkg_dir, &dst);
            return Some((dst, None, layer));
        }
        let (dst_domain, dst_layer) = contextual_target(by_name, &pkg_dir, &dst);
        return Some((dst, dst_domain, dst_layer));
    }
    let dst = if rest.is_empty() {
        ts_path_for(&entry.dir, "index", known)
    } else {
        ts_path_for(&entry.dir, rest, known)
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
                    exports: BTreeMap::new(),
                };
                if let Some(imports) = value.get("imports").and_then(|i| i.as_object()) {
                    for (key, spec) in imports {
                        if let Some(target) = import_target_of(spec) {
                            entry.imports.insert(key.clone(), target);
                        }
                    }
                }
                if let Some(exports) = value.get("exports") {
                    match exports {
                        serde_json::Value::String(_) => {
                            if let Some(target) = export_target_of(exports) {
                                entry.exports.insert(".".to_string(), target);
                            }
                        }
                        serde_json::Value::Object(map) => {
                            for (key, spec) in map {
                                if let Some(target) = export_target_of(spec) {
                                    let subpath = if key.starts_with('.') {
                                        key.clone()
                                    } else {
                                        format!("./{key}")
                                    };
                                    entry.exports.insert(subpath, target);
                                }
                            }
                        }
                        _ => {}
                    }
                }
                by_name.insert(name.to_string(), entry);
            }
            Some("tsconfig.json") => {
                let tsconfig = resolve_extends(tsconfig_of(contents), &dir, contents, manifests);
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
                                    exports: BTreeMap::new(),
                                },
                            );
                        }
                    }
                }
            }
            _ => {}
        }
    }

    let known: BTreeSet<PathBuf> = modules.iter().map(|module| module.path.clone()).collect();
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
                exports: BTreeMap::new(),
            },
        };
        for import in &module.raw_imports {
            let Some(spec) = module_path_of(&import.specifier) else {
                continue;
            };
            let Some((dst_file, dst_domain, dst_layer)) =
                resolve_specifier(&by_name, &src_entry, &module.path, &spec, &known)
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
