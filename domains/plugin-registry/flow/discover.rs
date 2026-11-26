use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;
use kernel_ir::idl::config::PluginsConfig;
use kernel_ir::idl::reports::{PluginDoctorReport, PluginHealthRow};
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer, Severity};
use kernel_ir::idl::workspace::{
    IndexedCommandSpec, LockfileManifest, LockfilePluginEntry, PlatformTriple, PluginIndex,
    SourceUri,
};
use crate::core::abi_verifier::{find_command, validate_command_index, verify_abi_major};
use crate::core::uri_guard::{parse_immutable_uri, reconcile_external_plugins, validate_source_uri, RegistryFault};
use crate::ports::registry_io::{LockfileStorePort, RemoteFetchPort};
pub fn parse_locked_source_uri(raw: &str) -> Result<SourceUri, String> {
    parse_immutable_uri(raw)
        .map_err(|fault| format!("lockfile source `{raw}` is floating/unparsable: {fault:?}"))
}
#[derive(Debug, Clone)]
pub struct PluginProbeResult {
    pub id: String,
    pub rule_id: Option<String>,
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
    CapabilityDenied(String),
    MissingPlatformBinary { plugin_id: String, triple: PlatformTriple },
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
            RegistryFault::CapabilityDenied(s) => Self::CapabilityDenied(s),
            RegistryFault::MissingPlatformBinary { plugin_id, triple } => Self::MissingPlatformBinary { plugin_id, triple },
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
pub fn route_external_command<'a>(
    index: &'a PluginIndex,
    verb: &str,
) -> Option<&'a IndexedCommandSpec> {
    find_command(index, verb)
}
pub fn check_plugin_abi(host_abi: &str, plugin_abi: &str) -> Result<(), RegistryError> {
    Ok(verify_abi_major(host_abi, plugin_abi)?)
}
pub fn plugin_binary_path(download_dir: &Path, id: &str) -> PathBuf {
    download_dir.join(format!("{id}{}", std::env::consts::EXE_SUFFIX))
}

/// §7.3 platform-binary resolution: the on-disk name comes from the lock
/// entry's `platform_binaries` URL for the host triple (last path segment
/// before the `#sha256:` fragment — e.g. `sql-lint-linux-x64`), falling
/// back to `<plugin_id>` when the entry has no platform map.
pub fn plugin_binary_path_from_entry(
    download_dir: &Path,
    id: &str,
    entry: Option<&LockfilePluginEntry>,
) -> PathBuf {
    let fallback = || plugin_binary_path(download_dir, id);
    let Some(entry) = entry else { return fallback() };
    let Some(bins) = &entry.platform_binaries else { return fallback() };
    let Some(triple) = host_platform_triple() else { return fallback() };
    let Some(url) = bins.get(&triple) else { return fallback() };
    let name = url
        .split('#')
        .next()
        .unwrap_or(url)
        .rsplit('/')
        .next()
        .unwrap_or(id);
    if name.is_empty() {
        return fallback();
    }
    download_dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
}

