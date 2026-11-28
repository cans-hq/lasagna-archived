use std::collections::BTreeSet;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::workspace::{DomainId, LayerKind, UnitState, WorkspaceSnapshot};
use plugin_abi::idl::hooks::LanguagePlugin;
const MAX_STAGE_BYTES: u64 = 16 * 1024 * 1024;
/// One staged workspace file: its BLAKE3 hash, byte length, and the
/// pragmas extracted during the single bounded read — and deliberately NO
/// retained raw bytes. Buffering every file's `Vec<u8>` for the whole repo
/// across L1/L2 blew up peak memory on large worktrees; the light pass
/// uses this metadata only, and `parse_staged` workers re-read the source
/// bytes on demand (cache-miss workers and the CST parse each hold one
/// file at a time). Public only because the crate-private `CstPoolPort`
/// trait hands it between `flow` and `adapters`.
pub struct StagedFile {
    pub path: PathBuf,
    pub domain: Option<DomainId>,
    pub layer: Option<LayerKind>,
    pub hash: [u8; 32],
    pub bytes_len: usize,
    pub pragmas: Vec<kernel_ir::idl::module_ir::InlinePragma>,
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
/// Canonical bounded read (WO A1 task 7): one `take(limit + 1)` reader —
/// the single copy `fs_workspace` and `manifest_walk` previously each
/// carried on their own. Fails closed when the file exceeds `limit`.
pub(crate) fn read_bounded(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let file =
        File::open(path).map_err(|err| format!("open {}: {err}", path.display()))?;
    let mut bytes: Vec<u8> = Vec::new();
    let mut limited = file.take(limit + 1);
    limited
        .read_to_end(&mut bytes)
        .map_err(|err| format!("read {}: {err}", path.display()))?;
    if bytes.len() as u64 > limit {
        return Err(format!(
            "{} exceeds the {} MiB read ceiling",
            path.display(),
            limit / (1024 * 1024)
        ));
    }
    Ok(bytes)
}
/// Stage one snapshot-declared file with a single bounded read: hash the
/// bytes, extract the language plugins' inline pragmas from the same
/// read, then drop the bytes — `StagedFile` is metadata-only (WO A1
/// task 6: no whole-repo `Vec<u8>` buffering across L1/L2).
pub(crate) fn stage_file(
    snap: &WorkspaceSnapshot,
    langs: &[&dyn LanguagePlugin],
    path: &Path,
    domain: Option<DomainId>,
    layer: Option<LayerKind>,
) -> Result<Option<StagedFile>, String> {
    let absolute = resolve_repo_path(snap, path);
    let (bytes, hash) = read_and_hash(&absolute)?;
    let pragmas = plugin_pragmas(snap, path, &bytes, langs);
    Ok(Some(StagedFile {
        path: path.to_path_buf(),
        domain,
        layer,
        hash,
        bytes_len: bytes.len(),
        pragmas,
    }))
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
pub(crate) fn stage_module(
    snap: &WorkspaceSnapshot,
    staged: &StagedFile,
) -> ParsedModule {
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
        pragmas: staged.pragmas.clone(),
        captures: std::collections::BTreeMap::new(),
        cache_key: [0u8; 32],
    }
}

/// Language-plugin-owned pragma extraction: the plugin that owns the
/// file's extension scans its own comment syntax (no hardcoded `//`/`#`
/// walker here). Files whose extension no plugin claims carry no pragmas.
/// Runs on the caller's single read; the bytes are dropped afterwards.
fn plugin_pragmas(
    snap: &WorkspaceSnapshot,
    path: &Path,
    bytes: &[u8],
    langs: &[&dyn LanguagePlugin],
) -> Vec<kernel_ir::idl::module_ir::InlinePragma> {
    let Some(ext) = path.extension().and_then(|ext| ext.to_str()) else {
        return Vec::new();
    };
    let Some(plugin) = langs
        .iter()
        .find(|plugin| plugin.file_extensions().contains(&ext))
    else {
        return Vec::new();
    };
    let source = String::from_utf8_lossy(bytes);
    let fallback_until = snap.lifecycle_schema.initial_phase();
    plugin.extract_inline_pragmas(source.as_ref(), fallback_until)
}

/// Atomic write via the canonical `platform/telemetry` implementation
/// (WO A1 task 7): tempfile staging + `sync_all` + persist with the
/// Windows lock backoff lives once in
/// `platform_telemetry::adapters::atomic_io::atomic_write_bytes`; this is
/// the pipeline-side wrapper mapping the io error into the crate's fault
/// string.
pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    platform_telemetry::adapters::atomic_io::atomic_write_bytes(path, bytes)
        .map_err(|err| format!("atomic write {}: {err}", path.display()))
}
#[allow(dead_code)]
pub(crate) fn unit_of_path<'a>(
    snap: &'a WorkspaceSnapshot,
    path: &Path,
) -> Option<&'a UnitState> {
    crate::core::stage_plan::unit_of_path(snap, path).map(|(_, unit)| unit)
}
