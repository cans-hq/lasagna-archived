
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use super::gomod_parse::{import_paths_of, parse_gomod, parse_gowork, GoModInfo};

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};
use kernel_ir::idl::workspace::{DomainId, LayerKind};
use plugin_abi::idl::workspace_index::{layer_for_file, WorkspaceIndex};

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

fn module_go_files(dir: &Path, rest: &str, modules: &[ParsedModule]) -> Vec<PathBuf> {
    let rest = rest.trim_matches('/');
    if !rest.is_empty() {
        let file_form = dir.join(format!("{rest}.go"));
        if modules.iter().any(|m| m.path == file_form) {
            return vec![file_form];
        }
    }
    let pkg_dir = if rest.is_empty() { dir.to_path_buf() } else { dir.join(rest) };
    // An import names a package, not a file: importing it must reach every
    // .go file in the package directory. Resolving to only the `.min()` file
    // left the rest unreachable and fired false RESIDUAL_ZOMBIE_FILE on
    // multi-file packages.
    let mut in_pkg: Vec<PathBuf> = modules
        .iter()
        .filter(|m| m.path.parent() == Some(pkg_dir.as_path()))
        .map(|m| m.path.clone())
        .collect();
    in_pkg.sort();
    if !in_pkg.is_empty() {
        return in_pkg;
    }
    if !rest.is_empty() {
        return vec![dir.join(format!("{rest}.go"))];
    }
    Vec::new()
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
) -> Vec<Resolved> {
    let Some((entry, rest)) = longest_module(by_name, path) else {
        return Vec::new();
    };
    let domain = if src_entry.is_some_and(|src| src.dir == entry.dir) {
        None
    } else {
        entry.domain.clone()
    };
    module_go_files(&entry.dir, &rest, modules)
        .into_iter()
        .map(|dst| {
            let layer = layer_for_file(&entry.dir, &dst);
            (dst, domain.clone().map(DomainId), layer)
        })
        .collect()
}

fn resolve_absolute(
    by_name: &BTreeMap<String, GoModuleEntry>,
    replaces: &[GoReplace],
    index: &WorkspaceIndex,
    modules: &[ParsedModule],
    src_entry: Option<&GoModuleEntry>,
    path: &str,
) -> Vec<Resolved> {
    if let Some((rep, rest)) = longest_replace(replaces, path) {
        if is_relative_target(&rep.to) {
            let target_dir = normalize(&join_rel(&rep.base_dir, &rep.to));
            let owner = entry_for_dir(by_name, &target_dir);
            let domain = match owner {
                Some(entry) => entry.domain.clone(),
                None if index.is_external_dir(&target_dir) => None,
                None => index.domain_of(&target_dir),
            };
            let unit_dir = owner.map(|entry| entry.dir.as_path()).unwrap_or(&target_dir);
            return module_go_files(&target_dir, &rest, modules)
                .into_iter()
                .map(|dst| {
                    let layer = layer_for_file(unit_dir, &dst);
                    (dst, domain.clone().map(DomainId), layer)
                })
                .collect();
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
                    // A relative import also names a package directory: edge
                    // to every staged `.go` file in it; the legacy single
                    // `{dir}.go` form is only the no-match fallback.
                    let mut targets = module_go_files(&joined, "", modules);
                    if targets.is_empty() {
                        targets.push(PathBuf::from(format!("{}.go", joined.display())));
                    }
                    for dst in targets {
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
                    }
                    continue;
                }
                for (dst_file, dst_domain, dst_layer) in
                    resolve_absolute(&by_name, &replaces, index, modules, src_entry, &path)
                {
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
    }

    edges.sort_by(|a, b| {
        a.src_file.cmp(&b.src_file).then_with(|| a.dst_file.cmp(&b.dst_file))
    });
    edges.dedup_by(|a, b| a.src_file == b.src_file && a.dst_file == b.dst_file);
    edges
}
