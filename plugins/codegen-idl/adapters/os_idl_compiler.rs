use std::path::{Path, PathBuf};
use std::process::Command;
use blake3::Hasher;
use crate::ports::IdlCompilerPort;

/// Largest artifact tree (bytes) the adapter will hash.
const MAX_TREE_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Debug, Default)]
pub struct OsIdlCompilerAdapter;

fn hash_files(files: &[(PathBuf, Vec<u8>)]) -> String {
    let mut hasher = Hasher::new();
    for (path, bytes) in files {
        hasher.update(path.to_string_lossy().as_bytes());
        hasher.update(&bytes.len().to_le_bytes());
        hasher.update(bytes);
    }
    hasher.finalize().to_hex().to_string()
}

fn collect_sorted(dir: &Path) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
    let mut files = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let entries = std::fs::read_dir(&current)
            .map_err(|err| format!("read {}: {err}", current.display()))?;
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == ".git" || name == "target" {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
            } else {
                let meta = entry
                    .metadata()
                    .map_err(|err| format!("stat {}: {err}", path.display()))?;
                if meta.len() > MAX_TREE_BYTES {
                    return Err(format!("{} exceeds the 32 MiB artifact ceiling", path.display()));
                }
                let bytes = std::fs::read(&path)
                    .map_err(|err| format!("read {}: {err}", path.display()))?;
                // Relative paths are rooted at the collected dir, not at the
                // subdirectory currently being walked (same-named files in
                // different subdirs must hash distinctly).
                let rel = path.strip_prefix(dir).unwrap_or(&path).to_path_buf();
                files.push((rel, bytes));
            }
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}

/// Deterministic generated artifact for IDL kinds with no configured code
/// generator (OpenAPI / JSON Schema): a manifest derived solely from the
/// IDL bytes, so `gen_blake3` reflects the IDL content instead of hashing
/// an empty `out_dir`. The file is labelled validate-only — it is not a
/// client/server stub, and a real generator replaces it wholesale.
fn emit_validate_only_manifest(idl_path: &Path, out_dir: &Path, kind: &str, idl_hash: &str) -> Result<(), String> {
    let manifest = format!(
        "{{\n  \"generator\": \"lasagna-validate-only\",\n  \"idl_kind\": \"{kind}\",\n  \"idl_blake3\": \"{idl_hash}\",\n  \"source\": \"{}\"\n}}\n",
        idl_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    );
    std::fs::write(out_dir.join("GENERATED.json"), manifest)
        .map_err(|err| format!("write {}: {err}", out_dir.join("GENERATED.json").display()))
}

fn run_generator(idl_path: &Path, out_dir: &Path, _strict: bool) -> Result<(), String> {
    let ext = idl_path.extension().and_then(|e| e.to_str()).unwrap_or_default();
    let proto_dir = idl_path.parent().map(Path::to_path_buf).unwrap_or_default();
    match ext {
        "proto" => {
            let protoc = which::which("protoc")
                .map_err(|err| format!("protoc not found on PATH ({err}); install the protobuf compiler"))?;
            let status = Command::new(protoc)
                .arg(format!("--proto_path={}", proto_dir.display()))
                .arg(format!("--descriptor_set_out={}", out_dir.join("descriptor.pb").display()))
                .arg(idl_path.as_os_str())
                .status()
                .map_err(|err| format!("protoc spawn: {err}"))?;
            if !status.success() {
                return Err(format!("protoc exited with {status}"));
            }
        }
        "yaml" | "yml" | "json" => {
            // OpenAPI / JSON Schema: there is no generator configured in
            // lasagna.yaml for these kinds (no `-g` target exists to pass
            // to openapi-generator-cli), so a real stub cannot be emitted.
            // Validate when a validator is present, then emit the
            // deterministic validate-only manifest so out_dir is never
            // empty and gen_blake3 never hashes empty bytes. Strict mode
            // with no validator at all fails explicitly instead of
            // pretending the IDL was verified.
            let tool = which::which("openapi-generator-cli")
                .or_else(|_| which::which("ajv"))
                .or_else(|_| which::which("spectral"))
                .ok();
            let Some(tool) = tool else {
                return Err(
                    "no openapi/jsonschema validator on PATH (openapi-generator-cli, ajv, or spectral) \
                     and no generator is configured for this IDL kind; refusing to hash an empty out_dir"
                        .into(),
                );
            };
            let status = Command::new(&tool)
                .arg("validate")
                .arg("-i")
                .arg(idl_path.as_os_str())
                .status()
                .map_err(|err| format!("{} spawn: {err}", tool.display()))?;
            if !status.success() {
                return Err(format!("{} exited with {status}", tool.display()));
            }
            let idl_bytes = std::fs::read(idl_path)
                .map_err(|err| format!("read {}: {err}", idl_path.display()))?;
            let idl_hash = blake3::hash(&idl_bytes).to_hex().to_string();
            let kind = crate::core::registry::kind_of(idl_path).unwrap_or("openapi");
            emit_validate_only_manifest(idl_path, out_dir, kind, &idl_hash)?;
        }
        other => return Err(format!("unsupported IDL extension `{other}`")),
    }
    Ok(())
}

impl IdlCompilerPort for OsIdlCompilerAdapter {
    fn invoke_generator(&self, idl_path: &Path, out_dir: &Path, strict: bool) -> Result<(String, String), String> {
        std::fs::create_dir_all(out_dir)
            .map_err(|err| format!("create {}: {err}", out_dir.display()))?;
        run_generator(idl_path, out_dir, strict)?;
        let idl_bytes = std::fs::read(idl_path)
            .map_err(|err| format!("read {}: {err}", idl_path.display()))?;
        let idl_hash = blake3::hash(&idl_bytes).to_hex().to_string();
        let gen_files = collect_sorted(out_dir)?;
        let gen_hash = hash_files(&gen_files);
        Ok((idl_hash, gen_hash))
    }
    fn committed_gen_hash(&self, idl_path: &Path) -> Result<Option<String>, String> {
        // Committed artifacts live in contracts/<unit>/gen, the sibling of
        // the idl/ directory — NOT contracts/<unit>/idl/gen.
        let gen_dir = crate::core::registry::gen_dir_of(idl_path);
        if !gen_dir.is_dir() {
            return Ok(None);
        }
        let files = collect_sorted(&gen_dir)?;
        if files.is_empty() {
            return Ok(None);
        }
        Ok(Some(hash_files(&files)))
    }
}
