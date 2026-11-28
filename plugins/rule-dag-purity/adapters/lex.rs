//! Lexical adapter (p3 workorder Agent 3, D1): ONE comment-, literal-, and
//! delimiter-aware token stream over source text, shared by every rule that
//! used to hand-roll its own byte lexer or string-split its operands
//! (`tokenize_body` for cognitive complexity, `arithmetic_on_non_literals`
//! string-splits for flow purity, the ` as ` substring probes for export
//! aliasing). Tokens outside comments and literals only — a `" as "` inside
//! a string literal or a `+` inside a doc comment never reaches a rule.

/// One code token stream of `text`: `(`, `)`, `[`, `]`, `{`, `}`, `&&`,
/// `||`, `?`, `->`/`=>` arrows, and identifier/keyword words. Line and
/// block comments (nesting-aware, `#` form under `hash_comments` for
/// Python) and string/char/template literals (single, escaped, and
/// triple-quoted) are skipped entirely.
pub(crate) fn code_tokens(text: &str, hash_comments: bool) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut tokens: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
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
            continue;
        }
        if hash_comments && b == b'#' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'"' || b == b'\'' || b == b'`' {
            let quote = b;
            let triple = bytes.get(i + 1) == Some(&quote) && bytes.get(i + 2) == Some(&quote);
            i += if triple { 3 } else { 1 };
            while i < bytes.len() {
                if triple {
                    if bytes[i] == quote
                        && bytes.get(i + 1) == Some(&quote)
                        && bytes.get(i + 2) == Some(&quote)
                    {
                        i += 3;
                        break;
                    }
                    i += 1;
                } else if quote != b'`' && bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                } else if bytes[i] == quote || bytes[i] == b'\n' && quote != b'`' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        if b == b'{' || b == b'}' || b == b'(' || b == b')' || b == b'[' || b == b']' {
            tokens.push((b as char).to_string());
            i += 1;
            continue;
        }
        if (b == b'&' && bytes.get(i + 1) == Some(&b'&'))
            || (b == b'|' && bytes.get(i + 1) == Some(&b'|'))
        {
            tokens.push(if b == b'&' { "&&".to_string() } else { "||".to_string() });
            i += 2;
            continue;
        }
        if b == b'?' && bytes.get(i + 1) != Some(&b'.') && bytes.get(i + 1) != Some(&b'?') {
            tokens.push("?".to_string());
            i += 1;
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            tokens.push(text[start..i].to_string());
            continue;
        }
        i += 1;
    }
    tokens
}

/// Does `text` contain an ` as ` alias token at ANY bracket depth (still
/// outside comments and literals)? Import/export clause aliases live
/// inside brace groups (`use a::{b as c}`, `export { a as b }`), so this
/// probe ignores depth but keeps the literal exclusion — the substring
/// probe `.contains(" as ")` matched aliases inside string payloads.
pub(crate) fn has_as_alias(text: &str) -> bool {
    let bytes = text.as_bytes();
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
            b'"' | b'\'' | b'`' => {
                let quote = b;
                i += 1;
                while i < bytes.len() && bytes[i] != quote && bytes[i] != b'\n' {
                    i += if quote != b'`' && bytes[i] == b'\\' { 2 } else { 1 };
                }
            }
            b' ' if text[i..].starts_with(" as ") => {
                return true;
            }
            _ => {}
        }
        i += 1;
    }
    false
}

/// Does `text` alias an import/export binding with a top-level ` as `
/// token (outside braces, brackets, and literals)? The retired substring
/// probe `.contains(" as ")` matched aliases inside string payloads
/// (`export const x = "use a as b"`) and inside brace groups; the token
/// stream cannot contain those by construction.
pub(crate) fn has_top_level_as_alias(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        match b {
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'"' | b'\'' | b'`' => {
                let quote = b;
                i += 1;
                while i < bytes.len() && bytes[i] != quote && bytes[i] != b'\n' {
                    i += if quote != b'`' && bytes[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'{' | b'(' | b'[' => depth += 1,
            b'}' | b')' | b']' => depth = depth.saturating_sub(1),
            b' ' if depth == 0 && text[i..].starts_with(" as ") => {
                return true;
            }
            _ => {}
        }
        i += 1;
    }
    false
}
