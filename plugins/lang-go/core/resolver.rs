
use std::path::PathBuf;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};

fn module_path_of(specifier: &str) -> Option<String> {
    let text = specifier.trim().trim_end_matches(';');
    let inner = text
        .strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .or_else(|| {
            text.rfind('"').and_then(|start| {
                text[start + 1..]
                    .find('"')
                    .map(|end| &text[start + 1..start + 1 + end])
            })
        })?;
    if inner.is_empty() {
        None
    } else {
        Some(inner.to_string())
    }
}

pub fn resolve_gomod_imports(
    _gomods: &[(PathBuf, String)],
    modules: &[ParsedModule],
) -> Vec<ImportEdge> {
    let mut edges = Vec::new();
    for module in modules {
        let Some(unit_root) = module.path.iter().next().map(|_| module.path.clone()) else {
            continue;
        };
        let _ = &unit_root;
        let Some(dir) = module.path.parent().map(|p| p.to_path_buf()) else {
            continue;
        };
        for import in &module.raw_imports {
            let Some(path) = module_path_of(&import.specifier) else { continue };
            if !(path.starts_with("./") || path.starts_with("../")) {
                continue;
            }
            let joined = dir.join(path.trim_end_matches('/'));
            let dst = PathBuf::from(format!("{}.go", joined.display()));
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
