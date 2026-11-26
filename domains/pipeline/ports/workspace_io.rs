use std::path::{Path, PathBuf};
use kernel_ir::idl::module_ir::{ModuleCacheHook, ParsedModule};
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{BaselineFile, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar};
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceIoError {
    #[allow(dead_code)]
    NotImplemented,
    SnapshotFault(String),
    #[allow(dead_code)]
    LockTamper(String),
    RepoMapDrift(String),
    DelegateFault(String),
    /// CST pool faults: grammar or `.scm` query compilation failures (L3).
    CstFault(String),
}
pub trait WorkspaceReaderPort: Send + Sync {
    fn load_snapshot(&self, root: &Path) -> Result<WorkspaceSnapshot, WorkspaceIoError>;
    fn load_baseline(&self, root: &Path) -> Result<BaselineFile, WorkspaceIoError>;
    fn verify_l0_lockfiles(&self, root: &Path) -> Result<Vec<Diagnostic>, WorkspaceIoError>;
    fn collect_modules(
        &self,
        snap: &WorkspaceSnapshot,
    ) -> Result<Vec<ParsedModule>, WorkspaceIoError>;
}
pub trait DelegateRunnerPort: Send + Sync {
    fn run_compilers_batch(
        &self,
        specs: &[CompilerSpec],
        max_workers: usize,
    ) -> Result<Vec<Diagnostic>, WorkspaceIoError>;
    fn run_tests_batch(
        &self,
        specs: &[CompilerSpec],
        max_workers: usize,
    ) -> Result<Vec<Diagnostic>, WorkspaceIoError>;
}
pub trait CstPoolPort: Send + Sync {
    fn parse_with_grammars(
        &self,
        snap: &WorkspaceSnapshot,
        grammars: &[LanguageGrammar],
        cache: Option<&dyn ModuleCacheHook>,
        baseline_digest: Option<[u8; 32]>,
    ) -> Result<(Vec<ParsedModule>, Option<f64>), WorkspaceIoError>;
}
pub trait WorkspaceWriterPort: Send + Sync {
    fn write_repo_map(
        &self,
        root: &Path,
        content: &str,
        strict: bool,
    ) -> Result<(), WorkspaceIoError>;
    fn write_baseline(&self, root: &Path, baseline: &BaselineFile) -> Result<(), WorkspaceIoError>;
    fn write_harnesses(&self, updates: &[(PathBuf, String)]) -> Result<(), WorkspaceIoError>;
}
