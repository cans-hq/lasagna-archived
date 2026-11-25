use std::path::PathBuf;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};

pub fn resolve_tsconfig_imports(_tsconfigs: &[(PathBuf, String)], _modules: &[ParsedModule]) -> Vec<ImportEdge> {
    todo!("resolve tsconfig paths and relative TS imports") // stub-until: P3
}
