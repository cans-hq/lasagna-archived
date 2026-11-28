
// lasagna-ignore: ctx-bpe/token-budget (reason: context packer; split tiering from pagination at P4, until: P4, approved_by: p3-boot-slice)
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use kernel_ir::idl::lifecycle::{LifecycleSchema, PhaseId, WriteAccess};
use kernel_ir::idl::module_ir::{ParsedModule, SymbolKind};
use kernel_ir::idl::reports::{ContextDeferredEntry, ContextFileEntry, ContextPackReport};
use kernel_ir::idl::telemetry::{AgentAction, AgentActionKind, ExecutionScope};
use kernel_ir::idl::workspace::{ContractState, DomainId};
use plugin_abi::idl::hooks::{ContextSlice, ContextTier, PluginErr};

use crate::core::counter::count_bpe_tokens;

const EXIT_OVERFLOW: u8 = 4;
const INITIAL_PHASE: &str = "P0";

const UNIT_ROOT_PRIORITY: [&str; 9] = [
    "domains", "apps", "frontend", "plugins", "crates", "packages", "platform", "infra", "contracts",
];

#[derive(Clone)]
struct Entry {
    rank: u8,
    path: PathBuf,
    tier: String,
    mode: String,
    tokens: u32,
    snippet: Option<String>,
}

fn phase_rank(schema: &LifecycleSchema, id: &PhaseId) -> u32 {
    schema.phase_rank(id).unwrap_or(0)
}

fn is_contract_module(module: &ParsedModule) -> bool {
    module
        .path
        .components()
        .next()
        .and_then(|c| c.as_os_str().to_str())
        .is_some_and(|seg| seg == "contracts")
}

fn in_focus(module: &ParsedModule, slice: &ContextSlice) -> bool {
    match &slice.target_domain {
        Some(target) => module.domain.as_ref() == Some(target),
        None => true,
    }
}

fn layer_matches(module: &ParsedModule, slice: &ContextSlice) -> bool {
    match slice.layer {
        Some(layer) => module.layer == Some(layer) || is_contract_module(module),
        None => true,
    }
}

fn in_scope(module: &ParsedModule, slice: &ContextSlice) -> bool {
    (in_focus(module, slice) || is_contract_module(module)) && layer_matches(module, slice)
}

fn is_tests_module(module: &ParsedModule) -> bool {
    module.layer == Some(kernel_ir::idl::workspace::LayerKind::Tests)
        || module
            .path
            .components()
            .any(|c| c.as_os_str() == "tests")
}

fn referenced_crates(slice: &ContextSlice) -> BTreeSet<String> {
    let mut referenced: BTreeSet<String> = BTreeSet::new();
    for module in &slice.modules {
        if !in_focus(module, slice) {
            continue;
        }
        for import in &module.raw_imports {
            // Root-specifier extraction is language-aware: Rust splits on `::`,
            // TS on `/` (with `@pkg` scope prefixes kept whole), Python on `.`
            // (relative `.` roots are skipped), Go keeps the full module path.
            let specifier = import.specifier.trim();
            let ext = module
                .path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("rs");
            let root: Option<&str> = match ext {
                "rs" => specifier.split("::").next(),
                "ts" | "tsx" => {
                    if specifier.starts_with('@') {
                        // Scoped package `@scope/name/...` — keep two segments.
                        let parts: Vec<&str> = specifier.split('/').collect();
                        if parts.len() >= 2 {
                            Some(&specifier[..parts[0].len() + 1 + parts[1].len()])
                        } else {
                            Some(specifier)
                        }
                    } else if specifier.starts_with("./") || specifier.starts_with("../") {
                        None
                    } else {
                        specifier.split('/').next()
                    }
                }
                "py" => {
                    if specifier.starts_with('.') {
                        None
                    } else {
                        specifier.split('.').next()
                    }
                }
                "go" => specifier.split('/').next(),
                _ => specifier
                    .split("::")
                    .next()
                    .or_else(|| specifier.split('/').next()),
            };
            if let Some(first) = root {
                let first = first.trim();
                if !first.is_empty() {
                    referenced.insert(first.replace('-', "_"));
                }
            }
        }
    }
    referenced
}

fn contract_crate(module: &ParsedModule) -> Option<String> {
    let mut components = module.path.components();
    let _contracts = components.next()?;
    let crate_seg = components.next()?.as_os_str().to_str()?;
    Some(crate_seg.replace('-', "_"))
}

