// lasagna-ignore: ctx-bpe/token-budget (reason: purity detector family split; further per-family decomposition at P4, until: P4, approved_by: p3-boot-slice)
//! Contract / purity-shape detector family (WO A2 task 3): core purity,
//! pure signatures, loop I/O, cognitive complexity, premature caching,
//! in-memory ports, IDL body/branch/escape-hatch rules, lexical bans,
//! expand-and-contract DDL, flow purity leaks, transparent aliases and
//! export aliasing.

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::{Diagnostic, Severity};
use serde_json::Value;

use super::context::{
    emit_with_code, glob_match, hit_text, qid_hits, snippet_of, PLUGIN_LAYER, RuleCtx,
};
use super::namespace_rules::sql_statements;
use super::stub_rules::call_text;



pub(crate) fn pure_only(
    ctx: &RuleCtx<'_>,
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
    layer: Option<&'static str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    if layer != Some("core") && layer != Some("idl") {
        return diags;
    }
    let lang = match m.path.extension().and_then(|e| e.to_str()) {
        Some("rs") => "lang-rust",
        Some("ts" | "tsx") => "lang-typescript",
        Some("go") => "lang-go",
        Some("py") => "lang-python",
        _ => "lang-rust",
    };
    // Typed `plugins_config` read off the snapshot's resolved config
    // (`lang-*.purity_banned_in_core`), with the structural default when
    // the language section is absent.
    let banned_cfg: Vec<String> = ctx
        .snapshot
        .config
        .plugin_configs
        .get(lang)
        .and_then(|lang_cfg| lang_cfg.get("purity_banned_in_core"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let banned_list: Vec<&str> = if banned_cfg.is_empty() {
        BANNED_PURE_CALLS.to_vec()
    } else {
        banned_cfg.iter().map(String::as_str).collect()
    };
    // Imported/aliased calls never start with the banned namespace text
    // (`use std::fs as f; f::read(...)` / `use std::fs::read; read(...)`):
    // resolve this module's raw imports to the banned roots they bind, so
    // calls spelled through imported symbols/aliases are caught too.
    let rooted = import_rooted_banned_calls(m, &banned_list);
    for h in qid_hits(m, &["purity"]) {
        let text = hit_text(h).trim_start();
        if let Some(banned) = banned_list.iter().find(|b| text.starts_with(*b)) {
            diags.push(emit_with_code(
                def,
                "CORE_IMPURE_CALL".into(),
                format!("`{}` in core/", banned),
                "move the effect to an adapter behind a port",
                kernel_ir::idl::telemetry::Severity::Error,
                &m.path,
                Some(h.span),
                m.domain.as_ref(),
                unit.map(|u| u.id.as_str()),
                phase,
                h.symbol.clone(),
                Some(snippet_of(text)),
            ));
            continue;
        }
        if let Some((name, banned)) = rooted.iter().find(|(name, _)| {
            text.starts_with(&format!("{name}::"))
                || text.starts_with(&format!("{name}("))
                || text.starts_with(&format!("{name}."))
        }) {
            diags.push(emit_with_code(
                def,
                "CORE_IMPURE_CALL".into(),
                format!("`{}` in core/ via imported `{name}` (binds `{banned}`)", snippet_of(text)),
                "move the effect to an adapter behind a port",
                kernel_ir::idl::telemetry::Severity::Error,
                &m.path,
                Some(h.span),
                m.domain.as_ref(),
                unit.map(|u| u.id.as_str()),
                phase,
                h.symbol.clone(),
                Some(snippet_of(text)),
            ));
        }
    }
    diags
}


/// Language-shape-aware banned-root resolution (WO A2 task 3): every
/// import spelling that binds a LOCAL name to a banned module root roots
/// that local, so aliased/named imports of banned modules are caught —
/// not just Rust `::` namespaces.
///
/// Rooted shapes per language (module path matched against the banned
/// list, then the local binding recorded):
/// - Rust: `use ns [as x];` / `use ns::item [as x];` / `use ns::*;`
///   (`::`-separated namespace, ` as ` aliasing);
/// - TypeScript: `import x from 'm'` / `import * as x from 'm'` /
///   `import { a as b } from 'm'` (` as ` aliasing, `/`-subpath modules);
/// - Python: `import m [as x]` / `from m import a [as x]`
///   (`.`-separated packages);
/// - Go: `x "m"` / `"m"` (quoted import with optional leading alias).
fn import_rooted_banned_calls(m: &ParsedModule, banned_list: &[&str]) -> Vec<(String, String)> {
    if banned_list.is_empty() || m.raw_imports.is_empty() {
        return Vec::new();
    }
    let ext = m.path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let mut rooted: Vec<(String, String)> = Vec::new();
    for imp in &m.raw_imports {
        let spec = imp.specifier.trim();
        // Strip statement heads across languages.
        let spec = spec
            .strip_prefix("pub use ")
            .or_else(|| spec.strip_prefix("use "))
            .or_else(|| spec.strip_prefix("import "))
            .or_else(|| spec.strip_prefix("from "))
            .unwrap_or(spec);
        let spec = spec.trim().trim_end_matches(';').trim();

        let banned_root = |module: &str| -> Option<&str> {
            banned_list
                .iter()
                .copied()
                .find(|ns| match ext {
                    // Rust: ns or ns::... prefix
                    "rs" => module == *ns || module.starts_with(&format!("{ns}::")),
                    // TypeScript: ns or ns/... path prefix
                    "ts" | "tsx" => module == *ns || module.starts_with(&format!("{ns}/")),
                    // Python: ns or ns.... package prefix
                    "py" => module == *ns || module.starts_with(&format!("{ns}.")),
                    // Go (and unknown): exact module
                    _ => module == *ns,
                })
        };

        match ext {
            "rs" => {
                // Rust namespace imports (only `::`-shaped bans root here).
                let (path_part, alias) = match spec.split_once(" as ") {
                    Some((path, alias)) => (path.trim(), Some(alias.trim())),
                    None => (spec, None),
                };
                if let Some(banned) = banned_root(path_part).filter(|ns| ns.contains("::")) {
                    if let Some(alias) = alias {
                        rooted.push((alias.to_string(), banned.to_string()));
                        continue;
                    }
                    let mut symbols = imp.imported_symbols.clone();
                    if path_part.ends_with("::*") {
                        // Glob re-exports carry no leaf symbols; the
                        // namespace's own final segment (`fs` in
                        // `std::fs::*`) prefixes nested calls.
                        if let Some(seg) = path_part
                            .trim_end_matches('*')
                            .trim_end_matches("::")
                            .rsplit("::")
                            .next()
                        {
                            if !seg.is_empty() {
                                symbols.push(seg.to_string());
                            }
                        }
                    }
                    for symbol in symbols {
                        if symbol.is_empty() || symbol == "self" || symbol == "crate" {
                            continue;
                        }
                        rooted.push((symbol, banned.to_string()));
                    }
                }
            }
            "ts" | "tsx" => {
                // `import x from 'm'` / `import * as x from 'm'` /
                // `import { a as b } from 'm'`: the module is the quoted
                // tail; every bound name roots.
                let module = spec
                    .rsplit(" from ")
                    .next()
                    .map(|m| m.trim().trim_matches(['\'', '"']))
                    .unwrap_or("");
                if let Some(banned) = banned_root(module) {
                    for name in import_bindings(spec, banned) {
                        rooted.push(name);
                    }
                }
            }
            "py" => {
                // `import m [as x]` / `from m import a [as x]`.
                let (module, tail) = match spec.split_once(" import ") {
                    Some((module, items)) => (module.trim(), Some(items.trim())),
                    None => {
                        let (path, alias) = match spec.split_once(" as ") {
                            Some((path, alias)) => (path.trim(), Some(alias.trim())),
                            None => (spec, None),
                        };
                        if let Some(banned) = banned_root(path) {
                            if let Some(alias) = alias {
                                rooted.push((alias.to_string(), banned.to_string()));
                            } else {
                                rooted.push((path.to_string(), banned.to_string()));
                            }
                        }
                        continue;
                    }
                };
                if let Some(banned) = banned_root(module) {
                    if let Some(items) = tail {
                        for item in items.split(',') {
                            let item = item.trim().trim_matches(['(', ')']).trim();
                            if item.is_empty() {
                                continue;
                            }
                            match item.split_once(" as ") {
                                Some((_, alias)) => {
                                    rooted.push((alias.trim().to_string(), banned.to_string()))
                                }
                                None => {
                                    rooted.push((item.to_string(), banned.to_string()))
                                }
                            }
                        }
                    }
                }
            }
            _ => {
                // Go: `alias "module"` or `"module"` (quoted imports).
                let module = spec.trim_matches('"');
                if let Some(quote_pos) = module.rfind('"') {
                    let alias = module[..quote_pos].trim();
                    let path = module[quote_pos + 1..].trim();
                    if let Some(banned) = banned_root(path) {
                        if !alias.is_empty() {
                            rooted.push((alias.to_string(), banned.to_string()));
                        } else {
                            rooted.push((path.to_string(), banned.to_string()));
                        }
                    }
                } else if let Some(banned) = banned_root(module) {
                    rooted.push((module.to_string(), banned.to_string()));
                }
            }
        }
    }
    rooted
}

/// TypeScript `import ... from` head: every local binding the statement
/// creates (default name, `* as x`, `{ a as b }` → b, `{ a }` → a),
/// paired with the banned root it now aliases.
fn import_bindings(head: &str, banned: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let Some((bindings, _)) = head.split_once(" from ") else {
        return out;
    };
    let bindings = bindings.trim();
    // `* as x`
    if let Some(x) = bindings.strip_prefix("* as ") {
        out.push((x.trim().to_string(), banned.to_string()));
        return out;
    }
    // `{ a as b, c }`
    if bindings.starts_with('{') && bindings.ends_with('}') {
        for item in bindings[1..bindings.len() - 1].split(',') {
            let item = item.trim();
            if item.is_empty() {
                continue;
            }
            match item.split_once(" as ") {
                Some((_, alias)) => out.push((alias.trim().to_string(), banned.to_string())),
                None => out.push((item.to_string(), banned.to_string())),
            }
        }
        return out;
    }
    // Default import name.
    if !bindings.is_empty() {
        out.push((bindings.to_string(), banned.to_string()));
    }
    out
}


pub(crate) fn pure_signatures(
    _ctx: &RuleCtx<'_>,
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
    layer: Option<&'static str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    if layer != Some("core") {
        return diags;
    }
    for h in qid_hits(m, &["purity"]) {
        let text = hit_text(h);
        for token in ["&mut", "Mutex<", "RwLock<", "Cell<", "RefCell<"] {
            if text.contains(token) {
                diags.push(emit_with_code(
                    def,
                    "CORE_IMPURE_SIGNATURE".into(),
                    format!("interior mutability `{}` in core/ signature", token),
                    "core/ must take and return values; mutation belongs to adapters",
                    kernel_ir::idl::telemetry::Severity::Error,
                    &m.path,
                    Some(h.span),
                    m.domain.as_ref(),
                    unit.map(|u| u.id.as_str()),
                    phase,
                    h.symbol.clone(),
                    Some(snippet_of(text)),
                ));
            }
        }
    }
    diags
}


