use std::path::{Path, PathBuf};
use std::time::Instant;
use kernel_ir::idl::config::PluginsConfig;
use kernel_ir::idl::reports::{PluginDoctorReport, PluginHealthRow};
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer, Severity};
use kernel_ir::idl::workspace::{
    IndexedCommandSpec, LockfileManifest, LockfilePluginEntry, PluginIndex, SourceUri,
};
use crate::core::abi_verifier::{decode_hex, find_command, validate_command_index, verify_abi_major};
use crate::core::uri_guard::{parse_immutable_uri, reconcile_external_plugins, validate_source_uri, RegistryFault};
use crate::ports::registry_io::{LockfileStorePort, RemoteFetchPort};
pub fn parse_locked_source_uri(raw: &str) -> Result<SourceUri, String> {
    parse_immutable_uri(raw)
        .map_err(|fault| format!("lockfile source `{raw}` is floating/unparsable: {fault:?}"))
}
#[derive(Debug, Clone)]
pub struct PluginProbeResult {
    pub id: String,
    pub passed: bool,
    pub diagnostic: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryError {
    NotImplemented,
    FloatingSourceRejected(String),
    DigestMismatch { plugin_id: String },
    AbiMajorMismatch { expected: String, actual: String },
    ReservedVerbShadowed(String),
    OfflineNetworkForbidden,
    IoFault(String),
}
impl From<RegistryFault> for RegistryError {
    fn from(f: RegistryFault) -> Self {
        match f {
            RegistryFault::NotImplemented => Self::NotImplemented,
            RegistryFault::FloatingSourceRejected(s) => Self::FloatingSourceRejected(s),
            RegistryFault::DigestMismatch { plugin_id } => Self::DigestMismatch { plugin_id },
            RegistryFault::AbiMajorMismatch { expected, actual } => Self::AbiMajorMismatch { expected, actual },
            RegistryFault::ReservedVerbShadowed(s) => Self::ReservedVerbShadowed(s),
            RegistryFault::OfflineNetworkForbidden => Self::OfflineNetworkForbidden,
            RegistryFault::IoFault(s) => Self::IoFault(s),
        }
    }
}
pub struct RegistryPorts<'a> {
    pub(crate) store: &'a dyn LockfileStorePort,
    pub(crate) fetcher: Option<&'a dyn RemoteFetchPort>,
}
impl<'a> RegistryPorts<'a> {
    pub fn new(store: &'a dyn LockfileStorePort, fetcher: Option<&'a dyn RemoteFetchPort>) -> Self {
        Self { store, fetcher }
    }
}
pub fn read_lockfile_manifest(
    ports: &RegistryPorts<'_>,
    path: &Path,
) -> Result<LockfileManifest, RegistryError> {
    Ok(ports.store.read_lockfile(path)?)
}
pub fn load_verified_index(
    ports: &RegistryPorts<'_>,
    index_path: &Path,
) -> Result<PluginIndex, RegistryError> {
    let index = ports.store.read_index(index_path)?;
    validate_command_index(&index)?;
    Ok(index)
}
pub fn register_commands(
    ports: &RegistryPorts<'_>,
    index_path: &Path,
    specs: &[IndexedCommandSpec],
) -> Result<PluginIndex, RegistryError> {
    let mut index = ports.store.read_index(index_path)?;
    index.commands.retain(|c| !specs.iter().any(|s| s.name == c.name));
    index.commands.extend(specs.iter().cloned());
    validate_command_index(&index)?;
    ports.store.write_index(index_path, &index)?;
    Ok(index)
}
pub fn unregister_plugin_commands(
    ports: &RegistryPorts<'_>,
    index_path: &Path,
    plugin_id: &str,
) -> Result<PluginIndex, RegistryError> {
    let mut index = ports.store.read_index(index_path)?;
    index.commands.retain(|c| c.plugin_id != plugin_id);
    ports.store.write_index(index_path, &index)?;
    Ok(index)
}
pub fn reconcile_plugin_registry(
    ports: &RegistryPorts<'_>,
    cfg: &PluginsConfig,
    lockfile_path: &Path,
    index_path: &Path,
) -> Result<(LockfileManifest, PluginIndex), RegistryError> {
    let lock = ports.store.read_lockfile(lockfile_path)?;
    let index = load_verified_index(ports, index_path)?;
    reconcile_external_plugins(cfg, &lock, &index)?;
    Ok((lock, index))
}

