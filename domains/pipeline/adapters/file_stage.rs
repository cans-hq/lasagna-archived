use std::collections::BTreeSet;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::workspace::{DomainId, LayerKind, UnitState, WorkspaceSnapshot};
const MAX_STAGE_BYTES: u64 = 16 * 1024 * 1024;
/// One staged workspace file: the bounded read of its bytes plus its BLAKE3
/// hash, kept in memory so the light (L1/L2) module pass and the tree-sitter
/// parse share a single I/O pass (WO Agent 3 task 5). Public only because the
/// crate-private `CstPoolPort` trait hands it between `flow` and `adapters`.
pub struct StagedFile {
    pub path: PathBuf,
    pub domain: Option<DomainId>,
    pub layer: Option<LayerKind>,
    pub hash: [u8; 32],
    pub bytes_len: usize,
    pub bytes: Vec<u8>,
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
    for file in &snap.unmapped_files {
        if seen.insert(file.clone()) {
            out.push((file.clone(), None, None));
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


fn scan_inline_pragmas(snap: &WorkspaceSnapshot, staged: &StagedFile) -> Vec<kernel_ir::idl::module_ir::InlinePragma> {
    use kernel_ir::idl::lifecycle::PhaseId;
    use kernel_ir::idl::module_ir::{InlinePragma, LineColSpan};
    let content = String::from_utf8_lossy(&staged.bytes);
    let content = content.as_ref();
    let fallback_horizon = snap.lifecycle_schema.initial_phase.clone();
    let mut pragmas = Vec::new();
    for (index, line) in content.lines().enumerate() {
        let trimmed = line.trim_start();
        if !is_comment_line(trimmed) {
            continue;
        }
        let span = LineColSpan {
            start_line: (index + 1) as u32,
            start_col: 1,
            end_line: (index + 1) as u32,
            end_col: line.chars().count() as u32 + 1,
        };
        if let Some(pos) = trimmed.find("stub-until:") {
            let horizon = trimmed[pos + "stub-until:".len()..].trim();
            if phase_like(horizon) {
                pragmas.push(InlinePragma {
                    rule_id: crate::core::stage_plan::STUB_UNTIL_RULE_ID.to_string(),
                    reason: horizon.to_string(),
                    until: PhaseId(horizon.to_string()),
                    approved_by: None,
                    span,
                });
            } else {
                pragmas.push(invalid_pragma(
                    fallback_horizon.clone(),
                    "stub-until pragma carries a missing or malformed phase horizon",
                    span,
                ));
            }
            continue;
        }
        let Some(pos) = trimmed.find("lasagna-ignore:") else { continue };
        let marker = trimmed[pos + "lasagna-ignore:".len()..].trim_start();
        let (head, fields_raw) = match marker.find('(') {
            Some(open) => (&marker[..open], marker[open..].trim()),
            None => {
                pragmas.push(invalid_pragma(
                    fallback_horizon.clone(),
                    "lasagna-ignore pragma is missing its (reason: <text>, until: P<n>) fields",
                    span,
                ));
                continue;
            }
        };
        let rule_id = head.trim().to_string();
        if rule_id.is_empty() || rule_id.contains(char::is_whitespace) {
            pragmas.push(invalid_pragma(
                fallback_horizon.clone(),
                "lasagna-ignore pragma carries an empty or malformed rule id",
                span,
            ));
            continue;
        }
        let Some(fields) = fields_raw.trim().strip_prefix('(') else {
            pragmas.push(invalid_pragma(
                fallback_horizon.clone(),
                "lasagna-ignore pragma fields must open with '(' after the rule id",
                span,
            ));
            continue;
        };
        let Some(fields) = fields.strip_suffix(')') else {
            pragmas.push(invalid_pragma(
                fallback_horizon.clone(),
                "lasagna-ignore pragma fields must close with ')'",
                span,
            ));
            continue;
        };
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
        if reason.is_empty() {
            pragmas.push(invalid_pragma(
                fallback_horizon.clone(),
                "lasagna-ignore pragma is missing a non-empty reason:",
                span,
            ));
            continue;
        }
        if until.is_empty() {
            pragmas.push(invalid_pragma(
                fallback_horizon.clone(),
                "lasagna-ignore pragma is missing a phase-shaped until: (e.g. until: P4)",
                span,
            ));
            continue;
        }
        pragmas.push(InlinePragma {
            rule_id,
            reason,
            until: PhaseId(until),
            approved_by,
            span,
        });
    }
    pragmas
}

fn invalid_pragma(
    horizon: kernel_ir::idl::lifecycle::PhaseId,
    reason: &str,
    span: kernel_ir::idl::module_ir::LineColSpan,
) -> kernel_ir::idl::module_ir::InlinePragma {
    kernel_ir::idl::module_ir::InlinePragma {
        rule_id: crate::core::stage_plan::INVALID_PRAGMA_RULE_ID.to_string(),
        reason: reason.to_string(),
        until: horizon,
        approved_by: None,
        span,
    }
}

fn is_comment_line(trimmed: &str) -> bool {
    trimmed.starts_with("//") || trimmed.starts_with('#')
}

fn phase_like(value: &str) -> bool {
    value.len() >= 2
        && value.starts_with('P')
        && value[1..].chars().all(|c| c.is_ascii_digit())
}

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


pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => std::path::PathBuf::from("."),
    };
    std::fs::create_dir_all(&parent)
        .map_err(|err| format!("mkdir {}: {err}", parent.display()))?;
    const MAX_RETRIES: u32 = 6;
    let mut attempt: u32 = 0;
    loop {
        let staged = (|| -> Result<(), String> {
            let mut tmp = tempfile::NamedTempFile::new_in(&parent)
                .map_err(|err| format!("create temp in {}: {err}", parent.display()))?;
            tmp.write_all(bytes).map_err(|e| e.to_string())?;
            tmp.flush().map_err(|e| e.to_string())?;
            tmp.as_file().sync_all().map_err(|e| e.to_string())?;
            tmp.persist(path).map_err(|err| err.error.to_string())?;
            Ok(())
        })();
        match staged {
            Ok(()) => return Ok(()),
            Err(err) => {
                attempt += 1;
                if attempt > MAX_RETRIES || !cfg!(windows) {
                    return Err(format!(
                        "atomic write {}: {err}",
                        path.display()
                    ));
                }
                std::thread::sleep(std::time::Duration::from_millis(1 << (attempt - 1).min(5)));
            }
        }
    }
}
#[allow(dead_code)]
pub(crate) fn unit_of_path<'a>(
    snap: &'a WorkspaceSnapshot,
    path: &Path,
) -> Option<&'a UnitState> {
    crate::core::stage_plan::unit_of_path(snap, path).map(|(_, unit)| unit)
}