pub(crate) fn io_in_loops(
    _ctx: &RuleCtx<'_>,
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for h in qid_hits(m, &["loop_io"]) {
        let text = hit_text(h);
        if text.is_empty() {
            continue;
        }
        diags.push(emit_with_code(
            def,
            "IO_IN_LOOP_DETECTED".into(),
            format!("I/O performing call inside loop body: {}", snippet_of(text)),
            "batch the I/O outside the loop (collect keys, one bounded call)",
            kernel_ir::idl::telemetry::Severity::Error,
            &m.path,
            Some(h.span),
            m.domain.as_ref(),
            unit.map(|u| u.id.as_str()),
            phase,
            h.symbol.clone(),
            Some(snippet_of(text)),
        ));
    }
    diags
}


pub(crate) fn cognitive_complexity(
    _ctx: &RuleCtx<'_>,
    active: &super::context::ActiveRule,
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let per_fn = _ctx.param_u32(active, "max", 8);
    // Real control-flow branching + nesting depth, read off the AST-captured
    // function body (`exports` @body is the full body text). Arithmetic
    // operators (flow_math) are not complexity: `a + b * c` is one
    // expression, while an `if` inside a `for` inside an `if` is three
    // decisions at three depths.
    for h in qid_hits(m, &["exports"]) {
        let Some(body) = h.metadata.get("body") else { continue };
        let owner = h.symbol.clone().unwrap_or_default();
        if owner.is_empty() {
            continue;
        }
        let (score, branches, max_depth) = score_body_complexity(body, &m.path);
        if score > per_fn {
            diags.push(emit_with_code(
                def,
                "COGNITIVE_COMPLEXITY_EXCEEDED".into(),
                format!("fn `{owner}` has cognitive complexity {score} ({branches} branches, max nesting depth {max_depth}) (max {per_fn})"),
                "flatten the nesting (early returns, guard clauses) or extract a helper",
                kernel_ir::idl::telemetry::Severity::Error,
                &m.path,
                Some(h.span),
                m.domain.as_ref(),
                unit.map(|u| u.id.as_str()),
                phase,
                Some(owner.clone()),
                None,
            ));
        }
    }
    diags
}


