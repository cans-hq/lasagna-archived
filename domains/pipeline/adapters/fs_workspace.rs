use std::path::Path;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, UnitScopeSpec};
use kernel_ir::idl::workspace::{BaselineFile, DomainId, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar};

pub use crate::core::precedence::PipelineError;
pub use crate::core::stage_plan::CheckOptions;
pub use crate::ports::plugin_host::HookBundle;
pub use crate::ports::workspace_io::{
    CacheBridgePort, CstPoolPort, DelegateRunnerPort, ScopeVerifyPort, WorkspaceReaderPort,
};

#[derive(Debug, Default)]
pub struct FsWorkspaceReader;

impl WorkspaceReaderPort for FsWorkspaceReader {
    fn verify_head_locks(&self, _root: &Path) -> Result<Vec<Diagnostic>, PipelineError> {
        Err(PipelineError::NotImplemented)
    }

    fn load_snapshot(&self, _root: &Path) -> Result<WorkspaceSnapshot, PipelineError> {
        Err(PipelineError::NotImplemented)
    }

    fn load_baseline(&self, _root: &Path) -> Result<BaselineFile, PipelineError> {
        Err(PipelineError::NotImplemented)
    }

    fn collect_modules(&self, _snap: &WorkspaceSnapshot) -> Result<Vec<ParsedModule>, PipelineError> {
        Err(PipelineError::NotImplemented)
    }

    fn dirty_paths(&self, _root: &Path, _base_ref: Option<&str>) -> Result<Vec<String>, PipelineError> {
        Err(PipelineError::NotImplemented)
    }

    fn head_metadata(&self, _root: &Path) -> Result<(String, String), PipelineError> {
        Err(PipelineError::NotImplemented)
    }
}

#[derive(Debug, Default)]
pub struct OsDelegateRunner;

impl DelegateRunnerPort for OsDelegateRunner {
    fn run_compilers_batch(&self, _specs: &[CompilerSpec]) -> Result<Vec<Diagnostic>, PipelineError> {
        Err(PipelineError::NotImplemented)
    }

    fn run_tests_batch(&self, _specs: &[CompilerSpec]) -> Result<Vec<Diagnostic>, PipelineError> {
        Err(PipelineError::NotImplemented)
    }
}

#[derive(Debug, Default)]
pub struct RayonTreeSitterPool;

impl CstPoolPort for RayonTreeSitterPool {
    fn parse_with_grammars(
        &self,
        _snap: &WorkspaceSnapshot,
        _grammars: &[LanguageGrammar],
        _cache: Option<&dyn CacheBridgePort>,
    ) -> Result<(Vec<ParsedModule>, Option<f64>), PipelineError> {
        Err(PipelineError::NotImplemented)
    }
}

#[derive(Debug, Default)]
pub struct NoopScopeGuard;

impl ScopeVerifyPort for NoopScopeGuard {
    fn verify_l0_hard_locks(&self, _root: &Path, _hard_locks: &[String]) -> Result<Vec<Diagnostic>, PipelineError> {
        Err(PipelineError::NotImplemented)
    }

    fn verify_l6_scope_batch(
        &self,
        _root: &Path,
        _scope: &ExecutionScope,
        _units: &[UnitScopeSpec],
        _legacy_paths: &[std::path::PathBuf],
    ) -> Result<Vec<Diagnostic>, PipelineError> {
        Err(PipelineError::NotImplemented)
    }
}

#[derive(Debug, Default)]
pub struct NullCacheBridge;

impl CacheBridgePort for NullCacheBridge {
    fn cached_modules_batch(&self, keys: &[(Option<DomainId>, [u8; 32])]) -> Vec<Option<ParsedModule>> {
        vec![None; keys.len()]
    }
    fn store_modules_batch(&self, _modules: &[ParsedModule]) -> Result<(), PipelineError> {
        Err(PipelineError::NotImplemented)
    }
}
