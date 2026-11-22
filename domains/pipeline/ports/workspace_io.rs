use std::path::Path;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, UnitScopeSpec};
use kernel_ir::idl::workspace::{BaselineFile, DomainId, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar};

use crate::core::precedence::PipelineError;

pub trait WorkspaceReaderPort: Send + Sync {
    fn verify_head_locks(&self, root: &Path) -> Result<Vec<Diagnostic>, PipelineError>;
    fn load_snapshot(&self, root: &Path) -> Result<WorkspaceSnapshot, PipelineError>;
    fn load_baseline(&self, root: &Path) -> Result<BaselineFile, PipelineError>;
    fn collect_modules(&self, snap: &WorkspaceSnapshot) -> Result<Vec<ParsedModule>, PipelineError>;
    fn dirty_paths(&self, root: &Path, base_ref: Option<&str>) -> Result<Vec<String>, PipelineError>;
    fn head_metadata(&self, root: &Path) -> Result<(String, String), PipelineError>;
}

pub trait DelegateRunnerPort: Send + Sync {
    fn run_compilers_batch(&self, specs: &[CompilerSpec]) -> Result<Vec<Diagnostic>, PipelineError>;
    fn run_tests_batch(&self, specs: &[CompilerSpec]) -> Result<Vec<Diagnostic>, PipelineError>;
}

pub trait CstPoolPort: Send + Sync {
    fn parse_with_grammars(
        &self,
        snap: &WorkspaceSnapshot,
        grammars: &[LanguageGrammar],
        cache: Option<&dyn CacheBridgePort>,
    ) -> Result<(Vec<ParsedModule>, Option<f64>), PipelineError>;
}

pub trait ScopeVerifyPort: Send + Sync {
    fn verify_l0_hard_locks(&self, root: &Path, hard_locks: &[String]) -> Result<Vec<Diagnostic>, PipelineError>;
    fn verify_l6_scope_batch(
        &self,
        root: &Path,
        scope: &ExecutionScope,
        units: &[UnitScopeSpec],
        legacy_paths: &[std::path::PathBuf],
    ) -> Result<Vec<Diagnostic>, PipelineError>;
}

pub trait CacheBridgePort: Send + Sync {
    fn cached_modules_batch(&self, keys: &[(Option<DomainId>, [u8; 32])]) -> Vec<Option<ParsedModule>>;
    fn store_modules_batch(&self, modules: &[ParsedModule]) -> Result<(), PipelineError>;
}
