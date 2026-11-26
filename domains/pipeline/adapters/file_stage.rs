//! Shared bounded-IO staging helpers for the pipeline adapters (P3).
//!
//! Both the `FsWorkspaceReader` (light module staging) and the
//! `RayonTreeSitterPool` (cache-first CST staging) enumerate files strictly
//! from the `WorkspaceSnapshot` — never from a raw filesystem walk — read
//! each file once with a size ceiling, and hash it with `blake3`. AST
//! extraction (exports / raw imports / pragmas / captures) requires a
//! linked tree-sitter grammar provider, which is plugin-side surface: the
//! pool reuses cached `ParsedModule` payloads (which carry full AST data
//! from earlier richer runs) and stages file-level IR otherwise.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::workspace::{DomainId, LayerKind, UnitState, WorkspaceSnapshot};

/// Per-file read ceiling for module staging (16 MiB). Larger files fault the
/// stage with a descriptive error instead of buffering unbounded bytes.
const MAX_STAGE_BYTES: u64 = 16 * 1024 * 1024;

/// One staged source file: path, owning domain, layer, content hash, and
/// byte length.
pub(crate) struct StagedFile {
    pub path: PathBuf,
    pub domain: Option<DomainId>,
    pub layer: Option<LayerKind>,
    pub hash: [u8; 32],
    pub bytes_len: usize,
}

/// Enumerate every file declared by the snapshot (unit layers + root files),
/// deduplicated and sorted. The snapshot is the single source of truth — no
/// directory walking happens here.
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

/// Resolve a snapshot-recorded path against the repo root (absolute recorded
/// paths pass through; recorded module paths keep their snapshot spelling and
/// are only rebased for reading).
pub(crate) fn resolve_repo_path(snap: &WorkspaceSnapshot, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else if snap.repo_root.as_os_str().is_empty() {
        path.to_path_buf()
    } else {
        snap.repo_root.join(path)
    }
}

/// Read one file with a size ceiling and compute its `blake3` digest.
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

/// Deterministic BPE estimate (`ceil(bytes / 4)`): the real tokenizer count
/// is the `ctx-bpe` plugin's measurement; adapters only stage the estimate
/// so token-budget diagnostics have a bounded approximation.
pub(crate) fn estimate_bpe_tokens(bytes_len: usize) -> u32 {
    (bytes_len as u64).div_ceil(4).min(u64::from(u32::MAX)) as u32
}

/// Whether a path sits inside the configured fakes directory
/// (`topology.naming.fakes_dir`, default `adapters/fakes`) — the topology
/// convention for quarantined fake adapters, not language syntax.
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

/// Stage a file-level `ParsedModule` from a staged file: hash, token
/// estimate, domain/layer attribution, and fake-adapter topology flag. AST
/// payloads (exports, raw imports, pragmas, captures) stay empty unless a
/// cached module supplies them.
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
    }
}

/// Textual `InlinePragma` extraction (P3): bounded line scan for waive
/// marker comments (grammar documented on `extract_field` below).
/// Tree-sitter capture-based extraction replaces this at P4 (the CST pool
/// owns the capture route); until grammars mount, the marker scan is the
/// auditable waiver ledger source.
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
        let marker = match trimmed.find("lasagna:waive ") {
            Some(pos) => &trimmed[pos + "lasagna:waive ".len()..],
            None => continue,
        };
        // grammar: <rule-id> until:<Pn> [reason:<text>] [approved_by:<text>]
        let rule_id = marker.split_whitespace().next().unwrap_or_default().to_string();
        if rule_id.is_empty() {
            continue;
        }
        let rest = &marker[rule_id.len()..];
        let until = extract_field(rest, "until:").map(str::to_string).unwrap_or_default();
        if until.is_empty() {
            continue;
        }
        let reason = extract_field(rest, "reason:").map(str::to_string).unwrap_or_default();
        let approved_by = extract_field(rest, "approved_by:").map(str::to_string);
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

/// Extract `key:<value>` from a marker tail; the value runs until the next
/// `key:` boundary or end-of-line.
fn extract_field<'a>(marker: &'a str, key: &str) -> Option<&'a str> {
    let start = marker.find(key)? + key.len();
    let value = &marker[start..];
    let end = value.find(" approved_by:").unwrap_or(value.len());
    let end = end.min(value.find(" reason:").unwrap_or(value.len()));
    Some(value[..end].trim_end())
}

/// Bounded atomic write: create parent directories, write
/// `<name>.<pid>.tmp`, fsync, then rename over the destination (the ARCH
/// §6.2 write protocol). Windows lock contention surfaces as an `Err` string
/// for the caller to classify.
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
    std::fs::rename(&tmp, path).map_err(|err| {
        let _ = std::fs::remove_file(&tmp);
        format!("rename {} -> {}: {err}", tmp.display(), path.display())
    })
}

/// Unit lookup helper mirroring the core ownership rule (longest root
/// prefix), for adapter-side attribution.
#[allow(dead_code)]
pub(crate) fn unit_of_path<'a>(
    snap: &'a WorkspaceSnapshot,
    path: &Path,
) -> Option<&'a UnitState> {
    crate::core::stage_plan::unit_of_path(snap, path).map(|(_, unit)| unit)
}
