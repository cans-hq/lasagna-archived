//! System adapters for the containment domain.
//!
//! Two collaborators:
//!
//! * [`GixWorktreeAdapter`] — in-process `gix` for all read-only inspection
//!   (status / HEAD / tree walks) plus bounded filesystem mutations: the
//!   `.lasagna/.lock` create-new lock file transaction, atomic
//!   tmp→fsync→rename writes, non-destructive quarantine moves, and
//!   `checkout_restore` implemented as an in-process ODB tree walk (the
//!   read-only object walk keeps the mutation bounded and hermetic — no
//!   unbounded system `git` invocation, no shell).
//! * [`SshSignerAdapter`] — detached OpenSSH signature verification through
//!   `ssh-keygen -Y verify` against `.lasagna/allowed_signers` (bounded
//!   subprocess: fixed argv, payload piped over stdin, hard timeout) and
//!   atomic `manifest.yaml` batch writes. When `ssh-keygen` is missing the
//!   adapter denies deterministically instead of degrading silently.

// lasagna:waive ctx-bpe/token-budget until:P4 reason: gix oracle breadth; split lock/restore/quarantine adapters at P4 approved_by: p3-boot-slice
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
use kernel_ir::idl::workspace::DomainManifest;

use crate::core::quarantine::classify_quarantine_reason;
use crate::core::scope_guard::{normalize_lexical, path_starts_with_os};
use crate::ports::git_containment::{ContainmentFault, SignerVerifyPort, WorktreePort};

/// Signature namespace binding `ssh-keygen -Y sign/verify` calls (the
/// namespace must match on both sides; detached signatures are produced with
/// `ssh-keygen -Y sign -n lasagna`).
const SIGN_NAMESPACE: &str = "lasagna";
/// Hard wall-clock bound for `ssh-keygen -Y verify` / `ssh-add -L`.
const VERIFY_TIMEOUT_MS: u64 = 10_000;
/// Bound for signing (FIDO2 touch prompts legitimately take longer).
const SIGN_TIMEOUT_MS: u64 = 30_000;
/// Agent keys tried for the `--sign` flow before falling back to an error.
const MAX_AGENT_KEYS: usize = 8;
/// Captured child output is capped to keep subprocess IO bounded.
const MAX_CHILD_OUTPUT_BYTES: usize = 1 << 20;
/// Harness fence markers (canonical kernel fence; ARCH §8.2).
const SYNC_FENCE_BEGIN: &str = "<!-- lasagna:begin -->";
const SYNC_FENCE_END: &str = "<!-- lasagna:end -->";
/// Directory recursion bounds for quarantine moves (explicit candidates may
/// name directories).
const MAX_SWEEP_TREE_DEPTH: usize = 16;
const MAX_SWEEP_FILES: usize = 10_000;

#[derive(Debug, Default)]
pub struct GixWorktreeAdapter;

// ---------------------------------------------------------------------------
// Small bounded-IO helpers
// ---------------------------------------------------------------------------

fn git_fault(context: impl std::fmt::Display, err: impl std::fmt::Display) -> ContainmentFault {
    ContainmentFault::GitFault(format!("git {context}: {err}"))
}

fn io_fault(action: &str, path: &Path, err: &std::io::Error) -> ContainmentFault {
    ContainmentFault::GitFault(format!("{action} {}: {err}", path.display()))
}

fn open_repo(root: &Path) -> Result<gix::Repository, ContainmentFault> {
    gix::discover(root).map_err(|err| git_fault(format!("discover {}", root.display()), err))
}

/// Convert a gix repository-relative byte path into a `PathBuf` without
/// panicking on non-UTF-8 (lossy on platforms without byte-oriented OsStr).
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

/// Resolve a writable path: absolute paths pass through; relative paths are
/// resolved against the enclosing git worktree (falling back to the process
/// working directory when discovery fails). The flow hands repo-relative
/// manifest/lock paths, and CLI wiring may run from anywhere inside the repo.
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

fn hex_string(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

fn unique_suffix() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_nanos())
        .unwrap_or(0);
    format!("{}-{}", std::process::id(), nanos)
}

/// `tmp → write → fsync → rename` atomic replace, creating parent directories
/// as needed. The temporary file is a dot-prefixed sibling cleaned up on
/// failure.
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
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Move a file, falling back to a streaming copy + remove for cross-device
/// renames (EXDEV on unix). Parent directories of the destination are
/// created as needed.
fn move_file(src: &Path, dst: &Path) -> std::io::Result<()> {
    if let Some(parent) = dst.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    match fs::rename(src, dst) {
        Ok(()) => Ok(()),
        #[cfg(unix)]
        Err(err) if err.raw_os_error() == Some(18) => {
            let mut reader = fs::File::open(src)?;
            let mut writer = fs::File::create(dst)?;
            std::io::copy(&mut reader, &mut writer)?;
            writer.sync_all()?;
            drop(writer);
            drop(reader);
            fs::remove_file(src)
        }
        #[cfg(unix)]
        Err(err) => Err(err),
        #[cfg(not(unix))]
        Err(err) => Err(err),
    }
}

