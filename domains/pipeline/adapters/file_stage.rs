use std::collections::BTreeSet;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::workspace::{DomainId, LayerKind, UnitState, WorkspaceSnapshot};
const MAX_STAGE_BYTES: u64 = 16 * 1024 * 1024;
pub(crate) struct StagedFile {
    pub path: PathBuf,
    pub domain: Option<DomainId>,
    pub layer: Option<LayerKind>,
    pub hash: [u8; 32],
    pub bytes_len: usize,
}
pub(crate) fn enumerate_unit_files(snap: &WorkspaceSnapshot) -> Vec<(PathBuf, Option<DomainId>, Option<LayerKind>)> {
    let mut seen: BTreeSet<PathBuf> = BTreeSet::new();
    let mut out: Vec<(PathBuf, Option<DomainId>, Option<LayerKind>)> = Vec::new();
    for unit in snap.units.values() {
        let domain = Some(unit.manifest.id.clone());
        for (layer, files) in &unit.layers {
            for file in files {
                if seen.insert(file.clone()) {
                    out.push((file.clone(), domain.clone(), Some(*layer)));
                }
            }
        }
        for file in &unit.root_files {
            if seen.insert(file.clone()) {
                out.push((file.clone(), domain.clone(), None));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}
pub(crate) fn resolve_repo_path(snap: &WorkspaceSnapshot, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else if snap.repo_root.as_os_str().is_empty() {
        path.to_path_buf()
    } else {
        snap.repo_root.join(path)
    }
}
pub(crate) fn read_and_hash(path: &Path) -> Result<(Vec<u8>, [u8; 32]), String> {
    let file =
        File::open(path).map_err(|err| format!("open {}: {err}", path.display()))?;
    let mut bytes: Vec<u8> = Vec::new();
    let mut limited = file.take(MAX_STAGE_BYTES + 1);
    limited
        .read_to_end(&mut bytes)
        .map_err(|err| format!("read {}: {err}", path.display()))?;
    if bytes.len() as u64 > MAX_STAGE_BYTES {
        return Err(format!(
            "file {} exceeds the {} MiB staging ceiling",
            path.display(),
            MAX_STAGE_BYTES / (1024 * 1024)
        ));
    }
    let hash: [u8; 32] = *blake3::hash(&bytes).as_bytes();
    Ok((bytes, hash))
}
pub(crate) fn estimate_bpe_tokens(bytes_len: usize) -> u32 {
    (bytes_len as u64).div_ceil(4).min(u64::from(u32::MAX)) as u32
}
pub(crate) fn is_fake_adapter_path(snap: &WorkspaceSnapshot, path: &Path) -> bool {
    let fakes_dir = snap.config.topology.naming.fakes_dir.trim_matches('/');
    let fakes_segments: Vec<&str> =
        fakes_dir.split('/').filter(|segment| !segment.is_empty()).collect();
    if fakes_segments.is_empty() {
        return false;
    }
    let path_segments: Vec<String> = crate::core::stage_plan::path_segments(path);
    if path_segments.len() < fakes_segments.len() {
        return false;
    }
    (0..=path_segments.len() - fakes_segments.len()).any(|offset| {
        path_segments[offset..offset + fakes_segments.len()]
            .iter()
            .map(String::as_str)
            .collect::<Vec<&str>>()
            == fakes_segments
    })
}
pub(crate) fn stage_module(snap: &WorkspaceSnapshot, staged: &StagedFile) -> ParsedModule {
    ParsedModule {
        path: staged.path.clone(),
        domain: staged.domain.clone(),
        layer: staged.layer,
        blake3_hash: staged.hash,
        bpe_tokens: estimate_bpe_tokens(staged.bytes_len),
        has_impl_bodies: false,
        is_fake_adapter: is_fake_adapter_path(snap, &staged.path),
        exports: Vec::new(),
        raw_imports: Vec::new(),
        pragmas: scan_inline_pragmas(snap, staged),
        captures: std::collections::BTreeMap::new(),
        cache_key: [0u8; 32],
    }
}

/// Textual `InlinePragma` extraction (P3): bounded line scan for the
/// canonical inline-suppression grammar (ARCH §5.2):
/// `// lasagna-ignore: <rule_id> (reason: <text>, until: P<n>[, approved_by: <user>])`.
/// Markers missing a non-empty `reason:` or `until: P<n>` are not extracted
/// (malformed suppressions never silence a rule); the CST pool owns the
/// capture route, this scan stays the auditable waiver ledger source until
/// then.

fn scan_inline_pragmas(snap: &WorkspaceSnapshot, staged: &StagedFile) -> Vec<kernel_ir::idl::module_ir::InlinePragma> {
    use kernel_ir::idl::lifecycle::PhaseId;
    use kernel_ir::idl::module_ir::{InlinePragma, LineColSpan};
    let abs = resolve_repo_path(snap, &staged.path);
    let content = match std::fs::read_to_string(&abs) {
        Ok(content) => content,
        Err(_) => return Vec::new(),
    };
    let mut pragmas = Vec::new();
    for (index, line) in content.lines().enumerate() {
        let trimmed = line.trim_start();
        let Some(pos) = trimmed.find("lasagna-ignore:") else { continue };
        let marker = trimmed[pos + "lasagna-ignore:".len()..].trim_start();
        // <rule-id> up to the opening paren of the field list.
        let (head, fields_raw) = match marker.find('(') {
            Some(open) => (&marker[..open], marker[open..].trim()),
            None => continue,
        };
        let rule_id = head.trim().to_string();
        if rule_id.is_empty() || rule_id.contains(char::is_whitespace) {
            continue;
        }
        let Some(fields) = fields_raw.trim().strip_prefix('(') else { continue };
        let Some(fields) = fields.strip_suffix(')') else { continue };
        let mut reason = String::new();
        let mut until = String::new();
        let mut approved_by: Option<String> = None;
        for field in split_pragma_fields(fields) {
            let Some((key, value)) = field.split_once(':') else { continue };
            let key = key.trim();
            let value = value.trim();
            match key {
                "reason" if !value.is_empty() => reason = value.to_string(),
                "until" if phase_like(value) => until = value.to_string(),
                "approved_by" if !value.is_empty() => approved_by = Some(value.to_string()),
                _ => {}
            }
        }
        if reason.is_empty() || until.is_empty() {
            continue;
        }
        pragmas.push(InlinePragma {
            rule_id,
            reason,
            until: PhaseId(until),
            approved_by,
            span: LineColSpan {
                start_line: (index + 1) as u32,
                start_col: 1,
                end_line: (index + 1) as u32,
                end_col: line.chars().count() as u32 + 1,
            },
        });
    }
    pragmas
}

/// `P<n>` phase-id shape (used verbatim as `PhaseId`).
fn phase_like(value: &str) -> bool {
    value.len() >= 2
        && value.starts_with('P')
        && value[1..].chars().all(|c| c.is_ascii_digit())
}

/// Split `reason: x, until: P4` style field lists on top-level commas
/// (nested commas inside quotes/parens stay in the field).
fn split_pragma_fields(fields: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, ch) in fields.char_indices() {
        match ch {
            '(' | '[' | '{' | '<' => depth += 1,
            ')' | ']' | '}' | '>' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                out.push(&fields[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    out.push(&fields[start..]);
    out
}


/// Bounded exponential backoff around the final atomic rename (ARCH
/// §0.4/§9.2): on Windows, concurrent readers (AV scanners, indexers,
/// competing agent processes) hold the destination and surface
/// `ERROR_ACCESS_DENIED` (5) / `ERROR_SHARING_VIOLATION` (32) transiently.
/// Six retries at 1/2/4/8/16/32 ms keep the write honest instead of failing
/// the whole pipeline on a millisecond-scale lock. Unix rename is atomic
/// and never retried.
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

/// Transient Windows lock-contention codes only; every other error
/// (missing parent, disk full, real permission loss) fails immediately.
fn rename_retryable(err: &std::io::Error) -> bool {
    if cfg!(windows) {
        matches!(err.raw_os_error(), Some(5) | Some(32))
            || err.kind() == std::io::ErrorKind::PermissionDenied
    } else {
        false
    }
}
pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|err| format!("mkdir {}: {err}", parent.display()))?;
        }
    }
    let tmp = path.with_file_name(format!(
        "{}.{}.tmp",
        path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        std::process::id()
    ));
    {
        let mut file = File::create(&tmp).map_err(|err| format!("create {}: {err}", tmp.display()))?;
        file.write_all(bytes).map_err(|err| format!("write {}: {err}", tmp.display()))?;
        file.sync_all().map_err(|err| format!("sync {}: {err}", tmp.display()))?;
    }
    rename_with_backoff(&tmp, path).map_err(|err| {
        let _ = std::fs::remove_file(&tmp);
        format!("rename {} -> {}: {err}", tmp.display(), path.display())
    })
}
#[allow(dead_code)]
pub(crate) fn unit_of_path<'a>(
    snap: &'a WorkspaceSnapshot,
    path: &Path,
) -> Option<&'a UnitState> {
    crate::core::stage_plan::unit_of_path(snap, path).map(|(_, unit)| unit)
}
