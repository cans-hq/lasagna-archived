use std::path::Path;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use plugin_abi::idl::hooks::CompilerSpec;

pub use crate::core::precedence::PipelineError;
pub use crate::core::stage_plan::CheckOptions;
pub use crate::ports::plugin_host::HookBundle;
pub use crate::ports::workspace_io::{DelegateRunnerPort, WorkspaceReaderPort};

#[derive(Debug, Default)]
pub struct FsWorkspaceReader;

impl WorkspaceReaderPort for FsWorkspaceReader {
    fn verify_head_locks(&self, _root: &Path) -> Result<Vec<Diagnostic>, PipelineError> {
        Err(PipelineError::NotImplemented)
    }

    fn load_snapshot(&self, _root: &Path) -> Result<WorkspaceSnapshot, PipelineError> {
        Err(PipelineError::NotImplemented)
    }

    fn collect_modules(&self, _snap: &WorkspaceSnapshot) -> Result<Vec<ParsedModule>, PipelineError> {
        Err(PipelineError::NotImplemented)
    }

    fn dirty_paths(&self, _root: &Path, _base_ref: Option<&str>) -> Result<Vec<String>, PipelineError> {
        Err(PipelineError::NotImplemented)
    }
}

#[derive(Debug, Default)]
pub struct OsDelegateRunner;

impl DelegateRunnerPort for OsDelegateRunner {
    fn run_compiler(&self, _spec: &CompilerSpec) -> Result<Vec<Diagnostic>, PipelineError> {
        Err(PipelineError::NotImplemented)
    }

    fn run_tests(&self, _spec: &CompilerSpec) -> Result<Vec<Diagnostic>, PipelineError> {
        Err(PipelineError::NotImplemented)
    }
}