/// Streaming blake3 of a regular file (64 KiB chunks — never buffers the
/// whole file).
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

// ---------------------------------------------------------------------------
// Bounded subprocess execution (ssh-keygen / ssh-add)
// ---------------------------------------------------------------------------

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

/// Run a fixed-argv subprocess with piped stdio, a small stdin payload and a
/// hard timeout (the child is killed and reaped past the deadline). No shell
/// is involved and captured output is size-capped, keeping process IO
/// bounded. A missing binary is reported as a deterministic fault.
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

// ---------------------------------------------------------------------------
// Dirty-tree collection (read-only gix status)
// ---------------------------------------------------------------------------

/// Content-dirty index→worktree statuses (`NeedsUpdate` is a stat-only
/// refresh with equal content — not a mutation).
fn is_content_dirty<T, U>(status: &EntryStatus<T, U>) -> bool {
    !matches!(status, EntryStatus::NeedsUpdate(_))
}

fn collect_dirty(repo: &gix::Repository, include_untracked: bool) -> Result<Vec<PathBuf>, ContainmentFault> {
    let mut paths: Vec<PathBuf> = Vec::new();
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
                    paths.push(bstr_to_path(item.rela_path()));
                }
            }
            StatusItem::Rewrite { source, dirwalk_entry, .. } => {
                paths.push(bstr_to_path(source.rela_path()));
                paths.push(bstr_to_path(dirwalk_entry.rela_path.as_bstr()));
            }
        }
    }
    collect_staged(repo, &mut paths)?;
    paths.sort();
    paths.dedup();
    Ok(paths)
}

