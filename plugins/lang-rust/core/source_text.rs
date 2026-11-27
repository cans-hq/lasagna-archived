//! Language-specific source-text interpretation for the `LanguagePlugin`
//! trait hooks, migrated out of `plugin-abi`'s generic `lang_text`
//! defaults per the codegendrop workorder: each `lang-*` plugin owns its
//! own decl/import/pragma grammar locally until the trait methods become
//! required. `extract_inline_pragmas` is the language-local twin of the
//! pipeline's scanner (`//` line comments for Rust): Agent 1 adds the
//! trait method, Agent 2 delegates `file_stage` to it.

use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::{InlinePragma, LineColSpan, SymbolKind};

/// Rust declaration keywords mapped to exported-symbol kinds. Visibility
/// and qualifier prefixes (`pub`, `pub(crate)`, `async`, `unsafe`,
/// `extern "C"`, `const fn`) are skipped before the kind keyword.
pub fn symbol_kind_of_decl(decl: &str) -> SymbolKind {
    let mut rest = decl.trim_start();
    loop {
        let head = rest.split_whitespace().next().unwrap_or_default();
        if head.is_empty() {
            return SymbolKind::Type;
        }
        let bare = head.trim_end_matches(|c| char::is_whitespace(c) || c == '(' || c == ')');
        let qualified_fn = bare == "const" && rest[head.len()..].trim_start().starts_with("fn");
        let is_qualifier = bare == "pub"
            || bare.starts_with("pub(")
            || matches!(bare, "async" | "unsafe" | "extern");
        if !is_qualifier && !qualified_fn {
            return match bare {
                "fn" => SymbolKind::Function,
                "struct" | "enum" | "union" | "type" => SymbolKind::Type,
                "trait" => SymbolKind::Interface,
                "const" | "static" => SymbolKind::Constant,
                _ => SymbolKind::Type,
            };
        }
        rest = rest[head.len()..].trim_start();
        // `pub(crate)`, `pub(super)`, `pub(in crate::x)`: skip the whole
        // parenthesized visibility group before re-reading the head token.
        while let Some(close) = rest.find(')') {
            if rest.starts_with('(') {
                rest = rest[close + 1..].trim_start();
            } else {
                break;
            }
        }
        if bare == "extern" {
            let head = rest.split_whitespace().next().unwrap_or_default();
            if head.starts_with('"') {
                rest = rest[head.len()..].trim_start();
            }
        }
    }
}

/// Rust `use` statements: `use` / `pub use` prefix and trailing `;`
/// stripped; the path payload stays verbatim (`a::{b, c as d}`).
pub fn import_specifier_of(statement: &str) -> String {
    let trimmed = statement.trim();
    let stripped = trimmed
        .strip_prefix("pub use ")
        .or_else(|| trimmed.strip_prefix("use "))
        .unwrap_or(trimmed);
    stripped.trim().trim_end_matches(';').to_string()
}

/// Leaf symbols bound by a Rust use statement: brace groups expand each
/// item (`use a::{b, c as d}` binds `b`, `d`), a plain path binds its
/// final segment, and the bound name of an alias replaces the symbol.
pub fn imported_symbols_of(specifier: &str) -> Vec<String> {
    let trimmed = specifier.trim().trim_end_matches(';').trim();
    let mut symbols = collect_leaves(trimmed);
    symbols.retain(|symbol| !symbol.is_empty());
    symbols.dedup();
    symbols
}

fn collect_leaves(item: &str) -> Vec<String> {
    let item = item.trim();
    if let Some(open) = item.find('{') {
        let prefix = item[..open].trim().trim_end_matches("::");
        if let Some(close) = matching_brace(item, open) {
            let mut out = Vec::new();
            for inner in split_top_level_commas(&item[open + 1..close]) {
                if prefix.is_empty() {
                    out.extend(collect_leaves(&inner));
                } else {
                    out.extend(collect_leaves(&format!("{prefix}::{inner}")));
                }
            }
            return out;
        }
        return Vec::new();
    }
    expand_leaf(item)
}

fn expand_leaf(leaf: &str) -> Vec<String> {
    let leaf = leaf.trim().trim_end_matches(';').trim();
    let last = leaf.rsplit("::").next().unwrap_or(leaf).trim();
    if last.is_empty() || last == "self" || last == "*" {
        return Vec::new();
    }
    if let Some((_, alias)) = last.split_once(" as ") {
        vec![alias.trim().to_string()]
    } else {
        vec![last.to_string()]
    }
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

/// Inline suppression and stub pragmas from Rust `//` line comments
/// (the language the pipeline's generic scanner handled for this
/// crate's own sources). Malformed pragmas surface as
/// `pipeline/invalid-pragma` entries against `fallback_until`.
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