fn symbol_prefix(kind: SymbolKind) -> &'static str {
    match kind {
        SymbolKind::Type => "type",
        SymbolKind::Interface => "trait",
        SymbolKind::Function => "fn",
        SymbolKind::Event => "event",
        SymbolKind::ErrorUnion => "error",
        SymbolKind::Constant => "const",
    }
}

/// Auto tier resolution order is `full -> used -> sigs` (codegendrop: the
/// old `full -> sigs` skip lost the whole used tier). `tier_fallback: false`
/// pins Auto at full — the overflow path reports instead of degrading.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ResolvedTier {
    Full,
    Used,
    Sigs,
}

fn module_signature_text(module: &ParsedModule, strip_private: bool) -> String {
    let ext = module
        .path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("rs");
    let mut lines: Vec<String> = Vec::new();
    for hit in module.captures.get("exports").into_iter().flatten() {
        let Some(decl) = hit.metadata.get("decl") else { continue };
        // `context_packing.strip_private_impls`: private declarations
        // (Rust `pub(crate)`/`pub(super)`, TS/Go `private`, Python `_name`)
        // stay out of signature tiers — they are implementation surface,
        // not context.
        if strip_private && is_private_decl(decl) {
            continue;
        }
        let head = match hit.metadata.get("body") {
            Some(body) if decl.ends_with(body.as_str()) => {
                // Tier C: brace body replaced by a language-valid no-op
                // sentinel, re-parsed in-memory; Tier B (bare signature)
                // on any parse failure or non-brace body.
                match tier_c_signature(decl, body, ext) {
                    Some(tier_c) => tier_c,
                    None => decl[..decl.len() - body.len()].trim_end().to_string(),
                }
            }
            _ => decl.trim_end().to_string(),
        };
        if !head.is_empty() {
            lines.push(head);
        }
    }
    if lines.is_empty() {
        return module
            .exports
            .iter()
            .map(|export| format!("{} {}", symbol_prefix(export.kind), export.name))
            .collect::<Vec<_>>()
            .join("\n");
    }
    lines.join("\n")
}

/// Tier C stripping for one export declaration: replace the trailing brace
/// body with the empty-block no-op sentinel (`{}`) — or, for Python
/// colon-shaped bodies, `pass` — and verify the candidate structurally
/// with a balanced-delimiter check (comments, string/char/template literals
/// excluded) instead of re-parsing with a bundled tree-sitter grammar:
/// the lang plugins already parsed the declaration once, so a
/// signature-shaped candidate only has to prove that every bracket it
/// opens is closed and no brace body remains. Returns `None` — caller
/// falls back to Tier B — when the body is neither brace nor Python
/// colon-shaped or the candidate fails the balance check.
fn tier_c_signature(decl: &str, body: &str, ext: &str) -> Option<String> {
    let head = decl[..decl.len() - body.len()].trim_end();
    if head.is_empty() {
        return None;
    }
    let candidate = if body.trim_start().starts_with('{') {
        format!("{head} {{}}")
    } else if ext == "py"
        && (body.trim_start().starts_with(':') || head.trim_end().ends_with(':'))
    {
        let head = if head.trim_end().ends_with(':') {
            head.to_string()
        } else {
            format!("{head}:")
        };
        format!("{head} pass")
    } else {
        return None;
    };
    if !delimiters_balanced(&candidate) {
        return None;
    }
    Some(candidate)
}

/// Balanced-delimiter gate for Tier C candidates: every `(`/`[`/`{`
/// opened outside comments and literals must be closed by its matching
/// closer, in order, before the text ends. Rust lifetime ticks (`'a`) and
/// Python/TS quote runs that never close on the same logical shape are
/// treated as literal starts only when a closer follows within one
/// escaped or single payload char — otherwise the tick is a lifetime and
/// skipped verbatim.
fn delimiters_balanced(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut stack: Vec<u8> = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        match b {
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                i += 2;
                let mut depth = 1usize;
                while i + 1 < bytes.len() && depth > 0 {
                    if bytes[i] == b'/' && bytes[i + 1] == b'*' {
                        depth += 1;
                        i += 2;
                    } else if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                        depth -= 1;
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
            }
            b'"' | b'`' => {
                i += 1;
                while i < bytes.len() {
                    if b != b'`' && bytes[i] == b'\\' && i + 1 < bytes.len() {
                        i += 2;
                        continue;
                    }
                    let closed = bytes[i] == b;
                    i += 1;
                    if closed {
                        break;
                    }
                }
            }
            b'\'' => {
                // Char literal only when a payload char (or escape) is
                // followed by the closing quote; otherwise it is a Rust
                // lifetime tick and belongs to the signature verbatim.
                if bytes.get(i + 1) == Some(&b'\\') && bytes.get(i + 3) == Some(&b'\'') {
                    i += 4;
                } else if bytes.get(i + 2) == Some(&b'\'') {
                    i += 3;
                } else {
                    i += 1;
                }
            }
            b'(' | b'[' | b'{' => stack.push(b),
            b')' | b']' | b'}' => {
                let opened = stack.pop();
                let closes = |open: u8, close: u8| -> bool {
                    matches!((open, close), (b'(', b')') | (b'[', b']') | (b'{', b'}'))
                };
                match opened {
                    Some(open) if closes(open, b) => {}
                    _ => return false,
                }
            }
            _ => {}
        }
        i += 1;
    }
    stack.is_empty()
}

