
// lasagna-ignore: ctx-bpe/token-budget (reason: fs adapter family; split reader/runner/pool/writer at P4, until: P4, approved_by: p3-boot-slice)
use std::path::{Path, PathBuf};
use std::process::Command;

use kernel_ir::idl::module_ir::{hex_encode as kernel_ir_hex, ImportEdge, ModuleCacheHook, ModuleCacheKey, ParsedModule};
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer, Severity};
use kernel_ir::idl::workspace::{BaselineFile, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{CompilerSpec, GrammarSource, LanguageGrammar, LanguagePlugin};
use rayon::prelude::*;
use tree_sitter::StreamingIterator;

use crate::adapters::file_stage::{
    atomic_write, enumerate_unit_files, read_and_hash, resolve_repo_path, stage_module, StagedFile,
};
use crate::ports::workspace_io::{
    CstPoolPort, DelegateRunnerPort, WorkspaceIoError, WorkspaceReaderPort, WorkspaceWriterPort,
};

const SNAPSHOT_CACHE_REL: &str = ".lasagna/cache/snapshot.json";

const PLUGIN_ABI_CONTRACT_ID: &str = "contracts.plugin-abi";

fn lifecycle_preset_id(preset_uri: &str) -> &str {
    preset_uri.rsplit('/').next().unwrap_or(preset_uri)
}

const BASELINE_REL: &str = ".lasagna/baseline.json";

const REPO_MAP_REL: &str = "REPO_MAP.md";

const REPO_MAP_CACHE_REL: &str = ".lasagna/cache/REPO_MAP.md";

const REPO_MAP_STAMP_REL: &str = ".lasagna/cache/repo_map.blake3";

const HARD_CONTROL_LOCKS: [&str; 3] = ["lasagna.yaml", "lasagna.lock", "AGENTS.md"];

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
    fn read_text_file(&self, path: &Path) -> String {
        let Ok(bytes) = read_bounded(path, MAX_SNAPSHOT_BYTES) else {
            return String::new();
        };
        String::from_utf8(bytes).unwrap_or_default()
    }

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

    fn verify_l0_lockfiles(&self, root: &Path) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
        // Presence of the hard control files only. SHA-256 pin format and
        // `.lasagna/plugins.idx` schema/reserved-verb integrity belong to
        // domain-plugin-registry (`load_verified_index` /
        // `reconcile_plugin_registry`), invoked by apps/cli — pipeline must
        // not duplicate that inspection (P3 hardening WO Agent 2 task 1).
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
                diags.push(lockfile_diag(
                    if missing {
                        format!("kernel lockfile `{lock}` is missing")
                    } else {
                        format!("kernel lockfile `{lock}` is empty or unreadable")
                    },
                    "restore the lockfile via `lasagna init` or `lasagna plugin fetch`",
                ));
            }
        }
        Ok(diags)
    }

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
                        bytes,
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


fn lockfile_diag(message: String, hint: &str) -> Diagnostic {
    Diagnostic {
        rule_id: "pipeline/lockfile-integrity".to_string(),
        severity: Severity::Error,
        domain: None,
        file: PathBuf::from("lasagna.lock"),
        span: None,
        message,
        agent_fix_hint: hint.to_string(),
        exit_code: 7,
        pipeline_layer: PipelineLayer::L0,
        unit: None,
        phase: None,
        symbol: None,
        snippet: None,
        actions: Vec::new(),
    }
}

/// L4/L5 delegate runner: every child spawn is bounded by a timeout and
/// scrubbed of the configured environment globs before it runs.
///
/// The ceiling and the scrub list live on the runner (set by the composition
/// root from `containment.isolation.env_scrub`); no timeout is configurable
/// in `lasagna.yaml` today (contracts frozen in Wave 1), so the default
/// ceiling is a constant the roots may tighten via `with_delegate_timeout`.
/// Children run in their own process group on Unix (`process_group(0)`) so
/// a timeout kill targets the delegate's group leader; `wait_timeout` +
/// `kill()` bounds the wait instead of the previous unbounded `output()`.
#[derive(Debug)]
pub struct OsDelegateRunner {
    env_scrub: Vec<String>,
    delegate_timeout: std::time::Duration,
}

impl Default for OsDelegateRunner {
    fn default() -> Self {
        Self {
            env_scrub: Vec::new(),
            delegate_timeout: DEFAULT_DELEGATE_TIMEOUT,
        }
    }
}

