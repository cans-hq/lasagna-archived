use std::fs;
use std::io::Write;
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

/// OS-kernel 2PC lock: `File::try_lock`/`unlock` on the open
/// `.lasagna/.lock` description, held in this field between
/// `acquire_lock` and `release_lock`. The kernel releases it if the
/// process dies (including `panic = "abort"`), so an aborted run can
/// never wedge the next one (codegendrop: `unsafe { libc::flock }`
/// retired). p3 (WO Agent 2): the idle lockfile is NEVER unlinked —
/// deleting it after unlock races a concurrent acquirer into mutual
/// "I hold the lock" states, and containment's L0 now tolerates the
/// persisted `.lasagna/.lock` anchor (it is excluded from the hard-lock
/// ledger's inspected control artifacts).
#[derive(Debug, Default)]
pub struct FsScaffolderAdapter {
    lock_file: Mutex<Option<fs::File>>,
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
        file.try_lock().map_err(|err| match err {
            std::fs::TryLockError::WouldBlock => {
                "scaffold lock held (.lasagna/.lock); another 2PC flow is running".to_string()
            }
            other => format!("lock {}: {other}", lock.display()),
        })?;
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
            let _ = file.unlock();
            drop(file);
        }
        // The lockfile itself stays on disk (WO Agent 2, POSIX flock race):
        // unlocking then unlinking lets a concurrent acquirer lock a file
        // that is about to vanish, so two flows can each believe they hold
        // `.lasagna/.lock`. The hold is the kernel lock on the open file
        // description — the idle anchor is inert and L0-tolerated.
        let _ = root;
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
                atomic_stage(&staged_path, content)?;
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
            purge(&root.join(BACKUP_REL));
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
                    purge(&root.join(BACKUP_REL));
                    return Err(format!("commit {}: {err}", target.display()));
                }
            }
        }
        // Success path: BOTH staging trees are cleaned explicitly — the
        // stage root and the backup dir — so a crash between the two
        // purges never leaves orphaned pre-init copies under
        // `.lasagna/tmp/` (WO Agent 2; the backups live under
        // `.lasagna/tmp/init/backup` but are purged by path, not by
        // assumption that one `remove_dir_all` covers both).
        purge(&stage);
        purge(&root.join(BACKUP_REL));
        Ok(())
    }
}

/// Stage one file through `tempfile::NamedTempFile::persist`: the staged
/// bytes land via a same-filesystem temp file and an atomic rename, so a
/// crash never leaves a half-written stage entry behind (codegendrop:
/// hand-rolled `fs::write` staging retired).
fn atomic_stage(staged_path: &Path, content: &str) -> Result<(), String> {
    let parent = staged_path.parent().unwrap_or(staged_path);
    let mut temp = tempfile::NamedTempFile::new_in(parent)
        .map_err(|err| format!("tempfile {}: {err}", parent.display()))?;
    temp.write_all(content.as_bytes())
        .and_then(|_| temp.flush())
        .map_err(|err| format!("stage {}: {err}", staged_path.display()))?;
    temp.persist(staged_path)
        .map_err(|err| format!("persist {}: {err}", staged_path.display()))
        .map(|_| ())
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
                prune_emptied_dir(target.parent());
            }
            None => {
                let _ = fs::remove_file(target);
                prune_emptied_dir(target.parent());
            }
        }
    }
}

/// Prune directories a rollback emptied (bottom-up while `fs::remove_dir`
/// keeps winning — an empty-only remove can never drop a dir a concurrent
/// write still occupies), so a rolled-back `domain add` leaves no
/// zero-file unit skeleton behind (WO Agent 2).
fn prune_emptied_dir(start: Option<&Path>) {
    let Some(mut current) = start.map(Path::to_path_buf) else { return };
    loop {
        if fs::remove_dir(&current).is_err() {
            break;
        }
        match current.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => current = parent.to_path_buf(),
            _ => break,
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
