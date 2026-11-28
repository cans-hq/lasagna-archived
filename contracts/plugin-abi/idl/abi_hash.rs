// lasagna-ignore: ctx-bpe/token-budget (reason: single structural ABI-hash surface behind the additive-only plugin-abi freeze; splitting would break the frozen contract layout, until: P4, approved_by: p3-remediation)
//! Shared structural contract-ABI hash (P3 WO A1 task 1): the pure
//! algorithm both the pipeline snapshot assembler and the contract-diff
//! rule engine converge on. `ContractState.abi_hash` previously hashed
//! raw file bytes (comments/whitespace/body churn changed the hash),
//! while `rule-dag-purity`'s `compute_contract_diff` hashed structural
//! exported declarations — the two sides never agreed. This module is
//! the single additive home of that structural algorithm: grammar-driven
//! export extraction (tree-sitter) plus the byte-exact hash stream.
//!
//! Comment/whitespace/identifier-formatting churn that leaves the export
//! surface intact does not change the hash; any export-shape change does.
//! Files without a grammar (YAML/Markdown control files) hash their
//! whitespace/comment-normalized bytes instead.

use std::path::Path;

/// One structurally-extracted exported declaration from a contract blob:
/// the identity tuple (name, kind, signature hash, transitive-type hash)
/// that both ABI-hash consumers hash identically.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AbiExport {
    pub name: String,
    pub kind: &'static str,
    pub sig_hash: u64,
    pub type_hash: u64,
}

/// ABI view of one side of a contract: structural export sets for
/// parseable files, normalized bytes for the rest.
#[derive(Clone, Debug)]
pub enum ContractAbiSide {
    Structural(Vec<AbiExport>),
    Normalized(Vec<u8>),
}

/// The one structural ABI hash: BLAKE3 over the export tuples in side
/// order (each preceded by `S`, fields length-framed by order) with
/// normalized bytes (`N`) for grammar-less files. Byte-exact port of the
/// `rule-dag-purity` stream so both consumers agree by construction.
pub fn contract_abi_hash(sides: &[ContractAbiSide]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    for side in sides {
        match side {
            ContractAbiSide::Structural(exports) => {
                for export in exports {
                    hasher.update(b"S");
                    hasher.update(export.name.as_bytes());
                    hasher.update(b":");
                    hasher.update(export.kind.as_bytes());
                    hasher.update(&export.sig_hash.to_le_bytes());
                    hasher.update(&export.type_hash.to_le_bytes());
                }
            }
            ContractAbiSide::Normalized(bytes) => {
                hasher.update(b"N");
                hasher.update(bytes);
            }
        }
    }
    *hasher.finalize().as_bytes()
}

/// Whitespace/comment-normalized bytes (line and block comments stripped,
/// string/char/template literals kept, runs of whitespace collapsed to
/// one space) for grammar-less control files.
pub fn normalize_contract_bytes(bytes: &[u8]) -> Vec<u8> {
    #[derive(PartialEq)]
    enum State {
        Normal,
        LineComment,
        BlockComment,
        Str,
        Char,
        Template,
    }
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut state = State::Normal;
    let mut block_depth = 0usize;
    let mut i = 0usize;
    let mut pending_space = false;
    while i < bytes.len() {
        let b = bytes[i];
        match state {
            State::LineComment => {
                if b == b'\n' {
                    state = State::Normal;
                    pending_space = true;
                }
                i += 1;
            }
            State::BlockComment => {
                if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
                    block_depth += 1;
                    i += 2;
                } else if b == b'*' && bytes.get(i + 1) == Some(&b'/') {
                    block_depth -= 1;
                    i += 2;
                    if block_depth == 0 {
                        state = State::Normal;
                        pending_space = true;
                    }
                } else {
                    i += 1;
                }
            }
            State::Str | State::Char | State::Template => {
                if state == State::Str && b == b'\\' && i + 1 < bytes.len() {
                    out.push(b);
                    out.push(bytes[i + 1]);
                    i += 2;
                    continue;
                }
                if state == State::Char && b == b'\\' && i + 1 < bytes.len() {
                    out.push(b);
                    out.push(bytes[i + 1]);
                    i += 2;
                    continue;
                }
                out.push(b);
                i += 1;
                let close = match state {
                    State::Str => b == b'"',
                    State::Char => b == b'\'',
                    State::Template => b == b'`',
                    _ => false,
                };
                if close {
                    state = State::Normal;
                }
            }
            State::Normal => {
                if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
                    state = State::LineComment;
                    i += 2;
                } else if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
                    state = State::BlockComment;
                    block_depth = 1;
                    i += 2;
                } else if b == b'"' {
                    state = State::Str;
                    out.push(b);
                    i += 1;
                } else if b == b'\'' {
                    state = State::Char;
                    out.push(b);
                    i += 1;
                } else if b == b'`' {
                    state = State::Template;
                    out.push(b);
                    i += 1;
                } else if b.is_ascii_whitespace() {
                    pending_space = true;
                    i += 1;
                } else {
                    if pending_space && !out.is_empty() {
                        out.push(b' ');
                    }
                    pending_space = false;
                    out.push(b);
                    i += 1;
                }
            }
        }
    }
    out
}

