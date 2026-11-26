//! Pure Go import resolution (ARCH §5.3 two-phase import map).
//!
//! `raw_imports` carry the import declaration text with `import` stripped
//! (pool convention): `"fmt"`, `"github.com/org/repo/unit/core/foo"`, or a
//! grouped block body. Stdlib and external module paths resolve to nothing;
//! paths inside the importing unit resolve lexically to files.

use std::path::PathBuf;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};

/// Extract the quoted module path from an import tail.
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
            // Relative intra-unit imports only; stdlib and remote module
            // paths are external (contracts route through declared pins).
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