/// Private declaration shapes filtered out of signature tiers under
/// `context_packing.strip_private_impls`.
fn is_private_decl(decl: &str) -> bool {
    let trimmed = decl.trim_start();
    if trimmed.starts_with("pub(crate)")
        || trimmed.starts_with("pub(super)")
        || trimmed.starts_with("private ")
        || trimmed.starts_with("private(")
    {
        return true;
    }
    decl_symbol_name(decl)
        .map(|name| name.starts_with('_'))
        .unwrap_or(false)
}

/// Symbol-level focus tree-shaking for `ContextTier::Used`: keep only the
/// exports whose declared name is imported by a focus module, sliced from
/// the real source via their `signature_span`/`body_span`. Returns `None`
/// when shaking is impossible (no exports, no named references, or a span
/// that does not slice the source) so the caller falls back to signatures
/// instead of silently dropping content.
pub fn strip_unreferenced_symbols(
    module: &ParsedModule,
    source: &str,
    referenced: &BTreeSet<String>,
) -> Option<String> {
    if module.exports.is_empty() || referenced.is_empty() {
        return None;
    }
    let mut chunks: Vec<&str> = Vec::new();
    for export in &module.exports {
        let decl_text = source.get(export.signature_span.start..export.signature_span.end)?;
        let end = export
            .body_span
            .map(|span| span.end)
            .unwrap_or(export.signature_span.end);
        let chunk = source.get(export.signature_span.start..end)?;
        match decl_symbol_name(decl_text) {
            // Unparseable name: keep the export rather than drop it.
            None => chunks.push(chunk),
            Some(name) if referenced.contains(&name) => chunks.push(chunk),
            Some(_) => {}
        }
    }
    if chunks.is_empty() {
        return None;
    }
    Some(chunks.join("\n"))
}

/// Declared identifier of one export declaration (`pub fn foo(` -> `foo`,
/// `export interface Bar` -> `Bar`). Returns `None` when no kind keyword
/// + identifier shape is found (attributes, macros, re-exports).
fn decl_symbol_name(decl: &str) -> Option<String> {
    const QUALIFIERS: [&str; 16] = [
        "pub", "pub(crate)", "pub(super)", "async", "unsafe", "extern", "export", "default",
        "declare", "abstract", "final", "override", "public", "private", "protected", "inline",
    ];
    const KINDS: [&str; 17] = [
        "fn", "function", "def", "func", "struct", "class", "enum", "type", "union", "trait",
        "interface", "const", "let", "var", "static", "impl", "mod",
    ];
    let mut tokens = decl.split_whitespace();
    for token in tokens.by_ref() {
        let bare = token.trim_end_matches(['(', '<', ':', ';', '{', ',']);
        if QUALIFIERS.contains(&bare) {
            continue;
        }
        if KINDS.contains(&bare) {
            let name = tokens.next()?;
            let name = name.trim_start_matches(['*', '&']);
            let end = name
                .find(|c: char| c == '(' || c == '<' || c == ':' || c == ';' || c == '{' || c == ',' || c == '>')
                .unwrap_or(name.len());
            let name = &name[..end];
            if name.is_empty() || !name.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') {
                return None;
            }
            return Some(name.to_string());
        }
        return None;
    }
    None
}

/// Bare symbol names imported by the focus modules: the signal for
/// symbol-level shaking (crate-level filtering only decides *which*
/// modules ride the slice).
fn referenced_symbol_names(slice: &ContextSlice) -> BTreeSet<String> {
    let mut names: BTreeSet<String> = BTreeSet::new();
    for module in &slice.modules {
        if !in_focus(module, slice) {
            continue;
        }
        for import in &module.raw_imports {
            for symbol in &import.imported_symbols {
                let leaf = symbol.rsplit("::").next().unwrap_or(symbol.as_str());
                let leaf = leaf.rsplit('.').next().unwrap_or(leaf);
                let leaf = leaf.rsplit('/').next().unwrap_or(leaf);
                let leaf = leaf.trim();
                if !leaf.is_empty() {
                    names.insert(leaf.to_string());
                }
            }
        }
    }
    names
}

