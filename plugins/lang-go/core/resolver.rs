
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use super::gomod_parse::{import_paths_of, module_name_of, parse_gomod, parse_gowork, require_entries, GoModInfo, GoRequire, GoWorkInfo};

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
struct GoModuleEntry {
    dir: PathBuf,
    domain: Option<String>,
}

#[derive(Debug, Clone)]
struct GoReplace {
    from: String,
    to: String,
    base_dir: PathBuf,
}

fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            std::path::Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            std::path::Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn join_rel(base: &Path, rel: &str) -> PathBuf {
    base.join(rel.trim_start_matches("./"))
}

fn is_relative_target(target: &str) -> bool {
    target.starts_with("./") || target.starts_with("../")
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
    let layer_seg = parts.next()?;
    layer_of_segment(layer_seg)
}

fn module_go_file(dir: &Path, rest: &str, modules: &[ParsedModule]) -> Option<PathBuf> {
    let rest = rest.trim_matches('/');
    if !rest.is_empty() {
        let file_form = dir.join(format!("{rest}.go"));
        if modules.iter().any(|m| m.path == file_form) {
            return Some(file_form);
        }
    }
    let pkg_dir = if rest.is_empty() { dir.to_path_buf() } else { dir.join(rest) };
    let first_in_pkg = modules
        .iter()
        .filter(|m| m.path.parent() == Some(pkg_dir.as_path()))
        .map(|m| m.path.clone())
        .min();
    if let Some(dst) = first_in_pkg {
        return Some(dst);
    }
    (!rest.is_empty()).then(|| dir.join(format!("{rest}.go")))
}

fn entry_for_dir<'a>(
    by_name: &'a BTreeMap<String, GoModuleEntry>,
    path: &Path,
) -> Option<&'a GoModuleEntry> {
    let mut best: Option<&'a GoModuleEntry> = None;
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

fn longest_module<'a>(
    by_name: &'a BTreeMap<String, GoModuleEntry>,
    path: &str,
) -> Option<(&'a GoModuleEntry, String)> {
    let mut best: Option<&String> = None;
    for name in by_name.keys() {
        let hit = path == name.as_str() || path.starts_with(&format!("{name}/"));
        if hit && best.map_or(true, |current| name.len() > current.len()) {
            best = Some(name);
        }
    }
    let name = best?;
    let rest = path[name.len()..].trim_start_matches('/').to_string();
    Some((&by_name[name], rest))
}

fn longest_replace<'a>(replaces: &'a [GoReplace], path: &str) -> Option<(&'a GoReplace, String)> {
    let mut best: Option<&GoReplace> = None;
    for rep in replaces {
        let hit = path == rep.from.as_str() || path.starts_with(&format!("{}/", rep.from));
        if hit && best.map_or(true, |current| rep.from.len() > current.from.len()) {
            best = Some(rep);
        }
    }
    let rep = best?;
    let rest = path[rep.from.len()..].trim_start_matches('/').to_string();
    Some((rep, rest))
}

type Resolved = (PathBuf, Option<DomainId>, Option<LayerKind>);

fn resolve_by_name(
    by_name: &BTreeMap<String, GoModuleEntry>,
    modules: &[ParsedModule],
    src_entry: Option<&GoModuleEntry>,
    path: &str,
) -> Option<Resolved> {
    let (entry, rest) = longest_module(by_name, path)?;
    let dst = module_go_file(&entry.dir, &rest, modules)?;
    let domain = if src_entry.is_some_and(|src| src.dir == entry.dir) {
        None
    } else {
        entry.domain.clone()
    };
    let layer = layer_for_file(&entry.dir, &dst);
    Some((dst, domain.map(DomainId), layer))
}

