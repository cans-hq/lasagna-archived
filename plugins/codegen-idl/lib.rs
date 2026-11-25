#[path = "codegen-idl.flow.rs"]
mod flow;
#[path = "codegen-idl.ports.rs"]
mod ports;
mod core;
pub mod adapters;

use std::path::Path;

use kernel_ir::idl::telemetry::CodegenReport;
use plugin_abi::idl::hooks::{CodegenPlugin, PluginErr};

pub struct CodegenIdlPlugin;

impl CodegenPlugin for CodegenIdlPlugin {
    fn compile_idl(&self, idl_path: &Path, out_dir: &Path, strict: bool) -> Result<CodegenReport, PluginErr> {
        flow::compile_idl(idl_path, out_dir, strict, &adapters::os_idl_compiler::OsIdlCompilerAdapter)
    }
    fn supported_idls(&self) -> Vec<String> { flow::supported_idls() }
}
