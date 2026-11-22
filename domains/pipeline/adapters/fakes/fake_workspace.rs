use std::path::Path;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, UnitScopeSpec};
use kernel_ir::idl::workspace::{BaselineFile, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar};

use crate::core::precedence::PipelineError;
use crate::ports::workspace_io::{
    CacheBridgePort, CstPoolPort, DelegateRunnerPort, ScopeVerifyPort, WorkspaceReaderPort,
};

pub struct FakeWorkspaceReader {
    pub snapshot: WorkspaceSnapshot,
    pub modules: Vec<ParsedModule>,
    pub l0_diagnostics: Vec<Diagnostic>,
}

impl WorkspaceReaderPort for FakeWorkspaceReader {
    fn verify_head_locks(&self, _root: &Path) -> Result<Vec<Diagnostic>, PipelineError> {
        todo!("fake verify head hard locks")
    }

    fn load_snapshot(&self, _root: &Path) -> Result<WorkspaceSnapshot, PipelineError> {
        todo!("fake load WorkspaceSnapshot")
    }

    fn load_baseline(&self, _root: &Path) -> Result<BaselineFile, PipelineError> {
        todo!("fake load BaselineFile")
    }

    fn collect_modules(&self, _snap: &WorkspaceSnapshot) -> Result<Vec<ParsedModule>, PipelineError> {
        todo!("fake collect ParsedModules")
    }

    fn dirty_paths(&self, _root: &Path, _base_ref: Option<&str>) -> Result<Vec<String>, PipelineError> {
        todo!("fake list dirty paths vs base ref")
    }

    fn head_metadata(&self, _root: &Path) -> Result<(String, String), PipelineError> {
        todo!("fake resolve git ref and sha")
    }
}

#[derive(Default)]
pub struct FakeDelegateRunner {
    pub diagnostics: Vec<Diagnostic>,
}

impl DelegateRunnerPort for FakeDelegateRunner {
    fn run_compilers_batch(&self, _specs: &[CompilerSpec]) -> Result<Vec<Diagnostic>, PipelineError> {
        todo!("fake run compiler batch")
    }

    fn run_tests_batch(&self, _specs: &[CompilerSpec]) -> Result<Vec<Diagnostic>, PipelineError> {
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
        _cache: Option<&dyn CacheBridgePort>,
    ) -> Result<(Vec<ParsedModule>, Option<f64>), PipelineError> {
        todo!("fake parse modules via grammar pool")
    }
}

#[derive(Default)]
pub struct FakeScopeVerify {
    pub diagnostics: Vec<Diagnostic>,
}

impl ScopeVerifyPort for FakeScopeVerify {
    fn verify_l0_hard_locks(&self, _root: &Path, _hard_locks: &[String]) -> Result<Vec<Diagnostic>, PipelineError> {
        todo!("fake verify L0 hard locks")
    }

    fn verify_l6_scope_batch(
        &self,
        _root: &Path,
        _scope: &ExecutionScope,
        _units: &[UnitScopeSpec],
        _legacy_paths: &[std::path::PathBuf],
    ) -> Result<Vec<Diagnostic>, PipelineError> {
        todo!("fake verify L6 scope batch")
    }
}
