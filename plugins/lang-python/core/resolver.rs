
use std::path::PathBuf;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};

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

fn resolve_relative(dir: &std::path::Path, dots: usize, rest: &str) -> PathBuf {
    let mut base = dir.to_path_buf();
    for _ in 0..dots.saturating_sub(1) {
        base = base.parent().map(|p| p.to_path_buf()).unwrap_or(base);
    }
    let joined = if rest.is_empty() {
        base
    } else {
        base.join(rest.replace('.', "/"))
    };
    PathBuf::from(format!("{}.py", joined.display()))
}

pub fn resolve_pyproject_imports(
    _pyprojects: &[(PathBuf, String)],
    modules: &[ParsedModule],
) -> Vec<ImportEdge> {
    let mut edges = Vec::new();
    for module in modules {
        let Some(dir) = module.path.parent().map(|p| p.to_path_buf()) else {
            continue;
        };
        for import in &module.raw_imports {
            let Some(path) = module_path_of(&import.specifier) else { continue };
            let dots = path.len() - path.trim_start_matches('.').len();
            if dots == 0 {
                continue;
            }
            if dots > 2 {
                continue;
            }
            let rest = path.trim_start_matches('.');
            let dst = resolve_relative(&dir, dots, rest);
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
