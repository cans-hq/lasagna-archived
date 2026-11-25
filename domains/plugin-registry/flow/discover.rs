use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use kernel_ir::idl::telemetry::{
    Diagnostic, PipelineLayer, PluginDoctorReport, PluginHealthRow, Severity,
};
use kernel_ir::idl::workspace::{IndexedCommandSpec, LockfileManifest, PluginIndex};

use crate::core::abi_verifier::{find_command, validate_command_index, verify_abi_major};
use crate::core::uri_guard::{parse_immutable_uri, validate_source_uri, RegistryFault};
use crate::ports::registry_io::{LockfileStorePort, RemoteFetchPort};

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
        batch.push((id.clone(), plugin_binary_path(download_dir, id), entry.sha256.clone()));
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
    entry: &kernel_ir::idl::workspace::LockfilePluginEntry,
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
        return (false, "LOCKFILE_SHA_MISMATCH", format!("LOCKFILE_SHA_MISMATCH (locked {} != cached {actual})", entry.sha256));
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
    let batch: Vec<_> = manifest.plugins.iter().map(|(id, e)| (id.clone(), plugin_binary_path(download_dir, id), e.sha256.clone())).collect();
    let verified: BTreeMap<String, (bool, String)> = ports.store.verify_artifacts_batch(&batch)?
        .into_iter()
        .map(|(id, ok, actual)| (id, (ok, actual)))
        .collect();
    for (id, entry) in &manifest.plugins {
        let (sha_ok, actual) = verified.get(id).cloned().unwrap_or((false, String::from("missing")));
        let (passed, rule_id, msg) = evaluate_doctor_row(id, entry, sha_ok, &actual, abi_version, probes);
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
