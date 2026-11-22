use std::path::{Path, PathBuf};

use kernel_ir::idl::telemetry::{
    Diagnostic, PipelineLayer, PluginDoctorReport, PluginHealthRow, Severity,
};
use kernel_ir::idl::workspace::{IndexedCommandSpec, LockfileManifest, PluginIndex};

use crate::core::abi_verifier::{
    find_command, validate_command_index, verify_abi_major,
};
use crate::core::uri_guard::{parse_immutable_uri, validate_source_uri, RegistryError};
use crate::ports::registry_io::LockfileStorePort;

pub fn load_verified_index(
    store: &dyn LockfileStorePort,
    index_path: &Path,
) -> Result<PluginIndex, RegistryError> {
    let index = store.read_index(index_path)?;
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
    verify_abi_major(host_abi, plugin_abi)
}

pub fn plugin_binary_path(download_dir: &Path, id: &str) -> PathBuf {
    download_dir.join(format!("{id}{}", std::env::consts::EXE_SUFFIX))
}

pub fn verify_locked_plugins(
    lockfile_path: &Path,
    download_dir: &Path,
    store: &dyn LockfileStorePort,
) -> Result<LockfileManifest, RegistryError> {
    let manifest = store.read_lockfile(lockfile_path)?;
    let mut batch = Vec::new();
    for (id, entry) in &manifest.plugins {
        let uri = parse_immutable_uri(&entry.source)?;
        validate_source_uri(&uri)?;
        batch.push((id.clone(), plugin_binary_path(download_dir, id), entry.sha256.clone()));
    }
    for (id, ok, _) in store.verify_artifacts_batch(&batch)? {
        if !ok {
            return Err(RegistryError::DigestMismatch { plugin_id: id });
        }
    }
    Ok(manifest)
}

pub fn doctor_locked_plugins(
    lockfile_path: &Path,
    download_dir: &Path,
    abi_version: &str,
    stdio_timeout_ms: u64,
    env_scrub_count: u32,
    store: &dyn LockfileStorePort,
) -> Result<PluginDoctorReport, RegistryError> {
    let manifest = store.read_lockfile(lockfile_path)?;
    let mut rows = Vec::new();
    let mut faults = Vec::new();
    for (id, entry) in &manifest.presets {
        let passed = parse_immutable_uri(&entry.source).and_then(|u| validate_source_uri(&u)).is_ok();
        rows.push(PluginHealthRow {
            id: id.clone(),
            runtime: "preset".into(),
            passed,
            diagnostic: if passed { format!("sha256: {} verified", entry.sha256) } else { "MUTABLE_SOURCE_URI".into() },
        });
    }
    let batch: Vec<_> = manifest
        .plugins
        .iter()
        .map(|(id, e)| (id.clone(), plugin_binary_path(download_dir, id), e.sha256.clone()))
        .collect();
    let verified = store.verify_artifacts_batch(&batch)?;
    for ((id, entry), (_, sha_ok, actual)) in manifest.plugins.iter().zip(verified) {
        let uri_ok = parse_immutable_uri(&entry.source).and_then(|u| validate_source_uri(&u)).is_ok();
        let passed = uri_ok && sha_ok;
        let (rule_id, msg) = if !uri_ok {
            ("MUTABLE_SOURCE_URI", format!("MUTABLE_SOURCE_URI (`{}`)", entry.source))
        } else if !sha_ok {
            ("LOCKFILE_SHA_MISMATCH", format!("LOCKFILE_SHA_MISMATCH (locked {} != cached {actual})", entry.sha256))
        } else {
            ("", format!("abi: {abi_version} · verified"))
        };
        rows.push(PluginHealthRow {
            id: id.clone(),
            runtime: entry.runtime.clone().unwrap_or_else(|| "stdio".into()),
            passed,
            diagnostic: msg.clone(),
        });
        if !passed {
            faults.push(Diagnostic {
                rule_id: rule_id.into(),
                severity: Severity::Error,
                domain: None,
                file: lockfile_path.to_path_buf(),
                span: None,
                message: msg,
                agent_fix_hint: "lasagna plugin fetch --frozen".into(),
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
