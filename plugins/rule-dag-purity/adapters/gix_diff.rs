use std::path::{Path, PathBuf};

use crate::ports::ContractDiffGitPort;

/// Reads blobs at `base_ref` via the gix git oracle.
///
/// Uses git's `rev:path` resolution so tree traversal stays in the library.
/// Paths absent from the base ref are skipped (they are additions, which the
/// diff core treats as evidence of change).
/// Bounded live-blob read ceiling for contract diff parity (16 MiB).
const MAX_LIVE_BLOB_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug, Default)]
pub struct GixContractDiffAdapter;

impl ContractDiffGitPort for GixContractDiffAdapter {
    fn read_base_blobs(&self, base_ref: &str, paths: &[PathBuf]) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
        let repo = gix::open(".").map_err(|e| format!("open repo at cwd: {}", e))?;
        let mut out = Vec::new();
        for path in paths {
            let rel = path
                .to_str()
                .ok_or_else(|| format!("non-utf8 path {}", path.display()))?;
            let rel = rel.trim_start_matches("./");
            let rev = format!("{}:{}", base_ref, rel);
            let Ok(id) = repo.rev_parse_single(rev.as_str()) else { continue };
            let Ok(obj) = repo.find_object(id) else { continue };
            let Ok(blob) = obj.try_into_blob() else { continue };
            out.push((path.clone(), blob.data.to_vec()));
        }
        Ok(out)
    }
    fn read_live_blobs(&self, root: &Path, paths: &[PathBuf]) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
        let mut out = Vec::new();
        for path in paths {
            let abs = root.join(path);
            let meta = std::fs::metadata(&abs)
                .map_err(|err| format!("stat {}: {err}", abs.display()))?;
            if meta.len() > MAX_LIVE_BLOB_BYTES {
                return Err(format!(
                    "{} exceeds the {} MiB live-blob ceiling",
                    abs.display(),
                    MAX_LIVE_BLOB_BYTES / (1024 * 1024)
                ));
            }
            let bytes = std::fs::read(&abs)
                .map_err(|err| format!("read {}: {err}", abs.display()))?;
            out.push((path.clone(), bytes));
        }
        Ok(out)
    }
}
