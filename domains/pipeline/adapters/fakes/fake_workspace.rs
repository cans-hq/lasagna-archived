use std::path::Path;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use plugin_abi::idl::hooks::CompilerSpec;

use crate::core::precedence::PipelineError;
use crate::ports::workspace_io::{DelegateRunnerPort, WorkspaceReaderPort};

pub struct FakeWorkspaceReader {
    pub snapshot: WorkspaceSnapshot,
    pub modules: Vec<ParsedModule>,
    pub l0_diagnostics: Vec<Diagnostic>,
}

impl WorkspaceReaderPort for FakeWorkspaceReader {
    fn verify_head_locks(&self, _root: &Path) -> Result<Vec<Diagnostic>, PipelineError> {
        Ok(self.l0_diagnostics.clone())
    }

    fn load_snapshot(&self, _root: &Path) -> Result<WorkspaceSnapshot, PipelineError> {
        Ok(self.snapshot.clone())
    }

    fn collect_modules(&self, _snap: &WorkspaceSnapshot) -> Result<Vec<ParsedModule>, PipelineError> {
        Ok(self.modules.clone())
    }

    fn dirty_paths(&self, _root: &Path, _base_ref: Option<&str>) -> Result<Vec<String>, PipelineError> {
        Ok(Vec::new())
    }
}

#[derive(Default)]
pub struct FakeDelegateRunner {
    pub diagnostics: Vec<Diagnostic>,
}

impl DelegateRunnerPort for FakeDelegateRunner {
    fn run_compiler(&self, _spec: &CompilerSpec) -> Result<Vec<Diagnostic>, PipelineError> {
        Ok(self.diagnostics.clone())
    }

    fn run_tests(&self, _spec: &CompilerSpec) -> Result<Vec<Diagnostic>, PipelineError> {
        Ok(self.diagnostics.clone())
    }
}
