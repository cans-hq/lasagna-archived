use std::path::Path;

use kernel_ir::idl::module_ir::{ModuleCacheHook, ParsedModule};
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{BaselineFile, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WorkspaceIoError {
    NotImplemented,
    SnapshotFault(String),
    LockTamper(String),
    DelegateFault(String),
}

pub trait WorkspaceReaderPort: Send + Sync {
    fn load_snapshot(&self, root: &Path) -> Result<WorkspaceSnapshot, WorkspaceIoError>;
    fn load_baseline(&self, root: &Path) -> Result<BaselineFile, WorkspaceIoError>;
    fn collect_modules(&self, snap: &WorkspaceSnapshot) -> Result<Vec<ParsedModule>, WorkspaceIoError>;
}

pub trait DelegateRunnerPort: Send + Sync {
    fn run_compilers_batch(&self, specs: &[CompilerSpec]) -> Result<Vec<Diagnostic>, WorkspaceIoError>;
    fn run_tests_batch(&self, specs: &[CompilerSpec]) -> Result<Vec<Diagnostic>, WorkspaceIoError>;
}

pub trait CstPoolPort: Send + Sync {
    fn parse_with_grammars(
        &self,
        snap: &WorkspaceSnapshot,
        grammars: &[LanguageGrammar],
        cache: Option<&dyn ModuleCacheHook>,
    ) -> Result<(Vec<ParsedModule>, Option<f64>), WorkspaceIoError>;
}
