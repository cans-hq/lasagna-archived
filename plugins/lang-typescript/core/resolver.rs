use std::path::Path;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};

pub fn resolve_tsconfig_imports(_root: &Path, _modules: &[ParsedModule]) -> Vec<ImportEdge> {
    todo!("resolve tsconfig paths and relative TS imports") // stub-until: P3
}
