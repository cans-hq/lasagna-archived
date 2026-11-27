//! `mod foo;` module-tree edge resolution for flat Rust units: pure over the
//! staged module paths (no filesystem access), feeding the DomainGraph and
//! reachability BFS.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};
use kernel_ir::idl::workspace::{DomainId};

use plugin_abi::idl::workspace_index::{layer_for_file, WorkspaceIndex};

use super::resolver::path_of_attr;

pub(crate) fn resolve_mod_edges(
    module: &ParsedModule,
    known: &BTreeSet<PathBuf>,
    index: &WorkspaceIndex,
    crate_dir: &Path,
) -> Vec<ImportEdge> {
    let mut edges = Vec::new();
    // `mod foo;` declarations (with an optional `#[path = "..."]`
        // attribute on the preceding line) resolve module-tree edges so flat
        // Rust units connect in the DomainGraph and reachability BFS even
        // without `use` statements.
        let attr_for = |mod_hit_span: (u32, u32)| -> Option<String> {
            module
                .captures
                .get("mod_path")
                .into_iter()
                .flatten()
                .find(|attr| attr.span.end_line.saturating_add(1) == mod_hit_span.0)
                .map(|attr| attr.symbol.clone().unwrap_or_default())
        };
        for hit in module.captures.get("mods").into_iter().flatten() {
            let Some(mod_name) = hit
                .metadata
                .get("mod_name")
                .map(|name| name.trim().to_string())
                .filter(|name| !name.is_empty())
                .or_else(|| {
                    hit.symbol.as_deref().and_then(|text| {
                        text.split_whitespace()
                            .find(|token| *token != "mod" && *token != "pub")
                            .map(|name| name.trim_end_matches(';').trim().to_string())
                    })
                })
            else {
                continue;
            };
            let path_override =
                attr_for((hit.span.start_line, hit.span.start_col)).and_then(|attr| path_of_attr(&attr));
            let Some(base) = module.path.parent() else { continue };
            let dst_file = match path_override {
                Some(rel) => {
                    let target = base.join(rel);
                    if target.extension().is_some_and(|ext| ext == "rs") {
                        target
                    } else {
                        target.join(format!("{}.rs", mod_name))
                    }
                }
                None => {
                    // Pure resolution: pick the candidate that is actually a
                    // staged module path (sibling flat file first, then the
                    // nested directory file), never touching the filesystem.
                    let sibling = base.join(format!("{}.rs", mod_name));
                    let nested = base.join(&mod_name).join(format!("{}.rs", mod_name));
                    if known.contains(&sibling) || !known.contains(&nested) {
                        sibling
                    } else {
                        nested
                    }
                }
            };
            if dst_file == module.path || !known.contains(&dst_file) {
                continue;
            }
            let dst_domain = dst_file
                .parent()
                .and_then(|dir| index.domain_of(dir))
                .map(DomainId);
            let dst_layer = layer_for_file(crate_dir, &dst_file);
            edges.push(ImportEdge {
                src_file: module.path.clone(),
                dst_file,
                dst_domain,
                dst_layer,
            });
        }

    edges
}
