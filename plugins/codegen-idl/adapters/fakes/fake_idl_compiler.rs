use std::path::Path;

use crate::ports::IdlCompilerPort;

#[derive(Debug, Default)]
pub struct FakeIdlCompilerAdapter;

impl IdlCompilerPort for FakeIdlCompilerAdapter {
    fn invoke_generator(&self, _idl_path: &Path, _out_dir: &Path, _strict: bool) -> Result<(String, String), String> {
        todo!("fake IDL compilation and blake3 parity")
    }
}
