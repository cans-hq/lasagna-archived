mod core;

use std::path::Path;

use kernel_ir::idl::telemetry::CodegenReport;
use plugin_abi::idl::hooks::{CodegenPlugin, PluginErr};

pub struct CodegenIdlPlugin;

impl CodegenPlugin for CodegenIdlPlugin {
    fn compile_idl(&self, _idl_path: &Path, _out_dir: &Path, _strict: bool) -> Result<CodegenReport, PluginErr> {
        todo!("compile IDL to typed bindings")
    }

    fn supported_idls(&self) -> Vec<String> {
        core::registry::SUPPORTED.iter().map(|s| (*s).into()).collect()
    }
}
