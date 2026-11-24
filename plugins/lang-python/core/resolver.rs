use std::path::Path;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};

pub fn resolve_pyproject_imports(_root: &Path, _modules: &[ParsedModule]) -> Vec<ImportEdge> {
    todo!("resolve pyproject.toml package imports") // stub-until: P3
}
