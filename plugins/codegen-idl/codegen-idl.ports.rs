use std::path::Path;

pub trait IdlCompilerPort: Send + Sync {
    fn invoke_generator(&self, idl_path: &Path, out_dir: &Path, strict: bool) -> Result<(String, String), String>;
}
