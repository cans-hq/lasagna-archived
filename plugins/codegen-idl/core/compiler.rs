use std::path::Path;

use kernel_ir::idl::telemetry::CodegenReport;
use plugin_abi::idl::hooks::PluginErr;

pub fn build_report(_idl_path: &Path, _strict: bool, _idl_hash: &str, _gen_hash: &str) -> Result<CodegenReport, PluginErr> {
    todo!("assemble CodegenReport and parity verdict") // stub-until: P3
}