/// Default ceiling for one L4/L5 delegate spawn.
const DEFAULT_DELEGATE_TIMEOUT: std::time::Duration =
    std::time::Duration::from_secs(600);

impl OsDelegateRunner {
    pub fn new() -> Self {
        Self::default()
    }

    /// Glob list (`containment.isolation.env_scrub`) whose matching env vars
    /// are stripped from every spawned delegate (inherited and spec-given).
    pub fn with_env_scrub(mut self, globs: Vec<String>) -> Self {
        self.env_scrub = globs;
        self
    }

    /// Per-delegate wall-clock ceiling; a delegate still running past it is
    /// killed and reported as a delegate fault.
    pub fn with_delegate_timeout(mut self, timeout: std::time::Duration) -> Self {
        self.delegate_timeout = timeout;
        self
    }

    fn env_scrubbed(&self, key: &str) -> bool {
        self.env_scrub
            .iter()
            .any(|glob| plugin_abi::idl::hooks::glob_match(glob, key))
    }
}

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
                .map(|spec| self.run_one_spec(spec, rule_id, layer))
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

    fn run_one_spec(
        &self,
        spec: &CompilerSpec,
        rule_id: &str,
        layer: PipelineLayer,
    ) -> Result<Option<Diagnostic>, String> {
        use std::io::Read;
        use std::process::Stdio;
        use wait_timeout::ChildExt;
        let program = which::which(&spec.program)
            .map_err(|err| format!("delegate program `{}` not found on PATH: {err}", spec.program))?;
        let mut command = Command::new(program);
        command
            .args(&spec.args)
            .current_dir(&spec.cwd)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // Spec-given env applies only when it survives the scrub list: a
        // delegate must never inherit LD_*/DYLD_*/NODE_OPTIONS/PYTHONPATH/
        // RUSTFLAGS (or any configured `containment.isolation.env_scrub`
        // glob) from either the parent process or its own spec.
        for (key, value) in &spec.env {
            if self.env_scrubbed(key) {
                continue;
            }
            command.env(key, value);
        }
        for (key, _) in std::env::vars_os() {
            let key = key.to_string_lossy().into_owned();
            if self.env_scrubbed(&key) {
                command.env_remove(&key);
            }
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let mut child = command.spawn().map_err(|err| {
            format!(
                "delegate `{}` failed to spawn in {}: {err}",
                spec.program,
                spec.cwd.display()
            )
        })?;
        // Drain both pipes on helper threads so a verbose delegate cannot
        // block on a full pipe while the watchdog waits for its exit.
        let stdout_thread = std::thread::spawn({
            let mut out = child.stdout.take();
            move || {
                let mut buf = Vec::new();
                if let Some(stream) = out.as_mut() {
                    let _ = stream.read_to_end(&mut buf);
                }
                buf
            }
        });
        let stderr_thread = std::thread::spawn({
            let mut err = child.stderr.take();
            move || {
                let mut buf = Vec::new();
                if let Some(stream) = err.as_mut() {
                    let _ = stream.read_to_end(&mut buf);
                }
                buf
            }
        });
        let status = match child
            .wait_timeout(self.delegate_timeout)
            .map_err(|err| format!("delegate `{}` wait fault: {err}", spec.program))?
        {
            Some(status) => status,
            None => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = stdout_thread.join();
                let _ = stderr_thread.join();
                return Err(format!(
                    "delegate `{}` timed out after {}s in {}",
                    spec.program,
                    self.delegate_timeout.as_secs(),
                    spec.cwd.display()
                ));
            }
        };
        let stdout = stdout_thread.join().unwrap_or_default();
        let stderr = stderr_thread.join().unwrap_or_default();
        if status.success() {
            return Ok(None);
        }
        let code = status.code().unwrap_or(-1);
        let stderr_head = String::from_utf8_lossy(&stderr);
        let detail: String = stderr_head.lines().take(2).collect::<Vec<&str>>().join(" | ");
        let detail = if detail.is_empty() {
            String::from_utf8_lossy(&stdout)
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
    fn run_compilers_batch(
        &self,
        specs: &[CompilerSpec],
        max_workers: usize,
    ) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
        self.run_specs(specs, max_workers, "COMPILER_DELEGATE_FAULT", PipelineLayer::L4)
    }

    fn run_tests_batch(
        &self,
        specs: &[CompilerSpec],
        max_workers: usize,
    ) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
        self.run_specs(specs, max_workers, "TEST_DELEGATE_FAULT", PipelineLayer::L5)
    }
}


