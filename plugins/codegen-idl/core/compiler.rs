use std::path::Path;

use kernel_ir::idl::telemetry::CodegenReport;
use plugin_abi::idl::hooks::PluginErr;

pub fn compile(_idl_path: &Path, _out_dir: &Path, _strict: bool) -> Result<CodegenReport, PluginErr> {
    todo!("invoke protoc/openapi/jsonschema generator into out_dir") // stub-until: P3
}