fn score_body_complexity(body: &str, path: &std::path::Path) -> (u32, u32, u32) {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let branch_words: &[&str] = match ext {
        "ts" | "tsx" | "js" | "jsx" => &["if", "for", "while", "switch", "catch"],
        "go" => &["if", "for", "switch", "select"],
        "py" => &["if", "elif", "for", "while", "except", "match"],
        _ => &["if", "match", "for", "while", "loop"],
    };
    let word_ops: &[&str] = match ext {
        "py" => &["and", "or"],
        _ => &[],
    };
    let tokens = tokenize_body(body, ext == "py");
    let mut depth: i32 = 0;
    let mut score: u32 = 0;
    let mut branches: u32 = 0;
    let mut max_depth: u32 = 0;
    for token in tokens {
        match token.as_str() {
            "{" => depth += 1,
            "}" => depth = (depth - 1).max(0),
            "&&" | "||" => score += 1,
            word => {
                if branch_words.contains(&word) {
                    branches += 1;
                    let nesting = (depth - 1).max(0) as u32;
                    max_depth = max_depth.max(nesting);
                    score += 1 + nesting;
                } else if word_ops.contains(&word) {
                    score += 1;
                }
            }
        }
    }
    (score, branches, max_depth)
}


fn tokenize_body(body: &str, hash_comments: bool) -> Vec<String> {
    let bytes = body.as_bytes();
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
        if b == b'{' || b == b'}' {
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
            tokens.push(body[start..i].to_string());
            continue;
        }
        i += 1;
    }
    tokens
}