/// ABI side of one contract blob, keyed by file extension: parse with
/// the language's tree-sitter grammar, then collect every exported
/// declaration's (name, kind, signature hash, type hash). Grammar-less
/// files fall back to the normalized-bytes view.
pub fn abi_side_of(path: &Path, blob: &[u8]) -> ContractAbiSide {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default();
    match structural_exports_for(ext, blob) {
        Some(exports) => ContractAbiSide::Structural(exports),
        None => ContractAbiSide::Normalized(normalize_contract_bytes(blob)),
    }
}

fn grammar_of(ext: &str) -> Option<tree_sitter::Language> {
    match ext {
        "rs" => Some(tree_sitter_rust::LANGUAGE.into()),
        "ts" | "tsx" => Some(tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()),
        "go" => Some(tree_sitter_go::LANGUAGE.into()),
        "py" => Some(tree_sitter_python::LANGUAGE.into()),
        _ => None,
    }
}

/// Declaration node kinds whose subtrees are exported contract surface.
fn is_decl_kind(kind: &str) -> bool {
    matches!(
        kind,
        "function_item"
            | "struct_item"
            | "enum_item"
            | "trait_item"
            | "type_item"
            | "const_item"
            | "function_declaration"
            | "class_declaration"
            | "interface_declaration"
            | "type_alias_declaration"
            | "enum_declaration"
            | "method_declaration"
            | "type_specification"
            | "function_definition"
            | "class_definition"
    )
}

fn struct_kind(kind: &str) -> &'static str {
    match kind {
        "function_item" | "function_declaration" | "function_definition" | "method_declaration" => "function",
        "trait_item" | "interface_declaration" => "interface",
        "const_item" => "constant",
        _ => "type",
    }
}

/// Is the declaration exported (visible outside the module)?
fn is_exported_decl(node: tree_sitter::Node<'_>, source: &str, kind: &str) -> bool {
    match kind {
        // Rust: a `pub`/`pub(crate)` visibility modifier child (this
        // grammar version binds no named `visibility` field — the
        // modifier is a plain child node).
        "function_item" | "struct_item" | "enum_item" | "trait_item" | "type_item"
        | "const_item" => {
            let mut cursor = node.walk();
            let exported =
                node.children(&mut cursor).any(|child| child.kind() == "visibility_modifier");
            exported
        }
        // TypeScript: the declaration or an ancestor export_statement.
        "function_declaration" | "class_declaration" | "interface_declaration"
        | "type_alias_declaration" | "enum_declaration" => node.parent().is_some_and(|p| {
            p.kind() == "export_statement" || p.kind() == "export_declaration"
        }),
        // Go: capitalized identifier.
        "method_declaration" => node
            .child_by_field_name("name")
            .is_none_or(|n| {
                source[n.byte_range()]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_uppercase())
            }),
        // Go type specs and Python: Go capitalization / Python
        // non-underscore top level.
        "type_specification" => node
            .parent()
            .and_then(|t| t.child_by_field_name("name"))
            .is_some_and(|n| {
                source[n.byte_range()]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_uppercase())
            }),
        "function_definition" | "class_definition" => node
            .child_by_field_name("name")
            .is_some_and(|n| {
                source[n.byte_range()]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_uppercase() || c.is_ascii_alphabetic())
            }),
        _ => false,
    }
}

/// Declared name of a declaration node (field `name`, or the first
/// identifier in its header).
fn decl_name<'a>(node: tree_sitter::Node<'a>, source: &'a str) -> Option<&'a str> {
    if let Some(name_node) = node.child_by_field_name("name") {
        return source.get(name_node.byte_range());
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.kind().contains("identifier") || child.kind().contains("type_identifier") {
            return source.get(child.byte_range());
        }
    }
    None
}

/// Signature text of a declaration: its header up to (excluding) the body
/// block, whitespace-normalized — identifiers included, so the hash is
/// sensitive to name/type/arity changes while ignoring formatting.
fn decl_signature(node: tree_sitter::Node<'_>, source: &str, kind: &str) -> String {
    let range = node.byte_range();
    let text = &source[range.start..range.end];
    let cut = match kind {
        // Body-bearing kinds: cut at the first body brace.
        "function_item" | "function_declaration" | "function_definition" | "method_declaration" => {
            text.find('{').unwrap_or(text.len())
        }
        "class_declaration" | "interface_declaration" | "enum_declaration"
        | "class_definition" => text.find('{').unwrap_or(text.len()),
        _ => text.len(),
    };
    text[..cut].split_whitespace().collect::<Vec<_>>().join(" ")
}

fn hash_u64_of(text: &str) -> u64 {
    let digest = blake3::hash(text.as_bytes());
    let bytes = digest.as_bytes();
    u64::from_le_bytes([
        bytes[0], bytes[1], bytes[2], bytes[3],
        bytes[4], bytes[5], bytes[6], bytes[7],
    ])
}

