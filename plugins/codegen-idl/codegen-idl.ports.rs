use std::path::Path;

pub trait IdlCompilerPort: Send + Sync {
    /// Run the language generator for `idl_path`, writing fresh artifacts
    /// into the temp `out_dir`. Returns `(idl_blake3, fresh_gen_blake3)`.
    fn invoke_generator(&self, idl_path: &Path, out_dir: &Path, strict: bool) -> Result<(String, String), String>;
    /// blake3 over the committed `gen/**` artifacts beside the IDL, or None
    /// when the contract has no generated directory yet (first generation).
    fn committed_gen_hash(&self, idl_path: &Path) -> Result<Option<String>, String>;
}