pub(crate) fn premature_caching(
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for h in qid_hits(m, &["purity"]) {
        let text = call_text(h);
        let hit = ["OnceLock::new", "LazyLock::new", "OnceCell::new", "lazy_static!", "static mut"]
            .iter()
            .find(|b| text.starts_with(*b) || text.starts_with(&format!(".{b}")) || text.contains(&format!(" {b}")));
        let Some(banned) = hit else { continue };
        diags.push(emit_with_code(
            def,
            "PREMATURE_CACHING".into(),
            format!("module-level cache `{banned}` in core module {}", m.path.display()),
            "caching belongs in adapters/ behind a port; core/ stays pure until a measurement justifies it",
            kernel_ir::idl::telemetry::Severity::Error,
            &m.path,
            Some(h.span),
            m.domain.as_ref(),
            unit.map(|u| u.id.as_str()),
            phase,
            None,
            None,
        ));
    }
    diags
}


pub(crate) fn in_memory_ports(
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    const IN_MEMORY: [&str; 7] = [
        "Mutex::new", "RwLock::new", "Arc::new(Mutex", "mpsc::channel", "mpsc::unbounded",
        "HashMap::new", "VecDeque::new",
    ];
    const IN_MEMORY_FIELD_TYPES: [&str; 8] = [
        "Mutex", "RwLock", "RefCell", "Cell", "Arc", "HashMap", "BTreeMap", "VecDeque",
    ];
    let mut diags = Vec::new();
    for h in qid_hits(m, &["purity"]) {
        let text = call_text(h);
        let Some(banned) = IN_MEMORY.iter().find(|b| text.contains(*b)) else { continue };
        diags.push(emit_with_code(
            def,
            "IN_MEMORY_PORT_FORBIDDEN".into(),
            format!("in-memory construct `{banned}` in port {}", m.path.display()),
            "ports/ wrap external boundaries (DB, network, queue, clock, fs); in-memory state is a fake, not a port",
            kernel_ir::idl::telemetry::Severity::Error,
            &m.path,
            Some(h.span),
            m.domain.as_ref(),
            unit.map(|u| u.id.as_str()),
            phase,
            None,
            None,
        ));
    }
    for h in qid_hits(m, &["primitives"]) {
        let field = h.metadata.get("field").cloned().unwrap_or_default();
        let type_ = h.metadata.get("type").cloned().unwrap_or_default();
        if !IN_MEMORY_FIELD_TYPES.contains(&type_.as_str()) {
            continue;
        }
        diags.push(emit_with_code(
            def,
            "IN_MEMORY_PORT_FORBIDDEN".into(),
            format!("in-memory state field `{field}: {type_}` in port {}", m.path.display()),
            "ports/ wrap external boundaries (DB, network, queue, clock, fs); in-memory state is a fake, not a port",
            kernel_ir::idl::telemetry::Severity::Error,
            &m.path,
            Some(h.span),
            m.domain.as_ref(),
            unit.map(|u| u.id.as_str()),
            phase,
            None,
            Some(format!("{field}: {type_}")),
        ));
    }
    diags
}