fn contract_signature_text(contract: &ContractState) -> String {
    let mut lines: Vec<String> = contract
        .exported_types
        .iter()
        .map(|export| format!("{} {}", symbol_prefix(export.kind), export.name))
        .collect();
    lines.extend(
        contract
            .const_decls
            .iter()
            .map(|constant| format!("const {}: {} = {}", constant.name, constant.type_repr, constant.value_repr)),
    );
    lines.join("\n")
}

/// Target-domain phase resolution (WO A2 task 5): read the target unit's
/// actual `manifest.phase` from the snapshot data riding the slice — the
/// contract the target unit OWNS carries that manifest phase (snapshot
/// assembly stamps `contract.phase` from the owning manifest), so the
/// owned contract is the authoritative mirror of the unit's real phase.
/// The old code took `max` over every contract riding the slice, so a
/// global pack anchored a P0 unit at whatever the highest pinned contract
/// happened to declare.
fn resolve_phase(slice: &ContextSlice) -> PhaseId {
    let candidates: Vec<&ContractState> = match &slice.target_domain {
        Some(target) => {
            // The target unit's own manifest phase, mirrored through the
            // contract it owns — never the max over the slice.
            if let Some(owned) = slice
                .contracts
                .iter()
                .find(|contract| contract.owner_domain == *target)
            {
                return owned.phase.clone();
            }
            // Units without an owned contract ride the referenced crates'
            // max phase (their own manifest is not on the slice).
            let referenced = referenced_crates(slice);
            slice
                .contracts
                .iter()
                .filter(|contract| {
                    let short = contract
                        .id
                        .0
                        .strip_prefix("contracts.")
                        .unwrap_or(contract.id.0.as_str());
                    referenced.contains(&short.replace('-', "_"))
                })
                .collect()
        }
        // A global pack has no target unit: the pack's anchor defaults to
        // the entry phase (the strict, conservative floor) instead of the
        // highest contract phase on the slice.
        None => Vec::new(),
    };
    candidates
        .iter()
        .map(|contract| &contract.phase)
        .max_by_key(|phase| (phase_rank(&slice.lifecycle_schema, phase), phase.0.clone()))
        .cloned()
        .unwrap_or_else(|| PhaseId(INITIAL_PHASE.to_string()))
}

fn scope_of(slice: &ContextSlice) -> ExecutionScope {
    match &slice.target_domain {
        Some(target) => ExecutionScope::Domain { target: target.0.clone() },
        None => ExecutionScope::Global,
    }
}

fn unit_root_of(slice: &ContextSlice) -> Option<String> {
    if let Some(target) = slice.target_domain.as_ref() {
        let candidates = unit_root_candidates(slice, &target.0);
        if let Some(root) = candidates.first() {
            return Some(root.clone());
        }
    }
    module_prefix_of(slice)
}

fn unit_root_candidates(slice: &ContextSlice, target: &str) -> Vec<String> {
    let configured: Vec<String> = slice
        .config
        .topology
        .units
        .unit_roots
        .keys()
        .map(|key| key.trim_end_matches("/*").to_string())
        .filter(|root| !root.is_empty())
        .collect();
    let mut candidates: Vec<String> = Vec::new();
    for module in &slice.modules {
        let parts: Vec<String> = module
            .path
            .components()
            .filter_map(|component| component.as_os_str().to_str().map(str::to_string))
            .collect();
        if parts.len() < 2 || parts[1] != target {
            continue;
        }
        if !configured.contains(&parts[0]) {
            continue;
        }
        let root = format!("{}/{}", parts[0], parts[1]);
        if !candidates.contains(&root) {
            candidates.push(root);
        }
    }
    candidates.sort_by_key(|root| {
        let macro_root = root.split('/').next().unwrap_or_default();
        UNIT_ROOT_PRIORITY
            .iter()
            .position(|prefix| macro_root == *prefix)
            .unwrap_or(usize::MAX)
    });
    candidates
}

