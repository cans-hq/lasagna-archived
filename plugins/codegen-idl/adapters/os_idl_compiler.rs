use std::path::Path;

use crate::ports::IdlCompilerPort;

#[derive(Debug, Default)]
pub struct OsIdlCompilerAdapter;

impl IdlCompilerPort for OsIdlCompilerAdapter {
    fn invoke_generator(&self, _idl_path: &Path, _out_dir: &Path, _strict: bool) -> Result<(String, String), String> {
        todo!("invoke protoc/openapi/jsonschema generator and hash outputs")
    }
}