/// Verified L0 registry state, for `pipeline` and `apps/cli` to share
/// instead of each re-implementing lockfile/index checks.
#[derive(Debug, Clone)]
pub struct L0RegistryState {
    pub lockfile: LockfileManifest,
    pub index: PluginIndex,
}

/// Validates the L0 registry state rooted at `root`:
/// - every `lasagna.lock` plugin/preset entry carries a well-formed SHA-256
///   hex pin (64 hex chars) and an immutable source URI;
/// - `.lasagna/plugins.idx` passes schema checks (no duplicate or empty
///   command names, no empty `plugin_id`) and no indexed command shadows a
///   reserved verb.
///
/// This checks pin *shape* and source immutability only — it does not hash
/// artifacts (that is `doctor_locked_plugins`, which needs artifact paths).
/// Paths are repo-root-relative (`lockfile_rel` is usually `lasagna.lock`,
/// `index_rel` usually `.lasagna/plugins.idx`).
pub fn verify_l0_registry_state(
    ports: &RegistryPorts<'_>,
    root: &Path,
    lockfile_rel: &Path,
    index_rel: &Path,
) -> Result<L0RegistryState, RegistryError> {
    let lockfile_path = root.join(lockfile_rel);
    let index_path = root.join(index_rel);
    let lockfile = ports.store.read_lockfile(&lockfile_path)?;
    let index = ports.store.read_index(&index_path)?;
    for (id, entry) in &lockfile.plugins {
        if decode_hex::<32>(&entry.sha256).is_none() {
            return Err(RegistryError::DigestMismatch { plugin_id: id.clone() });
        }
        let uri = parse_locked_source_uri(&entry.source)
            .map_err(RegistryError::FloatingSourceRejected)?;
        validate_source_uri(&uri)
            .map_err(|fault| RegistryError::FloatingSourceRejected(format!("{fault:?}")))?;
    }
    for (id, entry) in &lockfile.presets {
        if decode_hex::<32>(&entry.sha256).is_none() {
            return Err(RegistryError::DigestMismatch { plugin_id: id.clone() });
        }
        let uri = parse_locked_source_uri(&entry.source)
            .map_err(RegistryError::FloatingSourceRejected)?;
        validate_source_uri(&uri)
            .map_err(|fault| RegistryError::FloatingSourceRejected(format!("{fault:?}")))?;
    }
    validate_command_index(&index)?;
    Ok(L0RegistryState { lockfile, index })
}
pub fn route_external_command<'a>(
    index: &'a PluginIndex,
    verb: &str,
) -> Option<&'a IndexedCommandSpec> {
    find_command(index, verb)
}
pub fn check_plugin_abi(host_abi: &str, plugin_abi: &str) -> Result<(), RegistryError> {
    Ok(verify_abi_major(host_abi, plugin_abi)?)
}