fn module_prefix_of(slice: &ContextSlice) -> Option<String> {
    let mut prefix: Option<Vec<String>> = None;
    for module in &slice.modules {
        if !in_focus(module, slice) {
            continue;
        }
        let parent: Vec<String> = module
            .path
            .parent()
            .unwrap_or(Path::new(""))
            .components()
            .filter_map(|c| c.as_os_str().to_str().map(str::to_string))
            .collect();
        prefix = Some(match prefix {
            None => parent,
            Some(current) => current
                .into_iter()
                .zip(parent)
                .take_while(|(a, b)| a == b)
                .map(|(a, _)| a)
                .collect(),
        });
    }
    prefix
        .filter(|parts| !parts.is_empty())
        .map(|parts| parts.join("/"))
}

fn write_boundary(slice: &ContextSlice, phase: &PhaseId) -> (Vec<String>, Vec<String>) {
    let unit_root = unit_root_of(slice);
    let unit_id = unit_root
        .as_deref()
        .and_then(|root| root.rsplit('/').next().map(str::to_string));
    let mut access: std::collections::BTreeMap<String, u8> = std::collections::BTreeMap::new();
    let rank = slice.lifecycle_schema.phase_rank(phase).unwrap_or(0);
    // Walk the real preset phases by rank — synthesized `P{step}` ids break
    // the moment a preset names its phases differently. Write rules come
    // from the RESOLVED lifecycle schema: the lifecycle plugin already
    // merged `phase_overrides` into `PhaseSpec.write_rules` per Arch §5.2
    // (strictest-per-target), so preset-driven repos
    // (`phase_overrides: {}`) read their rules straight off the schema —
    // the old overrides-only lookup folded every preset rule away and
    // `WRITABLE NOW` was always empty.
    for spec in slice
        .lifecycle_schema
        .phases
        .iter()
        .filter(|spec| spec.rank <= u32::from(rank))
    {
        for rule in &spec.write_rules {
            let mut target = rule.target.clone();
            if let Some(root) = &unit_root {
                target = target.replace("{unit_root}", root);
            }
            if let Some(id) = &unit_id {
                target = target.replace("{unit}", id);
            }
            let strictness = match rule.access {
                WriteAccess::Writable => 0,
                WriteAccess::AdditiveContractOnly => 1,
                WriteAccess::Locked => 2,
                WriteAccess::Forbidden => 3,
            };
            access.entry(target)
                .and_modify(|current| *current = (*current).max(strictness))
                .or_insert(strictness);
        }
    }
    let mut writable: Vec<String> = Vec::new();
    let mut locked: Vec<String> = Vec::new();
    for (target, strictness) in &access {
        if *strictness == 0 {
            writable.push(target.clone());
        } else {
            locked.push(target.clone());
        }
    }
    locked.extend(slice.config.containment.hard_control_locks.clone());
    writable.sort();
    writable.dedup();
    locked.sort();
    locked.dedup();
    (writable, locked)
}

fn paginate_action(target: Option<&DomainId>, next_cursor: &str) -> AgentAction {
    let mut argv = vec!["lasagna".to_string(), "ctx".to_string()];
    match target {
        Some(domain) => argv.push(domain.0.clone()),
        None => argv.push("--contracts-all".to_string()),
    }
    argv.push("--cursor".to_string());
    argv.push(next_cursor.to_string());
    AgentAction {
        id: "ctx-paginate".to_string(),
        kind: AgentActionKind::Paginate,
        label: Some("fetch the next context chunk".to_string()),
        safe_auto: true,
        requires_approval: None,
        argv,
        mcp: None,
    }
}

fn overflow_action(target: Option<&DomainId>) -> AgentAction {
    let mut argv = vec!["lasagna".to_string(), "ctx".to_string()];
    match target {
        Some(domain) => argv.push(domain.0.clone()),
        None => argv.push("--contracts-all".to_string()),
    }
    argv.push("--budget".to_string());
    AgentAction {
        id: "ctx-overflow".to_string(),
        kind: AgentActionKind::Remediate,
        label: Some("rank the token footprint to split oversized files".to_string()),
        safe_auto: false,
        requires_approval: None,
        argv,
        mcp: None,
    }
}

fn status_of(tokens: u32, cap: u32, warn_threshold: f32) -> &'static str {
    if cap > 0 && tokens > cap {
        "over"
    } else if cap > 0 && (tokens as f32) >= (cap as f32) * warn_threshold {
        "warn"
    } else {
        "ok"
    }
}

fn contract_state_entry(contract: &ContractState, text: &str, tokens: u32) -> Entry {
    let short = contract
        .id
        .0
        .strip_prefix("contracts.")
        .unwrap_or(contract.id.0.as_str());
    Entry {
        rank: 0,
        path: PathBuf::from("contracts").join(short),
        tier: "sigs".to_string(),
        mode: "sigs".to_string(),
        tokens,
        snippet: (!text.is_empty()).then(|| text.to_string()),
    }
}

