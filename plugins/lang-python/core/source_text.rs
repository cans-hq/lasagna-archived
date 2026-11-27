//! Language-specific source-text interpretation for the `LanguagePlugin`
//! trait hooks, migrated out of `plugin-abi`'s generic `lang_text`
//! defaults per the codegendrop workorder. `extract_inline_pragmas` is
//! the language-local twin of the pipeline's scanner (`#` line comments
//! for Python): Agent 1 adds the trait method, Agent 2 delegates
//! `file_stage` to it.

use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::{InlinePragma, LineColSpan, SymbolKind};

/// Python declaration keywords mapped to exported-symbol kinds. `async`
/// and visibility decorators precede the kind keyword.
pub fn symbol_kind_of_decl(decl: &str) -> SymbolKind {
    let mut rest = decl.trim_start();
    loop {
        let head = rest.split_whitespace().next().unwrap_or_default();
        if head.is_empty() {
            return SymbolKind::Type;
        }
        if head != "async" {
            return match head.trim_end_matches('(') {
                "def" => SymbolKind::Function,
                "class" => SymbolKind::Type,
                _ => SymbolKind::Type,
            };
        }
        rest = rest[head.len()..].trim_start();
    }
}

/// Python `from x import y` / `import x.y`: the statement keeps its
/// binding text (import list, or dotted module path).
pub fn import_specifier_of(statement: &str) -> String {
    let trimmed = statement.trim();
    let stripped = trimmed
        .strip_prefix("from ")
        .or_else(|| trimmed.strip_prefix("import "))
        .unwrap_or(trimmed);
    stripped.trim().to_string()
}

/// Leaves bound by a Python import: `from x import a, b as c` binds `a`,
/// `c`; `import x.y` keeps the full dotted path (leaf resolution is the
/// workspace index's job, not the text layer's).
pub fn imported_symbols_of(specifier: &str) -> Vec<String> {
    let trimmed = specifier.trim().trim_end_matches(';').trim();
    let mut symbols: Vec<String> = Vec::new();
    if let Some((_, names)) = trimmed.split_once(" import ") {
        for item in names.split(',') {
            let item = item.trim();
            if item.is_empty() {
                continue;
            }
            if let Some((_, alias)) = item.split_once(" as ") {
                symbols.push(alias.trim().to_string());
            } else if item != "*" {
                symbols.push(item.to_string());
            }
        }
        return symbols;
    }
    if !trimmed.is_empty() && trimmed != "*" {
        symbols.push(trimmed.to_string());
    }
    symbols
}

/// Inline suppression and stub pragmas from Python `#` line
/// comments.
pub fn extract_inline_pragmas(source: &str, fallback_until: &PhaseId) -> Vec<InlinePragma> {
    let mut pragmas = Vec::new();
    for (index, line) in source.lines().enumerate() {
        let trimmed = line.trim_start();
        if !trimmed.starts_with('#') {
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