pub(crate) fn contract_bodies(
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let is_contract = unit.map(|u| u.kind.as_str()) == Some("contract")
        || m.path.to_string_lossy().starts_with("contracts/");
    if is_contract && m.has_impl_bodies {
        diags.push(emit_with_code(
            def,
            "CONTRACT_FUNCTION_BODY".into(),
            "function body in contract IDL (P1 requires signatures only)".into(),
            "move the body to a consumer domain; keep the contract declarative",
            kernel_ir::idl::telemetry::Severity::Error,
            &m.path,
            None,
            m.domain.as_ref(),
            unit.map(|u| u.id.as_str()),
            phase,
            None,
            None,
        ));
    }
    diags
}


pub(crate) fn contract_branching(
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let is_contract = unit.map(|u| u.kind.as_str()) == Some("contract")
        || m.path.to_string_lossy().starts_with("contracts/");
    if !is_contract {
        return diags;
    }
    for h in qid_hits(m, &["flow_math", "slop"]) {
        let text = hit_text(h);
        if text.contains("if ") || text.contains("match ") || text.contains("?") {
            diags.push(emit_with_code(
                def,
                "CONTRACT_BRANCH_FORBIDDEN".into(),
                format!("branching/default in contract IDL: {}", snippet_of(text)),
                "contracts are branch-free at P1",
                kernel_ir::idl::telemetry::Severity::Error,
                &m.path,
                Some(h.span),
                m.domain.as_ref(),
                unit.map(|u| u.id.as_str()),
                phase,
                h.symbol.clone(),
                Some(snippet_of(text)),
            ));
        }
    }
    diags
}


