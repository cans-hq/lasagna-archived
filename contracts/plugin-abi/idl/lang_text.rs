// Language-agnostic import/symbol text interpretation shared by the
// lang-* plugins through the `LanguagePlugin` trait defaults.

use kernel_ir::idl::module_ir::SymbolKind;

fn split_first_token(text: &str) -> (&str, &str) {
    match text.find(char::is_whitespace) {
        Some(idx) => (&text[..idx], &text[idx..]),
        None => (text, ""),
    }
}

pub fn symbol_kind_of_decl(decl: &str) -> SymbolKind {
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

pub fn import_specifier_of(statement: &str) -> String {
    let trimmed = statement.trim();
    let stripped = trimmed
        .strip_prefix("pub use ")
        .or_else(|| trimmed.strip_prefix("use "))
        .or_else(|| trimmed.strip_prefix("import "))
        .or_else(|| trimmed.strip_prefix("from "))
        .unwrap_or(trimmed);
    stripped.trim().trim_end_matches(';').to_string()
}

pub fn imported_symbols_of(specifier: &str) -> Vec<String> {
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

pub fn expand_use_leaf(leaf: &str, out: &mut Vec<String>) {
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

