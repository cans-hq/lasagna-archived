use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

use crate::ports::ScaffoldIoPort;

const LOCK_REL: &str = ".lasagna/.lock";
const STAGE_REL: &str = ".lasagna/tmp/init";
const BACKUP_REL: &str = ".lasagna/tmp/init/backup";
const BASELINE_REL: &str = ".lasagna/baseline.json";
const READ_CEILING_BYTES: u64 = 1 << 20;
const LOC_WALK_DEPTH: usize = 6;
const LOC_EXTENSIONS: [&str; 12] =
    ["rs", "ts", "tsx", "js", "go", "py", "toml", "yaml", "yml", "md", "json", "scm"];
const LOC_SKIP_DIRS: [&str; 5] = [".git", ".lasagna", "target", "node_modules", "backup"];

/// OS-kernel 2PC lock: the lock is the `flock`/`LockFileEx` held on the
/// open `.lasagna/.lock` description, kept in this field between
/// `acquire_lock` and `release_lock`. The kernel releases it if the process
/// dies (including `panic = "abort"`), so an aborted run can never wedge
/// the next one — unlike the old `create_new` sentinel. The file itself is
/// only the anchor; `release_lock` unlinks it so the path keeps its old
/// idle state for the containment side, which still gates on existence.
#[derive(Debug, Default)]
pub struct FsScaffolderAdapter {
    lock_file: Mutex<Option<fs::File>>,
}

/// Non-blocking exclusive lock on an open file description.
fn lock_exclusive(file: &fs::File) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::io::AsRawFd;
        // SAFETY: flock is a plain fd syscall; fd comes from our own open file.
        let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if rc == 0 {
            return Ok(());
        }
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::EWOULDBLOCK) {
            return Err("scaffold lock held (.lasagna/.lock); another 2PC flow is running".into());
        }
        return Err(format!("flock .lasagna/.lock: {err}"));
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        // SAFETY: LockFileEx on our own open handle with a zeroed OVERLAPPED.
        let mut overlapped = Overlapped::default();
        let rc = unsafe {
            LockFileEx(
                file.as_raw_handle() as *mut std::ffi::c_void,
                LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY,
                0,
                u32::MAX,
                u32::MAX,
                &mut overlapped,
            )
        };
        if rc != 0 {
            return Ok(());
        }
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() == Some(33) {
            // ERROR_LOCK_VIOLATION: another process holds the lock.
            return Err("scaffold lock held (.lasagna/.lock); another 2PC flow is running".into());
        }
        return Err(format!("LockFileEx .lasagna/.lock: {err}"));
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = file;
        Err("OS file locking is not supported on this platform".into())
    }
}

