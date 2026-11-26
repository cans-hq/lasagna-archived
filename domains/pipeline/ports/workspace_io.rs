use std::path::{Path, PathBuf};

use kernel_ir::idl::module_ir::{ModuleCacheHook, ParsedModule};
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{BaselineFile, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar};

/// Port-level IO error. Declared `pub` so the (crate-private) port traits can
/// mention it in `pub` method signatures without tripping the
/// `private_interfaces` lint; the `ports` module itself stays crate-private,
/// so the type never escapes the crate boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceIoError {
    /// Reserved channel for adapters whose behavior is deliberately
    /// policy-deferred (surfaced as `PipelineError::NotImplemented`); no P3
    /// adapter currently defers.
    #[allow(dead_code)]
    NotImplemented,
    SnapshotFault(String),
    /// Reserved channel for lockfile tamper detection (L0 git-anchored
    /// verification lives in the containment scope guard, not the IO ports).
    #[allow(dead_code)]
    LockTamper(String),
    RepoMapDrift(String),
    DelegateFault(String),
}

pub trait WorkspaceReaderPort: Send + Sync {
    fn load_snapshot(&self, root: &Path) -> Result<WorkspaceSnapshot, WorkspaceIoError>;
    fn load_baseline(&self, root: &Path) -> Result<BaselineFile, WorkspaceIoError>;
    fn verify_l0_lockfiles(&self, root: &Path) -> Result<Vec<Diagnostic>, WorkspaceIoError>;
    fn collect_modules(&self, snap: &WorkspaceSnapshot) -> Result<Vec<ParsedModule>, WorkspaceIoError>;
}

pub trait DelegateRunnerPort: Send + Sync {
    fn run_compilers_batch(&self, specs: &[CompilerSpec], max_workers: usize) -> Result<Vec<Diagnostic>, WorkspaceIoError>;
    fn run_tests_batch(&self, specs: &[CompilerSpec], max_workers: usize) -> Result<Vec<Diagnostic>, WorkspaceIoError>;
}

pub trait CstPoolPort: Send + Sync {
    fn parse_with_grammars(
        &self,
        snap: &WorkspaceSnapshot,
        grammars: &[LanguageGrammar],
        cache: Option<&dyn ModuleCacheHook>,
    ) -> Result<(Vec<ParsedModule>, Option<f64>), WorkspaceIoError>;
}

pub trait WorkspaceWriterPort: Send + Sync {
    fn write_repo_map(&self, root: &Path, content: &str, strict: bool) -> Result<(), WorkspaceIoError>;
    fn write_baseline(&self, root: &Path, baseline: &BaselineFile) -> Result<(), WorkspaceIoError>;
    fn write_harnesses(&self, updates: &[(PathBuf, String)]) -> Result<(), WorkspaceIoError>;
}
