use std::path::Path;

use kernel_ir::idl::module_ir::{ModuleCacheHook, ParsedModule};
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{BaselineFile, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar};

use crate::flow::run_check::PipelinePorts;
use crate::ports::workspace_io::{
    CstPoolPort, DelegateRunnerPort, WorkspaceIoError, WorkspaceReaderPort, WorkspaceWriterPort,
};

#[derive(Debug, Default)]
pub struct FsWorkspaceReader;

impl WorkspaceReaderPort for FsWorkspaceReader {
    fn load_snapshot(&self, _root: &Path) -> Result<WorkspaceSnapshot, WorkspaceIoError> {
        Err(WorkspaceIoError::NotImplemented)
    }

    fn load_baseline(&self, _root: &Path) -> Result<BaselineFile, WorkspaceIoError> {
        Err(WorkspaceIoError::NotImplemented)
    }

    fn collect_modules(&self, _snap: &WorkspaceSnapshot) -> Result<Vec<ParsedModule>, WorkspaceIoError> {
        Err(WorkspaceIoError::NotImplemented)
    }
}

#[derive(Debug, Default)]
pub struct OsDelegateRunner;

impl DelegateRunnerPort for OsDelegateRunner {
    fn run_compilers_batch(&self, _specs: &[CompilerSpec], _max_workers: usize) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
        Err(WorkspaceIoError::NotImplemented)
    }

    fn run_tests_batch(&self, _specs: &[CompilerSpec], _max_workers: usize) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
        Err(WorkspaceIoError::NotImplemented)
    }
}

#[derive(Debug, Default)]
pub struct RayonTreeSitterPool;

impl CstPoolPort for RayonTreeSitterPool {
    fn parse_with_grammars(
        &self,
        _snap: &WorkspaceSnapshot,
        _grammars: &[LanguageGrammar],
        _cache: Option<&dyn ModuleCacheHook>,
    ) -> Result<(Vec<ParsedModule>, Option<f64>), WorkspaceIoError> {
        Err(WorkspaceIoError::NotImplemented)
    }
}

pub fn os_pipeline_ports<'a>(
    reader: &'a FsWorkspaceReader,
    runner: &'a OsDelegateRunner,
    cst_pool: Option<&'a RayonTreeSitterPool>,
    writer: Option<&'a FsWorkspaceWriter>,
) -> PipelinePorts<'a> {
    PipelinePorts {
        reader,
        runner,
        cst_pool: cst_pool.map(|p| p as &dyn CstPoolPort),
        writer: writer.map(|w| w as &dyn WorkspaceWriterPort),
    }
}

#[derive(Debug, Default)]
pub struct FsWorkspaceWriter;

impl WorkspaceWriterPort for FsWorkspaceWriter {
    fn write_repo_map(&self, _root: &Path, _content: &str, _strict: bool) -> Result<(), WorkspaceIoError> {
        Err(WorkspaceIoError::NotImplemented)
    }

    fn write_baseline(&self, _root: &Path, _baseline: &BaselineFile) -> Result<(), WorkspaceIoError> {
        Err(WorkspaceIoError::NotImplemented)
    }
}