fn resolve_absolute(
    by_name: &BTreeMap<String, GoModuleEntry>,
    replaces: &[GoReplace],
    index: &WorkspaceIndex,
    modules: &[ParsedModule],
    src_entry: Option<&GoModuleEntry>,
    path: &str,
) -> Option<Resolved> {
    if let Some((rep, rest)) = longest_replace(replaces, path) {
        if is_relative_target(&rep.to) {
            let target_dir = normalize(&join_rel(&rep.base_dir, &rep.to));
            let dst = module_go_file(&target_dir, &rest, modules)?;
            let owner = entry_for_dir(by_name, &target_dir);
            let domain = match owner {
                Some(entry) => entry.domain.clone(),
                None if index.is_external_dir(&target_dir) => None,
                None => index.domain_of(&target_dir),
            };
            let unit_dir = owner.map(|entry| entry.dir.as_path()).unwrap_or(&target_dir);
            let layer = layer_for_file(unit_dir, &dst);
            return Some((dst, domain.map(DomainId), layer));
        }
        let redirected = if rest.is_empty() {
            rep.to.clone()
        } else {
            format!("{}/{}", rep.to.trim_end_matches('/'), rest)
        };
        return resolve_by_name(by_name, modules, src_entry, &redirected);
    }
    resolve_by_name(by_name, modules, src_entry, path)
}

pub fn resolve_gomod_imports(
    gomods: &[(PathBuf, String)],
    modules: &[ParsedModule],
    index: &WorkspaceIndex,
) -> Vec<ImportEdge> {
    let mut parsed_gomods: Vec<(PathBuf, GoModInfo)> = Vec::new();
    let mut replaces: Vec<GoReplace> = Vec::new();
    let mut member_dirs: Vec<PathBuf> = Vec::new();

    for (path, text) in gomods {
        let dir = path.parent().unwrap_or(Path::new("")).to_path_buf();
        match path.file_name().and_then(|name| name.to_str()) {
            Some("go.mod") => parsed_gomods.push((dir, parse_gomod(text))),
            Some("go.work") => {
                let work = parse_gowork(text);
                for (from, to) in work.replaces {
                    replaces.push(GoReplace { from, to, base_dir: dir.clone() });
                }
                for use_dir in work.uses {
                    member_dirs.push(normalize(&join_rel(&dir, &use_dir)));
                }
            }
            _ => {}
        }
    }
    for (dir, info) in &parsed_gomods {
        for (from, to) in &info.replaces {
            replaces.push(GoReplace {
                from: from.clone(),
                to: to.clone(),
                base_dir: dir.clone(),
            });
        }
    }

    let domain_of_dir = |dir: &Path| -> Option<String> {
        if index.is_external_dir(dir) {
            None
        } else {
            index.domain_of(dir).or_else(|| {
                dir.file_name()
                    .and_then(|name| name.to_str())
                    .filter(|name| !name.is_empty())
                    .map(str::to_string)
            })
        }
    };

    let mut by_name: BTreeMap<String, GoModuleEntry> = BTreeMap::new();
    for pass in [true, false] {
        for (dir, info) in &parsed_gomods {
            let Some(name) = &info.module else { continue };
            let member = member_dirs.iter().any(|member| member == dir);
            if member != pass {
                continue;
            }
            let entry = GoModuleEntry { dir: dir.clone(), domain: domain_of_dir(dir) };
            if pass {
                by_name.insert(name.clone(), entry);
            } else {
                by_name.entry(name.clone()).or_insert(entry);
            }
        }
    }

    let mut edges: Vec<ImportEdge> = Vec::new();
    for module in modules {
        let src_entry = entry_for_dir(&by_name, &module.path);
        for import in &module.raw_imports {
            for path in import_paths_of(&import.specifier) {
                if path.starts_with("./") || path.starts_with("../") {
                    let Some(dir) = module.path.parent() else { continue };
                    let joined = normalize(&dir.join(path.trim_end_matches('/')));
                    let dst = PathBuf::from(format!("{}.go", joined.display()));
                    if dst == module.path {
                        continue;
                    }
                    let layer = src_entry.and_then(|entry| layer_for_file(&entry.dir, &dst));
                    edges.push(ImportEdge {
                        src_file: module.path.clone(),
                        dst_file: dst,
                        dst_domain: None,
                        dst_layer: layer,
                    });
                    continue;
                }
                let Some((dst_file, dst_domain, dst_layer)) =
                    resolve_absolute(&by_name, &replaces, index, modules, src_entry, &path)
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
    }

    edges.sort_by(|a, b| {
        a.src_file.cmp(&b.src_file).then_with(|| a.dst_file.cmp(&b.dst_file))
    });
    edges.dedup_by(|a, b| a.src_file == b.src_file && a.dst_file == b.dst_file);
    edges
}