struct CstEngine {
    parser: tree_sitter::Parser,
    queries: std::collections::BTreeMap<String, tree_sitter::Query>,
    language: tree_sitter::Language,
}

thread_local! {
    static ENGINES: std::cell::RefCell<std::collections::BTreeMap<String, CstEngine>> =
        std::cell::RefCell::new(std::collections::BTreeMap::new());
}

fn symbol_text(source: &str, range: std::ops::Range<usize>) -> String {
    let text = &source[range];
    let first_line = text.lines().next().unwrap_or("");
    let trimmed = first_line.trim();
    let mut out = String::new();
    for ch in trimmed.chars().take(80) {
        out.push(ch);
    }
    if trimmed.chars().count() > 80 {
        out.push('…');
    }
    out
}

fn line_col_span(node: tree_sitter::Node<'_>) -> kernel_ir::idl::module_ir::LineColSpan {
    kernel_ir::idl::module_ir::LineColSpan {
        start_line: node.start_position().row as u32 + 1,
        start_col: node.start_position().column as u32 + 1,
        end_line: node.end_position().row as u32 + 1,
        end_col: node.end_position().column as u32 + 1,
    }
}

fn hash_u64(text: &str) -> u64 {
    let digest = blake3::hash(text.as_bytes());
    let bytes = digest.as_bytes();
    u64::from_le_bytes([
        bytes[0], bytes[1], bytes[2], bytes[3],
        bytes[4], bytes[5], bytes[6], bytes[7],
    ])
}

#[derive(Debug, Default)]
pub struct RayonTreeSitterPool;

impl RayonTreeSitterPool {
    /// The single bounded I/O pass (WO Agent 3 task 5): every snapshot
    /// file read + hashed once; the light modules and the tree-sitter
    /// parse below both reuse these staged bytes.
    fn stage_all(&self, snap: &WorkspaceSnapshot) -> Result<Vec<StagedFile>, WorkspaceIoError> {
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
                        bytes,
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

fn absorb_file(hasher: &mut blake3::Hasher, label: &str, path: &Path) {
    hasher.update(label.as_bytes());
    match std::fs::read(path) {
        Ok(bytes) => {
            hasher.update(&(bytes.len() as u64).to_le_bytes());
            hasher.update(&bytes);
        }
        Err(_) => {
            hasher.update(&u64::MAX.to_le_bytes());
        }
    }
}

fn resolver_configs_hash_with_triggers(snap: &WorkspaceSnapshot) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&snap.resolver_configs_hash);
    for trigger in &snap.config.platform.invalidation_triggers {
        let label = trigger.to_string_lossy();
        absorb_file(&mut hasher, &label, &resolve_repo_path(snap, trigger));
    }
    *hasher.finalize().as_bytes()
}

fn external_contracts_hash_with_roots(snap: &WorkspaceSnapshot) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&snap.external_contracts_hash);
    for file in crate::core::stage_plan::external_root_files(snap) {
        let label = file.to_string_lossy();
        absorb_file(&mut hasher, &label, &file);
    }
    *hasher.finalize().as_bytes()
}

impl CstPoolPort for RayonTreeSitterPool {
    fn parse_with_grammars(
        &self,
        snap: &WorkspaceSnapshot,
        grammars: &[LanguageGrammar],
        langs: &[&dyn LanguagePlugin],
        cache: Option<&dyn ModuleCacheHook>,
        baseline_digest: Option<[u8; 32]>,
    ) -> Result<(Vec<ParsedModule>, Option<f64>), WorkspaceIoError> {
        let staged = self.stage_workspace(snap)?;
        self.parse_staged(snap, &staged, grammars, langs, cache, baseline_digest)
    }

    fn stage_workspace(
        &self,
        snap: &WorkspaceSnapshot,
    ) -> Result<Vec<StagedFile>, WorkspaceIoError> {
        self.stage_all(snap)
    }