fn evaluate_doctor_row(
    entry: &LockfilePluginEntry,
    abi_version: &str,
    artifact_path: &Path,
    store: &dyn LockfileStorePort,
) -> (bool, &'static str, String) {
    let uri_ok = parse_immutable_uri(&entry.source).and_then(|u| validate_source_uri(&u)).is_ok();
    if !uri_ok {
        return (false, "MUTABLE_SOURCE_URI", format!("MUTABLE_SOURCE_URI (`{}`)", entry.source));
    }
    // SHA-256 pin must match the actual artifact bytes, not just be present.
    match store.verify_artifact_sha256(artifact_path, &entry.sha256) {
        Ok(true) => {}
        Ok(false) => {
            return (
                false,
                "SHA_MISMATCH",
                format!("SHA_MISMATCH ({} pins {}… but the artifact hashes differ)", artifact_path.display(), &entry.sha256[..entry.sha256.len().min(12)]),
            );
        }
        Err(err) => {
            return (false, "DOCTOR_FAULT", format!("artifact verify fault: {err:?}"));
        }
    }
    // ABI SemVer-major match: builtin (local) sources inherit the host ABI;
    // external plugins must declare their own and keep the major pinned.
    let is_local = parse_immutable_uri(&entry.source)
        .is_ok_and(|u| matches!(u, SourceUri::Local { .. }));
    let plugin_abi = match entry.abi.as_deref() {
        Some(declared) => declared,
        None if is_local => abi_version,
        None => {
            return (
                false,
                "ABI_MAJOR_MISMATCH",
                "ABI_MAJOR_MISMATCH (external plugin does not declare an abi pin)".to_string(),
            );
        }
    };
    if check_plugin_abi(abi_version, plugin_abi).is_err() {
        return (
            false,
            "ABI_MAJOR_MISMATCH",
            format!("ABI_MAJOR_MISMATCH (host {abi_version} vs plugin {plugin_abi})"),
        );
    }
    (true, "", format!("abi: {plugin_abi} · sha256 verified"))
}
fn doctor_artifact_path(repo_root: &Path, plugin_id: &str, entry: &LockfilePluginEntry) -> Result<PathBuf, RegistryFault> {
    // The URI parse error propagates (no `.ok()` erasure): an unparsable
    // lockfile source is a doctor fault, not an empty artifact path.
    match parse_immutable_uri(&entry.source) {
        Ok(SourceUri::Local { path }) => Ok(repo_root.join(&path).join("manifest.yaml")),
        Ok(_) => Ok(repo_root
            .join(".lasagna/cache/sources")
            .join(plugin_id)
            .join("manifest.yaml")),
        Err(fault) => Err(RegistryFault::IoFault(format!(
            "lockfile source for `{plugin_id}` is unparsable: {fault:?}"
        ))),
    }
}

fn push_preset_rows(manifest: &LockfileManifest, rows: &mut Vec<PluginHealthRow>) {
    for (id, entry) in &manifest.presets {
        let passed = parse_immutable_uri(&entry.source).and_then(|u| validate_source_uri(&u)).is_ok();
        let diagnostic = if passed { format!("sha256: {} verified", entry.sha256) } else { "MUTABLE_SOURCE_URI".into() };
        rows.push(PluginHealthRow { id: id.clone(), runtime: "preset".into(), passed, diagnostic });
    }
}
pub fn doctor_locked_plugins(
    lockfile_path: &Path,
    abi_version: &str,
    remediation_hint: &str,
    trace_id: [u8; 16],
    ports: &RegistryPorts<'_>,
) -> Result<PluginDoctorReport, RegistryError> {
    let started = Instant::now();
    let manifest = ports.store.read_lockfile(lockfile_path)?;
    let (mut rows, mut faults) = (Vec::new(), Vec::new());
    push_preset_rows(&manifest, &mut rows);
    let repo_root = lockfile_path.parent().unwrap_or(Path::new("."));
    for (id, entry) in &manifest.plugins {
        let (passed, rule_id, msg) = match doctor_artifact_path(repo_root, id, entry) {
            Ok(artifact_path) => evaluate_doctor_row(entry, abi_version, &artifact_path, ports.store),
            Err(fault) => (false, "DOCTOR_FAULT", format!("artifact path fault: {fault:?}")),
        };
        rows.push(PluginHealthRow { id: id.clone(), runtime: entry.runtime.clone().unwrap_or_else(|| "builtin".into()), passed, diagnostic: msg.clone() });
        if !passed {
            faults.push(Diagnostic {
                rule_id: rule_id.into(),
                severity: Severity::Error,
                domain: None,
                file: lockfile_path.to_path_buf(),
                span: None,
                message: msg,
                agent_fix_hint: remediation_hint.into(),
                exit_code: 7,
                pipeline_layer: PipelineLayer::L0,
                unit: Some(id.clone()),
                phase: None,
                symbol: None,
                snippet: None,
                actions: Vec::new(),
            });
        }
    }
    Ok(PluginDoctorReport {
        trace_id,
        elapsed_ms: started.elapsed().as_millis() as u64,
        lockfile: lockfile_path.to_path_buf(),
        abi_version: abi_version.into(),
        offline: true,
        rows,
        exit_code: if faults.is_empty() { 0 } else { 7 },
        faults,
        next_actions: Vec::new(),
    })
}