/// HEAD→index (staged) additions and modifications: gix's status iterator
/// compares index↔worktree only, so staged tampering (e.g. `git add` on a
/// locked file) is detected by comparing every index entry against the HEAD
/// tree. Staged deletions of still-existing worktree files surface through
/// the index↔worktree pass.
fn collect_staged(repo: &gix::Repository, paths: &mut Vec<PathBuf>) -> Result<(), ContainmentFault> {
    let index = repo
        .index_or_empty()
        .map_err(|err| git_fault("index open", err))?;
    let state: &gix::index::State = &index;
    let head_tree = match repo.head_tree() {
        Ok(tree) => tree,
        // Unborn HEAD: nothing staged can be compared against an anchor.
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
            Ok(None) => paths.push(path),
            Err(err) => return Err(git_fault("head tree lookup", err)),
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Anchor tree resolution & in-process checkout-restore
// ---------------------------------------------------------------------------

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

/// Write a single blob entry from the ODB into the worktree.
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
    // Symlink restore is unix-only; other platforms skip link entries.
    Ok(())
}

/// Recursively materialize a git tree under `disk_dir` (git
/// `checkout <sha> -- <path>` semantics: files from the anchor are restored;
/// worktree-only files are left for the sweeper). Submodule anchors are
/// skipped; depth is bounded.
fn write_tree_to_worktree(
    repo: &gix::Repository,
    tree: &gix::Tree<'_>,
    disk_dir: &Path,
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
        let child = disk_dir.join(bstr_to_path(entry.filename));
        if entry.mode.is_tree() {
            fs::create_dir_all(&child).map_err(|err| io_fault("checkout mkdir", &child, &err))?;
            let subtree = repo
                .find_tree(entry.oid.to_owned())
                .map_err(|err| git_fault("subtree read", err))?;
            write_tree_to_worktree(repo, &subtree, &child, depth + 1)?;
        } else if entry.mode.is_commit() {
            // Submodule gitlink anchors are not restored into the worktree.
        } else if entry.mode.is_link() {
            write_symlink(repo, entry.oid, &child)?;
        } else {
            write_blob_file(repo, entry.oid, &child, entry.mode)?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Harness fence injection
// ---------------------------------------------------------------------------

/// Replace the fenced region of a harness file with `fence_body`, appending a
/// new fenced block at EOF when markers are missing (ARCH §8.2: user content
/// outside the fence is never touched).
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

// ---------------------------------------------------------------------------
// Quarantine moves
// ---------------------------------------------------------------------------

/// Quarantine one candidate (file, symlink or directory tree) preserving the
/// repo-relative layout inside the quarantine root.
fn quarantine_candidate(
    root: &Path,
    rel: &Path,
    quarantine_root: &Path,
    entries: &mut Vec<QuarantineEntry>,
) -> Result<(), ContainmentFault> {
    let src = root.join(rel);
    let metadata = match fs::symlink_metadata(&src) {
        Ok(metadata) => metadata,
        // Already moved or removed: sweep stays idempotent.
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
    // Symlinks hash their target path bytes (never follows the link).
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

// ---------------------------------------------------------------------------
// WorktreePort — gix-backed worktree containment
// ---------------------------------------------------------------------------

impl WorktreePort for GixWorktreeAdapter {
    /// Acquire the `.lasagna/.lock` transaction lock with an atomic
    /// `create_new` (O_EXCL). An existing lock file means a concurrent
    /// kernel transaction → `LockBusy`. The file auto-releases on process
    /// death; holders remove it via [`WorktreePort::release_lock`].
    fn acquire_lock(&self, lock_path: &Path) -> Result<(), ContainmentFault> {
        let target = resolve_writable(lock_path);
        if let Some(parent) = target.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|err| io_fault("lock mkdir", parent, &err))?;
            }
        }
        match fs::OpenOptions::new().write(true).create_new(true).open(&target) {
            Ok(mut file) => {
                let pid = std::process::id().to_string();
                file.write_all(pid.as_bytes())
                    .and_then(|()| file.sync_all())
                    .map_err(|err| io_fault("lock stamp", &target, &err))?;
                Ok(())
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                Err(ContainmentFault::LockBusy)
            }
            Err(err) => Err(io_fault("lock create", &target, &err)),
        }
    }

    /// Release the transaction lock; a missing file is a benign no-op
    /// (idempotent release after partial failures).
    fn release_lock(&self, lock_path: &Path) -> Result<(), ContainmentFault> {
        let target = resolve_writable(lock_path);
        match fs::remove_file(&target) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(io_fault("lock release", &target, &err)),
        }
    }

    fn head_sha(&self, root: &Path) -> Result<String, ContainmentFault> {
        let repo = open_repo(root)?;
        let commit = repo
            .head_commit()
            .map_err(|err| git_fault("HEAD resolve", err))?;
        Ok(commit.id().to_hex().to_string())
    }

    /// Repo-relative dirty set: index→worktree modifications (incl. removals
    /// and conflicts), untracked files, rewrites (both sides), staged
    /// additions and staged modifications (HEAD→index). Sorted and deduped.
    fn dirty_files(&self, root: &Path) -> Result<Vec<PathBuf>, ContainmentFault> {
        let repo = open_repo(root)?;
        collect_dirty(&repo, true)
    }

    /// Clean tree = no tracked modifications and no staged changes; untracked
    /// files do not block a checkout-restore.
    fn is_clean(&self, root: &Path) -> Result<bool, ContainmentFault> {
        let repo = open_repo(root)?;
        Ok(collect_dirty(&repo, false)?.is_empty())
    }

    /// Deterministic pre-restore forensic hash: blake3 over the anchor SHA,
    /// the HEAD SHA and, for every path differing between anchor↔HEAD trees
    /// plus every dirty worktree path, the current worktree bytes (or
    /// `<absent>` markers). Binds the diff to the exact pre-checkout state.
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
        let mut changed = collect_dirty(&repo, true)?;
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
                    hasher.update(hex_string(&file_hash).as_bytes());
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

    /// Non-destructive sweep: hash each violating file (`pre_blake3`, symlink
    /// targets hash their link path), move it under
    /// `<quarantine_dir>/<q_id>/<repo-relative-path>`, then persist the
    /// manifest as `manifest.json` inside the quarantine directory. Never
    /// hard-deletes; candidates inside the quarantine directory itself are
    /// skipped (the sweeper must not quarantine its own evidence).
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
            hex_string(&id_hasher.finalize().as_bytes()[..4])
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

    /// Undo a sweep: read `<quarantine_dir>/<id>/manifest.json`, move every
    /// entry back to its original path, and return the manifest for report
    /// rendering. The quarantine id is sanitized (flat identifier only).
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

    /// In-process `git checkout <anchor_sha> -- <unit_root>`: resolve the
    /// anchor commit, walk the tree at the unit-root prefix and restore every
    /// blob (mode-aware) and symlink below it. Worktree-only files are left
    /// for the sweeper; a path absent from the anchor is a no-op.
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
        if entry.mode().is_tree() {
            let subtree = entry
                .object()
                .map_err(|err| git_fault("anchor subtree read", err))?
                .try_into_tree()
                .map_err(|err| git_fault("anchor entry not a tree", err))?;
            fs::create_dir_all(&disk).map_err(|err| io_fault("checkout mkdir", &disk, &err))?;
            write_tree_to_worktree(&repo, &subtree, &disk, 0)?;
        } else if entry.mode().is_link() {
            write_symlink(&repo, entry.oid(), &disk)?;
        } else if entry.mode().is_blob() {
            write_blob_file(&repo, entry.oid(), &disk, entry.mode())?;
        }
        Ok(())
    }

    /// Fenced harness sync: for each target the provided fence body replaces
    /// the content strictly inside the `<!-- lasagna:begin/end -->` markers
    /// (appended at EOF when markers are missing) and the result is written
    /// atomically. User-authored text outside the fence is preserved.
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

    /// Atomic REPO_MAP.md refresh (full-content write: tmp → fsync → rename).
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

// ---------------------------------------------------------------------------
// SignerVerifyPort — ssh-keygen -Y verify + atomic manifest writes
// ---------------------------------------------------------------------------

/// Extract the principals authorized by an allowed_signers file
/// (`<principals> <keytype> <key> [comment]`, comma-separated principals).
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

/// Verify a detached signature against the allowed_signers file, trying every
/// authorized principal (the kernel is identity-blind). The payload is piped
/// over stdin; a missing `ssh-keygen` denies deterministically.
fn verify_detached(
    signers_path: &Path,
    sig_path: &Path,
    payload: &[u8],
    principals: &[String],
) -> Result<String, ContainmentFault> {
    for principal in principals {
        let mut command = Command::new("ssh-keygen");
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

/// `--sign` flow: enumerate the ssh-agent's resident keys (`ssh-add -L`),
/// sign the payload with each (bounded), and verify the fresh signature
/// against allowed_signers. Returns the verified principal. When no agent or
/// no matching key is available the caller is directed to `--sig`.
fn sign_via_agent_then_verify(
    signers_path: &Path,
    payload: &[u8],
    principals: &[String],
) -> Result<String, ContainmentFault> {
    let mut list = Command::new("ssh-add");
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
    for key in keys {
        let _cleanup = TempScratch::new(scratch.clone());
        let key_path = scratch.join("agent.pub");
        let payload_path = scratch.join("payload");
        let mut key_line = String::from(key);
        key_line.push('\n');
        if let Err(fault) = write_scratch(&key_path, key_line.as_bytes())
            .and_then(|()| write_scratch(&payload_path, payload))
        {
            return Err(fault);
        }
        let mut command = Command::new("ssh-keygen");
        command
            .arg("-Y")
            .arg("sign")
            .arg("-n")
            .arg(SIGN_NAMESPACE)
            .arg("-f")
            .arg(&key_path)
            .arg(&payload_path);
        let signed = run_bounded(&mut command, None, SIGN_TIMEOUT_MS);
        if let Ok(outcome) = signed {
            if outcome.success {
                let sig_path = scratch.join("payload.sig");
                if let Ok(principal) = verify_detached(signers_path, &sig_path, payload, principals) {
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

fn write_scratch(path: &Path, bytes: &[u8]) -> Result<(), ContainmentFault> {
    fs::write(path, bytes).map_err(|err| io_fault("sign scratch write", path, &err))
}

/// Best-effort scratch directory removal on scope exit.
struct TempScratch(PathBuf);

impl TempScratch {
    fn new(path: PathBuf) -> Self {
        let _ = fs::create_dir_all(&path);
        Self(path)
    }
}

impl Drop for TempScratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Serialize a `DomainManifest` for `manifest.yaml`. JSON is a strict subset
/// of YAML 1.2, so the pretty-printed JSON round-trips through any YAML
/// loader — this keeps manifest writes machine-compatible without adding a
/// YAML emitter dependency to the crate (comment round-tripping is out of
/// scope for kernel-generated manifests).
fn serialize_manifest(manifest: &DomainManifest) -> Result<Vec<u8>, ContainmentFault> {
    serde_json::to_vec_pretty(manifest)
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
    /// Verify the detached signature over `payload` against
    /// `.lasagna/allowed_signers` and return the verified principal.
    ///
    /// * `sig_path` `Some` — `ssh-keygen -Y verify` with the payload on
    ///   stdin, trying each authorized principal until one verifies.
    /// * `sig_path` `None` (`--sign`) — enumerate agent keys via
    ///   `ssh-add -L`, sign the payload with each and verify the fresh
    ///   signature.
    ///
    /// Missing `ssh-keygen`/`ssh-add` binaries and unreadable signers files
    /// deny deterministically (never silently pass).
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

    /// Two-phase batch write: serialize and stage every manifest to a
    /// dot-prefixed sibling temp file (fsynced), then rename all of them into
    /// place. Staging failures roll the temp files back; a rename failure
    /// mid-batch propagates (already-swapped manifests are restored by the
    /// flow's `rollback_manifests`, which rewrites the snapshot state).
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
            for (tmp, target) in &staged {
                fs::rename(tmp, target)
                    .map_err(|err| io_fault("manifest swap", target, &err))?;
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