pub(crate) fn untyped_escape_hatches(
    ctx: &RuleCtx<'_>,
    active: &super::context::ActiveRule,
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let is_contract = unit.map(|u| u.kind.as_str()) == Some("contract")
        || m.path.to_string_lossy().starts_with("contracts/");
    if !is_contract {
        return diags;
    }
    // params.banned / params.allow drive the detector (Arch §4.9): defaults
    // cover the classic Rust dyn Any plus TS `any`/`as any`, Python `Any`,
    // and Go `any`/`interface{}` escapes.
    let mut banned: Vec<String> = ["dyn Any", "Box<dyn Any>", "any", "as any", "Any", "interface{}"]
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    if let Some(list) = active.params.get("banned").and_then(Value::as_array) {
        let configured: Vec<String> = list
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect();
        if !configured.is_empty() {
            banned = configured;
        }
    }
    let allowed: Vec<String> = active
        .params
        .get("allow")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_else(|| vec!["serde_json::Value".to_string()]);
    let _ = ctx;
    for h in qid_hits(m, &["primitives", "exports"]) {
        let text = hit_text(h);
        let hit = banned
            .iter()
            .find(|token| token_matches_token(&text, token))
            .cloned();
        let Some(token) = hit else { continue };
        if allowed
            .iter()
            .any(|allow| token_matches_token(&text, allow))
        {
            continue;
        }
        diags.push(emit_with_code(
            def,
            "UNTYPED_ESCAPE_HATCH".into(),
            format!("untyped escape hatch `{token}` in contract"),
            "use a typed enum or an explicitly allowed carrier",
            kernel_ir::idl::telemetry::Severity::Error,
            &m.path,
            Some(h.span),
            m.domain.as_ref(),
            unit.map(|u| u.id.as_str()),
            phase,
            h.symbol.clone(),
            Some(snippet_of(text)),
        ));
    }
    diags
}


fn token_matches_token(text: &str, token: &str) -> bool {
    if token.contains(|c: char| !c.is_alphanumeric() && c != '_') {
        return text.contains(token);
    }
    let lower = text.to_lowercase();
    let token_lower = token.to_lowercase();
    lower
        .match_indices(&token_lower)
        .any(|(idx, _)| {
            let before = lower[..idx].chars().next_back();
            let after = lower[idx + token_lower.len()..].chars().next();
            let boundary = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric() && c != '_');
            boundary(before) && boundary(after)
        })
}


pub(crate) fn lexical_ban_violations(
    owner: &super::context::UnitInfo,
    m: &ParsedModule,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    if owner.lexical_bans.is_empty() {
        return diags;
    }
    let rel = m.path.to_string_lossy().replace('\\', "/");
    let rel = rel.trim_start_matches("./");
    for (target, banned) in &owner.lexical_bans {
        if !glob_match(target, rel) {
            continue;
        }
        let mut surfaces: Vec<String> = Vec::new();
        for import in &m.raw_imports {
            surfaces.push(import.specifier.clone());
            for symbol in &import.imported_symbols {
                surfaces.push(symbol.clone());
            }
        }
        for export in &m.exports {
            surfaces.push(export.name.clone());
        }
        for pragma in &m.pragmas {
            surfaces.push(pragma.reason.clone());
        }
        for hits in m.captures.values() {
            for hit in hits {
                surfaces.extend(hit.symbol.iter().cloned());
                surfaces.extend(hit.payload.iter().cloned());
            }
        }
        for token in banned {
            let hit = surfaces
                .iter()
                .find(|surface| token_matches_token(surface, token))
                .cloned();
            if let Some(surface) = hit {
                diags.push(Diagnostic {
                    rule_id: "rule-dag-purity/lexical-ban-violated".to_string(),
                    severity: Severity::Error,
                    domain: m.domain.clone(),
                    file: m.path.clone(),
                    span: None,
                    message: format!(
                        "LEXICAL_BAN_VIOLATED (`{token}` banned in {} by {})",
                        target, owner.id
                    ),
                    agent_fix_hint: "remove the banned token or amend the PhaseSpec lexical_bans with a signed approval".to_string(),
                    exit_code: 4,
                    pipeline_layer: PLUGIN_LAYER,
                    unit: Some(owner.id.clone()),
                    phase: owner.phase.clone().map(kernel_ir::idl::lifecycle::PhaseId),
                    symbol: None,
                    snippet: Some(snippet_of(&surface)),
                    actions: Vec::new(),
                });
            }
        }
    }
    diags
}


