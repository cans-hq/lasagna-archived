//! Deterministic in-memory fakes for the pipeline ports (P3). Zero
//! filesystem IO — every method returns the fixture data it was constructed
//! with or honest empty defaults, mirroring the port contracts exactly.

use std::path::{Path, PathBuf};

use kernel_ir::idl::module_ir::{ModuleCacheHook, ParsedModule};
use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, UnitScopeSpec};
use kernel_ir::idl::workspace::{BaselineFile, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar, PluginErr, ScopeVerifyHook};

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
    /// Default empty ratchet for fixture construction (kept as an associated
    /// helper so future P4 harnesses share one canonical empty baseline).
    #[allow(dead_code)]
    fn baseline_fixture() -> BaselineFile {
        BaselineFile { schema_version: 1, entries: Vec::new() }
    }
}

impl WorkspaceReaderPort for FakeWorkspaceReader {
    /// Replay the fixture snapshot (root is ignored — zero IO).
    fn load_snapshot(&self, _root: &Path) -> Result<WorkspaceSnapshot, WorkspaceIoError> {
        Ok(self.snapshot.clone())
    }

    /// Replay the fixture baseline (empty ratchet by default).
    fn load_baseline(&self, _root: &Path) -> Result<BaselineFile, WorkspaceIoError> {
        Ok(self.baseline.clone())
    }

    /// Replay the fixture L0 diagnostics (clean by default).
    fn verify_l0_lockfiles(&self, _root: &Path) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
        Ok(self.l0_diagnostics.clone())
    }

    /// Replay the fixture modules (empty batch by default).
    fn collect_modules(&self, _snap: &WorkspaceSnapshot) -> Result<Vec<ParsedModule>, WorkspaceIoError> {
        Ok(self.modules.clone())
    }
}

#[derive(Default)]
pub struct FakeDelegateRunner {
    pub diagnostics: Vec<Diagnostic>,
}

impl DelegateRunnerPort for FakeDelegateRunner {
    /// Replay the fixture compiler diagnostics for every spec batch (empty by
    /// default — the fake runner never executes delegates).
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

    /// Replay the fixture test diagnostics for every spec batch.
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
    /// Replay the fixture modules with no cache telemetry (hit ratio unknown
    /// — the fake never touches a cache hook).
    fn parse_with_grammars(
        &self,
        _snap: &WorkspaceSnapshot,
        _grammars: &[LanguageGrammar],
        _cache: Option<&dyn ModuleCacheHook>,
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
    /// Replay the fixture L0 hard-lock diagnostics (clean by default).
    fn verify_l0_hard_locks(
        &self,
        _root: &Path,
        _hard_locks: &[String],
    ) -> Result<Vec<Diagnostic>, PluginErr> {
        Ok(self.diagnostics.clone())
    }

    /// Replay the fixture L6 scope diagnostics (clean by default).
    fn verify_l6_scope_batch(
        &self,
        _root: &Path,
        _scope: &ExecutionScope,
        _units: &[UnitScopeSpec],
        _legacy_paths: &[PathBuf],
    ) -> Result<Vec<Diagnostic>, PluginErr> {
        Ok(self.diagnostics.clone())
    }

    /// Replay the fixture dirty path list (no dirty files by default).
    fn dirty_paths(&self, _root: &Path, _base_ref: Option<&str>) -> Result<Vec<String>, PluginErr> {
        Ok(self.dirty.clone())
    }

    /// Replay the fixture head metadata or a deterministic synthetic HEAD.
    fn head_metadata(&self, _root: &Path) -> Result<(String, String), PluginErr> {
        Ok(self
            .head
            .clone()
            .unwrap_or_else(|| ("refs/heads/main".to_string(), "0".repeat(40))))
    }
}

#[derive(Default)]
pub struct FakeWorkspaceWriter;

impl WorkspaceWriterPort for FakeWorkspaceWriter {
    /// Accept writes without touching the filesystem (record-keeping lives
    /// in the P4 harness wiring).
    fn write_repo_map(&self, _root: &Path, _content: &str, _strict: bool) -> Result<(), WorkspaceIoError> {
        Ok(())
    }

    /// Accept baseline writes without touching the filesystem.
    fn write_baseline(&self, _root: &Path, _baseline: &BaselineFile) -> Result<(), WorkspaceIoError> {
        Ok(())
    }

    /// Accept harness writes without touching the filesystem.
    fn write_harnesses(&self, _updates: &[(PathBuf, String)]) -> Result<(), WorkspaceIoError> {
        Ok(())
    }
}
