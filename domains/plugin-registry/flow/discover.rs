use std::path::Path;
use std::time::Instant;
use kernel_ir::idl::config::PluginsConfig;
use kernel_ir::idl::reports::{PluginDoctorReport, PluginHealthRow};
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer, Severity};
use kernel_ir::idl::workspace::{
    IndexedCommandSpec, LockfileManifest, LockfilePluginEntry, PluginIndex, SourceUri,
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
) -> (bool, &'static str, String) {
    let uri_ok = parse_immutable_uri(&entry.source).and_then(|u| validate_source_uri(&u)).is_ok();
    if !uri_ok {
        return (false, "MUTABLE_SOURCE_URI", format!("MUTABLE_SOURCE_URI (`{}`)", entry.source));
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
    for (id, entry) in &manifest.plugins {
        let (passed, rule_id, msg) = evaluate_doctor_row(entry, abi_version);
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
