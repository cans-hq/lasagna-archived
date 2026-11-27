use std::path::Path;
use std::time::Instant;
use kernel_ir::idl::reports::CodegenReport;
use plugin_abi::idl::hooks::PluginErr;

use crate::core::{compiler, registry};
use crate::ports::IdlCompilerPort;

pub fn compile_idl(
    idl_path: &Path,
    out_dir: &Path,
    strict: bool,
    port: &dyn IdlCompilerPort,
) -> Result<CodegenReport, PluginErr> {
    let (idl_hash, gen_hash) = port
        .invoke_generator(idl_path, out_dir, strict)
        .map_err(|message| PluginErr { code: "CODEGEN_FAULT".into(), message })?;
    let committed = port
        .committed_gen_hash(idl_path)
        .map_err(|message| PluginErr { code: "CODEGEN_FAULT".into(), message })?;
    // The wall clock lives in the flow layer (core/ stays pure — no
    // std::time): time the report build and stamp elapsed_ms here.
    let started = Instant::now();
    let mut report = compiler::build_report(idl_path, strict, &idl_hash, &gen_hash, committed)?;
    report.elapsed_ms = started.elapsed().as_millis() as u64;
    Ok(report)
}

pub fn supported_idls() -> Vec<String> {
    registry::SUPPORTED.iter().map(|s| (*s).into()).collect()
}
