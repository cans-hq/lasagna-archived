mod core;

use std::path::Path;

use plugin_abi::idl::hooks::{CodegenPlugin, PluginErr};

pub struct CodegenIdlPlugin;

impl CodegenPlugin for CodegenIdlPlugin {
    fn compile_idl(&self, idl_path: &Path, out_dir: &Path) -> Result<(), PluginErr> {
        core::compiler::compile(idl_path, out_dir)
    }

    fn supported_idls(&self) -> Vec<String> {
        core::registry::SUPPORTED.iter().map(|s| (*s).into()).collect()
    }
}