const SNIPPET_CHAR_CAP: usize = 4096;

fn truncate_snippet(text: &str) -> String {
    if text.chars().count() <= SNIPPET_CHAR_CAP {
        return text.to_string();
    }
    let cut: String = text.chars().take(SNIPPET_CHAR_CAP).collect();
    format!("{cut}\n… [snippet truncated at {SNIPPET_CHAR_CAP} chars]")
}

pub fn pack_context_slice(
    slice: &ContextSlice,
    sources: &std::collections::BTreeMap<PathBuf, String>,
) -> Result<ContextPackReport, PluginErr> {
    if slice.modules.is_empty() && slice.contracts.is_empty() {
        return Err(PluginErr {
            code: "EMPTY_CONTEXT_SLICE".to_string(),
            message: "no modules or contracts supplied".to_string(),
        });
    }

    let cfg = &slice.config;
    let budget = cfg.token_budget.caps.task_pack.max(1);
    let per_file = cfg.token_budget.caps.per_file;
    let warn_threshold = cfg.token_budget.warn_threshold.max(0.0);
    let tokenizer = cfg.token_budget.tokenizer.as_str();

    let phase = resolve_phase(slice);
    let referenced = referenced_crates(slice);
    let referenced_names = referenced_symbol_names(slice);

    let mut covered_contracts: BTreeSet<String> = BTreeSet::new();
    for module in &slice.modules {
        if is_contract_module(module) {
            if let Some(crate_name) = contract_crate(module) {
                covered_contracts.insert(crate_name);
            }
        }
    }

    let (tier_label, resolved) = match slice.tier {
        ContextTier::Full => ("full".to_string(), ResolvedTier::Full),
        ContextTier::Sigs => ("sigs".to_string(), ResolvedTier::Sigs),
        ContextTier::Used => ("used".to_string(), ResolvedTier::Used),
        ContextTier::Auto => {
            let full_total: u32 = slice
                .modules
                .iter()
                .filter(|module| in_scope(module, slice))
                .map(|module| module.bpe_tokens)
                .fold(0u32, |acc, tokens| acc.saturating_add(tokens));
            if full_total <= budget {
                ("auto>full".to_string(), ResolvedTier::Full)
            } else if !cfg.token_budget.context_packing.tier_fallback {
                // No degradation: the overflow path reports instead.
                ("auto>full".to_string(), ResolvedTier::Full)
            } else {
                // Used-tier estimate mirrors what the tier will actually
                // pack: focus modules keep their full bodies, referenced
                // contract rows collapse to shaken signatures when
                // `strip_unreferenced_symbols` is on (sizes counted from
                // the shaken text, not raw `bpe_tokens`), and non-focus
                // non-contract modules are excluded from the used tier
                // entirely — so the estimate can no longer overshoot into
                // `auto>sigs` when `auto>used` fits.
                let used_total: u32 = slice
                    .modules
                    .iter()
                    .filter(|module| in_scope(module, slice) || is_contract_module(module))
                    .map(|module| {
                        if in_focus(module, slice) {
                            module.bpe_tokens
                        } else if is_contract_module(module)
                            && cfg.token_budget.context_packing.strip_unreferenced_symbols
                        {
                            sources
                                .get(&module.path)
                                .and_then(|text| {
                                    strip_unreferenced_symbols(module, text, &referenced_names)
                                })
                                .map(|text| count_bpe_tokens(tokenizer, &text))
                                .unwrap_or_else(|| {
                                    count_bpe_tokens(
                                        tokenizer,
                                        &module_signature_text(
                                            module,
                                            cfg.token_budget.context_packing.strip_private_impls,
                                        ),
                                    )
                                })
                        } else if is_contract_module(module) {
                            count_bpe_tokens(
                                tokenizer,
                                &module_signature_text(
                                    module,
                                    cfg.token_budget.context_packing.strip_private_impls,
                                ),
                            )
                        } else {
                            0
                        }
                    })
                    .fold(0u32, |acc, tokens| acc.saturating_add(tokens));
                if used_total <= budget {
                    ("auto>used".to_string(), ResolvedTier::Used)
                } else {
                    ("auto>sigs".to_string(), ResolvedTier::Sigs)
                }
            }
        }
    };
    let use_sigs = resolved == ResolvedTier::Sigs;
    let strip_private = cfg.token_budget.context_packing.strip_private_impls;

    let mut entries: Vec<Entry> = Vec::new();
    let mut excluded: Vec<String> = Vec::new();

    for contract in &slice.contracts {
        let short = contract
            .id
            .0
            .strip_prefix("contracts.")
            .unwrap_or(contract.id.0.as_str());
        let crate_name = short.replace('-', "_");
        if covered_contracts.contains(&crate_name) {
            continue;
        }
        let include = match &slice.target_domain {
            Some(target) => {
                contract.owner_domain == *target || referenced.contains(&crate_name)
            }
            None => true,
        };
        if !include {
            continue;
        }
        let text = contract_signature_text(contract);
        let tokens = count_bpe_tokens(tokenizer, &text);
        entries.push(contract_state_entry(contract, &text, tokens));
    }

    // Test-tier sources only ride context slices once the unit reached P4
    // (below that the test surface is not contractual context).
    let tests_allowed = phase_rank(&slice.lifecycle_schema, &phase) >= 4;
    let mut module_rows: Vec<(&ParsedModule, bool)> = Vec::new();
    for module in &slice.modules {
        if !tests_allowed && is_tests_module(module) {
            excluded.push(format!(
                "{} (tests tier requires phase >= P4)",
                module.path.display()
            ));
            continue;
        }
        if !layer_matches(module, slice) {
            excluded.push(module.path.display().to_string());
            continue;
        }
        if !in_focus(module, slice) {
            if is_contract_module(module) {
                let crate_name = contract_crate(module).unwrap_or_default();
                let keep = match slice.tier {
                    ContextTier::Used => referenced.contains(&crate_name),
                    _ => true,
                };
                if keep {
                    module_rows.push((module, true));
                } else {
                    excluded.push(module.path.display().to_string());
                }
            } else {
                excluded.push(module.path.display().to_string());
            }
            continue;
        }
        module_rows.push((module, false));
    }
    module_rows.sort_by_key(|(module, _)| module.path.clone());

    for (module, contract_row) in module_rows {
        let (mode, tokens, snippet) = if use_sigs {
            let text = module_signature_text(module, strip_private);
            let tokens = count_bpe_tokens(tokenizer, &text);
            ("sigs".to_string(), tokens, (!text.is_empty()).then_some(text))
        } else if resolved == ResolvedTier::Used && contract_row {
            // Symbol-level tree-shaking replaces the old coarse behaviour
            // (full body of every referenced crate): keep only the exports
            // the focus modules import by name. When shaking is impossible
            // (no source/spans, or no named references) fall back to Tier C
            // signatures — never the full body.
            let shaken = if slice.config.token_budget.context_packing.strip_unreferenced_symbols {
                sources
                    .get(&module.path)
                    .and_then(|text| strip_unreferenced_symbols(module, text, &referenced_names))
            } else {
                None
            };
            match shaken {
                Some(text) => {
                    let tokens = count_bpe_tokens(tokenizer, &text);
                    ("used".to_string(), tokens, Some(truncate_snippet(&text)))
                }
                None => {
                    let text = module_signature_text(module, strip_private);
                    let tokens = count_bpe_tokens(tokenizer, &text);
                    ("used".to_string(), tokens, (!text.is_empty()).then_some(text))
                }
            }
        } else {
            let body = sources.get(&module.path).map(|text| truncate_snippet(text));
            (tier_label.clone(), module.bpe_tokens, body)
        };
        entries.push(Entry {
            rank: if contract_row { 0 } else { 1 },
            path: module.path.clone(),
            tier: tier_label.clone(),
            mode,
            tokens,
            snippet,
        });
    }

    entries.sort_by(|a, b| (a.rank, a.path.clone()).cmp(&(b.rank, b.path.clone())));

    if slice.budget_only {
        let mut ranked = entries;
        ranked.sort_by(|a, b| b.tokens.cmp(&a.tokens).then_with(|| a.path.cmp(&b.path)));
        let tokens_used: u32 = ranked.iter().map(|entry| entry.tokens).fold(0u32, |acc, t| acc.saturating_add(t));
        let files: Vec<ContextFileEntry> = ranked
            .into_iter()
            .map(|entry| file_entry(entry, per_file, warn_threshold))
            .collect();
        return Ok(ContextPackReport {
            trace_id: slice.trace_id,
            elapsed_ms: 0,
            scope: scope_of(slice),
            phase,
            tier_trace: "budget".to_string(),
            compile_check_passed: true,
            compile_check_detail: "budget listing: no context compiled".to_string(),
            tokens_used,
            tokens_budget: budget,
            total_files: files.len() as u32,
            chunk_index: 1,
            total_chunks: 1,
            cursor: None,
            next_cursor: None,
            writable_now: Vec::new(),
            locked: Vec::new(),
            excluded,
            files,
            deferred: Vec::new(),
            overflow_remediation: None,
            exit_code: 0,
            next_actions: Vec::new(),
        });
    }

    let mut chunks: Vec<Vec<usize>> = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    let mut current_tokens = 0u32;
    for (index, entry) in entries.iter().enumerate() {
        if !current.is_empty() && current_tokens.saturating_add(entry.tokens) > budget {
            chunks.push(std::mem::take(&mut current));
            current_tokens = 0;
        }
        current.push(index);
        current_tokens = current_tokens.saturating_add(entry.tokens);
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    if chunks.is_empty() {
        chunks.push(Vec::new());
    }

    let total_chunks = chunks.len() as u32;
    let requested = slice
        .cursor
        .as_deref()
        .and_then(|cursor| cursor.trim().parse::<u32>().ok())
        .map(|index| index as usize)
        .filter(|index| *index < chunks.len())
        .unwrap_or(0);
    let chunk = chunks.get(requested).cloned().unwrap_or_default();
    let overflow = entries.iter().any(|entry| entry.tokens > budget);

    let tokens_used: u32 = chunk
        .iter()
        .map(|index| entries[*index].tokens)
        .fold(0u32, |acc, tokens| acc.saturating_add(tokens));
    let deferred: Vec<ContextDeferredEntry> = entries
        .iter()
        .enumerate()
        .filter(|(index, _)| !chunk.contains(index))
        .map(|(_, entry)| ContextDeferredEntry { path: entry.path.clone(), tokens: entry.tokens })
        .collect();
    let files: Vec<ContextFileEntry> = chunk
        .into_iter()
        .map(|index| file_entry(entries[index].clone(), per_file, warn_threshold))
        .collect();

    let next_cursor = (requested + 1 < chunks.len()).then(|| (requested + 1).to_string());
    let (writable_now, locked) = write_boundary(slice, &phase);

    // `token_budget.context_packing.overflow_action: error`: an entry that
    // still exceeds the whole-pack budget after tier fallbacks is a hard
    // TOKEN_CAP fault, not a silent success with a remediation hint. Any
    // other value keeps the report-and-remediate behaviour (exit code 4 +
    // overflow_remediation action).
    if overflow && slice.config.token_budget.context_packing.overflow_action == "error" {
        let over: Vec<String> = entries
            .iter()
            .filter(|entry| entry.tokens > budget)
            .map(|entry| format!("{} ({} tokens)", entry.path.display(), entry.tokens))
            .collect();
        return Err(PluginErr {
            code: "TOKEN_CAP".to_string(),
            message: format!(
                "packed context exceeds the {budget}-token task_pack budget even after tier fallbacks: {}",
                over.join(", ")
            ),
        });
    }

    let mut next_actions = Vec::new();
    if let Some(cursor) = &next_cursor {
        next_actions.push(paginate_action(slice.target_domain.as_ref(), cursor));
    }
    if overflow {
        next_actions.push(overflow_action(slice.target_domain.as_ref()));
    }

    Ok(ContextPackReport {
        trace_id: slice.trace_id,
        elapsed_ms: 0,
        scope: scope_of(slice),
        phase,
        tier_trace: tier_label,
        compile_check_passed: true,
        compile_check_detail: "pure pack: compile evidence owned by the L4 delegate stage"
            .to_string(),
        tokens_used,
        tokens_budget: budget,
        total_files: entries.len() as u32,
        chunk_index: (requested + 1) as u32,
        total_chunks,
        cursor: slice.cursor.clone(),
        next_cursor,
        writable_now,
        locked,
        excluded,
        files,
        deferred,
        overflow_remediation: overflow.then(|| {
            "narrow the scope (--layer) or split the oversized files; use --budget for a ranked footprint".to_string()
        }),
        exit_code: if overflow { EXIT_OVERFLOW } else { 0 },
        next_actions,
    })
}

fn file_entry(entry: Entry, per_file: u32, warn_threshold: f32) -> ContextFileEntry {
    ContextFileEntry {
        tier: entry.tier,
        path: entry.path,
        mode: entry.mode,
        tokens: entry.tokens,
        cap: Some(per_file),
        status: status_of(entry.tokens, per_file, warn_threshold).to_string(),
        snippet: entry.snippet,
    }
}
