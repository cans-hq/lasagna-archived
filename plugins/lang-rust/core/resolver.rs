use std::path::Path;

use kernel_ir::idl::module_ir::{ImportEdge, ParsedModule};

pub fn resolve_cargo_imports(_root: &Path, _modules: &[ParsedModule]) -> Vec<ImportEdge> {
    todo!("resolve Rust crate::/super::/Cargo.toml path imports") // stub-until: P3
}