pub(crate) fn expand_contract_ddl(
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let mut has_create = false;
    let mut drop_span: Option<kernel_ir::idl::module_ir::LineColSpan> = None;
    for (sql, span) in sql_statements(m) {
        let lowered = sql.trim_start().to_ascii_lowercase();
        if lowered.starts_with("create table")
            || lowered.starts_with("create index")
            || lowered.starts_with("create unique")
        {
            has_create = true;
        }
        if lowered.starts_with("drop table")
            || lowered.starts_with("drop column")
            || lowered.starts_with("drop index")
        {
            drop_span = drop_span.or(span);
        }
    }
    // A standalone destructive DROP is a violation on its own: expand and
    // contract are separate migrations with a release between them, so a
    // DROP that never had a paired CREATE in the same file is not safe by
    // virtue of being alone — it is a contract-phase drop with no expand.
    let Some(drop_span) = drop_span else {
        return Vec::new();
    };
    let detail = if has_create {
        format!("CREATE and DROP in the same migration {}", m.path.display())
    } else {
        format!(
            "standalone DROP in migration {} (no paired CREATE)",
            m.path.display()
        )
    };
    vec![emit_with_code(
        def,
        "EXPAND_AND_CONTRACT_DDL".into(),
        detail,
        "split into expand (create + dual-write) and contract (drop) migrations with a release between them",
        kernel_ir::idl::telemetry::Severity::Error,
        &m.path,
        Some(drop_span),
        m.domain.as_ref(),
        unit.map(|u| u.id.as_str()),
        phase,
        None,
        None,
    )]
}


pub(crate) fn flow_purity_leak(
    _ctx: &RuleCtx<'_>,
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
    layer: Option<&'static str>,
) -> Vec<Diagnostic> {
    if layer != Some("flow") {
        return Vec::new();
    }
    let mut diags = Vec::new();
    for h in qid_hits(m, &["flow_math"]) {
        let owner = h
            .metadata
            .get("flow_fn")
            .cloned()
            .unwrap_or_else(|| "<fn>".to_string());
        let expression = hit_text(h);
        if !arithmetic_on_non_literals(&expression) {
            continue;
        }
        diags.push(emit_with_code(
            def,
            "FLOW_PURITY_LEAK".into(),
            format!("flow fn `{owner}` computes on non-literals: {}", snippet_of(&expression)),
            "business math and validation belong in core/; flow/ only orchestrates",
            kernel_ir::idl::telemetry::Severity::Error,
            &m.path,
            Some(h.span),
            m.domain.as_ref(),
            unit.map(|u| u.id.as_str()),
            phase,
            Some(owner),
            Some(snippet_of(&expression)),
        ));
    }
    for h in qid_hits(m, &["purity"]) {
        let text = hit_text(h);
        if text.contains("Regex::new") || text.contains("regex::Regex::new") {
            diags.push(emit_with_code(
                def,
                "FLOW_PURITY_LEAK".into(),
                format!("regex construction in flow/: {}", snippet_of(&text)),
                "compile Regex once in core/ or adapters/ and pass it through ports",
                kernel_ir::idl::telemetry::Severity::Error,
                &m.path,
                Some(h.span),
                m.domain.as_ref(),
                unit.map(|u| u.id.as_str()),
                phase,
                h.symbol.clone(),
                Some(snippet_of(&text)),
            ));
        }
    }
    diags
}


fn is_numeric_literal(text: &str) -> bool {
    let trimmed = text.trim();
    !trimmed.is_empty()
        && trimmed
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == '_')
        && trimmed.chars().any(|c| c.is_ascii_digit())
}


fn operand_is_non_literal(operand: &str) -> bool {
    let trimmed = operand.trim();
    let is_literal = is_numeric_literal(trimmed)
        || (trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() > 1)
        || (trimmed.starts_with('\'') && trimmed.ends_with('\'') && trimmed.len() > 1);
    !is_literal && trimmed.chars().any(|c| c.is_ascii_alphabetic() || c == '_')
}


