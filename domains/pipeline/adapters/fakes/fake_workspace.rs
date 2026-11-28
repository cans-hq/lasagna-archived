use std::path::{Path, PathBuf};
use kernel_ir::idl::module_ir::{ModuleCacheHook, ParsedModule};
use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, UnitScopeSpec};
use kernel_ir::idl::workspace::{BaselineFile, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar, LanguagePlugin, PluginErr, ScopeVerifyHook};
use crate::ports::workspace_io::{
    CstPoolPort, DelegateRunnerPort, WorkspaceIoError, WorkspaceReaderPort, WorkspaceWriterPort,
};
pub struct FakeWorkspaceReader {
    pub snapshot: WorkspaceSnapshot,
    pub modules: Vec<ParsedModule>,
    pub l0_diagnostics: Vec<Diagnostic>,
    pub baseline: BaselineFile,
}
impl FakeWorkspaceReader {
    #[allow(dead_code)]
    fn baseline_fixture() -> BaselineFile {
        BaselineFile { schema_version: 1, entries: Vec::new() }
    }
}
impl WorkspaceReaderPort for FakeWorkspaceReader {
    fn read_text_file(&self, path: &Path) -> String {
        std::fs::read_to_string(path).unwrap_or_default()
    }
    fn load_snapshot(&self, _root: &Path) -> Result<WorkspaceSnapshot, WorkspaceIoError> {
        Ok(self.snapshot.clone())
    }
    fn load_baseline(&self, _root: &Path) -> Result<BaselineFile, WorkspaceIoError> {
        Ok(self.baseline.clone())
    }
    fn verify_l0_lockfiles(&self, _root: &Path) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
        Ok(self.l0_diagnostics.clone())
    }
    fn collect_modules(
        &self,
        _snap: &WorkspaceSnapshot,
        _langs: &[&dyn plugin_abi::idl::hooks::LanguagePlugin],
    ) -> Result<Vec<ParsedModule>, WorkspaceIoError> {
        Ok(self.modules.clone())
    }
}
#[derive(Default)]
pub struct FakeDelegateRunner {
    pub diagnostics: Vec<Diagnostic>,
}
impl DelegateRunnerPort for FakeDelegateRunner {
    fn run_compilers_batch(
        &self,
        specs: &[CompilerSpec],
        _max_workers: usize,
    ) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
        if specs.is_empty() {
            return Ok(Vec::new());
        }
        Ok(self.diagnostics.clone())
    }
    fn run_tests_batch(
        &self,
        specs: &[CompilerSpec],
        _max_workers: usize,
    ) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
        if specs.is_empty() {
            return Ok(Vec::new());
        }
        Ok(self.diagnostics.clone())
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
        _langs: &[&dyn LanguagePlugin],
        _cache: Option<&dyn ModuleCacheHook>,
        _baseline_digest: Option<[u8; 32]>,
    ) -> Result<(Vec<ParsedModule>, Option<f64>), WorkspaceIoError> {
        Ok((self.modules.clone(), None))
    }
    fn stage_workspace(
        &self,
        _snap: &WorkspaceSnapshot,
        _langs: &[&dyn LanguagePlugin],
    ) -> Result<Vec<crate::adapters::file_stage::StagedFile>, WorkspaceIoError> {
        // The fake never touches the filesystem: no staged files exist, so
        // callers fall back to the reader's light module pass.
        Ok(Vec::new())
    }
    fn parse_staged(
        &self,
        _snap: &WorkspaceSnapshot,
        _staged: &[crate::adapters::file_stage::StagedFile],
        _grammars: &[LanguageGrammar],
        _langs: &[&dyn LanguagePlugin],
        _cache: Option<&dyn ModuleCacheHook>,
        _baseline_digest: Option<[u8; 32]>,
    ) -> Result<(Vec<ParsedModule>, Option<f64>), WorkspaceIoError> {
        Ok((self.modules.clone(), None))
    }
}
#[derive(Default)]
pub struct FakeScopeVerify {
    pub diagnostics: Vec<Diagnostic>,
    pub dirty: Vec<String>,
    pub head: Option<(String, String)>,
}
impl ScopeVerifyHook for FakeScopeVerify {
    fn is_main_worktree(&self, root: &Path) -> bool {
        // Derived from the input (the fake has no repository handle).
        !root.as_os_str().is_empty()
    }
    fn verify_l0_hard_locks(
        &self,
        _root: &Path,
        _hard_locks: &[String],
    ) -> Result<Vec<Diagnostic>, PluginErr> {
        Ok(self.diagnostics.clone())
    }
    fn verify_l6_scope_batch(
        &self,
        _root: &Path,
        _scope: &ExecutionScope,
        _units: &[UnitScopeSpec],
        _legacy_paths: &[PathBuf],
    ) -> Result<Vec<Diagnostic>, PluginErr> {
        Ok(self.diagnostics.clone())
    }
    fn dirty_paths(&self, _root: &Path, _base_ref: Option<&str>) -> Result<Vec<String>, PluginErr> {
        Ok(self.dirty.clone())
    }
    fn head_metadata(&self, _root: &Path) -> Result<(String, String), PluginErr> {
        Ok(self
            .head
            .clone()
            .unwrap_or_else(|| ("refs/heads/main".to_string(), "0".repeat(40))))
    }
}
/// Recording fake (WO p3stab): the writer records every write it accepted
/// instead of a hollow `Ok(())` body — a no-op fake is indistinguishable
/// from a dropped write at the call site, so the double now leaves evidence.
#[derive(Default)]
pub struct FakeWorkspaceWriter {
    pub repo_map_writes: std::sync::atomic::AtomicUsize,
    pub baseline_writes: std::sync::atomic::AtomicUsize,
    pub harness_write_batches: std::sync::atomic::AtomicUsize,
}
impl WorkspaceWriterPort for FakeWorkspaceWriter {
    fn write_repo_map(&self, _root: &Path, _content: &str, _strict: bool, _main_worktree: bool) -> Result<(), WorkspaceIoError> {
        self.repo_map_writes.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }
    fn write_baseline(&self, _root: &Path, _baseline: &BaselineFile) -> Result<(), WorkspaceIoError> {
        self.baseline_writes.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }
    fn write_harnesses(&self, _updates: &[(PathBuf, String)]) -> Result<(), WorkspaceIoError> {
        self.harness_write_batches.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }
}
