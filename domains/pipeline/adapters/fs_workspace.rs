//! Filesystem-backed pipeline adapters (P3): workspace reader (prebuilt
//! JSON snapshot + baseline), OS delegate runner (bounded `rayon` pool,
//! direct exec via `which` resolution — never `sh -c`), cache-first CST
//! staging pool, and the atomic workspace writer.
//!
//! Every adapter propagates failures as `WorkspaceIoError` values — zero
//! `unwrap`/`expect`/panic paths, bounded reads (16 MiB staging ceiling),
//! and snapshot-guided enumeration (no free-form directory walks).

// lasagna:waive ctx-bpe/token-budget until:P4 reason: fs adapter family; split reader/runner/pool/writer at P4 approved_by: p3-boot-slice
use std::path::{Path, PathBuf};
use std::process::Command;

use kernel_ir::idl::module_ir::{ModuleCacheHook, ParsedModule};
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer, Severity};
use kernel_ir::idl::workspace::{BaselineFile, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{CompilerSpec, LanguageGrammar};
use rayon::prelude::*;

use crate::adapters::file_stage::{
    atomic_write, enumerate_unit_files, read_and_hash, resolve_repo_path, stage_module, StagedFile,
};
use crate::ports::workspace_io::{
    CstPoolPort, DelegateRunnerPort, WorkspaceIoError, WorkspaceReaderPort, WorkspaceWriterPort,
};

/// Snapshot cache artifact written by the snapshot assembly wiring above the
/// pipeline (`serde_yml` is deliberately not a pipeline dependency: the
/// pipeline consumes the resolved snapshot as JSON and never parses YAML).
const SNAPSHOT_CACHE_REL: &str = ".lasagna/cache/snapshot.json";

/// Baseline ratchet artifact (ARCH §6.3: `.lasagna/baseline.json`).
const BASELINE_REL: &str = ".lasagna/baseline.json";

/// Root `REPO_MAP.md` written on passing runs.
const REPO_MAP_REL: &str = "REPO_MAP.md";

/// Hard control locks verified at L0 for presence/readability (git-anchored
/// tamper detection is the containment scope guard's job).
const HARD_CONTROL_LOCKS: [&str; 3] = ["lasagna.yaml", "lasagna.lock", "AGENTS.md"];

/// Bounded snapshot read ceiling (16 MiB).
const MAX_SNAPSHOT_BYTES: u64 = 16 * 1024 * 1024;

fn read_bounded(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|err| format!("open {}: {err}", path.display()))?;
    let mut bytes = Vec::new();
    let mut limited = file.take(limit + 1);
    limited
        .read_to_end(&mut bytes)
        .map_err(|err| format!("read {}: {err}", path.display()))?;
    if bytes.len() as u64 > limit {
        return Err(format!("{} exceeds the {} MiB read ceiling", path.display(), limit / (1024 * 1024)));
    }
    Ok(bytes)
}

// ---------------------------------------------------------------------------
// Reader
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
pub struct FsWorkspaceReader;

impl FsWorkspaceReader {
    fn snapshot_cache_path(root: &Path) -> PathBuf {
        root.join(SNAPSHOT_CACHE_REL)
    }

    fn baseline_path(root: &Path) -> PathBuf {
        root.join(BASELINE_REL)
    }
}

impl WorkspaceReaderPort for FsWorkspaceReader {
    /// Load the prebuilt `WorkspaceSnapshot` from
    /// `<root>/.lasagna/cache/snapshot.json`. Snapshot assembly (YAML
    /// parsing, unit discovery, contract hashing) lives in the wiring above
    /// the pipeline; this adapter only performs the bounded JSON read.
    fn load_snapshot(&self, root: &Path) -> Result<WorkspaceSnapshot, WorkspaceIoError> {
        let path = Self::snapshot_cache_path(root);
        let bytes = read_bounded(&path, MAX_SNAPSHOT_BYTES)
            .map_err(|err| WorkspaceIoError::SnapshotFault(format!(
                "workspace snapshot unavailable at {} ({err}); regenerate it via the snapshot assembly wiring",
                path.display()
            )))?;
        serde_json::from_slice::<WorkspaceSnapshot>(&bytes)
            .map_err(|err| WorkspaceIoError::SnapshotFault(format!(
                "workspace snapshot at {} is malformed: {err}",
                path.display()
            )))
    }

