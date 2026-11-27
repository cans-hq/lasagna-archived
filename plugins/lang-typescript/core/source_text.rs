//! Language-specific source-text interpretation for the `LanguagePlugin`
//! trait hooks, migrated out of `plugin-abi`'s generic `lang_text`
//! defaults per the codegendrop workorder. `extract_inline_pragmas` is
//! the language-local twin of the pipeline's scanner (`//` line comments
//! for TypeScript): Agent 1 adds the trait method, Agent 2 delegates
//! `file_stage` to it.

use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::{InlinePragma, LineColSpan, SymbolKind};

/// TypeScript declaration keywords mapped to exported-symbol kinds.
/// Modifier prefixes (`export`, `default`, `declare`, `abstract`,
/// `async`, `public`/`private`/`protected`, `readonly`) are skipped.
pub fn symbol_kind_of_decl(decl: &str) -> SymbolKind {
    let mut rest = decl.trim_start();
    loop {
        let head = rest.split_whitespace().next().unwrap_or_default();
        if head.is_empty() {
            return SymbolKind::Type;
        }
        let bare = head.trim_end_matches(|c| char::is_whitespace(c) || c == '(' || c == ')');
        let qualified_fn = bare == "const" && rest[head.len()..].trim_start().starts_with("function");
        if !matches!(
            bare,
            "export" | "default" | "declare" | "abstract" | "async" | "public" | "private"
                | "protected" | "readonly" | "static"
        ) && !qualified_fn
        {
            return match bare {
                "function" => SymbolKind::Function,
                "class" | "enum" | "type" | "interface" | "struct" | "union" => {
                    if bare == "interface" {
                        SymbolKind::Interface
                    } else {
                        SymbolKind::Type
                    }
                }
                "const" | "let" | "var" => SymbolKind::Constant,
                _ => SymbolKind::Type,
            };
        }
        rest = rest[head.len()..].trim_start();
    }
}

/// TS `import ... from '...'` / `import '...'`: the statement keeps its
/// named/default/namespace binding text (`{a, b as c}`, `x`, `* as ns`).
pub fn import_specifier_of(statement: &str) -> String {
    let trimmed = statement.trim();
    let stripped = trimmed
        .strip_prefix("import ")
        .or_else(|| trimmed.strip_prefix("export "))
        .or_else(|| trimmed.strip_prefix("from "))
        .unwrap_or(trimmed);
    stripped.trim().trim_end_matches(';').to_string()
}

/// Named leaves bound by a TS import clause: `{a, b as c}` binds `a`,
/// `c`; a default import binds its local name; `* as ns` binds `ns`.
pub fn imported_symbols_of(specifier: &str) -> Vec<String> {
    let trimmed = specifier.trim().trim_end_matches(';').trim();
    let symbols_part = match trimmed.split_once(" from ") {
        Some((names, _)) => names.trim(),
        None => trimmed,
    };
    let mut symbols = collect_leaves(symbols_part);
    symbols.retain(|symbol| !symbol.is_empty());
    symbols.dedup();
    symbols
}

fn collect_leaves(item: &str) -> Vec<String> {
    let item = item.trim();
    if let Some(open) = item.find('{') {
        if let Some(close) = matching_brace(item, open) {
            let mut out = Vec::new();
            for inner in split_top_level_commas(&item[open + 1..close]) {
                out.extend(collect_leaves(&inner));
            }
            return out;
        }
        return Vec::new();
    }
    if let Some((_, alias)) = item.split_once(" as ") {
        return vec![alias.trim().to_string()];
    }
    if !item.is_empty() && item != "*" {
        return vec![item.trim().to_string()];
    }
    Vec::new()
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
    let mut current = String::new();
    let mut depth = 0usize;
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

/// Inline suppression and stub pragmas from TypeScript `//`
/// line comments.
pub fn extract_inline_pragmas(source: &str, fallback_until: &PhaseId) -> Vec<InlinePragma> {
    let mut pragmas = Vec::new();
    for (index, line) in source.lines().enumerate() {
        let trimmed = line.trim_start();
        if !trimmed.starts_with("//") {
            continue;
        }
        let span = LineColSpan {
            start_line: (index + 1) as u32,
            start_col: 1,
            end_line: (index + 1) as u32,
            end_col: line.chars().count() as u32 + 1,
        };
        pragmas.extend(super::pragma_text::scan_pragma_line(
            trimmed,
            &span,
            fallback_until,
        ));
    }
    pragmas
}