pub fn host_platform_triple() -> Option<PlatformTriple> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Some(PlatformTriple::X86_64UnknownLinuxGnu),
        ("linux", "aarch64") => Some(PlatformTriple::Aarch64UnknownLinuxGnu),
        ("macos", "aarch64") => Some(PlatformTriple::Aarch64AppleDarwin),
        ("macos", "x86_64") => Some(PlatformTriple::X86_64AppleDarwin),
        ("windows", "x86_64") => Some(PlatformTriple::X86_64PcWindowsMsvc),
        _ => None,
    }
}
pub(crate) fn resolve_expected_sha256(entry: &LockfilePluginEntry) -> String {
    let Some(bins) = &entry.platform_binaries else {
        return entry.sha256.clone();
    };
    let Some(triple) = host_platform_triple() else {
        return entry.sha256.clone();
    };
    let Some(url) = bins.get(&triple) else {
        return entry.sha256.clone();
    };
    url.split("#sha256:")
        .nth(1)
        .map(String::from)
        .unwrap_or_else(|| entry.sha256.clone())
}
pub fn verify_locked_plugins(
    lockfile_path: &Path,
    download_dir: &Path,
    ports: &RegistryPorts<'_>,
) -> Result<LockfileManifest, RegistryError> {
    let manifest = ports.store.read_lockfile(lockfile_path)?;
    let mut batch = Vec::new();
    for (id, entry) in &manifest.plugins {
        let uri = parse_immutable_uri(&entry.source)?;
        validate_source_uri(&uri)?;
        let expected_sha = resolve_expected_sha256(entry);
        batch.push((id.clone(), plugin_binary_path(download_dir, id), expected_sha));
    }
    for (id, ok, _) in ports.store.verify_artifacts_batch(&batch)? {
        if !ok {
            return Err(RegistryError::DigestMismatch { plugin_id: id });
        }
    }
    Ok(manifest)
}
fn evaluate_doctor_row(
    id: &str,
    entry: &LockfilePluginEntry,
    expected_sha: &str,
    sha_ok: bool,
    actual: &str,
    abi_version: &str,
    probes: &[PluginProbeResult],
) -> (bool, &'static str, String) {
    let uri_ok = parse_immutable_uri(&entry.source).and_then(|u| validate_source_uri(&u)).is_ok();
    if !uri_ok {
        return (false, "MUTABLE_SOURCE_URI", format!("MUTABLE_SOURCE_URI (`{}`)", entry.source));
    }
    if !sha_ok {
        return (false, "LOCKFILE_SHA_MISMATCH", format!("LOCKFILE_SHA_MISMATCH (locked {expected_sha} != cached {actual})"));
    }
    if entry.capabilities.net || entry.capabilities.fs_write.iter().any(|g| g == "**") {
        return (false, "CAPABILITY_DENIED", "CAPABILITY_DENIED (requested `net: true` or `fs_write: [\"**\"]`)".into());
    }
    if let Some(pf) = probes.iter().find(|p| p.id == id && p.rule_id.is_some()) {
        let msg = pf.diagnostic.clone().unwrap_or_default();
        return (false, "PLUGIN_SANDBOX_FAULT", msg);
    }
    (true, "", format!("abi: {abi_version} · verified"))
}
fn push_preset_rows(manifest: &LockfileManifest, rows: &mut Vec<PluginHealthRow>) {
    for (id, entry) in &manifest.presets {
        let passed = parse_immutable_uri(&entry.source).and_then(|u| validate_source_uri(&u)).is_ok();
        let diagnostic = if passed { format!("sha256: {} verified", entry.sha256) } else { "MUTABLE_SOURCE_URI".into() };
        rows.push(PluginHealthRow { id: id.clone(), runtime: "preset".into(), passed, diagnostic });
    }
}
#[allow(clippy::too_many_arguments)]
pub fn doctor_locked_plugins(
    lockfile_path: &Path,
    download_dir: &Path,
    abi_version: &str,
    stdio_timeout_ms: u64,
    env_scrub_count: u32,
    remediation_hint: &str,
    trace_id: [u8; 16],
    probes: &[PluginProbeResult],
    ports: &RegistryPorts<'_>,
) -> Result<PluginDoctorReport, RegistryError> {
    let started = Instant::now();
    let manifest = ports.store.read_lockfile(lockfile_path)?;
    let (mut rows, mut faults) = (Vec::new(), Vec::new());
    push_preset_rows(&manifest, &mut rows);
    let batch: Vec<_> = manifest
        .plugins
        .iter()
        .map(|(id, e)| (id.clone(), plugin_binary_path(download_dir, id), resolve_expected_sha256(e)))
        .collect();
    let verified: BTreeMap<String, (bool, String)> = ports.store.verify_artifacts_batch(&batch)?
        .into_iter()
        .map(|(id, ok, actual)| (id, (ok, actual)))
        .collect();
    for (id, entry) in &manifest.plugins {
        let expected_sha = resolve_expected_sha256(entry);
        let (sha_ok, actual) = verified.get(id).cloned().unwrap_or((false, String::from("missing")));
        let (passed, rule_id, msg) = evaluate_doctor_row(id, entry, &expected_sha, sha_ok, &actual, abi_version, probes);
        rows.push(PluginHealthRow { id: id.clone(), runtime: entry.runtime.clone().unwrap_or_else(|| "stdio".into()), passed, diagnostic: msg.clone() });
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
        stdio_timeout_ms,
        env_scrub_count,
        rows,
        exit_code: if faults.is_empty() { 0 } else { 7 },
        faults,
        next_actions: Vec::new(),
    })
}