    fn parse_staged(
        &self,
        snap: &WorkspaceSnapshot,
        staged: &[StagedFile],
        grammars: &[LanguageGrammar],
        langs: &[&dyn LanguagePlugin],
        cache: Option<&dyn ModuleCacheHook>,
        baseline_digest: Option<[u8; 32]>,
    ) -> Result<(Vec<ParsedModule>, Option<f64>), WorkspaceIoError> {
        let total = staged.len();
        if total == 0 {
            return Ok((Vec::new(), None));
        }

        let domain_config_hash: [u8; 32] = {
            let cfg_bytes = serde_json::to_vec(&snap.config).unwrap_or_default();
            *blake3::hash(&cfg_bytes).as_bytes()
        };
        let preset_sha256: [u8; 32] = snap
            .locked_presets
            .get(lifecycle_preset_id(&snap.config.lifecycle.preset))
            .map(|p| p.sha256)
            .unwrap_or([0u8; 32]);
        let plugin_abi_hash: [u8; 32] = snap
            .contracts
            .iter()
            .find(|(k, _)| k.0 == PLUGIN_ABI_CONTRACT_ID)
            .map(|(_, c)| c.abi_hash)
            .unwrap_or([0u8; 32]);
        let lang_profile_hash: [u8; 32] = {
            let mut profile = Vec::new();
            for grammar in grammars {
                profile.extend_from_slice(grammar.language_id.as_bytes());
                for (key, scm) in &grammar.queries_scm {
                    profile.extend_from_slice(key.as_bytes());
                    profile.extend_from_slice(scm.as_bytes());
                }
            }
            *blake3::hash(&profile).as_bytes()
        };
        let baseline_hash: [u8; 32] = baseline_digest.unwrap_or([0u8; 32]);
        let resolver_configs_hash: [u8; 32] = resolver_configs_hash_with_triggers(snap);
        let external_contracts_hash: [u8; 32] = external_contracts_hash_with_roots(snap);

        let keys: Vec<(Option<kernel_ir::idl::workspace::DomainId>, [u8; 32])> = staged
            .par_iter()
            .map(|file| {
                let inputs = kernel_ir::idl::module_ir::CacheKeyInputs {
                    file_bytes: &file.bytes,
                    domain_config_hash: &domain_config_hash,
                    preset_sha256: &preset_sha256,
                    lang_profile_hash: &lang_profile_hash,
                    resolver_configs_hash: &resolver_configs_hash,
                    external_contracts_hash: &external_contracts_hash,
                    plugin_abi_hash: &plugin_abi_hash,
                    baseline_hash: &baseline_hash,
                };
                let module_key = kernel_ir::idl::module_ir::compute_module_key(&inputs).0;
                (file.domain.clone(), module_key)
            })
            .collect();

        let cached: Vec<Option<ParsedModule>> = match cache {
            Some(hook) => hook.cached_modules_batch(&keys),
            None => vec![None; total],
        };
        let mut hits = 0usize;
        let miss_indexes: Vec<usize> = staged
            .iter()
            .enumerate()
            .filter(|(idx, _)| {
                if cached[*idx].is_some() {
                    hits += 1;
                    false
                } else {
                    true
                }
            })
            .map(|(idx, _)| idx)
            .collect();

        let parsed: Vec<Result<ParsedModule, WorkspaceIoError>> = miss_indexes
            .par_iter()
            .map(|idx| {
                let file = &staged[*idx];
                let key = keys[*idx].1;
                let Some(ext) = file.path.extension().and_then(|ext| ext.to_str()) else {
                    return Ok(stage_module(snap, file));
                };
                let Some((lang_id, plugin)) = langs
                    .iter()
                    .find(|plugin| plugin.file_extensions().contains(&ext))
                    .map(|plugin| (plugin.language_id(), *plugin))
                else {
                    return Ok(stage_module(snap, file));
                };
                let Some(grammar) = grammars
                    .iter()
                    .find(|g| g.language_id == lang_id && matches!(g.grammar_source, GrammarSource::BuiltIn))
                    .filter(|_g| plugin.builtin_grammar().is_some())
                else {
                    return Ok(stage_module(snap, file));
                };
                let mut module = parse_file(snap, file, plugin, &grammar.queries_scm)?;
                module.cache_key = key;
                Ok(module)
            })
            .collect();

        let mut out_modules: Vec<ParsedModule> = Vec::with_capacity(total);
        let mut fresh: Vec<(ModuleCacheKey, ParsedModule)> = Vec::with_capacity(miss_indexes.len());
        {
            let mut parsed_iter = parsed.into_iter();
            for (idx, entry) in cached.into_iter().enumerate() {
                match entry {
                    Some(hit) => out_modules.push(hit),
                    None => match parsed_iter.next() {
                        Some(Ok(module)) => {
                            fresh.push((ModuleCacheKey(keys[idx].1), module.clone()));
                            out_modules.push(module);
                        }
                        Some(Err(err)) => return Err(err),
                        None => out_modules.push(stage_module(snap, &staged[idx])),
                    },
                }
            }
        }
        if let Some(hook) = cache {
            let _ = hook.store_modules_batch(&fresh);
        }

        out_modules.sort_by(|a, b| a.path.cmp(&b.path));
        // Cross-unit import edges (WO Agent 3 task 4): the language
        // plugins resolve non-relative specifiers (`use kernel_ir::…`, Go
        // module paths, TS aliases, Python packages) against the workspace
        // unit/contract map, so the transitive fold below sees upstream
        // `contracts/*` modules and breaking changes there propagate into
        // downstream `transitive_type_hash` values.
        let import_edges = resolve_cross_unit_imports(snap, langs, &out_modules);
        resolve_transitive_type_hashes(&mut out_modules, &import_edges);
        let hit_pct = (hits as f64) / (total as f64) * 100.0;
        Ok((out_modules, Some(hit_pct)))
    }
}

