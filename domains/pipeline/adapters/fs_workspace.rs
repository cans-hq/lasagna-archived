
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

const SNAPSHOT_CACHE_REL: &str = ".lasagna/cache/snapshot.json";

const PLUGIN_ABI_CONTRACT_ID: &str = "contracts.plugin-abi";

fn lifecycle_preset_id(preset_uri: &str) -> &str {
    preset_uri.rsplit('/').next().unwrap_or(preset_uri)
}

const BASELINE_REL: &str = ".lasagna/baseline.json";

const REPO_MAP_REL: &str = "REPO_MAP.md";

const REPO_MAP_CACHE_REL: &str = ".lasagna/cache/REPO_MAP.md";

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


fn builtin_language(id: &str) -> Option<tree_sitter::Language> {
    match id {
        "rust" => Some(tree_sitter_rust::LANGUAGE.into()),
        "typescript" => Some(tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()),
        "go" => Some(tree_sitter_go::LANGUAGE.into()),
        "python" => Some(tree_sitter_python::LANGUAGE.into()),
        _ => None,
    }
}

fn language_of(path: &Path) -> Option<&'static str> {
    match path.extension().and_then(|e| e.to_str())? {
        "rs" => Some("rust"),
        "ts" | "tsx" => Some("typescript"),
        "go" => Some("go"),
        "py" => Some("python"),
        _ => None,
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

fn split_first_token(text: &str) -> (&str, &str) {
    match text.find(char::is_whitespace) {
        Some(idx) => (&text[..idx], &text[idx..]),
        None => (text, ""),
    }
}

fn symbol_kind_of_decl(decl: &str) -> kernel_ir::idl::module_ir::SymbolKind {
    use kernel_ir::idl::module_ir::SymbolKind;
    let mut rest = decl.trim_start();
    loop {
        let (token, tail) = split_first_token(rest);
        if token.is_empty() {
            return SymbolKind::Type;
        }
        let bare = token.trim_end_matches(|c: char| c == '(' || c == ')');
        let visibility = bare == "pub" || bare.starts_with("pub(");
        let qualifier = matches!(
            bare,
            "async" | "unsafe" | "extern" | "export" | "default" | "declare"
                | "abstract" | "final" | "override" | "public" | "private" | "protected"
                | "inline" | "local" | "defer"
        );
        let const_fn = bare == "const" && tail.trim_start().starts_with("fn");
        if !visibility && !qualifier && !const_fn {
            return match bare {
                "fn" | "function" | "def" | "func" => SymbolKind::Function,
                "struct" | "class" | "enum" | "type" | "union" => SymbolKind::Type,
                "trait" | "interface" => SymbolKind::Interface,
                "const" | "let" | "var" | "static" => SymbolKind::Constant,
                _ => SymbolKind::Type,
            };
        }
        rest = tail.trim_start();
        while let Some(close) = rest.find(')') {
            if rest.starts_with('(') {
                rest = rest[close + 1..].trim_start();
            } else {
                break;
            }
        }
        if bare == "extern" {
            let (next, tail) = split_first_token(rest);
            if next.starts_with('"') {
                rest = tail.trim_start();
            }
        }
    }
}

fn import_specifier_of(statement: &str) -> String {
    let trimmed = statement.trim();
    let stripped = trimmed
        .strip_prefix("pub use ")
        .or_else(|| trimmed.strip_prefix("use "))
        .or_else(|| trimmed.strip_prefix("import "))
        .or_else(|| trimmed.strip_prefix("from "))
        .unwrap_or(trimmed);
    stripped.trim().trim_end_matches(';').to_string()
}

fn imported_symbols_of(specifier: &str) -> Vec<String> {
    let trimmed = specifier.trim().trim_end_matches(';').trim();
    let symbols_part = match trimmed.split_once(" from ") {
        Some((names, _)) => names.trim(),
        None => trimmed,
    };
    let mut symbols: Vec<String> = Vec::new();
    collect_import_leaves(symbols_part, &mut symbols);
    symbols.retain(|symbol| !symbol.is_empty());
    symbols.dedup();
    symbols
}

fn collect_import_leaves(item: &str, out: &mut Vec<String>) {
    let item = item.trim();
    if let Some(open) = item.find('{') {
        let prefix = item[..open].trim().trim_end_matches("::");
        if let Some(close) = matching_brace(item, open) {
            for inner in split_top_level_commas(&item[open + 1..close]) {
                if prefix.is_empty() {
                    collect_import_leaves(&inner, out);
                } else {
                    collect_import_leaves(&format!("{prefix}::{inner}"), out);
                }
            }
        }
        return;
    }
    expand_use_leaf(item, out);
}

fn matching_brace(item: &str, open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (offset, ch) in item[open..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(open + offset);
                }
            }
            _ => {}
        }
    }
    None
}

