
// lasagna-ignore: ctx-bpe/token-budget (reason: gix oracle breadth; split lock/restore/quarantine adapters at P4, until: P4, approved_by: p3-boot-slice)
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use gix::bstr::{ByteSlice, BStr};
use gix::object::tree::diff::ChangeDetached;
use gix::status::index_worktree::iter::Item as StatusItem;
use gix::status::plumbing::index_as_worktree::EntryStatus;
use kernel_ir::idl::audit::{QuarantineEntry, QuarantineManifest};
use kernel_ir::idl::module_ir::hex_encode as kernel_ir_hex;
use kernel_ir::idl::workspace::DomainManifest;
use crate::core::quarantine::classify_quarantine_reason;
use crate::core::scope_guard::{normalize_lexical, path_starts_with_os};
use crate::ports::git_containment::{
    ContainmentFault, DirtyState, HardLockArtifactState, HardLockLedgerEntry, SignerVerifyPort,
    WorktreePort, HARD_LOCK_LEDGER_REL, REPO_MAP_STAMP_REL, SYNC_FENCE_STAMP_REL,
};
/// Held transition locks keyed by canonical lock path (WO Agent 2: a
/// single process-global slot made unrelated transitions fight over one
/// `Mutex`, and `release_lock` ignored `lock_path`). Each distinct lock
/// file is held independently; a second acquire of the SAME canonical path
/// is `LockBusy` while held.
static HELD_TRANSITION_LOCKS: std::sync::Mutex<BTreeMap<PathBuf, fs::File>> =
    std::sync::Mutex::new(BTreeMap::new());
const MAX_SWEEP_TREE_DEPTH: usize = 16;
const MAX_SWEEP_FILES: usize = 10_000;
/// Read ceiling for `.lasagna/**` control artifacts inspected for the
/// hard-lock digest ledger (baseline ratchet, allowed signers, audit log).
const MAX_CONTROL_BYTES: u64 = 4 * 1024 * 1024;
#[derive(Debug, Default)]
pub struct GixWorktreeAdapter;
fn git_fault(context: impl std::fmt::Display, err: impl std::fmt::Display) -> ContainmentFault {
    ContainmentFault::GitFault(format!("git {context}: {err}"))
}
fn io_fault(action: &str, path: &Path, err: &std::io::Error) -> ContainmentFault {
    ContainmentFault::GitFault(format!("{action} {}: {err}", path.display()))
}
fn open_repo(root: &Path) -> Result<gix::Repository, ContainmentFault> {
    gix::discover(root).map_err(|err| git_fault(format!("discover {}", root.display()), err))
}
fn bstr_to_path(path: &BStr) -> PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let bytes: &[u8] = path.as_ref();
        return PathBuf::from(std::ffi::OsStr::from_bytes(bytes));
    }
    #[cfg(not(unix))]
    {
        PathBuf::from(path.to_string_lossy().into_owned())
    }
}
/// System `git` binary, resolved through `which` (zero shell).
fn system_git() -> Result<PathBuf, ContainmentFault> {
    which::which("git").map_err(|err| {
        ContainmentFault::GitFault(format!("system git not found on PATH: {err}"))
    })
}
/// Wall-clock ceiling for one system-git mutation.
const SYSTEM_GIT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);
/// Paths per single `git checkout`/`git rm` invocation (argv-length bound).
const SYSTEM_GIT_BATCH: usize = 64;
/// Run one system-git mutation under `wait-timeout`, draining stderr on a
/// helper thread so a chatty `git rm` cannot wedge on a full pipe.
fn run_system_git(root: &Path, args: &[std::ffi::OsString]) -> Result<(), ContainmentFault> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use wait_timeout::ChildExt;
    let git = system_git()?;
    let mut command = Command::new(&git);
    command
        .args(args)
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let label = args
        .first()
        .map(|first| first.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut child = command
        .spawn()
        .map_err(|err| git_fault(format!("spawn git {label}"), err))?;
    let stderr_thread = std::thread::spawn({
        let mut err_pipe = child.stderr.take();
        move || {
            let mut buf = Vec::new();
            if let Some(stream) = err_pipe.as_mut() {
                let _ = stream.read_to_end(&mut buf);
            }
            buf
        }
    });
    let status = match child.wait_timeout(SYSTEM_GIT_TIMEOUT) {
        Ok(Some(status)) => status,
        Ok(None) => {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stderr_thread.join();
            return Err(ContainmentFault::GitFault(format!(
                "git {label} timed out after {}s",
                SYSTEM_GIT_TIMEOUT.as_secs()
            )));
        }
        Err(err) => return Err(git_fault(format!("wait git {label}"), err)),
    };
    let stderr = stderr_thread.join().unwrap_or_default();
    if status.success() {
        return Ok(());
    }
    let mut detail = String::from_utf8_lossy(&stderr).into_owned();
    if detail.len() > 400 {
        detail.truncate(400);
    }
    Err(ContainmentFault::GitFault(format!(
        "git {label} exited with {:?}: {detail}",
        status.code()
    )))
}
/// Repo-relative slash form of a unit root prefix (`domains/foo/`).
fn unit_prefix(unit_root: &Path) -> String {
    let text = unit_root.to_string_lossy().replace('\\', "/");
    let text = text.trim_start_matches("./").trim_matches('/');
    format!("{text}/")
}
/// Recursively walk a git tree (bounded), collecting repo-relative blob
/// paths that live under `prefix` and are not in `keep`.
fn tree_paths_under(
    repo: &gix::Repository,
    tree_id: gix::ObjectId,
    prefix: &str,
    keep: &BTreeSet<PathBuf>,
    out: &mut Vec<PathBuf>,
) -> Result<(), ContainmentFault> {
    if out.len() >= MAX_SWEEP_FILES {
        return Err(ContainmentFault::GitFault(format!(
            "anchor tree walk exceeded the {MAX_SWEEP_FILES}-file cap under `{prefix}`"
        )));
    }
    let tree_obj = repo
        .find_object(tree_id)
        .map_err(|err| git_fault("tree read", err))?
        .try_into_tree()
        .map_err(|err| git_fault("tree decode", err))?;
    for entry in tree_obj.iter() {
        let entry = entry.map_err(|err| git_fault("tree entry", err))?;
        let name = entry.filename().to_str().unwrap_or_default().to_string();
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}{name}")
        };
        if entry.mode().is_tree() {
            tree_paths_under(repo, entry.oid().to_owned(), &format!("{rel}/"), keep, out)?;
        } else if !entry.mode().is_commit() {
            let path = PathBuf::from(&rel);
            if !keep.contains(&path) {
                out.push(path);
            }
        }
    }
    Ok(())
}
fn resolve_writable(path: &Path) -> PathBuf {
    if path.is_absolute() {
        return path.to_path_buf();
    }
    if let Ok(repo) = gix::discover(".") {
        if let Some(work_dir) = repo.work_dir() {
            return work_dir.join(path);
        }
    }
    path.to_path_buf()
}

