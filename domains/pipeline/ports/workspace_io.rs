use std::path::Path;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use plugin_abi::idl::hooks::CompilerSpec;

use crate::core::precedence::PipelineError;

pub trait WorkspaceReaderPort: Send + Sync {
    fn verify_head_locks(&self, root: &Path) -> Result<Vec<Diagnostic>, PipelineError>;
    fn load_snapshot(&self, root: &Path) -> Result<WorkspaceSnapshot, PipelineError>;
    fn collect_modules(&self, snap: &WorkspaceSnapshot) -> Result<Vec<ParsedModule>, PipelineError>;
    fn dirty_paths(&self, root: &Path, base_ref: Option<&str>) -> Result<Vec<String>, PipelineError>;
}

pub trait DelegateRunnerPort: Send + Sync {
    fn run_compiler(&self, spec: &CompilerSpec) -> Result<Vec<Diagnostic>, PipelineError>;
    fn run_tests(&self, spec: &CompilerSpec) -> Result<Vec<Diagnostic>, PipelineError>;
}
