use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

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

#[derive(Debug, Default)]
pub struct FsScaffolderAdapter;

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
        let lock = root.join(LOCK_REL);
        match fs::OpenOptions::new().write(true).create_new(true).open(&lock) {
            Ok(_) => Ok(()),
            Err(err) if err.kind() == ErrorKind::AlreadyExists => {
                Err("scaffold lock held (.lasagna/.lock); another 2PC flow is running".into())
            }
            Err(err) => Err(format!("open {}: {err}", lock.display())),
        }
    }

    fn release_lock(&self, root: &Path) {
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
        match backups.iter().find(|(backup, _)| backup.file_name() == target.file_name()) {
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
