use std::path::Path;

use kernel_ir::idl::module_ir::{ModuleCacheHook, ParsedModule};
use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, UnitScopeSpec};
use kernel_ir::idl::workspace::{BaselineFile, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar, PluginErr, ScopeVerifyHook};

use crate::flow::run_check::PipelinePorts;
use crate::ports::workspace_io::{
    CstPoolPort, DelegateRunnerPort, WorkspaceIoError, WorkspaceReaderPort, WorkspaceWriterPort,
};

pub struct FakeWorkspaceReader {
    pub snapshot: WorkspaceSnapshot,
    pub modules: Vec<ParsedModule>,
    pub l0_diagnostics: Vec<Diagnostic>,
}

impl WorkspaceReaderPort for FakeWorkspaceReader {
    fn load_snapshot(&self, _root: &Path) -> Result<WorkspaceSnapshot, WorkspaceIoError> {
        todo!("fake load WorkspaceSnapshot")
    }

    fn load_baseline(&self, _root: &Path) -> Result<BaselineFile, WorkspaceIoError> {
        todo!("fake load BaselineFile")
    }

    fn collect_modules(&self, _snap: &WorkspaceSnapshot) -> Result<Vec<ParsedModule>, WorkspaceIoError> {
        todo!("fake collect ParsedModules")
    }
}

#[derive(Default)]
pub struct FakeDelegateRunner {
    pub diagnostics: Vec<Diagnostic>,
}

impl DelegateRunnerPort for FakeDelegateRunner {
    fn run_compilers_batch(&self, _specs: &[CompilerSpec], _max_workers: usize) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
        todo!("fake run compiler batch")
    }

    fn run_tests_batch(&self, _specs: &[CompilerSpec], _max_workers: usize) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
        todo!("fake run test batch")
    }
}

#[derive(Default)]
pub struct FakeCstPool {
    pub modules: Vec<ParsedModule>,
}

impl CstPoolPort for FakeCstPool {
    fn parse_with_grammars(
        &self,
        _snap: &WorkspaceSnapshot,
        _grammars: &[LanguageGrammar],
        _cache: Option<&dyn ModuleCacheHook>,
    ) -> Result<(Vec<ParsedModule>, Option<f64>), WorkspaceIoError> {
        todo!("fake parse modules via grammar pool")
    }
}

#[derive(Default)]
pub struct FakeScopeVerify {
    pub diagnostics: Vec<Diagnostic>,
}

impl ScopeVerifyHook for FakeScopeVerify {
    fn verify_l0_hard_locks(&self, _root: &Path, _hard_locks: &[String]) -> Result<Vec<Diagnostic>, PluginErr> {
        todo!("fake verify L0 hard locks")
    }

    fn verify_l6_scope_batch(
        &self,
        _root: &Path,
        _scope: &ExecutionScope,
        _units: &[UnitScopeSpec],
        _legacy_paths: &[std::path::PathBuf],
    ) -> Result<Vec<Diagnostic>, PluginErr> {
        todo!("fake verify L6 scope batch")
    }

    fn dirty_paths(&self, _root: &Path, _base_ref: Option<&str>) -> Result<Vec<String>, PluginErr> {
        todo!("fake dirty paths")
    }

    fn head_metadata(&self, _root: &Path) -> Result<(String, String), PluginErr> {
        todo!("fake head metadata")
    }
}

pub fn fake_pipeline_ports<'a>(
    reader: &'a FakeWorkspaceReader,
    runner: &'a FakeDelegateRunner,
    cst_pool: Option<&'a FakeCstPool>,
    writer: Option<&'a FakeWorkspaceWriter>,
) -> PipelinePorts<'a> {
    PipelinePorts {
        reader,
        runner,
        cst_pool: cst_pool.map(|p| p as &dyn CstPoolPort),
        writer: writer.map(|w| w as &dyn WorkspaceWriterPort),
    }
}

#[derive(Default)]
pub struct FakeWorkspaceWriter;

impl WorkspaceWriterPort for FakeWorkspaceWriter {
    fn write_repo_map(&self, _root: &Path, _content: &str, _strict: bool) -> Result<(), WorkspaceIoError> {
        todo!("fake write REPO_MAP.md")
    }

    fn write_baseline(&self, _root: &Path, _baseline: &BaselineFile) -> Result<(), WorkspaceIoError> {
        todo!("fake write baseline.json")
    }
}
