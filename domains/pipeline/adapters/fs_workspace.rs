//! Filesystem-backed pipeline adapters (P3): workspace reader (prebuilt
//! JSON snapshot + baseline), OS delegate runner (bounded `rayon` pool,
//! direct exec via `which` resolution — never `sh -c`), cache-first CST
//! staging pool, and the atomic workspace writer.
//!
//! Every adapter propagates failures as `WorkspaceIoError` values — zero
//! `unwrap`/`expect`/panic paths, bounded reads (16 MiB staging ceiling),
//! and snapshot-guided enumeration (no free-form directory walks).

// lasagna-ignore: ctx-bpe/token-budget (reason: fs adapter family; split reader/runner/pool/writer at P4, until: P4, approved_by: p3-boot-slice)
use std::path::{Path, PathBuf};
use std::process::Command;

use kernel_ir::idl::module_ir::{ModuleCacheHook, ParsedModule};
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer, Severity};
use kernel_ir::idl::workspace::{BaselineFile, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{CompilerSpec, GrammarSource, LanguageGrammar};
use rayon::prelude::*;
use tree_sitter::StreamingIterator;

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
        self.run_specs(specs, max_workers, "COMPILER_DELEGATE_FAULT", PipelineLayer::L4)
    }

    /// Run unit/contract test delegates in a bounded worker pool; failures
    /// surface as exit-5 L5 diagnostics.
    fn run_tests_batch(
        &self,
        specs: &[CompilerSpec],
        max_workers: usize,
    ) -> Result<Vec<Diagnostic>, WorkspaceIoError> {
        self.run_specs(specs, max_workers, "TEST_DELEGATE_FAULT", PipelineLayer::L5)
    }
}

// ---------------------------------------------------------------------------
// CST pool
// ---------------------------------------------------------------------------

/// Statically linked built-in grammar registry (ARCH §1.1/§8.4): release
/// binaries embed the four canonical language grammars; `BuiltIn` grammar
/// sources resolve by `language_id` through this table.
fn builtin_language(id: &str) -> Option<tree_sitter::Language> {
    match id {
        "rust" => Some(tree_sitter_rust::LANGUAGE.into()),
        "typescript" => Some(tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()),
        "go" => Some(tree_sitter_go::LANGUAGE.into()),
        "python" => Some(tree_sitter_python::LANGUAGE.into()),
        _ => None,
    }
}

/// Re-read a module's bytes for cache-key hashing (bounded, same ceiling).
fn file_bytes_of(snap: &WorkspaceSnapshot, module: &ParsedModule) -> Vec<u8> {
    let absolute = resolve_repo_path(snap, &module.path);
    read_and_hash(&absolute).map(|(bytes, _)| bytes).unwrap_or_default()
}

/// File classification (routing only, not language syntax): `.rs` → rust,
/// `.ts`/`.tsx` → typescript, `.go` → go, `.py` → python.
fn language_of(path: &Path) -> Option<&'static str> {
    match path.extension().and_then(|e| e.to_str())? {
        "rs" => Some("rust"),
        "ts" | "tsx" => Some("typescript"),
        "go" => Some("go"),
        "py" => Some("python"),
        _ => None,
    }
}

/// Thread-local parse engine (ARCH §8.4): one `tree_sitter::Parser` plus the
/// compiled per-key queries for a language, created lazily per worker thread
/// and reused for every later file of that language on the same thread.
struct CstEngine {
    parser: tree_sitter::Parser,
    queries: std::collections::BTreeMap<String, tree_sitter::Query>,
    language: tree_sitter::Language,
}

thread_local! {
    static ENGINES: std::cell::RefCell<std::collections::BTreeMap<String, CstEngine>> =
        std::cell::RefCell::new(std::collections::BTreeMap::new());
}

/// First-line, length-bounded node text for `AstCaptureHit.symbol`.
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

