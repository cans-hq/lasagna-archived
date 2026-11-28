//! Slop detector family (WO A2 task 3): error erasure, TTY debug noise,
//! lossy primitives, shared mutable test state, and nondeterministic
//! test shapes.

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;

use super::stub_rules::TTY_NOISE_MARKERS;
use super::context::{emit_with_code, hit_text, qid_hits, snippet_of, RuleCtx};




/// Standalone discard binding `_ = <expr>` (Go/TS/Python): a `_ =`
/// whose `=` is not the head of a match-arm arrow (`_ => ...`) — match
/// wildcards are pattern arms, not value discards.
fn has_discard_binding(text: &str) -> bool {
    let mut start = 0usize;
    while let Some(rel) = text[start..].find(" _ =") {
        let at = start + rel;
        if !text[at + 4..].starts_with('>') {
            return true;
        }
        start = at + 1;
    }
    false
}

pub(crate) fn error_erasure(
    _ctx: &RuleCtx<'_>,
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for h in qid_hits(m, &["slop", "flow_math", "purity", "erasure"]) {
        // Full capture text from metadata, not the 80-char first-line
        // payload: parse_file truncates symbol/payload to the first line
        // (fs_workspace::symbol_text), while metadata values carry the
        // whole captured node. The enclosing node's first line rides
        // along too: the Rust erasure query captures every
        // `let x = call()`, so the `let _ =` binding shape is only
        // visible in that head text, not in `erased_call`.
        let mut full = String::new();
        for value in h.metadata.values() {
            if !full.is_empty() {
                full.push(' ');
            }
            full.push_str(value);
        }
        let head = hit_text(h);
        let text = if full.is_empty() {
            head.to_string()
        } else {
            format!("{full} {head}")
        };
        let text = text.as_str();
        // An `erasure`-query hit IS the erasure shape in Go/TS/Python
        // (`_ = f()`, empty `catch {}`, `except: pass`) — but NOT in Rust,
        // where the query captures every `let x = call()` and only the
        // underscore-binding arms below decide erasure.
        let is_rust = m.path.extension().and_then(|e| e.to_str()) == Some("rs");
        let query_erasure = h.query_id == "erasure" && !is_rust;
        // Discarded-binding detection (WO A2 task 3): the binding shape
        // itself is the erasure signal — `let _ = <call>` (or an
        // underscore-prefixed `let _name = <call>`) discards the
        // expression's value. The value being a CALL expression is
        // already guaranteed by the erasure query (Rust) or the query
        // shape (other languages); no callee-name allowlist decides it
        // any more (the retired 18-name list silently passed every other
        // discarded call).
        let discarded_underscore =
            text.contains("let _ =") || has_discard_binding(text);
        let discarded_named = text
            .split_once("let ")
            .and_then(|(_, rest)| rest.split_once(" ="))
            .map(|(name, _)| {
                name.trim_start_matches("mut ").trim().starts_with('_')
                    && !name.trim_start_matches("mut ").trim().is_empty()
            })
            .unwrap_or(false);
        if query_erasure
            || text.contains(".ok()")
            || discarded_underscore
            || (discarded_named && text.contains("let _"))
        {
            diags.push(emit_with_code(
                def,
                "ERROR_ERASURE".into(),
                format!("error silently discarded: {}", snippet_of(text)),
                "propagate Result or log-and-exit explicitly",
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


pub(crate) fn tty_noise(
    _ctx: &RuleCtx<'_>,
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for h in qid_hits(m, &["slop", "stubs", "stems"]) {
        let text = hit_text(h);
        if let Some(noise) = TTY_NOISE_MARKERS.iter().find(|n| text.contains(*n)) {
            diags.push(emit_with_code(
                def,
                "DEBUG_NOISE".into(),
                format!("`{}` print statement in production layer", noise),
                "route diagnostics through the telemetry port",
                kernel_ir::idl::telemetry::Severity::Warning,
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


pub(crate) fn lossy_primitives(
    _ctx: &RuleCtx<'_>,
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
    layer: Option<&'static str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let in_contracts = m
        .path
        .components()
        .next()
        .and_then(|c| c.as_os_str().to_str())
        .is_some_and(|seg| seg == "contracts");
    if !matches!(layer, Some("core") | Some("ports")) && !in_contracts {
        return diags;
    }
    for h in qid_hits(m, &["primitives"]) {
        let field = h.metadata.get("field").cloned().unwrap_or_default();
        let type_ = h.metadata.get("type").cloned().unwrap_or_default();
        if type_.is_empty() {
            continue;
        }
        let money_field = ["amount", "balance", "price", "rate", "fee"]
            .iter()
            .any(|m| field.to_lowercase().contains(m));
        let id_field = field.to_lowercase().ends_with("_id") || field.to_lowercase() == "id";
        let fires = LOSSY_PRIMITIVES.iter().any(|p| type_ == *p)
            || (money_field && ["f32", "f64", "float", "double", "number"].contains(&type_.as_str()))
            || (id_field && ["string", "String"].contains(&type_.as_str()));
        if fires {
            diags.push(emit_with_code(
                def,
                "LOSSY_PRIMITIVE_TYPE".into(),
                format!("lossy primitive `{type_}` on `{field}`"),
                "wrap ids in newtype structs (UnitId/DomainId)",
                kernel_ir::idl::telemetry::Severity::Info,
                &m.path,
                Some(h.span),
                m.domain.as_ref(),
                unit.map(|u| u.id.as_str()),
                phase,
                h.symbol.clone(),
                Some(snippet_of(&format!("{field}: {type_}"))),
            ));
        }
    }
    diags
}


pub(crate) fn test_state_guards(
    _ctx: &RuleCtx<'_>,
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let in_contracts = m
        .path
        .components()
        .next()
        .and_then(|c| c.as_os_str().to_str())
        .is_some_and(|seg| seg == "contracts");
    let tests_layer = m.layer == Some(kernel_ir::idl::workspace::LayerKind::Tests);
    if !tests_layer && !in_contracts {
        return diags;
    }
    for h in qid_hits(m, &["purity", "stems"]) {
        let text = hit_text(h);
        let shared_mut = text.contains("static mut")
            || text.contains("lazy_static")
            || text.contains("OnceLock")
            || text.contains("Mutex::new");
        if !shared_mut {
            continue;
        }
        if !tests_layer && !text.contains("static mut") {
            continue;
        }
        diags.push(emit_with_code(
            def,
            "SHARED_MUTABLE_TEST_STATE".into(),
            format!("shared mutable state: {}", snippet_of(text)),
            "isolate state per test case (TempDir per case) or move the static into an adapter",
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


pub(crate) fn deterministic_tests(
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let path_str = m.path.to_string_lossy();
    let integration = path_str.contains(".integration.")
        || path_str.starts_with("contracts/") && path_str.contains("/tests/");
    if !integration {
        return Vec::new();
    }
    let mut diags = Vec::new();
    for h in qid_hits(m, &["tests"]) {
        let text = hit_text(h);
        if is_skip_directive(text) {
            diags.push(emit_with_code(
                def,
                "NONDETERMINISTIC_TEST".into(),
                format!("skip directive in deterministic suite: {}", snippet_of(&text)),
                "integration and contract suites must run unskipped; delete the skip",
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
    for import in &m.raw_imports {
        let spec = &import.specifier;
        if spec.contains("adapters/fakes") || spec.contains("/fakes/") {
            diags.push(emit_with_code(
                def,
                "NONDETERMINISTIC_TEST".into(),
                format!("fake adapter import in deterministic suite: {spec}"),
                "integration and contract suites must execute real adapters (ARCH §10.1)",
                kernel_ir::idl::telemetry::Severity::Error,
                &m.path,
                Some(import.span),
                m.domain.as_ref(),
                unit.map(|u| u.id.as_str()),
                phase,
                None,
                Some(spec.clone()),
            ));
        }
    }
    diags
}


const LOSSY_PRIMITIVES: [&str; 5] = ["u8", "u16", "u32", "i8", "i16"];

/// Real skip directives only — the retired substring probes
/// (`contains("ignore")` / `contains("skip")`) flagged test NAMES like
/// `test_skip_whitespace`. A directive must be spelled as one of:
/// - Rust attributes: `#[ignore]`, `#[ignore = "..."]`, `#[cfg_attr(.., ignore)]`;
/// - Python decorators: `@pytest.mark.skip*`, `@unittest.skip*`;
/// - member/call shapes with an argument list: `test.skip(`, `t.Skip(`,
///   `xit(`, `xdescribe(`, `skipTest(`, `skipIf(`.
/// Identifiers merely containing `skip`/`ignore` never match.
fn is_skip_directive(text: &str) -> bool {
    let trimmed = text.trim_start();
    if trimmed.starts_with("#[") {
        let body = trimmed
            .trim_start_matches("#[")
            .trim_end_matches(']')
            .trim();
        let bare_ignore = body.starts_with("ignore")
            && !body["ignore".len()..]
                .starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
        return bare_ignore || (body.starts_with("cfg_attr") && body.contains(", ignore"));
    }
    if trimmed.starts_with('@') {
        return trimmed.starts_with("@pytest.mark.skip")
            || trimmed.starts_with("@unittest.skip");
    }
    // Method / call shapes: the skip must carry an argument list to be a
    // directive (`test.skip(`, `t.Skip(`, `.skipIf(`), never a bare
    // identifier suffix (`skip_whitespace`).
    let mut rest = trimmed;
    while let Some(at) = rest.find(".skip") {
        let after = &rest[at + ".skip".len()..];
        if after.starts_with('(') || after.starts_with("If(") || after.starts_with("Unless(") {
            return true;
        }
        rest = &rest[at + ".skip".len()..];
    }
    if let Some(at) = rest.find(".Skip") {
        if rest[at + ".Skip".len()..].starts_with('(') {
            return true;
        }
    }
    trimmed.starts_with("skipTest(")
        || trimmed.contains(".skipTest(")
        || trimmed.starts_with("skipIf(")
        || trimmed.starts_with("xit(")
        || trimmed.starts_with("xdescribe(")
}

