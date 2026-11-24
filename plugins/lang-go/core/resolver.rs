use std::path::Path;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};

pub fn resolve_gomod_imports(_root: &Path, _modules: &[ParsedModule]) -> Vec<ImportEdge> {
    todo!("resolve go.mod / go.work package imports") // stub-until: P3
}