/// `SymbolKind` from the leading keyword of the `@decl` auxiliary capture
/// (`fn`/`function`/`def`/`func` → Function, `struct`/`class`/`enum` → Type,
/// `trait`/`interface` → Interface, `const`/`let`-const → Constant).
fn symbol_kind_of_decl(decl: &str) -> kernel_ir::idl::module_ir::SymbolKind {
    use kernel_ir::idl::module_ir::SymbolKind;
    let keyword = decl.trim_start().split_whitespace().next().unwrap_or("");
    match keyword {
        "fn" | "function" | "def" | "func" => SymbolKind::Function,
        "struct" | "class" | "enum" => SymbolKind::Type,
        "trait" | "interface" => SymbolKind::Interface,
        "const" | "let" => SymbolKind::Constant,
        _ => SymbolKind::Type,
    }
}

/// Normalize an import statement into a path specifier: strip the leading
/// `use`/`import`/`from` keyword and the trailing `;`, keeping the remainder
/// (including grouped `{...}` tails) verbatim for the language resolver.
fn import_specifier_of(statement: &str) -> String {
    let trimmed = statement.trim();
    let stripped = trimmed
        .strip_prefix("use ")
        .or_else(|| trimmed.strip_prefix("import "))
        .or_else(|| trimmed.strip_prefix("from "))
        .unwrap_or(trimmed);
    stripped.trim().trim_end_matches(';').to_string()
}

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
    /// Cache-first CST staging with real tree-sitter parsing (ARCH §8.4):
    /// every snapshot-declared file is read + `blake3`-hashed in a bounded
    /// `rayon` map. Cache hits replay full `ParsedModule` payloads; misses
    /// whose language has a mounted `BuiltIn` grammar parse through the
    /// thread-local parser with a merged single-pass `QueryCursor` over the
    /// canonical query sections, filling exports, raw imports, impl-body
    /// presence, and the capture tables. Files without a grammar stage at
    /// file level. Fresh modules are stored back best-effort (a failed cache
    /// write only costs a re-parse on the next run).
    fn parse_with_grammars(
        &self,
        snap: &WorkspaceSnapshot,
        grammars: &[LanguageGrammar],
        cache: Option<&dyn ModuleCacheHook>,
        baseline_digest: Option<[u8; 32]>,
    ) -> Result<(Vec<ParsedModule>, Option<f64>), WorkspaceIoError> {
        let staged = self.stage_all(snap)?;
        let total = staged.len();
        if total == 0 {
            return Ok((Vec::new(), None));
        }

        // §6.3 eight-input cache keys: config hashes derive from the
        // snapshot once; per-file keys hash the file bytes through the
        // shared contract formula (editing lasagna.yaml / lock / baseline /
        // Cargo pins now invalidates `.lasagna/cache/content/`).
        let domain_config_hash: [u8; 32] = {
            let cfg_bytes = serde_json::to_vec(&snap.config).unwrap_or_default();
            *blake3::hash(&cfg_bytes).as_bytes()
        };
        let preset_sha256: [u8; 32] = snap
            .locked_presets
            .get("sdd-5")
            .map(|p| p.sha256)
            .unwrap_or([0u8; 32]);
        let plugin_abi_hash: [u8; 32] = snap
            .contracts
            .iter()
            .find(|(k, _)| k.0 == "contracts.plugin-abi")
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

        let parsed: Vec<Result<ParsedModule, WorkspaceIoError>> = staged
            .par_iter()
            .map(|file| {
                let absolute = resolve_repo_path(snap, &file.path);
                let Some(language) = language_of(&file.path) else {
                    return Ok(stage_module(snap, file));
                };
                let Some(grammar) = grammars
                    .iter()
                    .find(|g| g.language_id == language && matches!(g.grammar_source, GrammarSource::BuiltIn))
                    .filter(|_g| builtin_language(language).is_some())
                else {
                    return Ok(stage_module(snap, file));
                };
                parse_file(snap, file, &absolute, language, &grammar.queries_scm)
            })
            .collect();

        let mut modules: Vec<ParsedModule> = Vec::with_capacity(total);
        for entry in parsed {
            modules.push(entry?);
        }
        for module in &mut modules {
            let inputs = kernel_ir::idl::module_ir::CacheKeyInputs {
                file_bytes: &file_bytes_of(snap, module),
                domain_config_hash: &domain_config_hash,
                preset_sha256: &preset_sha256,
                lang_profile_hash: &lang_profile_hash,
                resolver_configs_hash: &snap.resolver_configs_hash,
                external_contracts_hash: &snap.external_contracts_hash,
                plugin_abi_hash: &plugin_abi_hash,
                baseline_hash: &baseline_hash,
            };
            module.cache_key = kernel_ir::idl::module_ir::compute_module_key(&inputs).0;
        }

        let mut hits = 0usize;
        let mut out_modules: Vec<ParsedModule> = Vec::with_capacity(total);
        match cache {
            Some(hook) => {
                let keys: Vec<(Option<kernel_ir::idl::workspace::DomainId>, [u8; 32])> = modules
                    .iter()
                    .map(|m| (m.domain.clone(), m.cache_key))
                    .collect();
                let cached = hook.cached_modules_batch(&keys);
                let mut fresh: Vec<ParsedModule> = Vec::new();
                for (entry, module) in cached.into_iter().zip(modules.iter()) {
                    match entry {
                        Some(hit) => {
                            hits += 1;
                            out_modules.push(hit);
                        }
                        None => {
                            fresh.push(module.clone());
                            out_modules.push(module.clone());
                        }
                    }
                }
                // Best-effort cache store: misses on the next run are only a
                // re-parse, never a failed check.
                let _ = hook.store_modules_batch(&fresh);
            }
            None => out_modules = modules,
        }

        out_modules.sort_by(|a, b| a.path.cmp(&b.path));
        let hit_pct = (hits as f64) / (total as f64) * 100.0;
        Ok((out_modules, Some(hit_pct)))
    }
}