fn unlock(file: &fs::File) {
    #[cfg(unix)]
    {
        use std::os::unix::io::AsRawFd;
        // SAFETY: flock unlock on our own open fd; failure only means the
        // description is already gone, and drop releases it regardless.
        unsafe {
            libc::flock(file.as_raw_fd(), libc::LOCK_UN);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        // SAFETY: UnlockFileEx on our own open handle with a zeroed OVERLAPPED.
        let mut overlapped = Overlapped::default();
        unsafe {
            UnlockFileEx(
                file.as_raw_handle() as *mut std::ffi::c_void,
                0,
                u32::MAX,
                u32::MAX,
                &mut overlapped,
            );
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = file;
    }
}

#[cfg(windows)]
const LOCKFILE_EXCLUSIVE_LOCK: u32 = 0x0000_0002;
#[cfg(windows)]
const LOCKFILE_FAIL_IMMEDIATELY: u32 = 0x0000_0001;

#[cfg(windows)]
#[repr(C)]
#[derive(Default)]
struct Overlapped {
    internal: usize,
    internal_high: usize,
    offset: u32,
    offset_high: u32,
    h_event: usize,
}

#[cfg(windows)]
extern "system" {
    fn LockFileEx(
        h_file: *mut std::ffi::c_void,
        dw_flags: u32,
        dw_reserved: u32,
        n_number_of_bytes_to_lock_low: u32,
        n_number_of_bytes_to_lock_high: u32,
        lp_overlapped: *mut Overlapped,
    ) -> i32;
    fn UnlockFileEx(
        h_file: *mut std::ffi::c_void,
        dw_reserved: u32,
        n_number_of_bytes_to_unlock_low: u32,
        n_number_of_bytes_to_unlock_high: u32,
        lp_overlapped: *mut Overlapped,
    ) -> i32;
}

impl FsScaffolderAdapter {
    fn contained(root: &Path, rel: &Path) -> Result<PathBuf, String> {
        let escapes = rel
            .components()
            .any(|component| matches!(component, Component::ParentDir | Component::Prefix(_) | Component::RootDir));
        if escapes || rel.as_os_str().is_empty() {
            return Err(format!("write target `{}` escapes the worktree", rel.display()));
        }
        Ok(root.join(rel))
    }
}

impl ScaffoldIoPort for FsScaffolderAdapter {
    fn acquire_lock(&self, root: &Path) -> Result<(), String> {
        let dir = root.join(".lasagna");
        fs::create_dir_all(&dir).map_err(|err| format!("mkdir {}: {err}", dir.display()))?;
        {
            let held = self.lock_file.lock().map_err(|_| "scaffold lock state poisoned".to_string())?;
            if held.is_some() {
                return Err("scaffold lock already held by this process (.lasagna/.lock)".into());
            }
        }
        let lock = root.join(LOCK_REL);
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .open(&lock)
            .map_err(|err| format!("open {}: {err}", lock.display()))?;
        lock_exclusive(&file)?;
        let mut held = self.lock_file.lock().map_err(|_| "scaffold lock state poisoned".to_string())?;
        *held = Some(file);
        Ok(())
    }

    fn release_lock(&self, root: &Path) {
        let taken = self
            .lock_file
            .lock()
            .ok()
            .and_then(|mut guard| guard.take());
        if let Some(file) = taken {
            unlock(&file);
            drop(file);
        }
        let _ = fs::remove_file(root.join(LOCK_REL));
    }

    fn read_text(&self, path: &Path) -> Result<String, String> {
        let bytes = read_bounded(path, READ_CEILING_BYTES)?;
        String::from_utf8(bytes).map_err(|err| format!("{} is not valid UTF-8: {err}", path.display()))
    }

    fn measure_repo_loc(&self, root: &Path) -> Result<u64, String> {
        let mut loc = 0u64;
        let mut stack: Vec<(PathBuf, usize)> = vec![(root.to_path_buf(), 0)];
        while let Some((dir, depth)) = stack.pop() {
            let entries = fs::read_dir(&dir).map_err(|err| format!("list {}: {err}", dir.display()))?;
            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                if path.is_dir() {
                    if depth + 1 <= LOC_WALK_DEPTH && !LOC_SKIP_DIRS.contains(&name.as_str()) {
                        stack.push((path, depth + 1));
                    }
                } else if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                    if LOC_EXTENSIONS.contains(&ext) {
                        if let Ok(bytes) = read_bounded(&path, READ_CEILING_BYTES) {
                            loc += u64::from(!bytes.is_empty()) + u64::try_from(bytes.iter().filter(|b| **b == b'\n').count()).unwrap_or(0);
                        }
                    }
                }
            }
        }
        Ok(loc)
    }

    fn stage_and_commit(&self, root: &Path, writes: &[(PathBuf, String)]) -> Result<(), String> {
        let stage = root.join(STAGE_REL);
        fs::create_dir_all(&stage).map_err(|err| format!("mkdir {}: {err}", stage.display()))?;
        let mut staged: Vec<(PathBuf, PathBuf)> = Vec::new();
        let mut backups: Vec<(PathBuf, PathBuf)> = Vec::new();
        let mut plan = || -> Result<(), String> {
            for (rel, content) in writes {
                let target = Self::contained(root, rel)?;
                // Day-1 baseline is first-init-only: an existing frozen
                // baseline is never clobbered (BASELINE_FROZEN_ERROR guard).
                if rel == Path::new(BASELINE_REL) && target.exists() {
                    continue;
                }
                let staged_path = stage.join(rel);
                if let Some(parent) = staged_path.parent() {
                    fs::create_dir_all(parent).map_err(|err| format!("mkdir {}: {err}", parent.display()))?;
                }
                fs::write(&staged_path, content).map_err(|err| format!("stage {}: {err}", staged_path.display()))?;
                if target.exists() {
                    let backup = root.join(BACKUP_REL).join(rel);
                    if let Some(parent) = backup.parent() {
                        fs::create_dir_all(parent).map_err(|err| format!("mkdir {}: {err}", parent.display()))?;
                    }
                    fs::copy(&target, &backup).map_err(|err| format!("backup {}: {err}", target.display()))?;
                    backups.push((backup, target.clone()));
                }
                staged.push((staged_path, target));
            }
            Ok(())
        };
        if let Err(err) = plan() {
            purge(&stage);
            return Err(err);
        }
        // Commit phase: atomic same-filesystem renames; any fault rolls the
        // already-renamed targets back from their staged backups.
        let mut committed: Vec<usize> = Vec::new();
        for (idx, (staged_path, target)) in staged.iter().enumerate() {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|err| format!("mkdir {}: {err}", parent.display()))?;
            }
            match fs::rename(staged_path, target) {
                Ok(()) => committed.push(idx),
                Err(err) => {
                    rollback(&backups, &staged, &committed);
                    purge(&stage);
                    return Err(format!("commit {}: {err}", target.display()));
                }
            }
        }
        purge(&stage);
        Ok(())
    }
}

fn rollback(backups: &[(PathBuf, PathBuf)], staged: &[(PathBuf, PathBuf)], committed: &[usize]) {
    for idx in committed.iter().rev() {
        let Some((_, target)) = staged.get(*idx) else { continue };
        // Match backups by full target path: matching on file_name() alone
        // restores the wrong manifest when several units share a basename
        // (every unit has a manifest.yaml).
        match backups.iter().find(|(_, backup_target)| backup_target == target) {
            Some((backup, _)) => {
                let _ = fs::copy(backup, target);
            }
            None => {
                let _ = fs::remove_file(target);
            }
        }
    }
}

fn purge(stage: &Path) {
    let _ = fs::remove_dir_all(stage);
}

fn read_bounded(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let file = fs::File::open(path).map_err(|err| format!("open {}: {err}", path.display()))?;
    let mut bytes = Vec::new();
    let mut limited = file.take(limit + 1);
    limited
        .read_to_end(&mut bytes)
        .map_err(|err| format!("read {}: {err}", path.display()))?;
    if bytes.len() as u64 > limit {
        return Err(format!("{} exceeds the {} MiB read ceiling", path.display(), limit / (1024 * 1024)));
    }
    Ok(bytes)
}
