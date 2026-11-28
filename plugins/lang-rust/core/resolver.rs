
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};

use super::mod_edges;
use kernel_ir::idl::workspace::{DomainId, LayerKind};
use plugin_abi::idl::workspace_index::{layer_for_file, layer_of_segment, WorkspaceIndex};

#[derive(Debug, Clone)]
struct CrateEntry {
    dir: PathBuf,
    package_name: String,
    domain: Option<String>,
}

/// Package name via the real Cargo manifest parser (WO p3stab): a
/// hand-rolled line scanner mishandles workspace inheritance
/// (`name.workspace` false-positives, dotted profiles, inline tables), so
/// resolve through `cargo_toml::Manifest` like every other manifest reader.
pub fn package_name_of(manifest: &str) -> Option<String> {
    cargo_toml::Manifest::from_str(manifest)
        .ok()
        .and_then(|parsed| parsed.package.map(|p| p.name))
        .filter(|name| !name.is_empty())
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

fn is_symbol_segment(segment: &str) -> bool {
    segment.chars().next().is_some_and(|c| c.is_uppercase())
}

/// File forms of a module path prefix (P3 WO A1 task 5): `[a, b]` is
/// both `dir/a/b.rs` and the nested `dir/a/b/mod.rs` — Rust module trees
/// allow either — and a bare layer segment takes the layer `mod.rs` form.
fn prefix_files(dir: &Path, segments: &[&str]) -> Vec<PathBuf> {
    let Some(last) = segments.last() else { return Vec::new() };
    let mut path = dir.to_path_buf();
    for seg in &segments[..segments.len() - 1] {
        path = path.join(seg);
    }
    let mut out = Vec::new();
    if segments.len() == 1 && layer_of_segment(last).is_some() {
        out.push(dir.join(last).join("mod.rs"));
        return out;
    }
    out.push(path.join(format!("{last}.rs")));
    out.push(path.join(last).join("mod.rs"));
    out
}

/// Longest-known-prefix module resolution: an import path may end in a
/// function or associated item living INSIDE a module file —
/// `crate::core::my_fn` resolves to `core.rs` when `core/my_fn.rs` does not
/// exist, and `crate::Type::assoc_fn` keeps its path root by resolving to
/// the type's own module file instead of collapsing to `assoc_fn.rs`.
/// Only when no known prefix file matches does the trailing-symbol heuristic
/// (pop uppercase segments) keep its say.
fn module_file(dir: &Path, segments: &[&str], known: &std::collections::BTreeSet<PathBuf>) -> PathBuf {
    for end in (1..=segments.len()).rev() {
        for file in prefix_files(dir, &segments[..end]) {
            if known.contains(&file) {
                return file;
            }
        }
    }
    if segments.is_empty() || known.is_empty() {
        // No staged module matches any prefix: fall back to the deterministic
        // module-file form (upper-case trailing segments are types/items).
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
        return path.join(format!("{}.rs", segs[segs.len() - 1]));
    }
    // Known modules exist but none matches this specifier: the import lands
    // in the crate root module rather than a fabricated deeper path.
    dir.join("lib.rs")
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
    known: &std::collections::BTreeSet<std::path::PathBuf>,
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
        let dst = module_file(&dir, &segments, known);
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
        let dst = module_file(&crate_dir, &rest, known);
        let layer = layer_for_file(&crate_dir, &dst);
        return Some((dst, None, layer));
    }
    let entry = by_name.get(&first_norm)?;
    let dst = module_file(&entry.dir, &rest, known);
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
                    resolve_specifier(&by_name, src_entry, &module.path, &spec, &known)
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn nested_module_paths_resolve_their_mod_rs_form() {
        let mut known: BTreeSet<PathBuf> = BTreeSet::new();
        // `crate::a::b` as a directory module: only `a/b/mod.rs` exists.
        known.insert(PathBuf::from("crate/a/b/mod.rs"));
        let resolved = module_file(
            &PathBuf::from("crate"),
            &["a", "b"],
            &known,
        );
        assert_eq!(resolved, PathBuf::from("crate/a/b/mod.rs"));
    }

    #[test]
    fn nested_file_form_still_wins_when_it_exists() {
        let mut known: BTreeSet<PathBuf> = BTreeSet::new();
        known.insert(PathBuf::from("crate/a/b.rs"));
        let resolved = module_file(
            &PathBuf::from("crate"),
            &["a", "b"],
            &known,
        );
        assert_eq!(resolved, PathBuf::from("crate/a/b.rs"));
    }
}