/// Parse one staged file through the thread-local engine and enrich the
/// file-level `ParsedModule` with AST payloads (single-pass captures).
fn parse_file(
    snap: &WorkspaceSnapshot,
    file: &StagedFile,
    absolute: &Path,
    language: &str,
    sections: &std::collections::BTreeMap<String, String>,
) -> Result<ParsedModule, WorkspaceIoError> {
    use kernel_ir::idl::module_ir::{
        AstCaptureHit, ByteSpan, ExportedSymbol, RawImport,
    };
    use std::collections::BTreeMap as Map;

    let Ok(source) = std::fs::read_to_string(absolute) else {
        return Ok(stage_module(snap, file));
    };
    let lang = builtin_language(language)
        .ok_or_else(|| WorkspaceIoError::CstFault(format!("grammar `{language}` is not linked")))?;

    // One thread-local engine per language: compile missing queries once,
    // parse the file, and run the merged single-pass capture cursor.
    let mut module = stage_module(snap, file);
    let parse_out: Result<(), WorkspaceIoError> = ENGINES.with(|engines| {
        let mut engines = engines.borrow_mut();
        let engine = engines.entry(language.to_string()).or_insert_with(|| {
            let mut parser = tree_sitter::Parser::new();
            // Built-in grammars are ABI-stable; a set_language fault downgrades
            // the engine to file-level staging (parse returns None below).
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
                        module.exports.push(ExportedSymbol {
                            name: text.trim().to_string(),
                            kind: symbol_kind_of_decl(
                                metadata.get("decl").map(String::as_str).unwrap_or(text.trim()),
                            ),
                            signature_span: ByteSpan {
                                start: range.start,
                                end: range.end,
                            },
                            body_span,
                            normalized_sig_hash: hash_u64(
                                metadata.get("decl").map(String::as_str).unwrap_or(text.trim()),
                            ),
                            transitive_type_hash: hash_u64(&format!(
                                "type:{}",
                                metadata.get("type").map(String::as_str).unwrap_or("")
                            )),
                        });
                    }
                    "imports" => {
                        module.raw_imports.push(RawImport {
                            specifier: import_specifier_of(text),
                            imported_symbols: Vec::new(),
                            span: line_col_span(node),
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
