//! Canonical atomic file write (WO A1 task 7): one tempfile staging +
//! `sync_all` + `persist` implementation with the Windows lock-contention
//! backoff, shared by `platform/telemetry`'s report writer and (through the
//! sanctioned `domains/pipeline -> platform/telemetry` dependency)
//! `domains/pipeline`'s `file_stage::atomic_write` — the two previously
//! each carried their own copy. `platform/cache`'s
//! `DiskCacheStore::write_entry` mirrors these semantics privately: a
//! platform -> platform dependency would be a CROSS_DOMAIN_IMPORT under
//! the workspace DAG law, so the hex spelling both crates share lives in
//! kernel-ir's `hex_encode`.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Atomic write of `bytes` to `path`: stage a `NamedTempFile` next to the
/// target, flush + `sync_all`, then `persist` (rename) into place. On
/// Windows a persist can race an AV/indexer file lock, so it retries with
/// exponential backoff (up to `MAX_RETRIES`); on every other platform a
/// failed persist fails immediately.
pub fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    fs::create_dir_all(&parent)?;
    const MAX_RETRIES: u32 = 6;
    let mut attempt: u32 = 0;
    loop {
        let staged = (|| -> Result<(), std::io::Error> {
            let mut tmp = tempfile::NamedTempFile::new_in(&parent)?;
            tmp.write_all(bytes)?;
            tmp.flush()?;
            tmp.as_file().sync_all()?;
            tmp.persist(path).map_err(|err| err.error)?;
            Ok(())
        })();
        match staged {
            Ok(()) => return Ok(()),
            Err(err) => {
                attempt += 1;
                if attempt > MAX_RETRIES || !cfg!(windows) {
                    return Err(err);
                }
                std::thread::sleep(std::time::Duration::from_millis(
                    1 << (attempt - 1).min(5),
                ));
            }
        }
    }
}
