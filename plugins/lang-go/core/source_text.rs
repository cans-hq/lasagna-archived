//! Language-specific source-text interpretation for the `LanguagePlugin`
//! trait hooks, migrated out of `plugin-abi`'s generic `lang_text`
//! defaults per the codegendrop workorder. `extract_inline_pragmas` is
//! the language-local twin of the pipeline's scanner (`//` line comments
//! for Go): Agent 1 adds the trait method, Agent 2 delegates `file_stage`
//! to it.

use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::{InlinePragma, LineColSpan, SymbolKind};

/// Go declaration keywords mapped to exported-symbol kinds. Go has no
/// visibility qualifiers inside declarations (`Func` / `Type` names carry
/// export casing), so the head token is already the kind keyword; a
/// method receiver (`func (r *S) Name`) is skipped before it.
pub fn symbol_kind_of_decl(decl: &str) -> SymbolKind {
    let rest = decl.trim_start();
    let head = rest.split_whitespace().next().unwrap_or_default();
    match head.trim_end_matches('(') {
        "func" => SymbolKind::Function,
        "type" | "struct" => SymbolKind::Type,
        "interface" => SymbolKind::Interface,
        "const" | "var" => SymbolKind::Constant,
        _ => SymbolKind::Type,
    }
}

/// Go `import "path"` (and `import path "url"`): the statement keeps its
/// binding text (alias or quoted module path).
pub fn import_specifier_of(statement: &str) -> String {
    let trimmed = statement.trim();
    let stripped = trimmed.strip_prefix("import ").unwrap_or(trimmed);
    stripped.trim().trim_end_matches(';').to_string()
}

/// Leaves bound by a Go import: a named import binds the local alias; a
/// plain `import "a/b"` keeps the full module path (leaf resolution is
/// the workspace index's job, not the text layer's).
pub fn imported_symbols_of(specifier: &str) -> Vec<String> {
    let trimmed = specifier.trim().trim_end_matches(';').trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    if let Some((alias, path)) = trimmed.split_once(char::is_whitespace) {
        let path = path.trim().trim_matches('"');
        if !alias.contains('/') && !path.is_empty() {
            return vec![alias.trim().to_string()];
        }
    }
    let path = trimmed.trim_matches('"');
    if path.is_empty() {
        Vec::new()
    } else {
        vec![path.to_string()]
    }
}

/// Inline suppression and stub pragmas from Go `//` line
/// comments.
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