/// Canonical hold key for a transition lock: the `fs::canonicalize`d
/// path when it can be resolved (aliasing two relative spellings of the
/// same lock must not fork the hold), falling back to the resolved path.
fn canonical_lock_key(target: &Path) -> PathBuf {
    fs::canonicalize(target).unwrap_or_else(|_| target.to_path_buf())
}

/// Bounded read of one control file (shared by `read_worktree_blob` and the
/// hard-lock ledger inspection — one internal helper, not two copies).
fn read_bounded(path: &Path, limit: u64) -> Result<Vec<u8>, ContainmentFault> {
    let file = fs::File::open(path)
        .map_err(|err| io_fault("control read", path, &err))?;
    let len = file
        .metadata()
        .map_err(|err| io_fault("control stat", path, &err))?
        .len();
    if len > limit {
        return Err(ContainmentFault::GitFault(format!(
            "{} exceeds the {} MiB control-file ceiling",
            path.display(),
            limit / (1024 * 1024)
        )));
    }
    let mut bytes = Vec::with_capacity(len as usize);
    file.take(limit)
        .read_to_end(&mut bytes)
        .map_err(|err| io_fault("control read", path, &err))?;
    Ok(bytes)
}


fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    fs::create_dir_all(&parent)?;
    const MAX_RETRIES: u32 = 6;
    let mut attempt: u32 = 0;
    loop {
        let mut tmp = tempfile::NamedTempFile::new_in(&parent)?;
        tmp.write_all(bytes)?;
        tmp.flush()?;
        tmp.as_file().sync_all()?;
        match tmp.persist(path) {
            Ok(_) => return Ok(()),
            Err(err) => {
                attempt += 1;
                if attempt > MAX_RETRIES || !cfg!(windows) {
                    return Err(err.error);
                }
                std::thread::sleep(std::time::Duration::from_millis(1 << (attempt - 1).min(5)));
            }
        }
    }
}
fn move_file(src: &Path, dst: &Path) -> std::io::Result<()> {
    fn is_cross_device(err: &std::io::Error) -> bool {
        if cfg!(windows) {
            err.raw_os_error() == Some(17)
        } else {
            err.raw_os_error() == Some(18)
        }
    }
    if let Some(parent) = dst.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    match fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(err) if is_cross_device(&err) => {
            let mut reader = fs::File::open(src)?;
            let mut writer = fs::File::create(dst)?;
            std::io::copy(&mut reader, &mut writer)?;
            writer.sync_all()?;
            drop(writer);
            drop(reader);
            fs::remove_file(src)
        }
        Err(err) => Err(err),
    }
}
fn blake3_file(path: &Path) -> Result<[u8; 32], ContainmentFault> {
    let mut file = fs::File::open(path).map_err(|err| io_fault("open for hash", path, &err))?;
    let mut hasher = blake3::Hasher::new();
    let mut chunk = [0u8; 65536];
    loop {
        let read = file
            .read(&mut chunk)
            .map_err(|err| io_fault("read for hash", path, &err))?;
        if read == 0 {
            break;
        }
        hasher.update(&chunk[..read]);
    }
    Ok(*hasher.finalize().as_bytes())
}
fn is_safe_component(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}
fn is_content_dirty<T, U>(status: &EntryStatus<T, U>) -> bool {
    !matches!(status, EntryStatus::NeedsUpdate(_))
}
/// BLAKE3 hex of the fenced region carried by one rendered harness body:
/// the kernel-rendered fence the L0 inside-fence check stamps. `None` when
/// the body carries no valid fence pair (nothing to stamp).
fn rendered_fence_digest(body: &str, fence_begin: &str, fence_end: &str) -> Option<String> {
    let fenced = crate::core::scope_guard::fence_body(body.as_bytes(), fence_begin, fence_end)?;
    Some(kernel_ir_hex(blake3::hash(fenced).as_bytes()))
}
fn collect_dirty(
    repo: &gix::Repository,
    include_untracked: bool,
) -> Result<(Vec<PathBuf>, Vec<PathBuf>), ContainmentFault> {
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut added: Vec<PathBuf> = Vec::new();
    let platform = repo
        .status(gix::progress::Discard)
        .map_err(|err| git_fault("status platform", err))?;
    let platform = if include_untracked {
        platform.untracked_files(gix::status::UntrackedFiles::Files)
    } else {
        platform.untracked_files(gix::status::UntrackedFiles::None)
    };
    let iterator = platform
        .into_index_worktree_iter(Vec::<gix::bstr::BString>::new())
        .map_err(|err| git_fault("status iterator", err))?;
    for item in iterator {
        let item = item.map_err(|err| git_fault("status scan", err))?;
        match &item {
            StatusItem::Modification { status, .. } => {
                if is_content_dirty(status) {
                    paths.push(bstr_to_path(item.rela_path()));
                }
            }
            StatusItem::DirectoryContents { entry, .. } => {
                if matches!(entry.status, gix::dir::entry::Status::Untracked) {
                    let path = bstr_to_path(item.rela_path());
                    paths.push(path.clone());
                    added.push(path);
                }
            }
            StatusItem::Rewrite { source, dirwalk_entry, .. } => {
                paths.push(bstr_to_path(source.rela_path()));
                paths.push(bstr_to_path(dirwalk_entry.rela_path.as_bstr()));
            }
        }
    }
    collect_staged(repo, &mut paths, &mut added)?;
    paths.sort();
    paths.dedup();
    added.sort();
    added.dedup();
    Ok((paths, added))
}
fn collect_staged(
    repo: &gix::Repository,
    paths: &mut Vec<PathBuf>,
    added: &mut Vec<PathBuf>,
) -> Result<(), ContainmentFault> {
    let index = repo
        .index_or_empty()
        .map_err(|err| git_fault("index open", err))?;
    let state: &gix::index::State = &index;
    let head_tree = match repo.head_tree() {
        Ok(tree) => tree,
        Err(_) => return Ok(()),
    };
    for entry in state.entries() {
        let path = bstr_to_path(entry.path(state));
        match head_tree.lookup_entry_by_path(&path) {
            Ok(Some(head_entry)) => {
                if head_entry.oid() != entry.id.as_ref() {
                    paths.push(path);
                }
            }
            Ok(None) => {
                paths.push(path.clone());
                added.push(path);
            }
            Err(err) => return Err(git_fault("head tree lookup", err)),
        }
    }
    Ok(())
}
fn anchor_tree<'a>(repo: &'a gix::Repository, anchor_sha: &str) -> Result<gix::Tree<'a>, ContainmentFault> {
    let id = repo
        .rev_parse_single(anchor_sha)
        .map_err(|err| git_fault(format!("rev-parse `{anchor_sha}`"), err))?;
    let object = id
        .object()
        .map_err(|err| git_fault(format!("anchor object `{anchor_sha}`"), err))?;
    let commit = object
        .try_into_commit()
        .map_err(|err| git_fault(format!("anchor `{anchor_sha}` not a commit"), err))?;
    commit
        .tree()
        .map_err(|err| git_fault(format!("anchor tree `{anchor_sha}`"), err))
}
/// Change shape of one `from..to` tree diff entry, flattened for the
/// restore flow (zombie detection + pre-restore diff hash).
struct UnitTreeChange {
    kind: TreeChangeKind,
    path: String,
    old_oid: gix::ObjectId,
    new_oid: gix::ObjectId,
}
enum TreeChangeKind {
    Added,
    Modified,
    Removed,
}
/// Every `from_ref..to_ref` tree change under `prefix`, sorted by path.
/// Read-only in-process `gix` walk (the restore mutations themselves run
/// through system git).
fn unit_tree_changes(
    repo: &gix::Repository,
    from_ref: &str,
    to_ref: &str,
    prefix: &str,
) -> Result<Vec<UnitTreeChange>, ContainmentFault> {
    let base = anchor_tree(repo, from_ref)?;
    let head = anchor_tree(repo, to_ref)?;
    let changes = repo
        .diff_tree_to_tree(Some(&base), Some(&head), None)
        .map_err(|err| git_fault("unit tree diff", err))?;
    let mut out: Vec<UnitTreeChange> = Vec::new();
    for change in &changes {
        let (location, old_oid, new_oid, kind) = match change {
            ChangeDetached::Addition { location, id, .. } => {
                (location.to_string(), None, Some(*id), TreeChangeKind::Added)
            }
            ChangeDetached::Deletion { location, id, .. } => {
                (location.to_string(), Some(*id), None, TreeChangeKind::Removed)
            }
            ChangeDetached::Modification { location, previous_id, id, .. } => (
                location.to_string(),
                Some(*previous_id),
                Some(*id),
                TreeChangeKind::Modified,
            ),
            ChangeDetached::Rewrite { .. } => continue,
        };
        if prefix != "/" && !location.starts_with(prefix) {
            continue;
        }
        let null_oid = gix::ObjectId::null(gix::hash::Kind::Sha1);
        out.push(UnitTreeChange {
            kind,
            path: location,
            old_oid: old_oid.unwrap_or(null_oid),
            new_oid: new_oid.unwrap_or(null_oid),
        });
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}
fn quarantine_candidate(
    root: &Path,
    rel: &Path,
    quarantine_root: &Path,
    legacy_paths: &[PathBuf],
    auto_purge_patterns: &[String],
    hard_control_locks: &[String],
    entries: &mut Vec<QuarantineEntry>,
) -> Result<(), ContainmentFault> {
    let src = root.join(rel);
    let metadata = match fs::symlink_metadata(&src) {
        Ok(metadata) => metadata,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(io_fault("quarantine stat", &src, &err)),
    };
    if metadata.is_dir() {
        quarantine_tree(&src, rel, quarantine_root, legacy_paths, auto_purge_patterns, hard_control_locks, entries, 0)?;
        // Prune the emptied candidate dir itself (never the repo root):
        // `fs::remove_dir` refuses non-empty dirs, so this can never drop
        // anything that was not moved to `.lasagna/quarantine/<id>/`.
        if src != root {
            let _ = fs::remove_dir(&src);
        }
    } else {
        quarantine_file(&src, rel, quarantine_root, legacy_paths, auto_purge_patterns, hard_control_locks, entries)?;
    }
    Ok(())
}
fn quarantine_file(
    src: &Path,
    rel: &Path,
    quarantine_root: &Path,
    legacy_paths: &[PathBuf],
    auto_purge_patterns: &[String],
    hard_control_locks: &[String],
    entries: &mut Vec<QuarantineEntry>,
) -> Result<(), ContainmentFault> {
    let (pre_blake3, bytes) = if src.symlink_metadata()
        .map(|meta| meta.file_type().is_symlink())
        .unwrap_or(false)
    {
        let target = fs::read_link(src).map_err(|err| io_fault("readlink", src, &err))?;
        let target_bytes = target.to_string_lossy().into_owned().into_bytes();
        let len = target_bytes.len() as u64;
        let mut hasher = blake3::Hasher::new();
        hasher.update(&target_bytes);
        (*hasher.finalize().as_bytes(), len)
    } else {
        (blake3_file(src)?, fs::metadata(src).map(|meta| meta.len()).unwrap_or(0))
    };
    let dst = quarantine_root.join(rel);
    move_file(src, &dst).map_err(|err| io_fault("quarantine move", &dst, &err))?;
    entries.push(QuarantineEntry {
        original_path: rel.to_path_buf(),
        quarantined_path: dst,
        pre_blake3,
        bytes,
        reason: classify_quarantine_reason(rel, legacy_paths, auto_purge_patterns, hard_control_locks).to_string(),
    });
    Ok(())
}
fn quarantine_tree(
    src_dir: &Path,
    rel_dir: &Path,
    quarantine_root: &Path,
    legacy_paths: &[PathBuf],
    auto_purge_patterns: &[String],
    hard_control_locks: &[String],
    entries: &mut Vec<QuarantineEntry>,
    depth: usize,
) -> Result<(), ContainmentFault> {
    if depth > MAX_SWEEP_TREE_DEPTH {
        return Err(ContainmentFault::GitFault(format!(
            "quarantine tree deeper than {MAX_SWEEP_TREE_DEPTH} levels at {}",
            src_dir.display()
        )));
    }
    let reader = fs::read_dir(src_dir).map_err(|err| io_fault("quarantine readdir", src_dir, &err))?;
    for item in reader {
        let item = item.map_err(|err| io_fault("quarantine readdir entry", src_dir, &err))?;
        if entries.len() >= MAX_SWEEP_FILES {
            return Err(ContainmentFault::GitFault(format!(
                "sweep exceeded the {MAX_SWEEP_FILES}-file quarantine cap at {}",
                src_dir.display()
            )));
        }
        let child = item.path();
        let child_rel = rel_dir.join(item.file_name());
        if child.symlink_metadata()
            .map(|meta| meta.is_dir())
            .unwrap_or(false)
        {
            quarantine_tree(&child, &child_rel, quarantine_root, legacy_paths, auto_purge_patterns, hard_control_locks, entries, depth + 1)?;
        } else {
            quarantine_file(&child, &child_rel, quarantine_root, legacy_paths, auto_purge_patterns, hard_control_locks, entries)?;
        }
    }
    // Prune this dir once every child moved to quarantine: an emptied
    // directory left behind would keep the unit's layer layout alive on
    // disk with zero files. `fs::remove_dir` only succeeds when empty, so
    // a concurrent write is never destroyed.
    let _ = fs::remove_dir(src_dir);
    Ok(())
}
impl WorktreePort for GixWorktreeAdapter {
    fn acquire_lock(&self, lock_path: &Path) -> Result<(), ContainmentFault> {
        let target = resolve_writable(lock_path);
        if let Some(parent) = target.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|err| io_fault("lock mkdir", parent, &err))?;
            }
        }
        let key = canonical_lock_key(&target);
        let mut held = HELD_TRANSITION_LOCKS
            .lock()
            .map_err(|_| ContainmentFault::LockBusy)?;
        // Per-path re-entrancy guard: the same canonical lock held twice is
        // `LockBusy` (two flows believing they own the same transition),
        // while a DIFFERENT lock path acquires independently — the old
        // single-slot guard needlessly serialized unrelated transitions.
        if held.contains_key(&key) {
            return Err(ContainmentFault::LockBusy);
        }
        // OS-kernel lock on every platform (`std::fs::File::try_lock` is
        // `flock(LOCK_EX|LOCK_NB)` on Unix and `LockFileEx` on Windows): the
        // kernel releases it when the process dies, so a `panic = "abort"`
        // crash can never wedge `.lasagna/.lock` the way the old
        // `create_new(true)` fallback did. The `File` stays in
        // `HELD_TRANSITION_LOCKS` for the whole hold so the lock is not
        // dropped while still held.
        let file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&target)
            .map_err(|err| io_fault("lock open", &target, &err))?;
        if file.try_lock().is_err() {
            return Err(ContainmentFault::LockBusy);
        }
        let _ = file.set_len(0);
        let _ = (&file).write_all(std::process::id().to_string().as_bytes());
        held.insert(key, file);
        Ok(())
    }
    fn release_lock(&self, lock_path: &Path) -> Result<(), ContainmentFault> {
        // The lockfile is never unlinked: the hold is the OS-kernel lock on
        // the open `File`, released by dropping it. Unlinking a lockfile
        // races concurrent acquirers into mutual "I hold the lock" states.
        // Release is keyed by the canonical path: a lock the process does
        // not hold is a no-op (idempotent release), never a release of some
        // OTHER transition's lock (the old code ignored `lock_path`).
        let target = resolve_writable(lock_path);
        let key = canonical_lock_key(&target);
        let mut held = HELD_TRANSITION_LOCKS
            .lock()
            .map_err(|_| ContainmentFault::LockBusy)?;
        if let Some(file) = held.remove(&key) {
            let _ = file.set_len(0);
            drop(file);
        }
        Ok(())
    }
    fn head_sha(&self, root: &Path) -> Result<String, ContainmentFault> {
        let repo = open_repo(root)?;
        let commit = repo
            .head_commit()
            .map_err(|err| git_fault("HEAD resolve", err))?;
        Ok(commit.id().to_hex().to_string())
    }
    fn head_branch(&self, root: &Path) -> Result<String, ContainmentFault> {
        let repo = open_repo(root)?;
        let head = repo
            .head_ref()
            .map_err(|err| git_fault("HEAD ref resolve", err))?;
        let Some(head) = head else {
            return Ok(String::new());
        };
        let name = head.name().shorten().to_string();
        Ok(name)
    }
    fn dirty_state(&self, root: &Path) -> Result<DirtyState, ContainmentFault> {
        let repo = open_repo(root)?;
        let (dirty, added) = collect_dirty(&repo, true)?;
        Ok(DirtyState { dirty, added })
    }
    fn move_to_quarantine(
        &self,
        root: &Path,
        paths: &[PathBuf],
        quarantine_dir: &Path,
        legacy_paths: &[PathBuf],
        auto_purge_patterns: &[String],
        hard_control_locks: &[String],
    ) -> Result<QuarantineManifest, ContainmentFault> {
        let quarantine_root = resolve_writable(quarantine_dir);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let mut id_hasher = blake3::Hasher::new();
        id_hasher.update(&now.as_nanos().to_le_bytes());
        for path in paths {
            id_hasher.update(path.to_string_lossy().as_bytes());
            id_hasher.update(&[0]);
        }
        let quarantine_id = format!(
            "q_{}_{}",
            now.as_secs(),
            kernel_ir_hex(&id_hasher.finalize().as_bytes()[..4])
        );
        let sweep_root = quarantine_root.join(&quarantine_id);
        fs::create_dir_all(&sweep_root)
            .map_err(|err| io_fault("quarantine mkdir", &sweep_root, &err))?;
        let quarantine_prefix = normalize_lexical(quarantine_dir);
        let quarantine_abs_prefix = normalize_lexical(&quarantine_root);
        let mut entries: Vec<QuarantineEntry> = Vec::new();
        for candidate in paths {
            let rel = if candidate.is_absolute() {
                match candidate.strip_prefix(root) {
                    Ok(stripped) => normalize_lexical(stripped),
                    Err(_) => normalize_lexical(candidate),
                }
            } else {
                normalize_lexical(candidate)
            };
            let candidate_abs = root.join(&rel);
            let self_quarantine = path_starts_with_os(&rel, &quarantine_prefix)
                || path_starts_with_os(&candidate_abs, &quarantine_abs_prefix);
            if self_quarantine {
                continue;
            }
            if entries.len() >= MAX_SWEEP_FILES {
                return Err(ContainmentFault::GitFault(format!(
                    "sweep exceeded the {MAX_SWEEP_FILES}-file quarantine cap"
                )));
            }
            quarantine_candidate(root, &rel, &sweep_root, legacy_paths, auto_purge_patterns, hard_control_locks, &mut entries)?;
        }
        let manifest = QuarantineManifest {
            quarantine_id: quarantine_id.clone(),
            timestamp_utc_ns: now.as_nanos() as u64,
            entries,
        };
        let manifest_path = sweep_root.join("manifest.json");
        let body = serde_json::to_vec_pretty(&manifest)
            .map_err(|err| ContainmentFault::GitFault(format!("quarantine manifest serialize: {err}")))?;
        atomic_write(&manifest_path, &body)
            .map_err(|err| io_fault("quarantine manifest write", &manifest_path, &err))?;
        Ok(manifest)
    }
    fn restore_from_quarantine(
        &self,
        root: &Path,
        quarantine_dir: &Path,
        quarantine_id: &str,
    ) -> Result<QuarantineManifest, ContainmentFault> {
        if !is_safe_component(quarantine_id) {
            return Err(ContainmentFault::GitFault(format!(
                "invalid quarantine id `{quarantine_id}`"
            )));
        }
        let manifest_path = resolve_writable(quarantine_dir)
            .join(quarantine_id)
            .join("manifest.json");
        let body = fs::read(&manifest_path)
            .map_err(|err| io_fault("quarantine manifest read", &manifest_path, &err))?;
        let manifest: QuarantineManifest = serde_json::from_slice(&body)
            .map_err(|err| ContainmentFault::GitFault(format!("quarantine manifest parse: {err}")))?;
        for entry in &manifest.entries {
            let src = if entry.quarantined_path.is_absolute() {
                entry.quarantined_path.clone()
            } else {
                root.join(&entry.quarantined_path)
            };
            let dst = root.join(&entry.original_path);
            move_file(&src, &dst).map_err(|err| io_fault("quarantine restore", &dst, &err))?;
        }
        Ok(manifest)
    }
    fn read_head_blob(&self, root: &Path, path: &Path) -> Result<Vec<u8>, ContainmentFault> {
        let repo = open_repo(root)?;
        let rel = path.to_str().ok_or_else(|| {
            ContainmentFault::GitFault(format!("non-utf8 path {}", path.display()))
        })?;
        let rev = format!("HEAD:{}", rel.trim_start_matches("./"));
        let id = repo
            .rev_parse_single(rev.as_str())
            .map_err(|err| git_fault("rev parse HEAD blob", err))?;
        let obj = repo
            .find_object(id)
            .map_err(|err| git_fault("find HEAD blob", err))?;
        let blob = obj
            .try_into_blob()
            .map_err(|err| git_fault("HEAD blob decode", err))?;
        Ok(blob.data.to_vec())
    }

    fn read_worktree_blob(&self, root: &Path, path: &Path) -> Result<Vec<u8>, ContainmentFault> {
        // Adapters own all FS I/O: bounded read of a working-tree control
        // file through the shared `read_bounded` helper.
        read_bounded(&root.join(path), MAX_CONTROL_BYTES)
    }

    fn tracked_files(&self, root: &Path) -> Result<Vec<PathBuf>, ContainmentFault> {
        let repo = open_repo(root)?;
        let tree = repo
            .head_tree()
            .map_err(|err| git_fault("HEAD tree", err))?;
        let mut out: Vec<PathBuf> = Vec::new();
        for entry in tree.iter() {
            let entry = entry.map_err(|err| git_fault("tree entry", err))?;
            let rel = bstr_to_path(entry.filename());
            // Tree entries are flattened recursive records: path strings carry
            // the full path of each blob inside the HEAD tree.
            let _ = &rel;
            out.push(rel);
        }
        if let Ok(index) = repo.index_or_empty() {
            let state: &gix::index::State = &index;
            for entry in state.entries() {
                out.push(bstr_to_path(entry.path(state)));
            }
        }
        out.sort();
        out.dedup();
        Ok(out)
    }

    fn diff_names(&self, root: &Path, base_ref: &str) -> Result<Vec<String>, ContainmentFault> {
        let repo = open_repo(root)?;
        let base_id = repo
            .rev_parse_single(base_ref)
            .map_err(|err| git_fault("rev parse base", err))?;
        let base_commit = repo
            .find_object(base_id)
            .map_err(|err| git_fault("find base commit", err))?
            .try_into_commit()
            .map_err(|err| git_fault("base commit decode", err))?;
        let base_tree = base_commit
            .tree()
            .map_err(|err| git_fault("base tree", err))?;
        let head_tree = repo
            .head_tree()
            .map_err(|err| git_fault("HEAD tree", err))?;
        let changes = repo
            .diff_tree_to_tree(Some(&base_tree), Some(&head_tree), None)
            .map_err(|err| git_fault("base→HEAD tree diff", err))?;
        let mut names: Vec<String> = Vec::new();
        for change in &changes {
            match change {
                ChangeDetached::Addition { location, .. }
                | ChangeDetached::Deletion { location, .. }
                | ChangeDetached::Modification { location, .. } => {
                    if !location.is_empty() {
                        names.push(location.to_string());
                    }
                }
                ChangeDetached::Rewrite { source_location, location, .. } => {
                    if !source_location.is_empty() {
                        names.push(source_location.to_string());
                    }
                    if !location.is_empty() {
                        names.push(location.to_string());
                    }
                }
            }
        }
        names.sort();
        names.dedup();
        Ok(names)
    }


    fn anchor_unit_paths(
        &self,
        root: &Path,
        anchor_sha: &str,
        unit_root: &Path,
        keep: &[PathBuf],
    ) -> Result<Vec<PathBuf>, ContainmentFault> {
        let repo = open_repo(root)?;
        let tree = anchor_tree(&repo, anchor_sha)?;
        let keep_set: BTreeSet<PathBuf> = keep
            .iter()
            .map(|path| {
                PathBuf::from(path.to_string_lossy().replace('\\', "/"))
            })
            .collect();
        let mut out = Vec::new();
        tree_paths_under(&repo, tree.id().into(), &unit_prefix(unit_root), &keep_set, &mut out)?;
        out.sort();
        Ok(out)
    }

    fn checkout_paths_at(
        &self,
        root: &Path,
        sha: &str,
        paths: &[PathBuf],
    ) -> Result<(), ContainmentFault> {
        if paths.is_empty() {
            return Ok(());
        }
        let _ = system_git()?;
        for batch in paths.chunks(SYSTEM_GIT_BATCH.max(1)) {
            let mut args: Vec<std::ffi::OsString> = vec![
                "checkout".into(),
                sha.into(),
                "--".into(),
            ];
            args.extend(batch.iter().map(|path| path.as_os_str().to_os_string()));
            run_system_git(root, &args)?;
        }
        Ok(())
    }

    fn diff_added_paths(
        &self,
        root: &Path,
        from_sha: &str,
        to_ref: &str,
        unit_root: &Path,
    ) -> Result<Vec<PathBuf>, ContainmentFault> {
        let repo = open_repo(root)?;
        let prefix = unit_prefix(unit_root);
        let changes = unit_tree_changes(&repo, from_sha, to_ref, &prefix)?;
        let mut added: Vec<PathBuf> = changes
            .into_iter()
            .filter_map(|change| match change.kind {
                TreeChangeKind::Added => Some(PathBuf::from(change.path)),
                _ => None,
            })
            .collect();
        added.sort();
        Ok(added)
    }

    fn remove_from_disk_and_index(
        &self,
        root: &Path,
        paths: &[PathBuf],
    ) -> Result<(), ContainmentFault> {
        if paths.is_empty() {
            return Ok(());
        }
        let _ = system_git()?;
        for batch in paths.chunks(SYSTEM_GIT_BATCH.max(1)) {
            let mut args: Vec<std::ffi::OsString> = vec!["rm".into(), "-f".into(), "--".into()];
            args.extend(batch.iter().map(|path| path.as_os_str().to_os_string()));
            run_system_git(root, &args)?;
        }
        // Prune directories the deletions emptied: walk every removed
        // path's ancestors (stopping at the repo root), removing bottom-up
        // while `fs::remove_dir` (empty-only) keeps winning.
        let mut dirs: Vec<&Path> = paths
            .iter()
            .filter_map(|path| path.parent())
            .filter(|dir| !dir.as_os_str().is_empty())
            .collect();
        dirs.sort_unstable();
        dirs.dedup();
        for dir in dirs {
            let mut current = dir.to_path_buf();
            while !current.as_os_str().is_empty() {
                if fs::remove_dir(&current).is_err() {
                    break;
                }
                let Some(parent) = current.parent() else { break };
                if parent.as_os_str().is_empty() {
                    break;
                }
                current = parent.to_path_buf();
            }
        }
        Ok(())
    }

    fn tree_diff_hash(
        &self,
        root: &Path,
        from_sha: &str,
        to_ref: &str,
        unit_root: &Path,
    ) -> Result<[u8; 32], ContainmentFault> {
        let repo = open_repo(root)?;
        let prefix = unit_prefix(unit_root);
        let changes = unit_tree_changes(&repo, from_sha, to_ref, &prefix)?;
        let mut hasher = blake3::Hasher::new();
        for change in &changes {
            hasher.update(change.path.as_bytes());
            hasher.update(change.old_oid.as_bytes());
            hasher.update(change.new_oid.as_bytes());
        }
        Ok(*hasher.finalize().as_bytes())
    }

    fn sync_harnesses_batch(
        &self,
        updates: &[(PathBuf, String)],
    ) -> Result<(), ContainmentFault> {
        // Updates carry fully rendered bodies: the caller (SyncPlugin)
        // already injected the fence into the existing content, so this is
        // a plain atomic write — no fence logic lives in the adapter.
        let mut fence_digest: Option<String> = None;
        let (fence_begin, fence_end) = match GixWorktreeAdapter.read_sync_fence(
            &gix::discover(".")
                .ok()
                .and_then(|repo| repo.work_dir().map(Path::to_path_buf))
                .unwrap_or_else(|| PathBuf::from(".")),
        ) {
            Ok(fence) => (fence.fence_begin, fence.fence_end),
            Err(_) => (
                crate::core::scope_guard::SYNC_FENCE_BEGIN.to_string(),
                crate::core::scope_guard::SYNC_FENCE_END.to_string(),
            ),
        };
        for (path, body) in updates {
            let target = resolve_writable(path);
            atomic_write(&target, body.as_bytes())
                .map_err(|err| io_fault("harness write", &target, &err))?;
            if let Some(digest) = rendered_fence_digest(body, &fence_begin, &fence_end) {
                fence_digest = Some(digest);
            }
        }
        // Stamp the rendered fence body (WO Agent 2, unstamped fence-rewrite
        // bypass): every harness write carries the same kernel-rendered
        // fenced region, whose BLAKE3 becomes the L0 inside-fence baseline
        // at `.lasagna/cache/sync_fence.blake3` (mirroring `repo_map.blake3`).
        if let Some(digest) = fence_digest {
            let root = gix::discover(".")
                .ok()
                .and_then(|repo| repo.work_dir().map(Path::to_path_buf))
                .unwrap_or_else(|| PathBuf::from("."));
            let stamp_path = resolve_writable(&root.join(SYNC_FENCE_STAMP_REL));
            atomic_write(&stamp_path, format!("{digest}\n").as_bytes())
                .map_err(|err| io_fault("sync-fence stamp write", &stamp_path, &err))?;
        }
        Ok(())
    }

    fn inspect_hard_lock_artifacts(
        &self,
        root: &Path,
        artifacts: &[PathBuf],
    ) -> Result<Vec<HardLockArtifactState>, ContainmentFault> {
        let mut out = Vec::new();
        for rel in artifacts {
            let abs = root.join(rel);
            match fs::symlink_metadata(&abs) {
                // Missing artifact: nothing on disk, nothing to digest (a
                // later kernel write adopts it at the next record point).
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
                Err(err) => return Err(io_fault("hard-lock artifact stat", &abs, &err)),
                Ok(_) => {}
            }
            let bytes = read_bounded(&abs, MAX_CONTROL_BYTES)?;
            let digest = kernel_ir_hex(blake3::hash(&bytes).as_bytes());
            out.push(HardLockArtifactState {
                path: normalize_lexical(rel),
                digest,
                bytes: bytes.len() as u64,
            });
        }
        out.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(out)
    }

    fn record_hard_lock_ledger(
        &self,
        root: &Path,
        entries: &[HardLockLedgerEntry],
    ) -> Result<(), ContainmentFault> {
        let ledger = resolve_writable(&root.join(HARD_LOCK_LEDGER_REL));
        atomic_write(&ledger, HardLockLedgerEntry::render(entries).as_bytes())
            .map_err(|err| io_fault("hard-lock ledger write", &ledger, &err))
    }

    fn write_repo_map_atomic(&self, path: &Path, content: &str) -> Result<(), ContainmentFault> {
        let target = resolve_writable(path);
        if let Some(parent) = target.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|err| io_fault("repo-map mkdir", parent, &err))?;
            }
        }
        atomic_write(&target, content.as_bytes())
            .map_err(|err| io_fault("repo-map write", &target, &err))?;
        // Stamp the kernel-written bytes so L6 can tell a kernel repo map
        // from a hand edit: the stamp is the BLAKE3 hex of exactly what was
        // written. A stamp write failure fails the op — a map without its
        // stamp would trip REPO_MAP_TAMPER on the next check.
        let stamp_path = repo_map_stamp_path(&target);
        let digest = kernel_ir_hex(blake3::hash(content.as_bytes()).as_bytes());
        atomic_write(&stamp_path, format!("{digest}\n").as_bytes())
            .map_err(|err| io_fault("repo-map stamp write", &stamp_path, &err))
    }
}

