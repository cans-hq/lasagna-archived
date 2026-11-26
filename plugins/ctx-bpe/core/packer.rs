//! Pure context packer: assembles a `ContextPackReport` from a `ContextSlice`
//! (modules + contracts + resolved config arrive by value — zero IO).
//!
//! Tier semantics (ARCH §5.5):
//! * `Full` — every in-scope module ships with its full token footprint
//!   (`ParsedModule.bpe_tokens`).
//! * `Sigs` — signature-only entries: export lists rendered as `kind name`
//!   lines and counted through the configured BPE tokenizer.
//! * `Used` — target-domain modules stay full; contract modules are
//!   tree-shaken to the crates actually referenced by the target's imports.
//! * `Auto` — full when the slice fits `token_budget.caps.task_pack`,
//!   otherwise falls back to `sigs`.
//!
//! The task_pack budget also drives chunking + cursor pagination (cursor
//! strings are plain 0-based chunk indices; chunks are recomputed
//! deterministically per call).

// lasagna-ignore: ctx-bpe/token-budget (reason: context packer; split tiering from pagination at P4, until: P4, approved_by: p3-boot-slice)
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use kernel_ir::idl::lifecycle::{PhaseId, WriteAccess};
use kernel_ir::idl::module_ir::{ParsedModule, SymbolKind};
use kernel_ir::idl::reports::{ContextDeferredEntry, ContextFileEntry, ContextPackReport};
use kernel_ir::idl::telemetry::{AgentAction, AgentActionKind, ExecutionScope};
use kernel_ir::idl::workspace::{ContractState, DomainId};
use plugin_abi::idl::hooks::{ContextSlice, ContextTier, PluginErr};

use crate::core::counter::count_bpe_tokens;

const EXIT_OVERFLOW: u8 = 4;
const INITIAL_PHASE: &str = "P0";

/// One packed file row (contract/control surface first, target slice second).
#[derive(Clone)]
struct Entry {
    rank: u8,
    path: PathBuf,
    tier: String,
    mode: String,
    tokens: u32,
    snippet: Option<String>,
}

