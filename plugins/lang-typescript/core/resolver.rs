//! Pure TypeScript import resolution (ARCH §5.3 two-phase import map).
//!
//! `ParsedModule.raw_imports` carry the import statement text with the
//! leading `import` keyword stripped (pool convention). Relative specifiers
//! (`./x`, `../y`) resolve inside the module's unit; package specifiers
//! (bare names, `@scope/...`) resolve to nothing here — the DAG law routes
//! cross-unit edges through `contracts/*` only.

use std::path::PathBuf;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};

/// Pull the module path out of an import statement tail: handles
/// `import def from "./x"`, `import { a } from "../y"`, and side-effect
/// `import "./z"` forms (all quoted or bare after keyword stripping).
fn module_path_of(specifier: &str) -> Option<String> {
    let text = specifier.trim().trim_end_matches(';');
    if text.is_empty() {
        return None;
    }
    // `... from "<mod>"` (static) or `import "<mod>"` / `import <mod>`.
    if let Some(idx) = text.rfind(" from ") {
        let tail = text[idx + " from ".len()..].trim();
        return unquote(tail);
    }
    // Strip a leading import list if present (`{ a, b } "./x"` never occurs,
    // but `import "./x"` arrives as plain `"./x"`).
    unquote(text)
}

fn unquote(value: &str) -> Option<String> {
    let trimmed = value.trim();
    let inner = trimmed
        .strip_prefix('"')
        .or_else(|| trimmed.strip_prefix('\''))
        .unwrap_or(trimmed);
    let inner = inner
        .strip_suffix('"')
        .or_else(|| inner.strip_suffix('\''))
        .unwrap_or(inner);
    if inner.is_empty() {
        None
    } else {
        Some(inner.to_string())
    }
}

/// Resolve relative TS imports against the importing module's directory.
/// Resolution is lexical (the pure core cannot stat files): `<dir>/<path>.ts`
/// with `.tsx` preferred when the specifier itself ends in `.tsx`.
fn resolve_relative(dir: &std::path::Path, path: &str) -> PathBuf {
    let joined = dir.join(path);
    if path.ends_with(".tsx") || path.ends_with(".ts") {
        return joined;
    }
    PathBuf::from(format!("{}.ts", joined.display()))
}

pub fn resolve_tsconfig_imports(
    _tsconfigs: &[(PathBuf, String)],
    modules: &[ParsedModule],
) -> Vec<ImportEdge> {
    let mut edges = Vec::new();
    for module in modules {
        let Some(dir) = module.path.parent().map(|p| p.to_path_buf()) else {
            continue;
        };
        for import in &module.raw_imports {
            let Some(path) = module_path_of(&import.specifier) else { continue };
            if !(path.starts_with("./") || path.starts_with("../")) {
                continue; // package specifier: external or contracts-routed
            }
            let dst = resolve_relative(&dir, &path);
            if dst == module.path {
                continue;
            }
            edges.push(ImportEdge {
                src_file: module.path.clone(),
                dst_file: dst,
                dst_domain: None,
                dst_layer: None,
            });
        }
    }
    edges
}