fn fold_hash_u64(parts: &[u64]) -> u64 {
    let mut hasher = blake3::Hasher::new();
    for part in parts {
        hasher.update(&part.to_le_bytes());
    }
    let digest = hasher.finalize();
    let bytes = digest.as_bytes();
    u64::from_le_bytes([
        bytes[0], bytes[1], bytes[2], bytes[3],
        bytes[4], bytes[5], bytes[6], bytes[7],
    ])
}

const TRANSITIVE_IMPORT_EXTS: [&str; 6] = ["rs", "ts", "tsx", "go", "py", "js"];

/// Resolve a relative import specifier (`./foo`, `../bar`) to a module path
/// in this snapshot, trying the literal path, known source extensions, and
/// directory-index files. Non-relative specifiers (`crate::…`, bare package
/// names, `contracts.<id>`) have no file to resolve to and return `None`.
fn resolve_relative_import(
    from: &Path,
    specifier: &str,
    by_path: &std::collections::BTreeMap<PathBuf, usize>,
) -> Option<PathBuf> {
    if !specifier.starts_with('.') {
        return None;
    }
    // Lexically normalize `./` and `../` (PathBuf::join keeps them, so a
    // joined candidate would never equal a snapshot path).
    let mut parts: Vec<String> = from
        .parent()
        .map(|parent| {
            parent
                .components()
                .filter_map(|component| match component {
                    std::path::Component::Normal(part) => {
                        part.to_str().map(str::to_string)
                    }
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    for component in specifier.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part.to_string()),
        }
    }
    let base = PathBuf::from(parts.join("/"));
    let mut candidates: Vec<PathBuf> = vec![base.clone()];
    for ext in TRANSITIVE_IMPORT_EXTS {
        candidates.push(PathBuf::from(format!("{}.{ext}", base.to_string_lossy())));
        candidates.push(base.join(format!("index.{ext}")));
        candidates.push(base.join(format!("mod.{ext}")));
    }
    candidates
        .into_iter()
        .find(|candidate| by_path.contains_key(candidate))
}

/// Resolve cross-unit import edges with the language plugins' own
/// resolvers (the same resolver L3 uses): the manifest walk is bounded and
/// read-only, so the adapters layer may run it here.
fn resolve_cross_unit_imports(
    snap: &WorkspaceSnapshot,
    langs: &[&dyn LanguagePlugin],
    modules: &[ParsedModule],
) -> Vec<ImportEdge> {
    let (index, manifests) =
        crate::adapters::manifest_walk::workspace_index_for(&snap.repo_root, snap);
    langs
        .iter()
        .flat_map(|lang| lang.resolve_imports(&index, &manifests, modules))
        .collect()
}

fn module_closure_hash(
    idx: usize,
    modules: &[ParsedModule],
    by_path: &std::collections::BTreeMap<PathBuf, usize>,
    edge_targets: &std::collections::BTreeMap<PathBuf, std::collections::BTreeSet<usize>>,
    memo: &mut Vec<Option<u64>>,
    visiting: &mut Vec<bool>,
) -> u64 {
    if let Some(hash) = memo[idx] {
        return hash;
    }
    if visiting[idx] {
        return 0;
    }
    visiting[idx] = true;
    let module = &modules[idx];
    let mut parts: Vec<u64> = module
        .exports
        .iter()
        .map(|export| export.normalized_sig_hash)
        .collect();
    let mut import_hashes: Vec<u64> = Vec::new();
    for import in &module.raw_imports {
        let Some(target) = resolve_relative_import(&module.path, &import.specifier, by_path)
            .and_then(|path| by_path.get(&path).copied())
        else {
            continue;
        };
        // Fold only the imported symbols' signatures when they name exports
        // of the target module; otherwise the whole target closure counts.
        let target_module = &modules[target];
        let named: Vec<u64> = import
            .imported_symbols
            .iter()
            .filter_map(|symbol| {
                target_module
                    .exports
                    .iter()
                    .find(|export| &export.name == symbol)
                    .map(|export| export.normalized_sig_hash)
            })
            .collect();
        if named.is_empty() {
            import_hashes.push(module_closure_hash(
                target, modules, by_path, edge_targets, memo, visiting,
            ));
        } else {
            import_hashes.extend(named);
        }
    }
    // Cross-unit/crate imports (WO Agent 3 task 4): non-relative
    // specifiers the plugins resolved to workspace files. Any such edge
    // folds the target's whole closure, so a breaking change in an
    // upstream `contracts/*` module moves this module's closure hash.
    if let Some(targets) = edge_targets.get(&module.path) {
        import_hashes.extend(
            targets
                .iter()
                .map(|&target| {
                    module_closure_hash(target, modules, by_path, edge_targets, memo, visiting)
                })
                .collect::<Vec<u64>>(),
        );
    }
    import_hashes.sort_unstable();
    parts.extend(import_hashes);
    parts.sort_unstable();
    let hash = fold_hash_u64(&parts);
    visiting[idx] = false;
    memo[idx] = Some(hash);
    hash
}

/// Replace each export's `transitive_type_hash` with a real transitive fold:
/// the export's own signature hash, its local declared-type seed from
/// `parse_file`, and the signature closure of every module it (transitively)
/// imports — so a breaking change in an imported contract symbol moves the
/// dependent's hash. `parse_file` alone can only hash local declaration
/// text; the closure needs the whole parsed module set, which exists only
/// once `parse_with_grammars` has assembled it. `import_edges` carries the
/// cross-unit imports (`use kernel_ir::…`, Go module paths, TS aliases,
/// Python packages) resolved by the language plugins, so upstream
/// `contracts/*` breakage propagates here too (WO Agent 3 task 4).
fn resolve_transitive_type_hashes(modules: &mut [ParsedModule], import_edges: &[ImportEdge]) {
    let by_path: std::collections::BTreeMap<PathBuf, usize> = modules
        .iter()
        .enumerate()
        .map(|(idx, module)| (module.path.clone(), idx))
        .collect();
    // Edge targets, keyed by the importing module's path: only edges whose
    // destination is a module in this set fold into the closure.
    let mut edge_targets: std::collections::BTreeMap<PathBuf, std::collections::BTreeSet<usize>> =
        std::collections::BTreeMap::new();
    for edge in import_edges {
        if let Some(&target) = by_path.get(&edge.dst_file) {
            edge_targets
                .entry(edge.src_file.clone())
                .or_default()
                .insert(target);
        }
    }
    let mut memo: Vec<Option<u64>> = vec![None; modules.len()];
    let mut visiting: Vec<bool> = vec![false; modules.len()];
    let closures: Vec<u64> = (0..modules.len())
        .map(|idx| {
            module_closure_hash(idx, modules, &by_path, &edge_targets, &mut memo, &mut visiting)
        })
        .collect();
    for (idx, module) in modules.iter_mut().enumerate() {
        for export in &mut module.exports {
            export.transitive_type_hash = fold_hash_u64(&[
                export.normalized_sig_hash,
                export.transitive_type_hash,
                closures[idx],
            ]);
        }
    }
}

fn parse_file(
    snap: &WorkspaceSnapshot,
    file: &StagedFile,
    plugin: &dyn LanguagePlugin,
    sections: &std::collections::BTreeMap<String, String>,
) -> Result<ParsedModule, WorkspaceIoError> {
    use kernel_ir::idl::module_ir::{
        AstCaptureHit, ByteSpan, ExportedSymbol, RawImport,
    };
    use std::collections::BTreeMap as Map;

    let Ok(source) = String::from_utf8(file.bytes.clone()) else {
        return Ok(stage_module(snap, file));
    };
    let lang = plugin
        .builtin_grammar()
        .ok_or_else(|| WorkspaceIoError::CstFault(format!("grammar `{}` is not linked", plugin.language_id())))?;
    let language = plugin.language_id();

    let mut module = stage_module(snap, file);
    let parse_out: Result<(), WorkspaceIoError> = ENGINES.with(|engines| {
        let mut engines = engines.borrow_mut();
        let engine = engines.entry(language.to_string()).or_insert_with(|| {
            let mut parser = tree_sitter::Parser::new();
            let _ = parser.set_language(&lang);
            CstEngine {
                parser,
                queries: Map::new(),
                language: lang,
            }
        });
        for key in plugin_abi::idl::hooks::CANONICAL_QUERY_KEYS {
            if engine.queries.contains_key(key) {
                continue;
            }
            let Some(src) = sections.get(key) else { continue };
            if src.trim().is_empty() {
                continue;
            }
            match tree_sitter::Query::new(&engine.language, src) {
                Ok(query) => {
                    engine.queries.insert(key.to_string(), query);
                }
                Err(err) => {
                    return Err(WorkspaceIoError::CstFault(format!(
                        "query `{key}` for {language} failed to compile: {err}"
                    )));
                }
            }
        }
        let Some(tree) = engine.parser.parse(&source, None) else {
            return Ok(());
        };
        let mut cursor = tree_sitter::QueryCursor::new();
        let root = tree.root_node();
        for (key, query) in &engine.queries {
            let names = query.capture_names();
            let mut hits: Vec<AstCaptureHit> = Vec::new();
            let mut all_matches = cursor.matches(query, root, source.as_bytes());
                while let Some(m) = all_matches.next() {
                let mut canonical: Option<tree_sitter::Node<'_>> = None;
                let mut extras: Vec<(&str, tree_sitter::Node<'_>)> = Vec::new();
                for cap in m.captures {
                    let name = names[cap.index as usize];
                    if name == key.as_str() {
                        canonical = Some(cap.node);
                    } else {
                        extras.push((name, cap.node));
                    }
                }
                let Some(node) = canonical else { continue };
                let range = node.byte_range();
                let text = &source[range.start..range.end];
                let mut metadata: Map<String, String> = Map::new();
                let mut body_span: Option<ByteSpan> = None;
                for (name, extra) in &extras {
                    let extra_range = extra.byte_range();
                    metadata.insert(
                        (*name).to_string(),
                        source[extra_range.start..extra_range.end].to_string(),
                    );
                    if *name == "body" {
                        body_span = Some(ByteSpan {
                            start: extra_range.start,
                            end: extra_range.end,
                        });
                    }
                }
                hits.push(AstCaptureHit {
                    query_id: key.to_string(),
                    span: line_col_span(node),
                    symbol: Some(symbol_text(&source, range.clone())),
                    payload: Some(symbol_text(&source, range.clone())),
                    metadata: metadata.clone(),
                });

                match key.as_str() {
                    "exports" => {
                        if body_span.is_some() {
                            module.has_impl_bodies = true;
                        }
                        let decl_text = metadata.get("decl").map(String::as_str).unwrap_or(text.trim());
                        module.exports.push(ExportedSymbol {
                            name: text.trim().to_string(),
                            kind: plugin.symbol_kind_of_decl(decl_text),
                            signature_span: ByteSpan {
                                start: range.start,
                                end: range.end,
                            },
                            body_span,
                            normalized_sig_hash: hash_u64(decl_text),
                            transitive_type_hash: hash_u64(&format!(
                                "type:{}",
                                metadata.get("type").map(String::as_str).unwrap_or("")
                            )),
                        });
                    }
                    "imports" => {
                        let specifier = plugin.import_specifier_of(text);
                        module.raw_imports.push(RawImport {
                            imported_symbols: plugin.imported_symbols_of(&specifier),
                            span: line_col_span(node),
                            specifier,
                        });
                    }
                    _ => {}
                }
            }
            if !hits.is_empty() {
                module.captures.insert(key.clone(), hits);
            }
        }
        Ok(())
    });
    parse_out?;
    Ok(module)
}


#[derive(Debug, Default)]
pub struct FsWorkspaceWriter;

impl FsWorkspaceWriter {
    fn repo_map_path(_root: &Path, main_worktree: bool) -> PathBuf {
        if main_worktree {
            PathBuf::from(REPO_MAP_REL)
        } else {
            PathBuf::from(REPO_MAP_CACHE_REL)
        }
    }

    /// Stamp path for a written repo map (WO Agent 3 task 3):
    /// `.lasagna/cache/repo_map.blake3` under the repo root, whether the map
    /// itself lives at the root (main worktree) or already inside
    /// `.lasagna/cache/` (linked worktree) — matching
    /// `GixWorktreeAdapter::repo_map_stamp_path`.
    fn repo_map_stamp_path(map_path: &Path) -> PathBuf {
        let parent = map_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let in_cache = parent.file_name().is_some_and(|name| name == "cache")
            && parent
                .parent()
                .and_then(|grand| grand.file_name())
                .is_some_and(|name| name == ".lasagna");
        if in_cache {
            let file_name = Path::new(REPO_MAP_STAMP_REL)
                .file_name()
                .unwrap_or_else(|| std::ffi::OsStr::new("repo_map.blake3"));
            parent.join(file_name)
        } else {
            parent.join(REPO_MAP_STAMP_REL)
        }
    }

    /// BLAKE3 stamp of the written bytes: without it, L6 `exempt_repo_maps`
    /// trips `REPO_MAP_TAMPER` on the next `lasagna check` (a kernel-written
    /// map must be distinguishable from a hand edit). A stamp write failure
    /// fails the write — a map without its stamp is indistinguishable from
    /// a tampered one.
    fn stamp_repo_map(map_path: &Path, content: &str) -> Result<(), WorkspaceIoError> {
        let stamp_path = Self::repo_map_stamp_path(map_path);
        let digest = kernel_ir_hex(blake3::hash(content.as_bytes()).as_bytes());
        atomic_write(&stamp_path, format!("{digest}\n").as_bytes()).map_err(|err| {
            WorkspaceIoError::SnapshotFault(format!(
                "repo-map stamp write to {} failed: {err}",
                stamp_path.display()
            ))
        })
    }
}

impl WorkspaceWriterPort for FsWorkspaceWriter {
    fn write_repo_map(&self, root: &Path, content: &str, strict: bool, main_worktree: bool) -> Result<(), WorkspaceIoError> {
        let path = Self::repo_map_path(root, main_worktree);
        if !main_worktree {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            atomic_write(&path, content.as_bytes())
                .map_err(|err| WorkspaceIoError::SnapshotFault(format!("REPO_MAP.md write failed: {err}")))?;
            Self::stamp_repo_map(&path, content)?;
            return Ok(());
        }
        if strict {
            let existing = match std::fs::read_to_string(&path) {
                Ok(existing) => existing,
                Err(err) if err.kind() == std::io::ErrorKind::NotFound && path != root.join(REPO_MAP_REL) => return Ok(()),
                Err(err) => {
                    return Err(WorkspaceIoError::RepoMapDrift(format!(
                        "REPO_MAP.md unreadable for strict parity check: {err}"
                    )))
                }
            };
            if existing == content {
                return Ok(());
            }
            return Err(WorkspaceIoError::RepoMapDrift(format!(
                "REPO_MAP.md drifted from the generated map (strict mode); regenerate via a non-strict `lasagna check` pass"
            )));
        }
        atomic_write(&path, content.as_bytes())
            .map_err(|err| WorkspaceIoError::SnapshotFault(format!("REPO_MAP.md write failed: {err}")))?;
        Self::stamp_repo_map(&path, content)
    }

    fn write_baseline(&self, root: &Path, baseline: &BaselineFile) -> Result<(), WorkspaceIoError> {
        let path = root.join(BASELINE_REL);
        let body = serde_json::to_vec_pretty(baseline).map_err(|err| {
            WorkspaceIoError::SnapshotFault(format!("baseline serialization failed: {err}"))
        })?;
        atomic_write(&path, &body)
            .map_err(|err| WorkspaceIoError::SnapshotFault(format!("baseline write failed: {err}")))
    }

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
