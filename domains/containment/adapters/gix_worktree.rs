
// lasagna-ignore: ctx-bpe/token-budget (reason: gix oracle breadth; split lock/restore/quarantine adapters at P4, until: P4, approved_by: p3-boot-slice)
use std::fs;
use std::io::{IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use wait_timeout::ChildExt;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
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
    ContainmentFault, DirtyState, SignerVerifyPort, WorktreePort, REPO_MAP_STAMP_REL,
};
const SIGN_NAMESPACE: &str = "lasagna";
const VERIFY_TIMEOUT_MS: u64 = 10_000;
const SIGN_TIMEOUT_MS: u64 = 30_000;
const MAX_AGENT_KEYS: usize = 8;
const MAX_CHILD_OUTPUT_BYTES: usize = 1 << 20;
const GIT_TIMEOUT_MS: u64 = 120_000;
static HELD_TRANSITION_LOCK: std::sync::Mutex<Option<(PathBuf, fs::File)>> =
    std::sync::Mutex::new(None);
const MAX_SWEEP_TREE_DEPTH: usize = 16;
const MAX_SWEEP_FILES: usize = 10_000;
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
struct ProcOutcome {
    success: bool,
    stdout: Vec<u8>,
}
fn read_capped(mut reader: impl Read) -> Vec<u8> {
    let mut out = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if out.len() + n > MAX_CHILD_OUTPUT_BYTES {
                    break;
                }
                out.extend_from_slice(&chunk[..n]);
            }
            Err(_) => break,
        }
    }
    out
}
fn run_bounded(
    command: &mut Command,
    stdin_payload: Option<&[u8]>,
    timeout_ms: u64,
) -> Result<ProcOutcome, ContainmentFault> {
    let program = command.get_program().to_string_lossy().into_owned();
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|err| {
        let detail = if err.kind() == std::io::ErrorKind::NotFound {
            format!("`{program}` not found on PATH")
        } else {
            format!("`{program}` spawn failed: {err}")
        };
        ContainmentFault::GitFault(detail)
    })?;
    if let Some(payload) = stdin_payload {
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(payload)
                .and_then(|()| stdin.flush())
                .map_err(|err| ContainmentFault::GitFault(format!("`{program}` stdin: {err}")))?;
        }
    }
    drop(child.stdin.take());
    let status = match child.wait_timeout(Duration::from_millis(timeout_ms)) {
        Ok(Some(status)) => status,
        Ok(None) => {
            drop(child.kill());
            drop(child.wait());
            return Err(ContainmentFault::GitFault(format!(
                "`{program}` exceeded {timeout_ms}ms and was killed"
            )));
        }
        Err(err) => {
            return Err(ContainmentFault::GitFault(format!("`{program}` wait: {err}")));
        }
    };
    let stdout_pipe: Box<dyn Read> = match child.stdout.take() {
        Some(pipe) => Box::new(pipe),
        None => Box::new(std::io::empty()),
    };
    let stdout = read_capped(stdout_pipe);
    let stderr_pipe: Box<dyn Read> = match child.stderr.take() {
        Some(pipe) => Box::new(pipe),
        None => Box::new(std::io::empty()),
    };
    let _stderr = read_capped(stderr_pipe);
    Ok(ProcOutcome { success: status.success(), stdout })
}
fn run_git(root: &Path, args: &[&str], context: &str) -> Result<String, ContainmentFault> {
    let mut command = Command::new("git");
    command.current_dir(root).args(args);
    match run_bounded(&mut command, None, GIT_TIMEOUT_MS) {
        Ok(outcome) if outcome.success => {
            Ok(String::from_utf8_lossy(&outcome.stdout).into_owned())
        }
        Ok(_) => Err(ContainmentFault::GitFault(format!(
            "git {context} exited non-zero for `{}`",
            rel_display(root)
        ))),
        Err(fault) => Err(ContainmentFault::GitFault(format!(
            "git {context}: {fault:?}"
        ))),
    }
}
fn rel_display(root: &Path) -> String {
    root.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| root.display().to_string())
}
fn is_content_dirty<T, U>(status: &EntryStatus<T, U>) -> bool {
    !matches!(status, EntryStatus::NeedsUpdate(_))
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
fn inject_fence(
    existing: Option<&str>,
    fence_body: &str,
    fence_begin: &str,
    fence_end: &str,
) -> String {
    let fenced_block = format!("{fence_begin}\n{fence_body}\n{fence_end}\n");
    match existing {
        None => fenced_block,
        Some(content) => match (content.find(fence_begin), content.find(fence_end)) {
            (Some(begin), Some(end)) if end > begin => {
                let mut merged = String::with_capacity(content.len() + fenced_block.len());
                merged.push_str(&content[..begin]);
                merged.push_str(&fenced_block);
                merged.push_str(&content[end + fence_end.len()..]);
                merged
            }
            _ => {
                let mut merged = String::with_capacity(content.len() + fenced_block.len() + 1);
                merged.push_str(content);
                if !merged.ends_with('\n') {
                    merged.push('\n');
                }
                merged.push('\n');
                merged.push_str(&fenced_block);
                merged
            }
        },
    }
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
    Ok(())
}
fn prune_index_entries(root: &Path, rels: &[PathBuf]) -> Result<(), ContainmentFault> {
    if rels.is_empty() {
        return Ok(());
    }
    let mut paths: Vec<String> = Vec::with_capacity(rels.len());
    for rel in rels {
        let path = rel.to_str().ok_or_else(|| {
            ContainmentFault::GitFault(format!("non-utf8 zombie path {}", rel.display()))
        })?;
        paths.push(path.to_string());
    }
    for chunk in paths.chunks(64) {
        let mut args: Vec<&str> = vec!["rm", "--cached", "--ignore-unmatch", "--"];
        args.extend(chunk.iter().map(String::as_str));
        run_git(root, &args, "prune zombie index entries")?;
    }
    Ok(())
}
fn unlink_zombie_file(root: &Path, rel: &Path, base: &Path) -> Result<(), ContainmentFault> {
    let disk = root.join(rel);
    if let Err(err) = fs::remove_file(&disk) {
        if err.kind() != std::io::ErrorKind::NotFound {
            return Err(io_fault("zombie delete", &disk, &err));
        }
    }
    let mut current = rel.parent();
    while let Some(dir) = current {
        if dir.as_os_str().is_empty() || dir == base || !path_starts_with_os(dir, base) {
            return Ok(());
        }
        let disk_dir = root.join(dir);
        match fs::read_dir(&disk_dir) {
            Ok(mut reader) => {
                if reader.next().is_some() {
                    return Ok(());
                }
                let _ = fs::remove_dir(&disk_dir);
            }
            Err(_) => return Ok(()),
        }
        current = dir.parent();
    }
    Ok(())
}
fn purge_post_anchor_files(
    repo: &gix::Repository,
    root: &Path,
    anchor_tree: &gix::Tree<'_>,
    rel: &Path,
    exclude: &Path,
) -> Result<(), ContainmentFault> {
    let head_tree = repo
        .head_tree()
        .map_err(|err| git_fault("HEAD tree", err))?;
    let changes = repo
        .diff_tree_to_tree(Some(anchor_tree), Some(&head_tree), None)
        .map_err(|err| git_fault("anchor to HEAD tree diff", err))?;
    let mut zombies: Vec<PathBuf> = Vec::new();
    for change in &changes {
        let location = match change {
            ChangeDetached::Addition { location, .. } => location,
            ChangeDetached::Rewrite { location, .. } => location,
            _ => continue,
        };
        if location.is_empty() {
            continue;
        }
        let zombie = normalize_lexical(&bstr_to_path(location.as_bstr()));
        if zombie == normalize_lexical(exclude) {
            continue;
        }
        if path_starts_with_os(&zombie, rel) && !zombies.contains(&zombie) {
            zombies.push(zombie);
        }
    }
    for zombie in &zombies {
        unlink_zombie_file(root, zombie, rel)?;
    }
    prune_index_entries(root, &zombies)?;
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
        let mut held = HELD_TRANSITION_LOCK
            .lock()
            .map_err(|_| ContainmentFault::LockBusy)?;
        if let Some((held_path, file)) = held.as_ref() {
            if held_path == &target {
                let _ = file;
                return Ok(());
            }
        }
        // OS-kernel lock on every platform (`std::fs::File::try_lock` is
        // `flock(LOCK_EX|LOCK_NB)` on Unix and `LockFileEx` on Windows): the
        // kernel releases it when the process dies, so a `panic = "abort"`
        // crash can never wedge `.lasagna/.lock` the way the old
        // `create_new(true)` fallback did. The `File` stays in
        // `HELD_TRANSITION_LOCK` for the whole hold so the lock is not
        // dropped (and the file unlinked) while still held.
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
        *held = Some((target, file));
        Ok(())
    }
    fn release_lock(&self, lock_path: &Path) -> Result<(), ContainmentFault> {
        let target = resolve_writable(lock_path);
        let mut held = HELD_TRANSITION_LOCK
            .lock()
            .map_err(|_| ContainmentFault::LockBusy)?;
        match held.take() {
            Some((held_path, file)) => {
                let _ = file.set_len(0);
                drop(file);
                if held_path == target {
                    let _ = fs::remove_file(&target);
                }
                Ok(())
            }
            None => match fs::remove_file(&target) {
                Ok(()) => Ok(()),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(err) => Err(io_fault("lock release", &target, &err)),
            },
        }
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
    fn is_clean(&self, root: &Path) -> Result<bool, ContainmentFault> {
        let repo = open_repo(root)?;
        Ok(collect_dirty(&repo, false)?.0.is_empty())
    }
    fn hash_diff(&self, root: &Path, anchor_sha: &str) -> Result<[u8; 32], ContainmentFault> {
        let repo = open_repo(root)?;
        let anchor_tree = anchor_tree(&repo, anchor_sha)?;
        let head_tree = repo
            .head_tree()
            .map_err(|err| git_fault("HEAD tree", err))?;
        let head_sha = repo
            .head_commit()
            .map_err(|err| git_fault("HEAD resolve", err))?
            .id()
            .to_hex()
            .to_string();
        let mut changed = collect_dirty(&repo, true)?.0;
        let tree_changes = repo
            .diff_tree_to_tree(Some(&anchor_tree), Some(&head_tree), None)
            .map_err(|err| git_fault("tree diff", err))?;
        for change in &tree_changes {
            match change {
                ChangeDetached::Addition { location, .. }
                | ChangeDetached::Deletion { location, .. }
                | ChangeDetached::Modification { location, .. } => {
                    if !location.is_empty() {
                        changed.push(bstr_to_path(location.as_bstr()));
                    }
                }
                ChangeDetached::Rewrite { source_location, location, .. } => {
                    if !source_location.is_empty() {
                        changed.push(bstr_to_path(source_location.as_bstr()));
                    }
                    if !location.is_empty() {
                        changed.push(bstr_to_path(location.as_bstr()));
                    }
                }
            }
        }
        changed.sort();
        changed.dedup();
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"lasagna-hash-diff-v1\n");
        hasher.update(format!("anchor: {anchor_sha}\nhead: {head_sha}\n").as_bytes());
        for rel in &changed {
            hasher.update(rel.to_string_lossy().as_bytes());
            hasher.update(b"\n");
            let abs = root.join(rel);
            match fs::metadata(&abs) {
                Ok(meta) if meta.is_file() => {
                    let file_hash = blake3_file(&abs)?;
                    hasher.update(kernel_ir_hex(&file_hash).as_bytes());
                    hasher.update(b"\n");
                }
                Ok(_) => {
                    hasher.update(b"<dir>\n");
                }
                Err(_) => {
                    hasher.update(b"<absent>\n");
                }
            }
        }
        Ok(*hasher.finalize().as_bytes())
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
    fn checkout_restore(
        &self,
        root: &Path,
        anchor_sha: &str,
        unit_root: &Path,
    ) -> Result<(), ContainmentFault> {
        let repo = open_repo(root)?;
        let anchor_tree = anchor_tree(&repo, anchor_sha)?;
        let rel = normalize_lexical(unit_root);
        if rel == Path::new(".") {
            return Ok(());
        }
        // `manifest.yaml` is excluded from every step of the restore: the
        // transition rewrites it via `write_manifests_batch` after the
        // checkout, so an interrupted restore must never revert it to the
        // old anchor (or delete it as a post-anchor zombie).
        let manifest_rel = rel.join("manifest.yaml");
        let manifest_exclude = format!(":!{}", manifest_rel.to_string_lossy());
        purge_post_anchor_files(&repo, root, &anchor_tree, &rel, &manifest_rel)?;
        let entry = anchor_tree
            .lookup_entry_by_path(&rel)
            .map_err(|err| git_fault("anchor tree lookup", err))?;
        if entry.is_none() {
            return Ok(());
        }
        let rel_str = rel
            .to_str()
            .ok_or_else(|| {
                ContainmentFault::GitFault(format!("non-utf8 unit path {}", rel.display()))
            })?
            .trim_start_matches("./")
            .to_string();
        run_git(
            root,
            &["checkout", "-f", anchor_sha, "--", &rel_str, &manifest_exclude],
            "restore anchor tree",
        )?;
        let added = run_git(
            root,
            &[
                "diff",
                "--name-only",
                "--no-renames",
                "--diff-filter=A",
                "-z",
                anchor_sha,
                "HEAD",
                "--",
                &rel_str,
            ],
            "list post-anchor additions",
        )?;
        let additions: Vec<&str> = added
            .split('\0')
            .filter(|name| !name.is_empty())
            .filter(|name| normalize_lexical(Path::new(name)) != manifest_rel)
            .collect();
        for chunk in additions.chunks(64) {
            let mut args: Vec<&str> = vec!["rm", "-f", "--ignore-unmatch", "--"];
            args.extend(chunk.iter().copied());
            run_git(root, &args, "prune post-anchor additions")?;
        }
        // `clean -fd` (not -fdx): .gitignore'd build artifacts inside the unit
        // root belong to the developer's workspace and must survive a
        // `demote --restore`; only untracked non-ignored leftovers are purged.
        run_git(root, &["clean", "-fd", "--", &rel_str, &manifest_exclude], "prune untracked leftovers")?;
        Ok(())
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
        // Adapters own all FS I/O: bounded read of a working-tree control file.
        const MAX_CONTROL_BYTES: u64 = 4 * 1024 * 1024;
        let file = std::fs::File::open(root.join(path)).map_err(|err| {
            ContainmentFault::GitFault(format!("worktree read {}: {err}", path.display()))
        })?;
        let len = file
            .metadata()
            .map_err(|err| {
                ContainmentFault::GitFault(format!("worktree stat {}: {err}", path.display()))
            })?
            .len();
        if len > MAX_CONTROL_BYTES {
            return Err(ContainmentFault::GitFault(format!(
                "{} exceeds the {} MiB control-file ceiling",
                path.display(),
                MAX_CONTROL_BYTES / (1024 * 1024)
            )));
        }
        use std::io::Read;
        let mut bytes = Vec::with_capacity(len as usize);
        file.take(MAX_CONTROL_BYTES)
            .read_to_end(&mut bytes)
            .map_err(|err| {
                ContainmentFault::GitFault(format!("worktree read {}: {err}", path.display()))
            })?;
        Ok(bytes)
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


    fn sync_harnesses_batch(
        &self,
        updates: &[(PathBuf, String)],
        fence_begin: &str,
        fence_end: &str,
    ) -> Result<(), ContainmentFault> {
        for (path, fence_body) in updates {
            let target = resolve_writable(path);
            let existing = match fs::read_to_string(&target) {
                Ok(content) => Some(content),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
                Err(err) => return Err(io_fault("harness read", &target, &err)),
            };
            let merged = inject_fence(existing.as_deref(), fence_body, fence_begin, fence_end);
            atomic_write(&target, merged.as_bytes())
                .map_err(|err| io_fault("harness write", &target, &err))?;
        }
        Ok(())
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
fn parse_allowed_principals(signers: &str) -> Vec<String> {
    let mut principals: Vec<String> = Vec::new();
    for line in signers.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some(first_field) = line.split_whitespace().next() else {
            continue;
        };
        for principal in first_field.split(',') {
            let principal = principal.trim();
            if !principal.is_empty() && !principals.iter().any(|known| known == principal) {
                principals.push(principal.to_string());
            }
        }
    }
    principals
}
fn ssh_keygen_program() -> PathBuf {
    resolve_ssh_program("ssh-keygen", "ssh-keygen.exe")
}
fn ssh_add_program() -> PathBuf {
    resolve_ssh_program("ssh-add", "ssh-add.exe")
}
fn resolve_ssh_program(unix_name: &str, windows_name: &str) -> PathBuf {
    const WINDOWS_SYSTEM_SSH: &str = "C:\\Windows\\System32\\OpenSSH";
    if cfg!(windows) {
        let system = Path::new(WINDOWS_SYSTEM_SSH).join(windows_name);
        if system.is_file() {
            return system;
        }
    }
    if let Ok(found) = which::which(unix_name) {
        return found;
    }
    for prefix in ["/usr/bin", "/bin", "/usr/local/bin", "/opt/homebrew/bin"] {
        let candidate = Path::new(prefix).join(unix_name);
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from(unix_name)
}
fn verify_detached(
    signers_path: &Path,
    sig_path: &Path,
    payload: &[u8],
    principals: &[String],
) -> Result<String, ContainmentFault> {
    for principal in principals {
        let mut command = Command::new(ssh_keygen_program());
        command
            .arg("-Y")
            .arg("verify")
            .arg("-f")
            .arg(signers_path)
            .arg("-I")
            .arg(principal)
            .arg("-n")
            .arg(SIGN_NAMESPACE)
            .arg("-s")
            .arg(sig_path);
        match run_bounded(&mut command, Some(payload), VERIFY_TIMEOUT_MS) {
            Ok(outcome) if outcome.success => return Ok(principal.clone()),
            Ok(_) => continue,
            Err(fault) => return Err(fault),
        }
    }
    Err(ContainmentFault::SignatureInvalid(format!(
        "detached signature {} rejected by {} (namespace `{SIGN_NAMESPACE}`): signing key not authorized",
        sig_path.display(),
        signers_path.display()
    )))
}

fn sign_via_agent_then_verify(
    signers_path: &Path,
    payload: &[u8],
    principals: &[String],
) -> Result<String, ContainmentFault> {
    // Unattended `ssh-agent` auto-signing is denied by default: an
    // autonomous agent must never be able to self-approve a P1/P4
    // transition by silently signing with whatever key the agent holds.
    // Opt in explicitly, per invocation, either interactively (a human at a
    // terminal) or with `LASAGNA_ALLOW_AGENT_SIGN=1` in the environment.
    // Otherwise pass a detached `--sig <path>` produced by a human signer.
    let interactive = std::io::stdin().is_terminal();
    let env_opt_in = std::env::var("LASAGNA_ALLOW_AGENT_SIGN")
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    if !interactive && !env_opt_in {
        return Err(ContainmentFault::SignatureRequired(
            "unattended ssh-agent signing is disabled: run interactively, set \
             LASAGNA_ALLOW_AGENT_SIGN=1, or pass a detached `--sig <path>` \
             produced by a human signer"
                .to_string(),
        ));
    }
    let mut list = Command::new(ssh_add_program());
    list.arg("-L");
    let listing = match run_bounded(&mut list, None, VERIFY_TIMEOUT_MS) {
        Ok(outcome) => outcome,
        Err(ContainmentFault::GitFault(detail)) => {
            return Err(ContainmentFault::SignatureRequired(format!(
                "ssh-agent unavailable for `--sign` ({detail}); pass a detached `--sig <path>` instead"
            )));
        }
        Err(fault) => return Err(fault),
    };
    if !listing.success {
        return Err(ContainmentFault::SignatureRequired(
            "no ssh-agent keys available (`ssh-add -L` failed); pass a detached `--sig <path>` instead"
                .to_string(),
        ));
    }
    let keys: Vec<&str> = std::str::from_utf8(&listing.stdout)
        .map(|text| text.lines().filter(|line| !line.trim().is_empty()).collect())
        .unwrap_or_default();
    let keys: Vec<&str> = keys.into_iter().take(MAX_AGENT_KEYS).collect();
    if keys.is_empty() {
        return Err(ContainmentFault::SignatureRequired(
            "ssh-agent reported no keys; pass a detached `--sig <path>` instead".to_string(),
        ));
    }
    let staging = tempfile::TempDir::new()
        .map_err(|err| io_fault("sign scratch mkdir", std::env::temp_dir().as_path(), &err))?;
    let scratch = staging.path();
    for key in keys {
        let key_path = scratch.join("agent.pub");
        let payload_path = scratch.join("payload");
        let mut key_line = String::from(key);
        key_line.push('\n');
        if let Err(fault) = write_staging(&key_path, key_line.as_bytes())
            .and_then(|()| write_staging(&payload_path, payload))
        {
            return Err(fault);
        }
        let mut command = Command::new(ssh_keygen_program());
        command
            .arg("-Y")
            .arg("sign")
            .arg("-n")
            .arg(SIGN_NAMESPACE)
            .arg("-f")
            .arg(&key_path)
            .arg("-U")
            .arg(&payload_path);
        let signed = run_bounded(&mut command, None, SIGN_TIMEOUT_MS);
        if let Ok(outcome) = signed {
            if outcome.success {
                let sig_path = scratch.join("payload.sig");
                if let Ok(principal) = verify_detached(signers_path, &sig_path, payload, principals) {
                    drop(staging);
                    return Ok(principal);
                }
            }
        }
    }
    Err(ContainmentFault::SignatureInvalid(format!(
        "no ssh-agent key produced a signature matching {} (namespace `{SIGN_NAMESPACE}`)",
        signers_path.display()
    )))
}

fn write_staging(path: &Path, bytes: &[u8]) -> Result<(), ContainmentFault> {
    fs::write(path, bytes).map_err(|err| io_fault("sign scratch write", path, &err))
}


fn serialize_manifest(manifest: &DomainManifest) -> Result<Vec<u8>, ContainmentFault> {
    serde_yml::to_string(manifest)
        .map(|body| body.into_bytes())
        .map_err(|err| ContainmentFault::GitFault(format!("manifest serialize: {err}")))
}
#[derive(Debug, Default)]
pub struct SshSignerAdapter;
impl SignerVerifyPort for SshSignerAdapter {
    fn verify_signature(
        &self,
        allowed_signers: &Path,
        sig_path: Option<&Path>,
        payload: &[u8],
    ) -> Result<String, ContainmentFault> {
        let signers_path = resolve_writable(allowed_signers);
        let signers = fs::read_to_string(&signers_path).map_err(|err| {
            ContainmentFault::SignatureInvalid(format!(
                "allowed_signers unreadable at {}: {err}",
                signers_path.display()
            ))
        })?;
        let principals = parse_allowed_principals(&signers);
        if principals.is_empty() {
            return Err(ContainmentFault::SignatureInvalid(format!(
                "allowed_signers at {} contains no principal entries",
                signers_path.display()
            )));
        }
        match sig_path {
            Some(sig_path) => {
                verify_detached(&signers_path, &resolve_writable(sig_path), payload, &principals)
            }
            None => sign_via_agent_then_verify(&signers_path, payload, &principals),
        }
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
        let mut staged: Vec<(tempfile::NamedTempFile, PathBuf)> = Vec::new();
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
                let mut tmp = tempfile::NamedTempFile::new_in(&parent)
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
                    for (done_target, original) in originals.iter().take(idx) {
                        if let Some(bytes) = original {
                            drop(fs::write(done_target, bytes));
                        }
                    }
                    return Err(io_fault("manifest swap", &target, &err.error));
                }
            }
            Ok(())
        })()
    }
}
