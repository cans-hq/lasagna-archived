use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use kernel_ir::idl::config::ResolvedGlobalConfig;
use kernel_ir::idl::module_ir::{ModuleCacheHook, ParsedModule};
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::{BaselineFile, LockedPlugin, LockedPreset, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar, LanguagePlugin};

use crate::adapters::file_stage::StagedFile;
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceIoError {
    #[allow(dead_code)]
    NotImplemented,
    SnapshotFault(String),
    #[allow(dead_code)]
    LockTamper(String),
    RepoMapDrift(String),
    DelegateFault(String),
    CstFault(String),
}
pub trait WorkspaceReaderPort: Send + Sync {
    fn load_snapshot(&self, root: &Path) -> Result<WorkspaceSnapshot, WorkspaceIoError>;
    fn load_baseline(&self, root: &Path) -> Result<BaselineFile, WorkspaceIoError>;
    fn verify_l0_lockfiles(&self, root: &Path) -> Result<Vec<Diagnostic>, WorkspaceIoError>;
    /// Bounded read of an existing UTF-8 file; empty string when unreadable.
    fn read_text_file(&self, path: &Path) -> String;
    fn collect_modules(
        &self,
        snap: &WorkspaceSnapshot,
        langs: &[&dyn LanguagePlugin],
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
        langs: &[&dyn LanguagePlugin],
        cache: Option<&dyn ModuleCacheHook>,
        baseline_digest: Option<[u8; 32]>,
    ) -> Result<(Vec<ParsedModule>, Option<f64>), WorkspaceIoError>;
    /// Stage the workspace once: a single bounded read + hash + pragma
    /// scan of every snapshot file, keeping only metadata (`StagedFile`:
    /// hash, byte length, pragmas) so the light (L1/L2) pass and the follow-up
    /// tree-sitter parse share one I/O pass without buffering the whole
    /// repo's raw bytes (WO Agent 3 task 5 + A1 task 6).
    fn stage_workspace(
        &self,
        snap: &WorkspaceSnapshot,
        langs: &[&dyn LanguagePlugin],
    ) -> Result<Vec<StagedFile>, WorkspaceIoError>;
    /// Tree-sitter parse of already-staged files (source bytes re-read on
    /// demand inside the cache-miss workers, one file at a time);
    /// `parse_with_grammars` is exactly `stage_workspace` + this.
    fn parse_staged(
        &self,
        snap: &WorkspaceSnapshot,
        staged: &[StagedFile],
        grammars: &[LanguageGrammar],
        langs: &[&dyn LanguagePlugin],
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
        main_worktree: bool,
    ) -> Result<(), WorkspaceIoError>;
    fn write_baseline(&self, root: &Path, baseline: &BaselineFile) -> Result<(), WorkspaceIoError>;
    fn write_harnesses(&self, updates: &[(PathBuf, String)]) -> Result<(), WorkspaceIoError>;
}
pub trait SnapshotAssemblerPort: Send + Sync {
    /// Assemble the `WorkspaceSnapshot` from the worktree (units, contracts,
    /// control files, unmapped inventory). Locked preset/plugin state is
    /// passed in pre-parsed (the app owns the lockfile contract binding).
    fn assemble_snapshot(
        &self,
        root: &Path,
        cfg: &ResolvedGlobalConfig,
        locked_presets: &BTreeMap<String, LockedPreset>,
        locked_plugins: &BTreeMap<String, LockedPlugin>,
    ) -> Result<WorkspaceSnapshot, WorkspaceIoError>;
    /// Persist the snapshot cache atomically (`.tmp.{pid}` staging +
    /// `sync_all` + rename, ARCH §9.2).
    fn persist_snapshot(&self, root: &Path, snap: &WorkspaceSnapshot) -> Result<(), WorkspaceIoError>;
}
