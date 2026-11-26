
// lasagna-ignore: ctx-bpe/token-budget (reason: gix oracle breadth; split lock/restore/quarantine adapters at P4, until: P4, approved_by: p3-boot-slice)
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use gix::bstr::{ByteSlice, BStr};
use gix::object::tree::diff::ChangeDetached;
use gix::status::index_worktree::iter::Item as StatusItem;
use gix::status::plumbing::index_as_worktree::EntryStatus;
use kernel_ir::idl::audit::{QuarantineEntry, QuarantineManifest};
use kernel_ir::idl::module_ir::hex_encode as kernel_ir_hex;
use kernel_ir::idl::workspace::DomainManifest;
use crate::core::quarantine::classify_quarantine_reason;
use crate::core::scope_guard::{normalize_lexical, path_starts_with_os};
use crate::ports::git_containment::{ContainmentFault, DirtyState, SignerVerifyPort, WorktreePort};
const SIGN_NAMESPACE: &str = "lasagna";
const VERIFY_TIMEOUT_MS: u64 = 10_000;
const SIGN_TIMEOUT_MS: u64 = 30_000;
const MAX_AGENT_KEYS: usize = 8;
const MAX_CHILD_OUTPUT_BYTES: usize = 1 << 20;
const SYNC_FENCE_BEGIN: &str = "<!-- lasagna:begin -->";

const SYNC_FENCE_END: &str = "<!-- lasagna:end -->";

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


fn unique_suffix() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_nanos())
        .unwrap_or(0);
    format!("{}-{}", std::process::id(), nanos)
}

fn rename_with_backoff(tmp: &Path, path: &Path) -> std::io::Result<()> {
    const MAX_RETRIES: u32 = 6;
    const BASE_DELAY_MS: u64 = 1;
    let mut attempt: u32 = 0;
    loop {
        match std::fs::rename(tmp, path) {
            Ok(()) => return Ok(()),
            Err(err) if attempt < MAX_RETRIES && rename_retryable(&err) => {
                let delay_ms = BASE_DELAY_MS << attempt;
                std::thread::sleep(std::time::Duration::from_millis(delay_ms));
                attempt += 1;
            }
            Err(err) => return Err(err),
        }
    }
}

fn rename_retryable(err: &std::io::Error) -> bool {
    if cfg!(windows) {
        matches!(err.raw_os_error(), Some(5) | Some(32))
            || err.kind() == std::io::ErrorKind::PermissionDenied
    } else {
        false
    }
}


fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    fs::create_dir_all(&parent)?;
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = parent.join(format!(".{file_name}.{}.tmp", unique_suffix()));
    let result = (|| -> std::io::Result<()> {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        rename_with_backoff(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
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
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(ContainmentFault::GitFault(format!(
                        "`{program}` exceeded {timeout_ms}ms and was killed"
                    )));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(err) => {
                return Err(ContainmentFault::GitFault(format!("`{program}` wait: {err}")));
            }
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
fn write_blob_file(repo: &gix::Repository, oid: &gix::hash::oid, disk: &Path, mode: gix::objs::tree::EntryMode) -> Result<(), ContainmentFault> {
    let object = repo
        .find_object(oid.to_owned())
        .map_err(|err| git_fault("blob read", err))?;
    if object.kind != gix::objs::Kind::Blob {
        return Ok(());
    }
    fs::write(disk, &object.data).map_err(|err| io_fault("checkout write", disk, &err))?;
    #[cfg(unix)]
    if mode.is_executable() {
        use std::os::unix::fs::PermissionsExt;
        let permissions = fs::Permissions::from_mode(0o755);
        let _ = fs::set_permissions(disk, permissions);
    }
    #[cfg(not(unix))]
    let _ = mode;
    Ok(())
}
#[cfg(unix)]
fn write_symlink(repo: &gix::Repository, oid: &gix::hash::oid, disk: &Path) -> Result<(), ContainmentFault> {
    let object = repo
        .find_object(oid.to_owned())
        .map_err(|err| git_fault("symlink read", err))?;
    use std::os::unix::ffi::OsStrExt;
    let target = std::ffi::OsStr::from_bytes(&object.data);
    if disk.symlink_metadata().is_ok() {
        if let Err(err) = fs::remove_file(disk) {
            if err.kind() != std::io::ErrorKind::NotFound {
                return Err(io_fault("symlink clear", disk, &err));
            }
        }
    }
    std::os::unix::fs::symlink(target, disk).map_err(|err| io_fault("symlink create", disk, &err))
}
#[cfg(not(unix))]
fn write_symlink(_repo: &gix::Repository, _oid: &gix::hash::oid, _disk: &Path) -> Result<(), ContainmentFault> {
    Ok(())
}
struct RestoredEntry {
    rel: PathBuf,
    oid: gix::ObjectId,
    mode: gix::index::entry::Mode,
}
fn index_mode_of(mode: &gix::object::tree::EntryMode) -> gix::index::entry::Mode {
    if mode.is_link() {
        gix::index::entry::Mode::SYMLINK
    } else if mode.is_executable() {
        gix::index::entry::Mode::FILE_EXECUTABLE
    } else {
        gix::index::entry::Mode::FILE
    }
}
fn anchor_tree_paths(
    repo: &gix::Repository,
    tree: &gix::Tree<'_>,
    rel_dir: &Path,
    out: &mut Vec<PathBuf>,
    depth: usize,
) -> Result<(), ContainmentFault> {
    if depth > MAX_SWEEP_TREE_DEPTH {
        return Err(ContainmentFault::GitFault(format!(
            "anchor tree deeper than {MAX_SWEEP_TREE_DEPTH} levels at {}",
            rel_dir.display()
        )));
    }
    let tree_ref = tree
        .decode()
        .map_err(|err| git_fault("tree decode", err))?;
    for entry in tree_ref.entries {
        let name = bstr_to_path(entry.filename);
        let child_rel = rel_dir.join(&name);
        if entry.mode.is_tree() {
            let subtree = repo
                .find_tree(entry.oid.to_owned())
                .map_err(|err| git_fault("anchor subtree read", err))?;
            anchor_tree_paths(repo, &subtree, &child_rel, out, depth + 1)?;
        } else if entry.mode.is_commit() {
        } else {
            out.push(child_rel);
        }
    }
    Ok(())
}
fn prune_post_anchor_leftovers(
    disk_dir: &Path,
    anchor_paths: &[PathBuf],
    rel_dir: &Path,
    removed: &mut Vec<PathBuf>,
    depth: usize,
) -> Result<(), ContainmentFault> {
    if depth > MAX_SWEEP_TREE_DEPTH {
        return Err(ContainmentFault::GitFault(format!(
            "post-anchor sweep deeper than {MAX_SWEEP_TREE_DEPTH} levels at {}",
            disk_dir.display()
        )));
    }
    let entries = match fs::read_dir(disk_dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(io_fault("post-anchor readdir", disk_dir, &err)),
    };
    for entry in entries {
        let entry = entry.map_err(|err| io_fault("post-anchor entry", disk_dir, &err))?;
        let name = entry.file_name();
        let child = disk_dir.join(&name);
        let child_rel = rel_dir.join(&name);
        let meta = match entry.metadata() {
            Ok(meta) => meta,
            Err(_) => continue,
        };
        if meta.is_dir() {
            prune_post_anchor_leftovers(&child, anchor_paths, &child_rel, removed, depth + 1)?;
        } else if !anchor_paths.contains(&child_rel) {
            fs::remove_file(&child).map_err(|err| io_fault("post-anchor remove", &child, &err))?;
            removed.push(child_rel);
        }
    }
    Ok(())
}
fn write_tree_to_worktree(
    repo: &gix::Repository,
    tree: &gix::Tree<'_>,
    disk_dir: &Path,
    rel_dir: &Path,
    restored: &mut Vec<RestoredEntry>,
    depth: usize,
) -> Result<(), ContainmentFault> {
    if depth > MAX_SWEEP_TREE_DEPTH {
        return Err(ContainmentFault::GitFault(format!(
            "checkout tree deeper than {MAX_SWEEP_TREE_DEPTH} levels at {}",
            disk_dir.display()
        )));
    }
    let tree_ref = tree
        .decode()
        .map_err(|err| git_fault("tree decode", err))?;
    for entry in tree_ref.entries {
        let name = bstr_to_path(entry.filename);
        let child = disk_dir.join(&name);
        let child_rel = rel_dir.join(&name);
        if entry.mode.is_tree() {
            fs::create_dir_all(&child).map_err(|err| io_fault("checkout mkdir", &child, &err))?;
            let subtree = repo
                .find_tree(entry.oid.to_owned())
                .map_err(|err| git_fault("subtree read", err))?;
            write_tree_to_worktree(repo, &subtree, &child, &child_rel, restored, depth + 1)?;
        } else if entry.mode.is_commit() {
        } else if entry.mode.is_link() {
            write_symlink(repo, entry.oid, &child)?;
            restored.push(RestoredEntry { rel: child_rel, oid: entry.oid.to_owned(), mode: index_mode_of(&entry.mode) });
        } else {
            write_blob_file(repo, entry.oid, &child, entry.mode)?;
            restored.push(RestoredEntry { rel: child_rel, oid: entry.oid.to_owned(), mode: index_mode_of(&entry.mode) });
        }
    }
    Ok(())
}
fn sync_index_to_worktree(
    repo: &gix::Repository,
    restored: &[RestoredEntry],
) -> Result<(), ContainmentFault> {
    if restored.is_empty() {
        return Ok(());
    }
    let workdir = repo
        .work_dir()
        .ok_or_else(|| ContainmentFault::GitFault("worktree dir unavailable".into()))?
        .to_path_buf();
    let snapshot = repo
        .index_or_empty()
        .map_err(|err| git_fault("index open", err))?;
    let mut index: gix::index::File = (**snapshot).clone();
    for entry in restored {
        let rel_bstr = gix::bstr::ByteSlice::as_bstr(entry.rel.as_os_str().as_encoded_bytes());
        let disk = workdir.join(&entry.rel);
        let stat = worktree_stat(&disk)?;
        match index.entry_index_by_path_and_stage(
            rel_bstr,
            gix::index::entry::Stage::Unconflicted,
        ) {
            Some(position) => {
                let slot = &mut index.entries_mut()[position];
                slot.id = entry.oid;
                slot.mode = entry.mode;
                slot.stat = stat;
            }
            None => {
                index.dangerously_push_entry(
                    stat,
                    entry.oid,
                    gix::index::entry::Flags::empty(),
                    entry.mode,
                    rel_bstr,
                );
            }
        }
    }
    index.sort_entries();
    index
        .write(gix::index::write::Options {
            extensions: gix::index::write::Extensions::None,
            skip_hash: false,
        })
        .map_err(|err| git_fault("index write", err))?;
    Ok(())
}
fn sync_index_removals(
    repo: &gix::Repository,
    gone: &[PathBuf],
) -> Result<(), ContainmentFault> {
    let snapshot = repo
        .index_or_empty()
        .map_err(|err| git_fault("index open", err))?;
    let mut index: gix::index::File = (**snapshot).clone();
    let gone_bstrs: Vec<gix::bstr::BString> = gone
        .iter()
        .map(|rel| {
            gix::bstr::BString::from(rel.as_os_str().as_encoded_bytes().to_vec())
        })
        .collect();
    index.remove_entries(|_position, path, _entry| {
        gone_bstrs.iter().any(|gone| gone.as_bstr() == path)
    });
    index
        .write(gix::index::write::Options {
            extensions: gix::index::write::Extensions::None,
            skip_hash: false,
        })
        .map_err(|err| git_fault("index write", err))?;
    Ok(())
}
fn worktree_stat(disk: &Path) -> Result<gix::index::entry::Stat, ContainmentFault> {
    let metadata = fs::metadata(disk)
        .map_err(|err| io_fault("restored stat", disk, &err))?;
    let (secs, nsecs) = metadata
        .modified()
        .ok()
        .and_then(|stamp| stamp.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| (duration.as_secs() as u32, duration.subsec_nanos()))
        .unwrap_or((0, 0));
    let time = gix::index::entry::stat::Time { secs, nsecs };
    Ok(gix::index::entry::Stat {
        mtime: time,
        ctime: time,
        dev: 0,
        ino: 0,
        uid: 0,
        gid: 0,
        size: metadata.len() as u32,
    })
}
fn inject_fence(existing: Option<&str>, fence_body: &str) -> String {
    let fenced_block = format!("{SYNC_FENCE_BEGIN}\n{fence_body}\n{SYNC_FENCE_END}\n");
    match existing {
        None => fenced_block,
        Some(content) => match (content.find(SYNC_FENCE_BEGIN), content.find(SYNC_FENCE_END)) {
            (Some(begin), Some(end)) if end > begin => {
                let mut merged = String::with_capacity(content.len() + fenced_block.len());
                merged.push_str(&content[..begin]);
                merged.push_str(&fenced_block);
                merged.push_str(&content[end + SYNC_FENCE_END.len()..]);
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
    entries: &mut Vec<QuarantineEntry>,
) -> Result<(), ContainmentFault> {
    let src = root.join(rel);
    let metadata = match fs::symlink_metadata(&src) {
        Ok(metadata) => metadata,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(io_fault("quarantine stat", &src, &err)),
    };
    if metadata.is_dir() {
        quarantine_tree(&src, rel, quarantine_root, entries, 0)?;
    } else {
        quarantine_file(&src, rel, quarantine_root, entries)?;
    }
    Ok(())
}
fn quarantine_file(
    src: &Path,
    rel: &Path,
    quarantine_root: &Path,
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
        reason: classify_quarantine_reason(rel).to_string(),
    });
    Ok(())
}
fn quarantine_tree(
    src_dir: &Path,
    rel_dir: &Path,
    quarantine_root: &Path,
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
            quarantine_tree(&child, &child_rel, quarantine_root, entries, depth + 1)?;
        } else {
            quarantine_file(&child, &child_rel, quarantine_root, entries)?;
        }
    }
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
        #[cfg(unix)]
        {
            let file = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .open(&target)
                .map_err(|err| io_fault("lock open", &target, &err))?;
            use std::os::fd::AsRawFd;
            let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
            if rc != 0 {
                return Err(ContainmentFault::LockBusy);
            }
            let _ = file.set_len(0);
            let _ = (&file).write_all(std::process::id().to_string().as_bytes());
            *held = Some((target, file));
            Ok(())
        }
        #[cfg(not(unix))]
        {
            match fs::OpenOptions::new().write(true).create_new(true).open(&target) {
                Ok(mut file) => {
                    let pid = std::process::id().to_string();
                    file.write_all(pid.as_bytes())
                        .and_then(|()| file.sync_all())
                        .map_err(|err| io_fault("lock stamp", &target, &err))?;
                    *held = Some((target, file));
                    Ok(())
                }
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                    Err(ContainmentFault::LockBusy)
                }
                Err(err) => Err(io_fault("lock create", &target, &err)),
            }
        }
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
            quarantine_candidate(root, &rel, &sweep_root, &mut entries)?;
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
        let entry = anchor_tree
            .lookup_entry_by_path(&rel)
            .map_err(|err| git_fault("anchor tree lookup", err))?;
        let Some(entry) = entry else {
            return Ok(());
        };
        let disk = root.join(&rel);
        let mut restored: Vec<RestoredEntry> = Vec::new();
        if entry.mode().is_tree() {
            let subtree = entry
                .object()
                .map_err(|err| git_fault("anchor subtree read", err))?
                .try_into_tree()
                .map_err(|err| git_fault("anchor entry not a tree", err))?;
            fs::create_dir_all(&disk).map_err(|err| io_fault("checkout mkdir", &disk, &err))?;
            write_tree_to_worktree(&repo, &subtree, &disk, &rel, &mut restored, 0)?;
            let mut anchor_paths: Vec<PathBuf> = Vec::new();
            anchor_tree_paths(&repo, &subtree, &rel, &mut anchor_paths, 0)?;
            let mut post_anchor: Vec<PathBuf> = Vec::new();
            prune_post_anchor_leftovers(&disk, &anchor_paths, &rel, &mut post_anchor, 0)?;
            if !post_anchor.is_empty() {
                sync_index_removals(&repo, &post_anchor)?;
            }
        } else if entry.mode().is_link() {
            write_symlink(&repo, entry.oid(), &disk)?;
            restored.push(RestoredEntry { rel: rel.clone(), oid: entry.oid().to_owned(), mode: index_mode_of(&entry.mode()) });
        } else if entry.mode().is_blob() {
            write_blob_file(&repo, entry.oid(), &disk, entry.mode())?;
            restored.push(RestoredEntry { rel: rel.clone(), oid: entry.oid().to_owned(), mode: index_mode_of(&entry.mode()) });
        }
        sync_index_to_worktree(&repo, &restored)?;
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


    fn sync_harnesses_batch(&self, updates: &[(PathBuf, String)]) -> Result<(), ContainmentFault> {
        for (path, fence_body) in updates {
            let target = resolve_writable(path);
            let existing = match fs::read_to_string(&target) {
                Ok(content) => Some(content),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
                Err(err) => return Err(io_fault("harness read", &target, &err)),
            };
            let merged = inject_fence(existing.as_deref(), fence_body);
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
            .map_err(|err| io_fault("repo-map write", &target, &err))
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
    let scratch = std::env::temp_dir().join(format!("lasagna-sign-{}", unique_suffix()));
    let staging = StagingFile::new(scratch.clone())?;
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

struct StagingFile(PathBuf);

impl StagingFile {
    fn new(path: PathBuf) -> Result<Self, ContainmentFault> {
        let mut builder = fs::DirBuilder::new();
        builder.recursive(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder
            .create(&path)
            .map_err(|err| io_fault("sign scratch mkdir", &path, &err))?;
        Ok(Self(path))
    }
}

impl Drop for StagingFile {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}


fn serialize_manifest(manifest: &DomainManifest) -> Result<Vec<u8>, ContainmentFault> {
    serde_yml::to_string(manifest)
        .map(|body| body.into_bytes())
        .map_err(|err| ContainmentFault::GitFault(format!("manifest serialize: {err}")))
}
fn manifest_tmp_path(target: &Path) -> PathBuf {
    let parent = match target.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let file_name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    parent.join(format!(".{file_name}.{}.tmp", unique_suffix()))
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
        let mut staged: Vec<(PathBuf, PathBuf)> = Vec::new();
        let result = (|| -> Result<(), ContainmentFault> {
            for (path, manifest) in updates {
                let target = resolve_writable(path);
                let body = serialize_manifest(manifest)?;
                if let Some(parent) = target.parent() {
                    if !parent.as_os_str().is_empty() {
                        fs::create_dir_all(parent)
                            .map_err(|err| io_fault("manifest mkdir", parent, &err))?;
                    }
                }
                let tmp = manifest_tmp_path(&target);
                let write = (|| -> std::io::Result<()> {
                    let mut file = fs::File::create(&tmp)?;
                    file.write_all(&body)?;
                    file.sync_all()?;
                    drop(file);
                    Ok(())
                })();
                if let Err(err) = write {
                    let _ = fs::remove_file(&tmp);
                    return Err(io_fault("manifest stage", &target, &err));
                }
                staged.push((tmp, target));
            }
            let originals: Vec<(PathBuf, Option<Vec<u8>>)> = staged
                .iter()
                .map(|(_, target)| (target.clone(), fs::read(target).ok()))
                .collect();
            for (idx, (tmp, target)) in staged.iter().enumerate() {
                if let Err(err) = rename_with_backoff(tmp, target) {
                    for (done_target, original) in originals.iter().take(idx) {
                        if let Some(bytes) = original {
                            let _ = fs::write(done_target, bytes);
                        }
                    }
                    return Err(io_fault("manifest swap", target, &err));
                }
            }
            Ok(())
        })();
        if result.is_err() {
            for (tmp, _) in &staged {
                let _ = fs::remove_file(tmp);
            }
        }
        result
    }
}