/// Stamp path for a repo map: `.lasagna/cache/repo_map.blake3` under the
/// repo root, whether the map itself lives at the root (main branches) or
/// already inside `.lasagna/cache/` (other branches).
fn repo_map_stamp_path(map_path: &Path) -> PathBuf {
    let parent = map_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let in_cache = parent.file_name().map(|name| name == "cache").unwrap_or(false)
        && parent
            .parent()
            .and_then(|grand| grand.file_name())
            .map(|name| name == ".lasagna")
            .unwrap_or(false);
    if in_cache {
        let file_name = Path::new(REPO_MAP_STAMP_REL)
            .file_name()
            .unwrap_or_else(|| std::ffi::OsStr::new("repo_map.blake3"));
        parent.join(file_name)
    } else {
        parent.join(REPO_MAP_STAMP_REL)
    }
}
impl GixWorktreeAdapter {
    /// Whether `root` is the repository's main worktree (a linked worktree
    /// answers false): the in-process `gix` repository handle knows its own
    /// worktree kind, so callers never stat `.git` themselves.
    pub fn is_main_worktree(root: &Path) -> bool {
        // A linked worktree keeps its git dir under the main worktree's
        // `.git/worktrees/`; the main worktree's git dir is `<root>/.git`
        // itself, so its parent is the worktree root.
        match gix::discover(root) {
            Ok(repo) => match repo.work_dir() {
                Some(work_dir) => repo.git_dir().parent() == Some(work_dir),
                None => false,
            },
            Err(_) => false,
        }
    }