    /// Load `.lasagna/baseline.json`. A missing baseline (NotFound) is an
    /// empty ratchet (fresh workspace — no debt); unreadable or malformed
    /// baselines fault.
    fn load_baseline(&self, root: &Path) -> Result<BaselineFile, WorkspaceIoError> {
        use std::io::Read;
        let path = Self::baseline_path(root);
        let file = match std::fs::File::open(&path) {
            Ok(file) => file,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Ok(BaselineFile { schema_version: 1, entries: Vec::new() });
            }
            Err(err) => {
                return Err(WorkspaceIoError::SnapshotFault(format!(
                    "baseline at {} is unreadable: {err}",
                    path.display()
                )));
            }
        };
        let mut bytes = Vec::new();
        let mut limited = file.take(MAX_SNAPSHOT_BYTES + 1);
        limited
            .read_to_end(&mut bytes)
            .map_err(|err| WorkspaceIoError::SnapshotFault(format!(
                "baseline read {} failed: {err}",
                path.display()
            )))?;
        if bytes.len() as u64 > MAX_SNAPSHOT_BYTES {
            return Err(WorkspaceIoError::SnapshotFault(format!(
                "baseline at {} exceeds the {} MiB read ceiling",
                path.display(),
                MAX_SNAPSHOT_BYTES / (1024 * 1024)
            )));
        }
        serde_json::from_slice::<BaselineFile>(&bytes)
            .map_err(|err| WorkspaceIoError::SnapshotFault(format!(
                "baseline at {} is malformed: {err}",
                path.display()
            )))
    }

    /// Verify the hard control locks exist and are readable (L0 file-level
    /// integrity). Git-anchored tamper detection against the head anchor is
    /// the `ScopeVerifyHook`'s responsibility; a missing or unreadable lock
    /// faults with exit 7 diagnostics here.
    fn verify_l0_lockfiles(&self, root: &Path) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
        let mut diags = Vec::new();
        for lock in HARD_CONTROL_LOCKS {
            let path = root.join(lock);
            let readable = std::fs::metadata(&path)
                .map(|meta| meta.is_file())
                .unwrap_or(false)
                && std::fs::read(&path)
                    .map(|bytes| !bytes.is_empty())
                    .unwrap_or(false);
            if !readable {
                let missing = std::fs::metadata(&path).is_err();
                diags.push(Diagnostic {
                    rule_id: "pipeline/lockfile-integrity".to_string(),
                    severity: Severity::Error,
                    domain: None,
                    file: PathBuf::from(lock),
                    span: None,
                    message: if missing {
                        format!("kernel lockfile `{lock}` is missing")
                    } else {
                        format!("kernel lockfile `{lock}` is empty or unreadable")
                    },
                    agent_fix_hint: "restore the lockfile via `lasagna init` or `lasagna plugin fetch`"
                        .to_string(),
                    exit_code: 7,
                    pipeline_layer: PipelineLayer::L0,
                    unit: None,
                    phase: None,
                    symbol: None,
                    snippet: None,
                    actions: Vec::new(),
                });
            }
        }
        Ok(diags)
    }

    /// Stage light modules for L1/L2: read + `blake3`-hash every file the
    /// snapshot declares (layers and root files) in a bounded `rayon` map.
    /// AST payloads stay empty here — the CST pool and language plugins own
    /// syntax extraction.
    fn collect_modules(&self, snap: &WorkspaceSnapshot) -> Result<Vec<ParsedModule>, WorkspaceIoError> {
        let files = enumerate_unit_files(snap);
        let staged: Vec<Result<Option<StagedFile>, String>> = files
            .par_iter()
            .map(|(path, domain, layer)| {
                let absolute = resolve_repo_path(snap, path);
                read_and_hash(&absolute).map(|(bytes, hash)| {
                    Some(StagedFile {
                        path: path.clone(),
                        domain: domain.clone(),
                        layer: *layer,
                        hash,
                        bytes_len: bytes.len(),
                    })
                })
            })
            .collect();
        let mut modules = Vec::with_capacity(staged.len());
        for entry in staged {
            match entry {
                Ok(Some(file)) => modules.push(stage_module(snap, &file)),
                Ok(None) => {}
                Err(err) => {
                    return Err(WorkspaceIoError::SnapshotFault(format!(
                        "snapshot-declared file failed to stage: {err}"
                    )))
                }
            }
        }
        Ok(modules)
    }
}

// ---------------------------------------------------------------------------
// Delegate runner
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
pub struct OsDelegateRunner;

impl OsDelegateRunner {
    fn run_specs(
        &self,
        specs: &[CompilerSpec],
        max_workers: usize,
        rule_id: &str,
        layer: PipelineLayer,
    ) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
        if specs.is_empty() {
            return Ok(Vec::new());
        }
        // Bounded by both the configured `l4_l5_max_workers` and the ambient
        // rayon pool size (`RAYON_NUM_THREADS` under the `min` resource
        // profile) so delegate parallelism never exceeds the resource cap.
        let workers = max_workers
            .max(1)
            .min(rayon::current_num_threads().max(1));
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .map_err(|err| WorkspaceIoError::DelegateFault(format!("worker pool build failed: {err}")))?;