fn arithmetic_on_non_literals(expression: &str) -> bool {
    let mut leaks: Vec<&str> = Vec::new();
    for operator in ['+', '-', '*', '/', '%'] {
        if !expression.contains(operator) {
            continue;
        }
        let parts: Vec<&str> = if operator == '-' && expression.trim_start().starts_with('-') {
            expression[1..].split(operator).collect()
        } else {
            expression.split(operator).collect()
        };
        if parts.len() < 2 {
            continue;
        }
        leaks.extend(parts.iter().filter(|part| operand_is_non_literal(part)).copied());
    }
    !leaks.is_empty()
}


pub(crate) fn transparent_alias(
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for h in qid_hits(m, &["exports"]) {
        let Some(decl) = h.metadata.get("decl") else { continue };
        // Normalize TS `export type` / Rust `pub type` down to `type ...`.
        let mut trimmed = decl.trim();
        for prefix in ["export ", "pub "] {
            if let Some(rest) = trimmed.strip_prefix(prefix) {
                trimmed = rest.trim_start();
            }
        }
        if !trimmed.starts_with("type ") {
            continue;
        }
        let Some((_, rhs)) = trimmed.split_once('=') else { continue };
        let rhs = rhs.trim().trim_end_matches(';').trim();
        if TRANSPARENT_ALIAS_RHS.iter().any(|p| rhs.eq_ignore_ascii_case(p)) {
            let name = trimmed
                .split_whitespace()
                .nth(1)
                .unwrap_or("?");
            diags.push(emit_with_code(
                def,
                "TRANSPARENT_PRIMITIVE_ALIAS".into(),
                format!("type alias `{name}` is a bare primitive (`{rhs}`)"),
                "wrap the primitive in a newtype (Rust) or branded type (TS)",
                kernel_ir::idl::telemetry::Severity::Error,
                &m.path,
                Some(h.span),
                m.domain.as_ref(),
                unit.map(|u| u.id.as_str()),
                phase,
                Some(name.to_string()),
                Some(snippet_of(decl)),
            ));
        }
    }
    diags
}


pub(crate) fn export_aliasing(
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    // `pub use a::b as c` re-exports arrive via the imports query (rust.scm
    // captures use_declaration under imports); aliasing hides the canonical
    // name from ABI pin audits (SCN-CMP-FNEVASION-EXPORT_ALIASING family).
    // TypeScript `export { a as b }` / `export * as ns from` hides it the
    // same way, and a Python `from x import y as z` inside `__init__.py`
    // re-exports under an alias. Go has no export-alias syntax.
    let is_py_barrel = m
        .path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n == "__init__.py");
    for h in qid_hits(m, &["exports", "imports"]) {
        let decl_text = h.metadata.get("decl").map(String::as_str).unwrap_or("");
        let text = if decl_text.is_empty() { hit_text(h) } else { decl_text };
        // Only the statement head (up to the first `;` or `{`) counts: a
        // TS `export function` body may contain `x as Y` casts that are
        // not export aliases.
        let head = text.split([';', '{']).next().unwrap_or(text);
        let trimmed = head.trim_start();
        let aliased = (trimmed.starts_with("pub use") && head.contains(" as "))
            || (trimmed.starts_with("export ") && head.contains(" as "))
            || (is_py_barrel
                && (trimmed.starts_with("from ") || trimmed.starts_with("import "))
                && head.contains(" as "));
        if aliased {
            diags.push(emit_with_code(
                def,
                "EXPORT_ALIASING_FORBIDDEN".into(),
                format!("export alias hides the exported name: {}", snippet_of(text)),
                "export the canonical name; aliasing breaks ABI pin audit",
                kernel_ir::idl::telemetry::Severity::Error,
                &m.path,
                Some(h.span),
                m.domain.as_ref(),
                unit.map(|u| u.id.as_str()),
                phase,
                h.symbol.clone(),
                Some(snippet_of(text)),
            ));
        }
    }
    diags
}


const BANNED_PURE_CALLS: [&str; 7] = [
    "std::fs", "std::net", "std::time", "std::env", "std::process", "std::thread", "static mut",
];


const TRANSPARENT_ALIAS_RHS: [&str; 18] = [
    "string", "str", "String", "number", "int", "integer", "float", "double",
    "f32", "f64", "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64",
];