    /// Git-tracked file list (HEAD tree ∪ index), repo-root-relative.
    /// Backs the `unmapped_files` population for `UNMAPPED_FILE_ERROR`.
    pub fn pub_tracked_files(root: &Path) -> Result<Vec<PathBuf>, ContainmentFault> {
        let repo = open_repo(root)?;
        let mut out: Vec<PathBuf> = Vec::new();
        if let Ok(tree) = repo.head_tree() {
            let mut stack: Vec<(gix::ObjectId, String)> = vec![(tree.id().into(), String::new())];
            while let Some((tree_id, prefix)) = stack.pop() {
                let tree_obj = repo
                    .find_object(tree_id)
                    .map_err(|err| git_fault("tree read", err))?
                    .try_into_tree()
                    .map_err(|err| git_fault("tree decode", err))?;
                for entry in tree_obj.iter() {
                    let entry = entry.map_err(|err| git_fault("tree entry", err))?;
                    let name = entry.filename().to_str().unwrap_or_default().to_string();
                    let rel = if prefix.is_empty() {
                        name.clone()
                    } else {
                        format!("{prefix}/{name}")
                    };
                    if entry.mode().is_tree() {
                        stack.push((entry.oid().to_owned(), rel));
                    } else if !entry.mode().is_commit() {
                        out.push(PathBuf::from(rel));
                    }
                }
            }
        }
        if let Ok(index) = repo.index_or_empty() {
            let state: &gix::index::State = &index;
            for entry in state.entries() {
                out.push(bstr_to_path(entry.path(state)));
            }
        }
        out.sort();
        out.dedup();
        Ok(out)
    }
}
fn serialize_manifest(manifest: &DomainManifest) -> Result<Vec<u8>, ContainmentFault> {
    serde_yml::to_string(manifest)
        .map(|body| body.into_bytes())
        .map_err(|err| ContainmentFault::GitFault(format!("manifest serialize: {err}")))
}
/// Detached-signature adapter backed by real `ssh-keygen -Y verify`
/// execution (fail closed). Verification runs against the
/// `.lasagna/allowed_signers` principal list with the `lasagna` signature
/// namespace; the binary is resolved via `which` (zero shell) and bounded by
/// `wait-timeout`. Any failure — `ssh-keygen` missing, an absent or empty
/// allowed-signers file, a missing/empty signature, a timeout, or a non-zero
/// exit — rejects the signature (`SignatureInvalid` / `SignatureRequired`);
/// an unattended agent must never be able to self-approve a signed
/// transition.
#[derive(Debug, Default)]
pub struct DetachedSignerAdapter;
/// Signature namespace for kernel transitions: signatures must be produced
/// with `ssh-keygen -Y sign -n lasagna` to verify here.
const SIGN_NAMESPACE: &str = "lasagna";
/// Ceiling for one `ssh-keygen -Y verify` invocation.
const SIGN_VERIFY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
/// Principal cap: a pathological allowed-signers file must not turn
/// verification into an unbounded spawn loop.
const MAX_SIGNER_PRINCIPALS: usize = 16;
fn signer_principals(allowed_signers: &Path) -> Result<Vec<String>, ContainmentFault> {
    let body = fs::read(allowed_signers).map_err(|err| {
        ContainmentFault::SignatureInvalid(format!(
            "allowed_signers {} unreadable: {err}",
            allowed_signers.display()
        ))
    })?;
    let mut out: Vec<String> = Vec::new();
    for line in String::from_utf8_lossy(&body).lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some(principal) = line.split_whitespace().next() else {
            continue;
        };
        if !out.iter().any(|known| known == principal) {
            out.push(principal.to_string());
        }
        if out.len() >= MAX_SIGNER_PRINCIPALS {
            break;
        }
    }
    if out.is_empty() {
        return Err(ContainmentFault::SignatureInvalid(format!(
            "allowed_signers {} declares no principals",
            allowed_signers.display()
        )));
    }
    Ok(out)
}
impl DetachedSignerAdapter {
    /// Run `ssh-keygen -Y verify -f <allowed_signers> -I <principal> -n
    /// lasagna -s <sig>` with `payload` on stdin, bounded by
    /// `wait-timeout`. Zero shell: the binary comes from `which` and is
    /// executed directly. Returns the verified principal.
    fn verify_one_principal(
        ssh_keygen: &Path,
        allowed_signers: &Path,
        principal: &str,
        sig: &Path,
        payload: &[u8],
    ) -> Result<String, ContainmentFault> {
        use std::io::Write as _;
        use std::process::{Command, Stdio};
        use wait_timeout::ChildExt;
        let mut child = Command::new(ssh_keygen)
            .arg("-Y")
            .arg("verify")
            .arg("-f")
            .arg(allowed_signers)
            .arg("-I")
            .arg(principal)
            .arg("-n")
            .arg(SIGN_NAMESPACE)
            .arg("-s")
            .arg(sig)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|err| {
                ContainmentFault::SignatureInvalid(format!(
                    "ssh-keygen spawn failed: {err}"
                ))
            })?;
        // The payload write may hit EPIPE when ssh-keygen exits early on a
        // bad signature; that still fails closed through the exit status.
        let payload_written = child
            .stdin
            .take()
            .map(|mut stdin| stdin.write_all(payload).is_ok())
            .unwrap_or(false);
        let status = match child.wait_timeout(SIGN_VERIFY_TIMEOUT) {
            Ok(Some(status)) => status,
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(ContainmentFault::SignatureInvalid(format!(
                    "ssh-keygen -Y verify timed out after {}s",
                    SIGN_VERIFY_TIMEOUT.as_secs()
                )));
            }
            Err(err) => {
                return Err(ContainmentFault::SignatureInvalid(format!(
                    "ssh-keygen wait fault: {err}"
                )))
            }
        };
        let _ = child.wait();
        if !status.success() || !payload_written {
            return Err(ContainmentFault::SignatureInvalid(format!(
                "signature {} rejected for principal `{principal}` (exit {:?})",
                sig.display(),
                status.code()
            )));
        }
        Ok(principal.to_string())
    }
}
impl SignerVerifyPort for DetachedSignerAdapter {
    fn verify_signature(
        &self,
        allowed_signers: &Path,
        sig_path: Option<&Path>,
        payload: &[u8],
    ) -> Result<String, ContainmentFault> {
        let Some(sig_path) = sig_path else {
            return Err(ContainmentFault::SignatureRequired(
                "no signature given: pass a detached `--sig <path>` produced by a human signer"
                    .to_string(),
            ));
        };
        let sig = resolve_writable(sig_path);
        let allowed = resolve_writable(allowed_signers);
        let sig_bytes = fs::read(&sig).map_err(|err| {
            ContainmentFault::SignatureInvalid(format!(
                "detached signature {} unreadable: {err}",
                sig.display()
            ))
        })?;
        if sig_bytes.is_empty() {
            return Err(ContainmentFault::SignatureInvalid(format!(
                "detached signature {} is empty",
                sig.display()
            )));
        }
        let principals = signer_principals(&allowed)?;
        let ssh_keygen = which::which("ssh-keygen").map_err(|err| {
            ContainmentFault::SignatureInvalid(format!(
                "ssh-keygen not found on PATH: {err}"
            ))
        })?;
        // One spawn per DISTINCT, VALID principal (duplicates, comments and
        // blank lines are filtered by `signer_principals`; the list is
        // capped at `MAX_SIGNER_PRINCIPALS`). Every rejection reason is
        // aggregated into the final diagnostic — surfacing only the last
        // principal's verdict hid which signers were actually tried
        // (WO Agent 2, signer-loop diagnostics).
        let mut rejections: Vec<String> = Vec::new();
        for principal in &principals {
            match Self::verify_one_principal(
                &ssh_keygen,
                &allowed,
                principal,
                &sig,
                payload,
            ) {
                Ok(verified) => return Ok(verified),
                Err(ContainmentFault::SignatureInvalid(reason)) => {
                    rejections.push(reason);
                }
                Err(other) => return Err(other),
            }
        }
        Err(ContainmentFault::SignatureInvalid(format!(
            "signature {} rejected by all {} allowed signer principal(s): {}",
            sig.display(),
            principals.len(),
            rejections.join("; ")
        )))
    }
    fn write_manifest_atomic(
        &self,
        manifest_path: &Path,
        manifest: &DomainManifest,
    ) -> Result<(), ContainmentFault> {
        SignerVerifyPort::write_manifests_batch(
            self,
            &[(manifest_path.to_path_buf(), manifest.clone())],
        )
    }
    fn write_manifests_batch(
        &self,
        updates: &[(PathBuf, DomainManifest)],
    ) -> Result<(), ContainmentFault> {
        // Staging home for the batch: `.lasagna/tmp/`, never the unit
        // dirs — a tempfile lingering inside a unit pollutes the layer
        // layout (and the snapshot) if a crash lands between create and
        // persist.
        let stage_root = resolve_writable(Path::new(".lasagna/tmp"));
        fs::create_dir_all(&stage_root)
            .map_err(|err| io_fault("manifest stage mkdir", &stage_root, &err))?;
        let mut staged: Vec<(tempfile::NamedTempFile, PathBuf)> = Vec::new();
        // Rollback of an interrupted batch swap: restore the original
        // bytes (or delete net-new files) of every already-persisted
        // target, in order, and REPORT a failed rollback write instead of
        // silently dropping it (the old path was `drop(fs::write(...))`).
        fn rollback_manifests(
            originals: &[(PathBuf, Option<Vec<u8>>)],
            failed_index: usize,
            fault: ContainmentFault,
        ) -> ContainmentFault {
            let mut reported = fault;
            for (done_target, original) in originals.iter().take(failed_index) {
                let restore = match original {
                    Some(bytes) => fs::write(done_target, bytes),
                    None => match fs::remove_file(done_target) {
                        Ok(()) => Ok(()),
                        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
                        Err(err) => Err(err),
                    },
                };
                if let Err(err) = restore {
                    reported = ContainmentFault::GitFault(format!(
                        "manifest rollback of {} failed: {err} (original fault: {reported:?})",
                        done_target.display()
                    ));
                }
            }
            reported
        }
        (|| -> Result<(), ContainmentFault> {
            for (path, manifest) in updates {
                let target = resolve_writable(path);
                let body = serialize_manifest(manifest)?;
                let parent = match target.parent() {
                    Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
                    _ => PathBuf::from("."),
                };
                fs::create_dir_all(&parent)
                    .map_err(|err| io_fault("manifest mkdir", &parent, &err))?;
                let mut tmp = tempfile::NamedTempFile::new_in(&stage_root)
                    .map_err(|err| io_fault("manifest stage", &target, &err))?;
                tmp.write_all(&body)
                    .and_then(|()| tmp.flush())
                    .and_then(|()| tmp.as_file().sync_all())
                    .map_err(|err| io_fault("manifest stage", &target, &err))?;
                staged.push((tmp, target));
            }
            let originals: Vec<(PathBuf, Option<Vec<u8>>)> = staged
                .iter()
                .map(|(_, target)| (target.clone(), fs::read(target).ok()))
                .collect();
            for (idx, (tmp, target)) in staged.into_iter().enumerate() {
                if let Err(err) = tmp.persist(&target) {
                    return Err(rollback_manifests(
                        &originals,
                        idx,
                        io_fault("manifest swap", &target, &err.error),
                    ));
                }
            }
            Ok(())
        })()
    }
}