        let results: Vec<Result<Option<Diagnostic>, String>> = pool.install(|| {
            specs
                .par_iter()
                .map(|spec| run_one_spec(spec, rule_id, layer))
                .collect()
        });

        let mut diags = Vec::new();
        for result in results {
            match result {
                Ok(Some(diag)) => diags.push(diag),
                Ok(None) => {}
                Err(err) => return Err(WorkspaceIoError::DelegateFault(err)),
            }
        }
        Ok(diags)
    }
}

fn run_one_spec(
    spec: &CompilerSpec,
    rule_id: &str,
    layer: PipelineLayer,
) -> Result<Option<Diagnostic>, String> {
    let program = which::which(&spec.program)
        .map_err(|err| format!("delegate program `{}` not found on PATH: {err}", spec.program))?;
    let mut command = Command::new(program);
    command
        .args(&spec.args)
        .envs(&spec.env)
        .current_dir(&spec.cwd);
    let output = command
        .output()
        .map_err(|err| format!("delegate `{}` failed to spawn in {}: {err}", spec.program, spec.cwd.display()))?;

    if output.status.success() {
        return Ok(None);
    }
    let code = output.status.code().unwrap_or(-1);
    let stderr_head = String::from_utf8_lossy(&output.stderr);
    let detail: String = stderr_head.lines().take(2).collect::<Vec<&str>>().join(" | ");
    let detail = if detail.is_empty() {
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .take(2)
            .collect::<Vec<&str>>()
            .join(" | ")
    } else {
        detail
    };
    Ok(Some(Diagnostic {
        rule_id: rule_id.to_string(),
        severity: Severity::Error,
        domain: None,
        file: spec.cwd.clone(),
        span: None,
        message: format!(
            "delegate `{}` exited with {code}: {}",
            spec.program,
            truncate_chars(&detail, 240)
        ),
        agent_fix_hint: "fix the reported delegate errors and re-run `lasagna check`".to_string(),
        exit_code: 5,
        pipeline_layer: layer,
        unit: None,
        phase: None,
        symbol: None,
        snippet: None,
        actions: Vec::new(),
    }))
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut out = String::new();
    let mut count = 0usize;
    for ch in text.chars() {
        if count >= max_chars {
            out.push('…');
            return out;
        }
        out.push(ch);
        count += 1;
    }
    out
}

impl DelegateRunnerPort for OsDelegateRunner {
    /// Run compiler/semantic-analyzer delegates in a bounded worker pool.
    /// Program names resolve through `which` (no shell, no `sh -c`); failures
    /// surface as exit-5 L4 diagnostics. Timeouts and env scrubbing are the
    /// sandbox domain's stdio dispatch responsibility.
    fn run_compilers_batch(
        &self,
        specs: &[CompilerSpec],
        max_workers: usize,
    ) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
        self.run_specs(specs, max_workers, "pipeline/compiler-delegate-fault", PipelineLayer::L4)
    }

    /// Run unit/contract test delegates in a bounded worker pool; failures
    /// surface as exit-5 L5 diagnostics.
    fn run_tests_batch(
        &self,
        specs: &[CompilerSpec],
        max_workers: usize,
    ) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
        self.run_specs(specs, max_workers, "pipeline/test-delegate-fault", PipelineLayer::L5)
    }
}

// ---------------------------------------------------------------------------
// CST pool
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
pub struct RayonTreeSitterPool;

impl RayonTreeSitterPool {
    fn stage_all(
        &self,
        snap: &WorkspaceSnapshot,
    ) -> Result<Vec<StagedFile>, WorkspaceIoError> {
        let files = enumerate_unit_files(snap);
        let staged: Vec<Result<Option<StagedFile>, String>> = files
            .par_iter()
            .map(|(path, domain, layer)| {
                let absolute = resolve_repo_path(snap, path);
                read_and_hash(&absolute).map(|(bytes, hash)| {
                    Some(StagedFile {
                        path: path.clone(),
                        domain: domain.clone(),
                        layer: *layer,
                        hash,
                        bytes_len: bytes.len(),
                    })
                })
            })
            .collect();
        let mut out = Vec::with_capacity(staged.len());
        for entry in staged {
            match entry {
                Ok(Some(file)) => out.push(file),
                Ok(None) => {}
                Err(err) => {
                    return Err(WorkspaceIoError::SnapshotFault(format!(
                        "CST stage failed: {err}"
                    )))
                }
            }
        }
        Ok(out)
    }
}

