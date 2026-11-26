use std::path::Path;
use blake3::Hasher;
use crate::ports::IdlCompilerPort;

/// Deterministic in-memory generator: "compiles" the IDL text by echoing a
/// canonical artifact body, so parity verdicts are reproducible in tests.
#[derive(Debug, Default)]
pub struct FakeIdlCompilerAdapter;

impl IdlCompilerPort for FakeIdlCompilerAdapter {
    fn invoke_generator(&self, idl_path: &Path, _out_dir: &Path, _strict: bool) -> Result<(String, String), String> {
        let idl = format!("fake-idl:{}", idl_path.display());
        let gen = format!("fake-gen:{}", idl_path.display());
        let idl_hash = blake3::hash(idl.as_bytes()).to_hex().to_string();
        let gen_hash = blake3::hash(gen.as_bytes()).to_hex().to_string();
        Ok((idl_hash, gen_hash))
    }
    fn committed_gen_hash(&self, idl_path: &Path) -> Result<Option<String>, String> {
        let gen = format!("fake-gen:{}", idl_path.display());
        Ok(Some(blake3::hash(gen.as_bytes()).to_hex().to_string()))
    }
}