fn split_top_level_commas(body: &str) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut depth = 0usize;
    let mut current = String::new();
    for ch in body.chars() {
        match ch {
            '{' => {
                depth += 1;
                current.push(ch);
            }
            '}' => {
                depth = depth.saturating_sub(1);
                current.push(ch);
            }
            ',' if depth == 0 => {
                parts.push(current.clone());
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    parts.push(current);
    parts
}

fn expand_use_leaf(leaf: &str, out: &mut Vec<String>) {
    let leaf = leaf.trim().trim_end_matches(';').trim();
    let Some(last) = leaf.rsplit("::").next() else { return };
    let last = last.trim();
    if last.is_empty() || last == "self" || last == "*" {
        return;
    }
    if let Some((_, alias)) = last.split_once(" as ") {
        out.push(alias.trim().to_string());
    } else {
        out.push(last.to_string());
    }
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
        cache: Option<&dyn ModuleCacheHook>,
        baseline_digest: Option<[u8; 32]>,
    ) -> Result<(Vec<ParsedModule>, Option<f64>), WorkspaceIoError> {
        let staged = self.stage_all(snap)?;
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
                let mut module = parse_file(snap, file, language, &grammar.queries_scm)?;
                module.cache_key = key;
                Ok(module)
            })
            .collect();

        let mut out_modules: Vec<ParsedModule> = Vec::with_capacity(total);
        let mut fresh: Vec<ParsedModule> = Vec::with_capacity(miss_indexes.len());
        {
            let mut parsed_iter = parsed.into_iter();
            for (idx, entry) in cached.into_iter().enumerate() {
                match entry {
                    Some(hit) => out_modules.push(hit),
                    None => match parsed_iter.next() {
                        Some(Ok(module)) => {
                            fresh.push(module.clone());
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
        let hit_pct = (hits as f64) / (total as f64) * 100.0;
        Ok((out_modules, Some(hit_pct)))
    }
}

fn parse_file(
    snap: &WorkspaceSnapshot,
    file: &StagedFile,
    language: &str,
    sections: &std::collections::BTreeMap<String, String>,
) -> Result<ParsedModule, WorkspaceIoError> {
    use kernel_ir::idl::module_ir::{
        AstCaptureHit, ByteSpan, ExportedSymbol, RawImport,
    };
    use std::collections::BTreeMap as Map;

    let Ok(source) = String::from_utf8(file.bytes.clone()) else {
        return Ok(stage_module(snap, file));
    };
    let lang = builtin_language(language)
        .ok_or_else(|| WorkspaceIoError::CstFault(format!("grammar `{language}` is not linked")))?;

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
                        let specifier = import_specifier_of(text);
                        module.raw_imports.push(RawImport {
                            imported_symbols: imported_symbols_of(&specifier),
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
    fn repo_map_path(root: &Path, _main_worktree: bool) -> PathBuf {
        match kernel_ir::current_branch(root).as_deref() {
            Some("main") | Some("master") | Some("development") => root.join(REPO_MAP_REL),
            _ => root.join(REPO_MAP_CACHE_REL),
        }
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
            .map_err(|err| WorkspaceIoError::SnapshotFault(format!("REPO_MAP.md write failed: {err}")))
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