impl CstPoolPort for RayonTreeSitterPool {
    /// Cache-first CST staging: read + hash every snapshot-declared file in a
    /// bounded `rayon` map, consult the `ModuleCacheHook` by
    /// `(domain, blake3)` identity (cache hits replay full `ParsedModule`
    /// payloads — exports, raw imports, pragmas, and captures from the run
    /// that parsed them), stage file-level IR for misses, and report the
    /// cache hit ratio. Fresh modules are stored back best-effort (a failed
    /// cache write only costs a re-parse on the next run).
    ///
    /// Note on grammar sources: executing `queries_scm` against
    /// `GrammarSource::BuiltIn` requires a grammar provider linked into the
    /// process (tree-sitter grammar crates are plugin-side surface, not
    /// pipeline dependencies) and `DynamicLibrary` sources need a loader
    /// this dependency set does not provide; AST extraction therefore rides
    /// the module cache until that wiring lands.
    fn parse_with_grammars(
        &self,
        snap: &WorkspaceSnapshot,
        _grammars: &[LanguageGrammar],
        cache: Option<&dyn ModuleCacheHook>,
    ) -> Result<(Vec<ParsedModule>, Option<f64>), WorkspaceIoError> {
        let staged = self.stage_all(snap)?;
        let total = staged.len();
        if total == 0 {
            return Ok((Vec::new(), None));
        }

        let mut modules: Vec<ParsedModule> = Vec::with_capacity(total);
        let mut hits = 0usize;
        let mut fresh: Vec<ParsedModule> = Vec::new();

        match cache {
            Some(hook) => {
                let keys: Vec<(Option<kernel_ir::idl::workspace::DomainId>, [u8; 32])> = staged
                    .iter()
                    .map(|file| (file.domain.clone(), file.hash))
                    .collect();
                let cached = hook.cached_modules_batch(&keys);
                for (file, entry) in staged.iter().zip(cached) {
                    match entry {
                        Some(module) => {
                            hits += 1;
                            modules.push(module);
                        }
                        None => {
                            let module = stage_module(snap, file);
                            fresh.push(module.clone());
                            modules.push(module);
                        }
                    }
                }
                // Best-effort cache store: misses on the next run are only a
                // re-parse, never a failed check.
                let _ = hook.store_modules_batch(&fresh);
            }
            None => {
                for file in &staged {
                    modules.push(stage_module(snap, file));
                }
            }
        }

        modules.sort_by(|a, b| a.path.cmp(&b.path));
        let hit_pct = (hits as f64) / (total as f64) * 100.0;
        Ok((modules, Some(hit_pct)))
    }
}

// ---------------------------------------------------------------------------
// Writer
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
pub struct FsWorkspaceWriter;

impl FsWorkspaceWriter {
    fn repo_map_path(root: &Path) -> PathBuf {
        root.join(REPO_MAP_REL)
    }
}

impl WorkspaceWriterPort for FsWorkspaceWriter {
    /// Write `REPO_MAP.md` atomically on passing runs. Under `--strict` the
    /// map is never written: on-disk parity is asserted and drift fails with
    /// `RepoMapDrift` (a missing map under strict also counts as drift).
    fn write_repo_map(&self, root: &Path, content: &str, strict: bool) -> Result<(), WorkspaceIoError> {
        let path = Self::repo_map_path(root);
        if strict {
            let existing = std::fs::read_to_string(&path)
                .map_err(|err| WorkspaceIoError::RepoMapDrift(format!(
                    "REPO_MAP.md unreadable for strict parity check: {err}"
                )))?;
            if existing == content {
                return Ok(());
            }
            return Err(WorkspaceIoError::RepoMapDrift(format!(
                "REPO_MAP.md drifted from the generated map (strict mode); regenerate via a non-strict `lasagna check` pass"
            )));
        }
        atomic_write(&path, content.as_bytes())
            .map_err(|err| WorkspaceIoError::SnapshotFault(format!("REPO_MAP.md write failed: {err}")))
    }

    /// Write `.lasagna/baseline.json` atomically (JSON serialization of the
    /// pruned ratchet).
    fn write_baseline(&self, root: &Path, baseline: &BaselineFile) -> Result<(), WorkspaceIoError> {
        let path = root.join(BASELINE_REL);
        let body = serde_json::to_vec_pretty(baseline).map_err(|err| {
            WorkspaceIoError::SnapshotFault(format!("baseline serialization failed: {err}"))
        })?;
        atomic_write(&path, &body)
            .map_err(|err| WorkspaceIoError::SnapshotFault(format!("baseline write failed: {err}")))
    }

    /// Write harness fence updates atomically. Paths arrive root-joined from
    /// the sync plugin (`SyncPlugin::target_files(root)`); relative paths are
    /// honored as given.
    fn write_harnesses(&self, updates: &[(PathBuf, String)]) -> Result<(), WorkspaceIoError> {
        for (path, body) in updates {
            atomic_write(path, body.as_bytes()).map_err(|err| {
                WorkspaceIoError::SnapshotFault(format!(
                    "harness write to {} failed: {err}",
                    path.display()
                ))
            })?;
        }
        Ok(())
    }
}