fn phase_rank(id: &PhaseId) -> u32 {
    u32::from(id.rank_or_zero())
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

/// Layer scope narrows the target read only — the contract surface stays in
/// scope regardless of `--layer`.
fn layer_matches(module: &ParsedModule, slice: &ContextSlice) -> bool {
    match slice.layer {
        Some(layer) => module.layer == Some(layer) || is_contract_module(module),
        None => true,
    }
}

fn in_scope(module: &ParsedModule, slice: &ContextSlice) -> bool {
    (in_focus(module, slice) || is_contract_module(module)) && layer_matches(module, slice)
}

/// Crate names referenced by the target slice's imports (`kernel_ir::…` ->
/// `kernel_ir`), with Cargo's `-`/`_` equivalence applied.
fn referenced_crates(slice: &ContextSlice) -> BTreeSet<String> {
    let mut referenced: BTreeSet<String> = BTreeSet::new();
    for module in &slice.modules {
        if !in_focus(module, slice) {
            continue;
        }
        for import in &module.raw_imports {
            let first = import.specifier.split("::").next().unwrap_or("");
            if !first.is_empty() {
                referenced.insert(first.replace('-', "_"));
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

fn module_signature_text(module: &ParsedModule) -> String {
    // §5.5 tier-C signatures: declaration heads carry their parameter and
    // return shapes (CST `decl` metadata) and aggregates keep their field
    // lists — not bare symbol names. Capture-less modules (older snapshots)
    // fall back to the staged symbol table.
    let mut lines: Vec<String> = Vec::new();
    for hit in module.captures.get("exports").into_iter().flatten() {
        let Some(decl) = hit.metadata.get("decl") else { continue };
        let trimmed = decl.trim_start();
        let is_fn = trimmed.starts_with("fn ")
            || trimmed.starts_with("pub fn ")
            || trimmed.starts_with("async fn ")
            || trimmed.starts_with("pub async fn ");
        let head = if is_fn {
            // strip the body block; the signature line(s) end at the first '{'
            decl.split('{').next().unwrap_or(decl).trim_end()
        } else {
            // structs/enums/traits/consts: the whole declaration IS the
            // signature surface (fields, variants, values included)
            decl.trim_end()
        };
        if !head.is_empty() {
            lines.push(head.to_string());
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

/// Phase of the pack: the target domain's owned contract phase, else the
/// highest contract phase in its dependency closure, else the initial phase.
fn resolve_phase(slice: &ContextSlice) -> PhaseId {
    let candidates: Vec<&ContractState> = match &slice.target_domain {
        Some(target) => {
            let owned: Vec<&ContractState> = slice
                .contracts
                .iter()
                .filter(|contract| contract.owner_domain == *target)
                .collect();
            if !owned.is_empty() {
                owned
            } else {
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
        }
        None => slice.contracts.iter().collect(),
    };
    candidates
        .iter()
        .map(|contract| &contract.phase)
        .max_by_key(|phase| (phase_rank(phase), phase.0.clone()))
        .cloned()
        .unwrap_or_else(|| PhaseId(INITIAL_PHASE.to_string()))
}

fn scope_of(slice: &ContextSlice) -> ExecutionScope {
    match &slice.target_domain {
        Some(target) => ExecutionScope::Domain { target: target.0.clone() },
        None => ExecutionScope::Global,
    }
}

/// Longest common directory of the target modules — the `{unit_root}` the
/// phase write rules talk about.
fn unit_root_of(slice: &ContextSlice) -> Option<String> {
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

fn access_label(access: WriteAccess) -> &'static str {
    match access {
        WriteAccess::Writable => "writable",
        WriteAccess::AdditiveContractOnly => "additive_contract_only",
        WriteAccess::Locked => "locked",
        WriteAccess::Forbidden => "forbidden",
    }
}

fn write_boundary(slice: &ContextSlice, phase: &PhaseId) -> (Vec<String>, Vec<String>) {
    // §3.1/§5.2 merge semantics: write rules inherit cumulatively from the
    // initial phase up to the pack's phase — the same target resolves to
    // the STRICTEST access across the stack (Locked/Forbidden dominate).
    let unit_root = unit_root_of(slice);
    // `{unit}` is the unit id — the tail segment of the resolved root.
    let unit_id = unit_root
        .as_deref()
        .and_then(|root| root.rsplit('/').next().map(str::to_string));
    let mut access: std::collections::BTreeMap<String, u8> = std::collections::BTreeMap::new();
    let rank = phase.rank().unwrap_or(0);
    for step in 0..=rank {
        let Some(delta) = slice
            .config
            .lifecycle
            .phase_overrides
            .get(&PhaseId(format!("P{step}")))
        else {
            continue;
        };
        let Some(rules) = &delta.write_rules else { continue };
        for rule in rules {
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

/// Assemble the `ContextPackReport` for one slice.
pub fn pack_context_slice(slice: &ContextSlice) -> Result<ContextPackReport, PluginErr> {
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

    // Contract modules present in the slice (their crate names, so
    // ContractState fallbacks are only emitted when no file module covers it).
    let mut covered_contracts: BTreeSet<String> = BTreeSet::new();
    for module in &slice.modules {
        if is_contract_module(module) {
            if let Some(crate_name) = contract_crate(module) {
                covered_contracts.insert(crate_name);
            }
        }
    }

    // Tier resolution (auto falls back to sigs when full exceeds the budget).
    let (tier_label, use_sigs) = match slice.tier {
        ContextTier::Full => ("full".to_string(), false),
        ContextTier::Sigs => ("sigs".to_string(), true),
        ContextTier::Used => ("used".to_string(), false),
        ContextTier::Auto => {
            let full_total: u32 = slice
                .modules
                .iter()
                .filter(|module| in_scope(module, slice))
                .map(|module| module.bpe_tokens)
                .fold(0u32, |acc, tokens| acc.saturating_add(tokens));
            if full_total <= budget {
                ("auto>full".to_string(), false)
            } else {
                ("auto>sigs".to_string(), true)
            }
        }
    };

    let mut entries: Vec<Entry> = Vec::new();
    let mut excluded: Vec<String> = Vec::new();

    // Contract-state fallback surface (crate-level signatures) for contracts
    // whose file modules are not part of the slice.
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

    // Module entries: target slice + (filtered) contract modules.
    let mut module_rows: Vec<(&ParsedModule, bool)> = Vec::new();
    for module in &slice.modules {
        if !layer_matches(module, slice) {
            excluded.push(module.path.display().to_string());
            continue;
        }
        if !in_focus(module, slice) {
            if is_contract_module(module) {
                // contract surface module — include unless tree-shaken below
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
            let text = module_signature_text(module);
            let tokens = count_bpe_tokens(tokenizer, &text);
            ("sigs".to_string(), tokens, (!text.is_empty()).then_some(text))
        } else if slice.tier == ContextTier::Used && contract_row {
            ("used".to_string(), module.bpe_tokens, None)
        } else {
            (tier_label.clone(), module.bpe_tokens, None)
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

    // Budget-only mode: ranked token footprint, single chunk, no pagination.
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

    // Chunking: greedy fill against task_pack; single files above the budget
    // still get their own chunk (reported as overflow).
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
