use std::path::Path;

use plugin_abi::idl::hooks::PluginErr;

pub fn compile(_idl_path: &Path, _out_dir: &Path) -> Result<(), PluginErr> {
    todo!("invoke protoc/openapi/jsonschema generator into out_dir") // stub-until: P3
}