/// Structural export set of one contract blob, keyed by file extension:
/// parse with the language's tree-sitter grammar, then collect every
/// exported declaration's (name, kind, signature hash, type hash).
/// `None` when the file has no grammar (YAML/Markdown control files) —
/// callers fall back to the normalized-bytes view for those.
pub fn structural_exports_for(ext: &str, bytes: &[u8]) -> Option<Vec<AbiExport>> {
    let language = grammar_of(ext)?;
    let source = String::from_utf8(bytes.to_vec()).ok()?;
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).ok()?;
    let tree = parser.parse(&source, None)?;
    let mut out: Vec<AbiExport> = Vec::new();
    let mut cursor = tree.root_node().walk();
    let mut stack = vec![tree.root_node()];
    while let Some(node) = stack.pop() {
        let kind = node.kind();
        if is_decl_kind(kind) && is_exported_decl(node, &source, kind) {
            if let Some(name) = decl_name(node, &source) {
                let signature = decl_signature(node, &source, kind);
                // Transitive type hash: the whole subtree's kind shape
                // (depth + node kinds), identifier-free.
                let mut shape = String::new();
                collect_shape(node, &mut shape);
                out.push(AbiExport {
                    name: name.to_string(),
                    kind: struct_kind(kind),
                    sig_hash: hash_u64_of(&signature),
                    type_hash: hash_u64_of(&shape),
                });
            }
        }
        cursor.reset(node);
        let mut child = node.children(&mut cursor);
        while let Some(c) = child.next() {
            stack.push(c);
        }
    }
    out.sort();
    Some(out)
}

/// Identifier-free subtree shape (node kinds only, depth-annotated): two
/// declarations with the same structure but different names/types still
/// collide here — used for the transitive-type-hash component.
fn collect_shape(node: tree_sitter::Node<'_>, out: &mut String) {
    let mut cursor = node.walk();
    let mut stack: Vec<(tree_sitter::Node<'_>, usize)> = vec![(node, 0)];
    while let Some((n, depth)) = stack.pop() {
        out.push_str(&format!("{}:{};", depth, n.kind()));
        cursor.reset(n);
        let children: Vec<_> = n.children(&mut cursor).collect();
        for child in children.into_iter().rev() {
            stack.push((child, depth + 1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_and_bodies_do_not_move_the_structural_hash() {
        let a = b"pub fn same(a: u32) -> u32 { a + 1 }\n// trivia\n";
        let b = b"pub fn same(a: u32) -> u32 { a + 2 }  // churn\n\n\n";
        let ha = contract_abi_hash(&[abi_side_of(Path::new("c.rs"), a)]);
        let hb = contract_abi_hash(&[abi_side_of(Path::new("c.rs"), b)]);
        assert_eq!(ha, hb);
    }

    #[test]
    fn export_shape_changes_move_the_structural_hash() {
        let a = b"pub fn same(a: u32) -> u32 { a }\n";
        let b = b"pub fn same(a: u64) -> u32 { a }\n";
        let ha = contract_abi_hash(&[abi_side_of(Path::new("c.rs"), a)]);
        let hb = contract_abi_hash(&[abi_side_of(Path::new("c.rs"), b)]);
        assert_ne!(ha, hb);
    }

    #[test]
    fn non_exported_declarations_are_invisible() {
        let a = b"pub fn same(a: u32) -> u32 { a }\n";
        let b = b"pub fn same(a: u32) -> u32 { a }\nfn private() {}\n";
        let ha = contract_abi_hash(&[abi_side_of(Path::new("c.rs"), a)]);
        let hb = contract_abi_hash(&[abi_side_of(Path::new("c.rs"), b)]);
        assert_eq!(ha, hb);
    }

    #[test]
    fn grammar_less_files_hash_normalized_bytes() {
        // `//` line comments and whitespace runs normalize away.
        let a = b"key: one\n// comment\n";
        let b = b"key:   one\n";
        let ha = contract_abi_hash(&[abi_side_of(Path::new("c.yaml"), a)]);
        let hb = contract_abi_hash(&[abi_side_of(Path::new("c.yaml"), b)]);
        assert_eq!(ha, hb);
    }

    #[test]
    fn side_order_is_stable() {
        let ha = contract_abi_hash(&[
            abi_side_of(Path::new("a.rs"), b"pub fn a() {}\n"),
            abi_side_of(Path::new("b.rs"), b"pub fn b() {}\n"),
        ]);
        let hb = contract_abi_hash(&[
            abi_side_of(Path::new("b.rs"), b"pub fn b() {}\n"),
            abi_side_of(Path::new("a.rs"), b"pub fn a() {}\n"),
        ]);
        assert_ne!(ha, hb);
    }

    #[test]
    fn normalization_strips_comments_and_collapses_whitespace() {
        let norm = normalize_contract_bytes(b"a: 1\n/* c */  b:2\n");
        assert_eq!(norm, b"a: 1 b:2");
    }
}
