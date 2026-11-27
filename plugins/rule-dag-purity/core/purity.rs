
// lasagna-ignore: ctx-bpe/token-budget (reason: purity rule suite; split detector families at P4, until: P4, approved_by: p3-boot-slice)
use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::{Diagnostic, Severity};
use serde_json::Value;

use super::context::{
    emit_with_code, find_def, glob_match, hit_text, qid_hits, snippet_of, target_applies,
    PLUGIN_LAYER, RuleCtx,
};

const STUB_MARKERS: [&str; 4] = ["todo!(", "unimplemented!(", "NotImplemented", "panic("];
const BANNED_PURE_CALLS: [&str; 7] = [
    "std::fs", "std::net", "std::time", "std::env", "std::process", "std::thread", "static mut",
];
const TTY_NOISE_MARKERS: [&str; 4] = ["println!", "eprintln!", "dbg!", "print!"];
const SILENT_RESILIENCE: [&str; 6] = [
    "unwrap_or(", "unwrap_or_default", "unwrap_or_else", ".ok()", "let _ =", "if let Ok(_) =",
];
const LOSSY_PRIMITIVES: [&str; 5] = ["u8", "u16", "u32", "i8", "i16"];

pub fn evaluate_core_purity(module: &ParsedModule, cfg: &Value) -> Vec<Diagnostic> {
    let ctx = RuleCtx::new(cfg);
    let mut diags = Vec::new();
    let unit = ctx.unit_of(&module.path);
    let layer = module.layer.map(super::context::layer_str);
    let phase = unit.as_ref().and_then(|u| u.phase.clone());

    if !module.pragmas.is_empty() {
        for def in super::context::rule_defs() {
            diags.extend(ctx.pragma_violations(module, def, unit.as_ref()));
        }
    }

    // PhaseSpec.lexical_bans: banned tokens must not appear anywhere in the
    // mapped file (capture payload, import specifier, symbol, pragma text).
    if let Some(owner) = unit.as_ref() {
        diags.extend(lexical_ban_violations(owner, module));
    }

    for def in super::context::rule_defs() {
        if !def.per_module {
            continue;
        }
        let Some(active) = ctx.active_for(def, unit.as_ref()) else { continue };
        if !target_applies(&active, &module.path, unit.as_ref()) {
            continue;
        }
        if ctx.is_suppressed(module, def, unit.as_ref()) {
            continue;
        }
        match def.kebab.as_str() {
            "rule-dag-purity/stubs-with-sentinels"
            | "rule-dag-purity/zero-stubs"
            | "rule-dag-purity/stub-only-impl"
            | "rule-dag-purity/max-stubs-per-file" => {
                diags.extend(stub_rules(&ctx, &active, module, def, unit.as_ref(), phase.as_deref(), layer));
            }
            "rule-dag-purity/no-silent-slop" => {
                diags.extend(silent_slop(&ctx, module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/pure-only" => {
                diags.extend(pure_only(&ctx, module, def, unit.as_ref(), phase.as_deref(), layer));
            }
            "rule-dag-purity/require-pure-value-signatures" => {
                diags.extend(pure_signatures(&ctx, module, def, unit.as_ref(), phase.as_deref(), layer));
            }
            "rule-dag-purity/no-premature-tests"
            | "rule-dag-purity/no-premature-domain-tests"
            | "rule-dag-purity/test-in-production-layer" => {
                let rank = unit.as_ref().and_then(|u| u.phase_rank());
                diags.extend(premature_tests(module, def, unit.as_ref(), phase.as_deref(), rank));
                diags.extend(premature_test_asts(module, def, unit.as_ref(), phase.as_deref(), rank, layer));
            }
            "rule-dag-purity/no-premature-caching" => {
                diags.extend(premature_caching(module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/require-valid-port-boundaries" => {
                diags.extend(in_memory_ports(module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/enforce-namespace-ownership" => {
                diags.extend(namespace_ownership(&ctx, module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/no-unbounded-queries" => {
                diags.extend(unbounded_queries(module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/enforce-expand-and-contract-ddl" => {
                diags.extend(expand_contract_ddl(module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/require-bounded-io" => {
                diags.extend(bounded_io(module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/require-idempotent-mutations" => {
                diags.extend(idempotent_mutations(module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/no-high-cardinality-labels" => {
                diags.extend(high_cardinality_labels(module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/no-insecure-dev-shortcuts" => {
                diags.extend(insecure_dev_shortcuts(module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/no-io-in-loops" => {
                diags.extend(io_in_loops(&ctx, module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/max-cognitive-complexity" => {
                diags.extend(cognitive_complexity(&ctx, &active, module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/no-error-erasure" => {
                diags.extend(error_erasure(&ctx, module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/no-silent-resilience" => {
                diags.extend(silent_resilience(&ctx, module, def, unit.as_ref(), phase.as_deref(), layer));
            }
            "rule-dag-purity/no-debug-noise" => {
                diags.extend(tty_noise(&ctx, module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/no-lossy-primitives" => {
                diags.extend(lossy_primitives(&ctx, module, def, unit.as_ref(), phase.as_deref(), layer));
            }
            "rule-dag-purity/no-shared-mutable-test-state" => {
                diags.extend(test_state_guards(&ctx, module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/no-export-aliasing" => {
                diags.extend(export_aliasing(module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/no-function-bodies" => {
                diags.extend(contract_bodies(module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/no-branching-or-defaults" => {
                diags.extend(contract_branching(module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/no-untyped-escape-hatches" => {
                diags.extend(untyped_escape_hatches(&ctx, &active, module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/no-pre-ship-compat-shims" => {
                diags.extend(compat_shims(module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/no-wire-aliases" => {
                diags.extend(wire_aliases(module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/no-proxy-hop" => {
                diags.extend(proxy_hop(module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/flow-purity-leak" => {
                diags.extend(flow_purity_leak(&ctx, module, def, unit.as_ref(), phase.as_deref(), layer));
            }
            "rule-dag-purity/no-transparent-alias" => {
                diags.extend(transparent_alias(module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/require-deterministic-tests" => {
                diags.extend(deterministic_tests(module, def, unit.as_ref(), phase.as_deref()));
            }
            _ => {}
        }
    }
    for d in &mut diags {
        d.pipeline_layer = kernel_ir::idl::telemetry::PipelineLayer::L3;
    }
    let mut seen = std::collections::BTreeSet::new();
    diags.retain(|d| {
        // `message` joins the dedup key: pragma violations emit under the
        // same rule kebab on the same (file, span) as the rule's own
        // diagnostic, and keying on (rule_id, file, span) alone could drop
        // one of the two (e.g. INVALID_PRAGMA vs the suppressed rule).
        let key = (
            d.rule_id.clone(),
            d.file.clone(),
            d.span.map(|s| (s.start_line, s.start_col, s.end_line, s.end_col)),
            d.message.clone(),
        );
        seen.insert(key)
    });
    diags
}

fn stub_rules(
    ctx: &RuleCtx<'_>,
    active: &super::context::ActiveRule,
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
    layer: Option<&'static str>,
) -> Vec<Diagnostic> {
    let stub_hits = qid_hits(m, &["stubs"]);
    let stub_count = stub_hits.len() as u32;
    let mut diags = Vec::new();
    // Layer membership follows the rule's configured `active.target` globs
    // (e.g. "core/**|adapters/**|routes/**") instead of a hardcoded set.
    let is_stubbed_layer = layer
        .map(|l| active_target_covers(&active.target, l))
        .unwrap_or(false);
    match def.kebab.as_str() {
        "rule-dag-purity/stubs-with-sentinels" => {
            for h in stub_hits {
                let text = hit_text(h);
                if !STUB_MARKERS.iter().any(|marker| text.contains(marker)) {
                    diags.push(emit_with_code(
                        def,
                        "STUB_WITHOUT_SENTINEL".into(),
                        "stub site without todo!()/unimplemented!()/NotImplemented sentinel".into(),
                        "make the stub loud: todo!(\"...\") or Err(NotImplemented)",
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
        "rule-dag-purity/zero-stubs" => {
            for h in stub_hits {
                let text = hit_text(h);
                if STUB_MARKERS.iter().any(|marker| text.contains(marker)) {
                    diags.push(emit_with_code(
                        def,
                        "ZERO_STUBS_VIOLATED".into(),
                        format!("stub marker `{}` still present", first_marker(text)),
                        "implement the real logic (P3 forbids stubs in this layer)",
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
        "rule-dag-purity/stub-only-impl" => {
            let export_hits = qid_hits(m, &["exports"]);
            let real_bodies = export_hits
                .iter()
                .filter(|h| h.metadata.contains_key("body"))
                .count();
            let bodies_without_stub = export_hits
                .iter()
                .filter(|h| {
                    h.metadata
                        .get("body")
                        .map(|b| !STUB_MARKERS.iter().any(|m| b.contains(m)))
                        .unwrap_or(false)
                })
                .count();
            if is_stubbed_layer
                && (m.has_impl_bodies && stub_count == 0 && real_bodies > 0
                    || real_bodies > 0 && bodies_without_stub > 0 && stub_count > 0)
            {
                let layer_name = layer.unwrap_or("core");
                let detail = if stub_count > 0 {
                    format!(
                        "{} real implementation bodies coexist with {} stub(s) in {}/ during P2",
                        bodies_without_stub, stub_count, layer_name
                    )
                } else {
                    format!("real implementation bodies in {}/ during P2", layer_name)
                };
                diags.push(emit_with_code(
                    def,
                    "IMPL_FORBIDDEN_IN_P2".into(),
                    detail,
                    "replace with stub-only todo!() until the unit promotes to P3",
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
        }
        "rule-dag-purity/max-stubs-per-file" => {
            let max = ctx.param_u32(&stub_active(ctx, unit), "max", 15);
            if stub_count > max {
                diags.push(emit_with_code(
                    def,
                    "MAX_STUBS_PER_FILE".into(),
                    format!("{} stubs in one file (max {})", stub_count, max),
                    "split the file or implement the stubs",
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
        }
        _ => {}
    }
    diags
}

/// Does the rule's configured `active.target` glob list cover `layer`?
fn active_target_covers(target: &str, layer: &str) -> bool {
    target.split('|').any(|pattern| {
        let pattern = pattern.trim();
        pattern == layer
            || pattern == format!("{layer}/**")
            || pattern == format!("{layer}/*")
            || pattern == "**"
    })
}

fn stub_active(ctx: &RuleCtx<'_>, unit: Option<&super::context::UnitInfo>) -> super::context::ActiveRule {
    let fallback_target = "core/**|adapters/**|routes/**|workers/**|wiring/**".to_string();
    find_def("rule-dag-purity/max-stubs-per-file")
        .and_then(|def| ctx.active_for(def, unit))
        .unwrap_or(super::context::ActiveRule {
            target: fallback_target,
            exclude: None,
            params: Value::Null,
        })
}

fn first_marker(text: &str) -> &str {
    STUB_MARKERS.iter().find(|m| text.contains(*m)).copied().unwrap_or("todo!()")
}

fn silent_slop(
    _ctx: &RuleCtx<'_>,
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for h in qid_hits(m, &["slop"]) {
        let text = hit_text(h);
        let trimmed = text.trim();
        // Tail-literal slop (implicit return of a literal) carries @tail_lit
        // metadata from rust.scm: `pub fn charge() -> bool { true }`.
        if h.metadata.contains_key("tail_lit") {
            // A tail literal behind branches/loops/returns is a fallback arm
            // of real logic, not whole-body slop. The body metadata (not the
            // first-line payload) carries the whole-body text. Anchored
            // whole-body patterns (go/typescript/python) carry no body
            // metadata: the query itself proved the single-statement body,
            // so the literal text is the whole body.
            let body_text = h
                .metadata
                .get("slop_body")
                .or_else(|| h.metadata.get("body"))
                .or_else(|| h.metadata.get("tail_lit"))
                .map(String::as_str)
                .unwrap_or(trimmed);
            let has_control_flow = ["if ", "if(", "match ", "while ", "loop ", "return ", "else"]
                .iter()
                .any(|kw| body_text.contains(kw));
            if has_control_flow {
                continue;
            }
            diags.push(emit_with_code(
                def,
                "SILENT_SLOP_DETECTED".into(),
                format!("implicit literal return: {}", snippet_of(trimmed)),
                "compute the value from inputs or return an explicit error",
                kernel_ir::idl::telemetry::Severity::Error,
                &m.path,
                Some(h.span),
                m.domain.as_ref(),
                unit.map(|u| u.id.as_str()),
                phase,
                h.symbol.clone(),
                Some(snippet_of(trimmed)),
            ));
            continue;
        }
        if h.metadata.contains_key("args") {
            continue;
        }
        if trimmed == "{}" {
            diags.push(emit_with_code(
                def,
                "SILENT_SLOP_DETECTED".into(),
                "empty catch block swallows the error".into(),
                "handle the error, propagate it, or re-throw deliberately",
                kernel_ir::idl::telemetry::Severity::Error,
                &m.path,
                Some(h.span),
                m.domain.as_ref(),
                unit.map(|u| u.id.as_str()),
                phase,
                h.symbol.clone(),
                Some("catch {}".to_string()),
            ));
            continue;
        }
        if trimmed.is_empty() {
            continue;
        }
        {
            diags.push(emit_with_code(
                def,
                "SILENT_SLOP_DETECTED".into(),
                format!("silent pass-through arm: {}", snippet_of(text)),
                "handle the arm explicitly or propagate an error",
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

fn pure_only(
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
    let banned_cfg: Vec<String> = ctx
        .raw
        .get("plugins_config")
        .and_then(|pc| pc.get(lang))
        .and_then(|l| l.get("purity_banned_in_core"))
        .and_then(|v| v.as_array())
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
            text.starts_with(&format!("{name}::")) || text.starts_with(&format!("{name}("))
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

/// Banned-namespace roots reachable through this module's imports. Only
/// namespace-shaped bans (`std::fs`, `std::net`, `std::time`, `std::env`)
/// root imports; token bans (`unwrap(`) match call text directly and stay
/// out of this map. `use std::fs;` binds the namespace itself (leaf calls
/// `fs::read(...)`), `use std::fs::read;` binds a leaf symbol (bare calls
/// `read(...)`), and `use std::fs as f;` binds an alias (calls `f::read(...)`).
fn import_rooted_banned_calls(m: &ParsedModule, banned_list: &[&str]) -> Vec<(String, String)> {
    let namespace_bans: Vec<&str> = banned_list
        .iter()
        .copied()
        .filter(|b| b.contains("::"))
        .collect();
    if namespace_bans.is_empty() || m.raw_imports.is_empty() {
        return Vec::new();
    }
    let mut rooted: Vec<(String, String)> = Vec::new();
    for imp in &m.raw_imports {
        let spec = imp.specifier.trim();
        let spec = spec
            .strip_prefix("pub use ")
            .or_else(|| spec.strip_prefix("use "))
            .or_else(|| spec.strip_prefix("import "))
            .unwrap_or(spec);
        let spec = spec.trim().trim_end_matches(';').trim();
        let (path_part, alias) = match spec.split_once(" as ") {
            Some((path, alias)) => (path.trim(), Some(alias.trim())),
            None => (spec, None),
        };
        let Some(&banned) = namespace_bans
            .iter()
            .find(|ns| path_part == **ns || path_part.starts_with(&format!("{ns}::")))
        else {
            continue;
        };
        if let Some(alias) = alias {
            rooted.push((alias.to_string(), banned.to_string()));
            continue;
        }
        let mut symbols = imp.imported_symbols.clone();
        if path_part.ends_with("::*") {
            // Glob re-exports carry no leaf symbols; the namespace's own
            // final segment (`fs` in `std::fs::*`) prefixes nested calls.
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
    rooted
}

fn pure_signatures(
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

fn premature_tests(
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
    rank: Option<u8>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let path_str = m.path.to_string_lossy();
    let in_tests = m.layer == Some(kernel_ir::idl::workspace::LayerKind::Tests)
        || path_str.contains("/tests/")
        || path_str.contains(".test.")
        || path_str.contains(".spec.");
    if !in_tests {
        return diags;
    }
    let kind = unit.map(|u| u.kind.as_str()).unwrap_or("domain");
    let fires = match def.kebab.as_str() {
        "rule-dag-purity/no-premature-tests" => rank.is_none_or(|r| r <= 2),
        "rule-dag-purity/no-premature-domain-tests" => {
            (kind == "domain" || kind == "plugin") && rank.is_some_and(|r| r <= 3)
        }
        _ => false,
    };
    if fires {
        diags.push(emit_with_code(
            def,
            "PREMATURE_TESTS".into(),
            format!("test file in {} unit at phase {}", kind, phase.unwrap_or("?")),
            "delete the test file or promote the unit first",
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

fn io_in_loops(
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

fn cognitive_complexity(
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

/// Score a function body: each branch keyword adds 1 plus its brace-nesting
/// depth above the function body, each boolean/ternary operator adds 1.
/// Strings and comments are stripped first so keywords inside them do not
/// count. Python has no braces, so its nesting bonus is always 0; its
/// branches still count.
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

/// Lex a function body into identifiers, braces, `&&`/`||` and `?`,
/// skipping line/block comments and string/char/template literals.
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

fn error_erasure(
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
        // whole captured node, so a fallible call past column 80 (e.g. an
        // `erased_call` on a long line) stays visible here. The enclosing
        // node's first line rides along too: the Rust erasure query
        // captures every `let x = call()`, so the `let _ =` binding shape
        // is only visible in that head text, not in `erased_call`.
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
        let fallible = text.contains("read_to_string")
            || text.contains("read_to_end")
            || text.contains("write_all")
            || text.contains(".send(")
            || text.contains("fs::")
            || text.contains(".remove_file(")
            || text.contains(".create(")
            || text.contains(".open(")
            || text.contains(".try_wait(")
            || text.contains("fetch(")
            || text.contains("readFile")
            || text.contains("writeFile")
            || text.contains("ReadAll(")
            || text.contains("http.Get(")
            || text.contains("os.Open")
            || text.contains("os.Create")
            || text.contains("requests.get(")
            || text.contains("urlopen(");
        let erased_underscore = (text.contains("let _ =") || text.contains("_ =")) && fallible;
        let erased_named = text.contains("let _")
            && text.contains(" = ")
            && fallible
            && text
                .split_once("let ")
                .and_then(|(_, rest)| rest.split_once(" ="))
                .map(|(name, _)| name.trim_start_matches("mut ").trim().starts_with('_'))
                .unwrap_or(false);
        if query_erasure || text.contains(".ok()") || erased_underscore || erased_named {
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

fn silent_resilience(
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
    for h in qid_hits(m, &["slop", "flow_math", "error"]) {
        let text = hit_text(h);
        if let Some(marker) = SILENT_RESILIENCE.iter().find(|m| text.contains(*m)) {
            diags.push(emit_with_code(
                def,
                "SILENT_RESILIENCE".into(),
                format!("fallback `{}` swallows failure state in core/", marker),
                "return Result or make the degradation an explicit port",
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

fn tty_noise(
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

fn lossy_primitives(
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

fn test_state_guards(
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

fn export_aliasing(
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

fn contract_bodies(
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

fn contract_branching(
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

fn untyped_escape_hatches(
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

/// Match a banned token inside capture text with word-ish boundaries so
/// `any` does not match `company` but `interface{}` matches verbatim.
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

/// PhaseSpec.lexical_bans: `(target glob, banned tokens)` pairs carried on the
/// unit entry; a banned token found in any lexical surface of the module is a
/// hard failure.
fn lexical_ban_violations(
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

fn compat_shims(
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for h in qid_hits(m, &["exports", "slop"]) {
        let text = hit_text(h);
        if text.contains("compat") || text.contains("_old") || text.contains("deprecated") {
            diags.push(emit_with_code(
                def,
                "PRE_SHIP_COMPAT_SHIM".into(),
                format!("compat shim/deprecated alias: {}", snippet_of(text)),
                "delete the shim; expand-and-contract only at P4",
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

fn wire_aliases(
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for h in qid_hits(m, &["purity"]) {
        let Some(alias) = h.metadata.get("wire_alias") else { continue };
        diags.push(emit_with_code(
            def,
            "PRE_SHIP_WIRE_ALIAS".into(),
            format!("wire alias `{}` keeps a dead wire name alive", snippet_of(alias)),
            "delete the alias and cut consumers over (expand-and-contract lands at P4)",
            kernel_ir::idl::telemetry::Severity::Error,
            &m.path,
            Some(h.span),
            m.domain.as_ref(),
            unit.map(|u| u.id.as_str()),
            phase,
            None,
            Some(snippet_of(alias)),
        ));
    }
    diags
}

fn proxy_hop(
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for h in qid_hits(m, &["slop"]) {
        if !h.metadata.contains_key("args") {
            continue;
        }
        let text = hit_text(h);
        let params = h.metadata.get("params").map(String::as_str).unwrap_or("");
        let args = h.metadata.get("args").map(String::as_str).unwrap_or("");
        if !forwards_parameters_verbatim(params, args) {
            continue;
        }
        // Only method-call hops on a forwarded receiver (`port.ping()`)
        // are proxy slop; `core::evaluate(input)` path delegation is the
        // sanctioned lib->flow->core binding mandated by the layer law.
        let call = h.metadata.get("call").map(String::as_str).unwrap_or("");
        let hop_head = call.split('(').next().unwrap_or("");
        if !hop_head.contains('.') {
            continue;
        }
        diags.push(emit_with_code(
            def,
            "PROXY_HOP_SLOP".into(),
            format!("delegation-only hop: {}", snippet_of(text)),
            "call the target directly or merge the layer",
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
    diags
}

fn forwarded_names(list: &str) -> Vec<String> {
    list.split(',')
        .map(|item| {
            item.trim()
                .split(':')
                .next()
                .unwrap_or("")
                .trim()
                .trim_start_matches("mut ")
                .trim()
                .trim_matches(|c| c == '(' || c == ')')
                .trim()
                .to_string()
        })
        .filter(|name| !name.is_empty())
        .collect()
}

fn forwards_parameters_verbatim(params: &str, args: &str) -> bool {
    let param_names = forwarded_names(params);
    let arg_names = forwarded_names(args);
    !params.trim().is_empty()
        && !param_names.is_empty()
        && !arg_names.is_empty()
        && param_names == arg_names
}



fn call_text(h: &kernel_ir::idl::module_ir::AstCaptureHit) -> &str {
    h.metadata
        .get("purity_call")
        .map(String::as_str)
        .unwrap_or_else(|| hit_text(h))
}

fn premature_test_asts(
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
    rank: Option<u8>,
    layer: Option<&'static str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    if m.captures.get("tests").is_none_or(Vec::is_empty) {
        return diags;
    }
    let kind = unit.map(|u| u.kind.as_str()).unwrap_or("domain");
    let fires = match def.kebab.as_str() {
        "rule-dag-purity/no-premature-tests" => rank.is_none_or(|r| r <= 2),
        "rule-dag-purity/no-premature-domain-tests" => {
            (kind == "domain" || kind == "plugin") && rank.is_some_and(|r| r <= 3)
        }
        // TEST_IN_PRODUCTION_LAYER_FORBIDDEN: test ASTs (`#[cfg(test)]`,
        // `#[test]`, `describe(`, `func Test*`, `@pytest`) inside production
        // layers are forbidden from P3 onward; the rule's `at_least:3` gate
        // keeps it dormant below P3 and `target_applies` scopes it to
        // flow|core|ports|adapters modules.
        "rule-dag-purity/test-in-production-layer" => {
            rank.is_some_and(|r| r >= 3) && in_production_layer(m, layer)
        }
        _ => false,
    };
    if fires {
        let production_layer = def.kebab == "rule-dag-purity/test-in-production-layer";
        let code = if production_layer {
            "TEST_IN_PRODUCTION_LAYER_FORBIDDEN"
        } else {
            "PREMATURE_TEST_AST"
        };
        let detail = if production_layer {
            format!(
                "test AST node in production layer {} of {} unit at phase {}",
                layer.unwrap_or("(unmapped production path)"),
                kind,
                phase.unwrap_or("?")
            )
        } else {
            format!("test AST node in {} unit at phase {}", kind, phase.unwrap_or("?"))
        };
        diags.push(emit_with_code(
            def,
            code.into(),
            detail,
            "delete the inline test node or promote the unit first",
            kernel_ir::idl::telemetry::Severity::Error,
            &m.path,
            m.captures.get("tests").and_then(|hits| hits.first()).map(|h| h.span),
            m.domain.as_ref(),
            unit.map(|u| u.id.as_str()),
            phase,
            None,
            None,
        ));
    }
    diags
}

/// Does this module live in a production layer (flow/core/ports/adapters)?
/// The mapped `layer` is authoritative; the path shape is the fallback for
/// modules whose layer is not yet mapped (light-pass batches).
fn in_production_layer(m: &ParsedModule, layer: Option<&str>) -> bool {
    if matches!(layer, Some("flow" | "core" | "ports" | "adapters")) {
        return true;
    }
    let path = m.path.to_string_lossy().replace('\\', "/");
    path.split('/')
        .any(|seg| matches!(seg, "flow" | "core" | "ports" | "adapters"))
}

fn premature_caching(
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

fn in_memory_ports(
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

fn sql_verb_table(text: &str) -> Option<(String, Vec<String>, Vec<String>)> {
    use sqlparser::ast::{visit_relations, Statement};
    use sqlparser::dialect::GenericDialect;
    use sqlparser::parser::Parser;

    let statements = Parser::parse_sql(&GenericDialect {}, text).ok()?;
    let first = statements.first()?;
    let verb = match first {
        Statement::Query(_) => "select",
        Statement::Insert { .. } => "insert",
        Statement::Delete { .. } => "delete",
        Statement::Update { .. } => "update",
        Statement::CreateTable { .. } => "create",
        Statement::Drop { .. } => "drop",
        Statement::AlterTable { .. } => "alter",
        _ => return None,
    };
    let mut cte_names: Vec<String> = Vec::new();
    for statement in &statements {
        if let Statement::Query(query) = statement {
            if let Some(with) = &query.with {
                for cte in &with.cte_tables {
                    cte_names.push(cte.alias.name.value.to_ascii_lowercase());
                }
            }
        }
    }
    let mut tables: Vec<String> = Vec::new();
    let mut push_table = |name: &str| {
        let rendered = name.to_ascii_lowercase();
        let table = rendered
            .rsplit('.')
            .next()
            .unwrap_or(rendered.as_str())
            .trim_matches('"')
            .to_string();
        let is_local = table.is_empty() || cte_names.iter().any(|cte| cte == &table);
        if !is_local && !tables.contains(&table) {
            tables.push(table);
        }
    };
    for statement in &statements {
        if let sqlparser::ast::Statement::Drop {
            object_type: sqlparser::ast::ObjectType::Table,
            names,
            ..
        } = statement
        {
            for name in names {
                push_table(&name.to_string());
            }
        }
        let mut visit =
            |relation: &sqlparser::ast::ObjectName| {
                push_table(&relation.to_string());
                std::ops::ControlFlow::<()>::Continue(())
            };
        let visitor = &mut visit;
        let _traversed = visit_relations(statement, visitor);
    }
    // Alias masking: a table hidden behind a CTE alias (or any construct
    // the relation walk does not visit) must not escape the ownership
    // check. A raw FROM/JOIN scan finds those tables; anything it finds
    // that the walk missed is a masked table.
    let masked: Vec<String> = raw_from_tables(text)
        .into_iter()
        .filter(|t| !tables.contains(t))
        .collect();
    Some((verb.to_string(), tables, masked))
}

/// Tables named after FROM/JOIN in the raw SQL text, excluding CTE aliases
/// (`WITH x AS (...)` — the alias is not a table). Used to catch tables
/// the sqlparser relation walk misses behind an alias.
fn raw_from_tables(sql: &str) -> Vec<String> {
    // Words plus `(` / `)` tokens (needed to spot `WITH x AS (` aliases).
    let mut words: Vec<String> = Vec::new();
    let mut current = String::new();
    for c in sql.chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '"' {
            current.push(c);
        } else {
            if !current.is_empty() {
                words.push(current.clone());
                current.clear();
            }
            if c == '(' || c == ')' {
                words.push(c.to_string());
            }
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    let mut cte_aliases: Vec<String> = Vec::new();
    for window in words.windows(3) {
        if window[1].eq_ignore_ascii_case("as") && window[2] == "(" {
            cte_aliases.push(window[0].to_ascii_lowercase());
        }
    }
    let mut out: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < words.len() {
        if words[i].eq_ignore_ascii_case("from") || words[i].eq_ignore_ascii_case("join") {
            if let Some(next) = words.get(i + 1) {
                if next != "(" && !next.eq_ignore_ascii_case("select") {
                    let table = next
                        .rsplit('.')
                        .next()
                        .unwrap_or(next.as_str())
                        .trim_matches('"')
                        .to_ascii_lowercase();
                    if !table.is_empty()
                        && !cte_aliases.iter().any(|cte| cte == &table)
                        && !out.contains(&table)
                    {
                        out.push(table);
                    }
                }
            }
        }
        i += 1;
    }
    out
}

fn sql_statements(m: &ParsedModule) -> Vec<(String, Option<kernel_ir::idl::module_ir::LineColSpan>)> {
    m.captures
        .get("sql_tables")
        .into_iter()
        .flatten()
        .map(|h| {
            let text = h
                .metadata
                .get("sql_stmt")
                .cloned()
                .unwrap_or_else(|| hit_text(h).to_string());
            (text, Some(h.span))
        })
        .collect()
}

fn namespace_ownership(
    ctx: &RuleCtx<'_>,
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for (sql, span) in sql_statements(m) {
        let Some((verb, tables, masked)) = sql_verb_table(&sql) else { continue };
        let check_table = |table: &str, masked: bool| -> Option<Diagnostic> {
            let owned = unit
                .map(|u| u.owns_tables.iter().any(|t| t.to_ascii_lowercase() == *table))
                .unwrap_or(false);
            let readable = owned
                || unit
                    .map(|u| u.reads_tables.iter().any(|t| t.to_ascii_lowercase() == *table))
                    .unwrap_or(false);
            let violation = match verb.as_str() {
                "insert" | "update" | "delete" | "drop" | "alter" => !owned,
                "select" => !readable,
                _ => false,
            };
            if !violation {
                return None;
            }
            let code = if masked { "NO_SQL_ALIAS_MASKING" } else { "CROSS_DOMAIN_TABLE_ACCESS" };
            let detail = if masked {
                format!("{verb} on table `{table}` hidden behind an alias, not declared in owns_tables/reads_tables")
            } else {
                format!("{verb} on table `{table}` not declared in owns_tables/reads_tables")
            };
            Some(emit_with_code(
                def,
                code.into(),
                detail,
                "declare the table in manifest.owns_tables (mutations) or reads_tables (reads), or move the sink to the owning unit",
                kernel_ir::idl::telemetry::Severity::Error,
                &m.path,
                span,
                m.domain.as_ref(),
                unit.map(|u| u.id.as_str()),
                phase,
                None,
                None,
            ))
        };
        if tables.is_empty() && masked.is_empty() {
            continue;
        }
        for table in &tables {
            if let Some(d) = check_table(table, false) {
                diags.push(d);
            }
        }
        for table in &masked {
            if let Some(d) = check_table(table, true) {
                diags.push(d);
            }
        }
    }
    diags.extend(namespace_claims(ctx, m, def, unit, phase));
    diags
}

/// Manifest ownership beyond tables: cache prefixes, events, routes and
/// env vars observed in call captures must be declared in the owning
/// unit's manifest, per the `namespaces.locks` gates. Observed names come
/// from the full (untruncated) capture metadata, not the 80-char payload.
fn namespace_claims(
    ctx: &RuleCtx<'_>,
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let Some(unit) = unit else { return Vec::new() };
    let check_events = ctx.namespaces_lock("events");
    let check_routes = ctx.namespaces_lock("routes");
    let check_env = ctx.namespaces_lock("env");
    let check_cache = ctx.namespaces_lock("cache_prefix");
    if !check_events && !check_routes && !check_env && !check_cache {
        return Vec::new();
    }
    let mut diags = Vec::new();
    let mut texts: Vec<String> = Vec::new();
    for hits in m.captures.values() {
        for hit in hits {
            texts.extend(hit.metadata.values().cloned());
            if let Some(symbol) = &hit.symbol {
                texts.push(symbol.clone());
            }
            if let Some(payload) = &hit.payload {
                texts.push(payload.clone());
            }
        }
    }
    let mut seen: std::collections::BTreeSet<(String, String)> = std::collections::BTreeSet::new();
    let mut report = |kind: &str, name: &str, declared: &str| -> Option<Diagnostic> {
        if !seen.insert((kind.to_string(), name.to_string())) {
            return None;
        }
        Some(emit_with_code(
            def,
            "CROSS_DOMAIN_NAMESPACE_ACCESS".into(),
            format!("{kind} `{name}` used but not declared in manifest.{declared}"),
            "declare the namespace in the manifest or move the sink to the owning unit",
            kernel_ir::idl::telemetry::Severity::Error,
            &m.path,
            None,
            m.domain.as_ref(),
            Some(unit.id.as_str()),
            phase,
            None,
            None,
        ))
    };
    for text in &texts {
        if check_events {
            for name in emitted_events(text) {
                if !owns_match(&unit.owns_events, &name) {
                    if let Some(d) = report("event", &name, "owns_events") {
                        diags.push(d);
                    }
                }
            }
            for name in subscribed_events(text) {
                if !owns_match(&unit.owns_events, &name) && !owns_match(&unit.subscribes_events, &name) {
                    if let Some(d) = report("event", &name, "subscribes_events") {
                        diags.push(d);
                    }
                }
            }
        }
        if check_routes {
            for name in observed_routes(text) {
                if !owns_match(&unit.owns_routes, &name) {
                    if let Some(d) = report("route", &name, "owns_routes") {
                        diags.push(d);
                    }
                }
            }
        }
        if check_env {
            for name in observed_env(text) {
                if !owns_match(&unit.owns_env, &name) {
                    if let Some(d) = report("env var", &name, "owns_env") {
                        diags.push(d);
                    }
                }
            }
        }
        if check_cache {
            for prefix in observed_cache_prefixes(text) {
                if !owns_match(&unit.owns_cache_prefixes, &prefix) {
                    if let Some(d) = report("cache prefix", &prefix, "owns_cache_prefixes") {
                        diags.push(d);
                    }
                }
            }
        }
    }
    diags
}

/// A manifest ownership pattern matches a name exactly, or by trailing-`*`
/// prefix (`payment.*`, `/v1/payments/*`, `PAYMENT_*`).
fn owns_match(patterns: &[String], name: &str) -> bool {
    patterns.iter().any(|p| {
        if let Some(prefix) = p.strip_suffix('*') {
            name.starts_with(prefix)
        } else {
            p == name
        }
    })
}

/// First quoted string in `text` (single, double or backtick quotes).
fn first_quoted(text: &str) -> Option<String> {
    first_quoted_from(text, 0)
}

/// First quoted string at or after byte `from` in `text`.
fn first_quoted_from(text: &str, from: usize) -> Option<String> {
    let bytes = text.as_bytes();
    let mut i = from.min(bytes.len());
    while i < bytes.len() {
        let q = bytes[i];
        if q == b'"' || q == b'\'' || q == b'`' {
            let start = i + 1;
            let mut j = start;
            while j < bytes.len() && bytes[j] != q {
                if bytes[j] == b'\\' {
                    j += 1;
                }
                j += 1;
            }
            if let Some(name) = text.get(start..j.min(text.len())) {
                if !name.is_empty() {
                    return Some(name.to_string());
                }
            }
            i = j + 1;
        } else {
            i += 1;
        }
    }
    None
}

fn emitted_events(text: &str) -> Vec<String> {
    const VERBS: [&str; 6] = [".emit(", ".publish(", ".dispatch(", ".broadcast(", "send_event(", "emit_event("];
    if !VERBS.iter().any(|v| text.contains(v)) {
        return Vec::new();
    }
    first_quoted(text).into_iter().collect()
}

fn subscribed_events(text: &str) -> Vec<String> {
    const VERBS: [&str; 4] = [".subscribe(", "subscribe(", ".on(", "add_listener("];
    if !VERBS.iter().any(|v| text.contains(v)) {
        return Vec::new();
    }
    first_quoted(text).into_iter().collect()
}

fn observed_routes(text: &str) -> Vec<String> {
    const VERBS: [&str; 8] = [".route(", ".get(", ".post(", ".put(", ".patch(", ".delete(", ".handle(", "route("];
    if !VERBS.iter().any(|v| text.contains(v)) {
        return Vec::new();
    }
    match first_quoted(text) {
        Some(name) if name.starts_with('/') => vec![name],
        _ => Vec::new(),
    }
}

fn observed_env(text: &str) -> Vec<String> {
    if text.contains("process.env.") {
        if let Some(after) = text.split("process.env.").nth(1) {
            let end = after
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(after.len());
            if !after[..end].is_empty() {
                return vec![after[..end].to_string()];
            }
        }
    }
    // The env var name is the first quoted string in the env-access
    // call's own argument list, not the first quoted string anywhere in
    // the capture: a capture spanning `std::env::vars_os()` plus an
    // unrelated `format!` string used to report the format string as an
    // env var. Bare enumeration (`vars()` / `vars_os()`) names no var,
    // so it observes nothing.
    let at = ["env::var", "getenv", "os.environ", "os.getenv"]
        .iter()
        .filter_map(|m| text.find(m).map(|i| (i, m.len())))
        .min_by_key(|(i, _)| *i);
    let Some((i, len)) = at else {
        return Vec::new();
    };
    let rest = &text[i + len..];
    let end = rest.find([';', '\n']).unwrap_or(rest.len());
    first_quoted_from(&rest[..end], 0).into_iter().collect()
}

fn observed_cache_prefixes(text: &str) -> Vec<String> {
    let lowered = text.to_ascii_lowercase();
    if !lowered.contains("cache") && !lowered.contains("redis") {
        return Vec::new();
    }
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let q = bytes[i];
        if q == b'"' || q == b'\'' || q == b'`' {
            let start = i + 1;
            let mut j = start;
            while j < bytes.len() && bytes[j] != q {
                j += 1;
            }
            let literal = &text[start..j.min(text.len())];
            if let Some(colon) = literal.find(':') {
                let prefix = &literal[..colon + 1];
                let head_ok = !prefix.is_empty()
                    && prefix[..prefix.len() - 1]
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
                let tail_ok = literal[colon + 1..]
                    .chars()
                    .next()
                    .is_none_or(|c| c != ' ' && c != '/');
                if head_ok
                    && tail_ok
                    && !literal.contains("://")
                    && !out.contains(&prefix.to_string())
                {
                    out.push(prefix.to_string());
                }
            }
            i = j + 1;
        } else {
            i += 1;
        }
    }
    out
}

fn unbounded_queries(
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for (sql, span) in sql_statements(m) {
        let Some((verb, _, _)) = sql_verb_table(&sql) else {
            continue;
        };
        if verb != "select" {
            continue;
        }
        let lowered = sql.to_ascii_lowercase();
        if lowered.contains(" limit ") || lowered.contains("top ") || lowered.contains("fetch first") {
            continue;
        }
        diags.push(emit_with_code(
            def,
            "UNBOUNDED_QUERY".into(),
            format!("SELECT without LIMIT/TOP bound in {}", m.path.display()),
            "bound the query (LIMIT / cursor pagination) or declare it in reads_tables with a documented ceiling",
            kernel_ir::idl::telemetry::Severity::Error,
            &m.path,
            span,
            m.domain.as_ref(),
            unit.map(|u| u.id.as_str()),
            phase,
            None,
            None,
        ));
    }
    diags
}

fn expand_contract_ddl(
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

/// String-literal contents with quotes removed, so a call-site check
/// cannot match its own pattern names inside a string (`"http.Get("` in
/// a rule implementation is not an HTTP call). Escape-aware; triple-quoted
/// Python strings are not handled — call text rarely spans them.
fn strip_string_literals(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' || c == '\'' || c == '`' {
            let iter = chars.by_ref();
            while let Some(inner) = iter.next() {
                if inner == '\\' {
                    let _ = iter.next();
                } else if inner == c {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn bounded_io(
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for h in qid_hits(m, &["purity"]) {
        let text = call_text(h);
        // Match against code with string literals stripped: the pattern
        // names themselves (`"http.Get("`, `".read()"`) occur as literals
        // in rule implementations and test fixtures.
        let code = strip_string_literals(&text);
        let text = code.as_str();
        // The bound must be visible AT the read site: a detached
        // `let mut limited = stream.take(N); limited.read_to_end(..)`
        // hides the bound from the call expression (SCN-CMP-FNEVASION-UNBOUNDED_IO-RS),
        // while `stream.take(4096).read_to_end(..)` carries it inline (TN).
        let receiver_chain = text.split(".read_to_end").next().unwrap_or("");
        let read_on_expression = receiver_chain.contains('.') || receiver_chain.contains('(');
        let bounded_inline = receiver_chain.contains(".take(");
        let unbounded = if text.contains("read_to_end(") && read_on_expression && !bounded_inline {
            Some("read_to_end without an inline take() bound")
        } else if text.contains(".read_to_end(")
            && !read_on_expression
            && !receiver_chain.trim().is_empty()
            && text.contains("let mut")
        {
            Some("read_to_end on a detached reader (bound assigned earlier)")
        } else if text.contains(".recv()") && !text.contains("self.recv()") {
            Some("bare channel recv() without timeout")
        } else if text.contains(".accept()") || text.contains(".Accept()") {
            Some("accept() without a bound")
        } else if text.contains("io.ReadAll(") && !text.contains("LimitReader") {
            Some("io.ReadAll without an io.LimitReader bound")
        } else if text.contains("http.Get(") {
            Some("http.Get on the default client (no timeout/context)")
        } else if text.contains("fetch(") && !text.contains("signal") {
            Some("fetch without an AbortSignal")
        } else if (text.contains("requests.get(") || text.contains("urlopen("))
            && !text.contains("timeout")
        {
            Some("HTTP GET without a timeout")
        } else if is_unbounded_bare_read(text) {
            Some("read() without a size bound")
        } else {
            None
        };
        let Some(detail) = unbounded else { continue };
        diags.push(emit_with_code(
            def,
            "UNBOUNDED_IO".into(),
            format!("{detail} in {}", m.path.display()),
            "bound the read (take/limit), use recv_timeout, or cap the accept loop",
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

/// Only the buffer-less zero-arg `read()` stays flagged: it is the
/// Python-style full read with no bound visible at the call site. Calls
/// with arguments bind the read there — a referenced buffer slice (Rust
/// `std::io::Read::read` takes `&mut`-passed buffers), a mutable-view
/// helper (`as_mut_slice` / `as_bytes_mut`), a size, or a builder flag
/// (`.read(true)`) — and are excluded.
fn is_unbounded_bare_read(text: &str) -> bool {
    let Some(open) = text.rfind(".read(") else { return false };
    let rest = &text[open + ".read(".len()..];
    let Some(close) = rest.find(')') else { return false };
    rest[..close].trim().is_empty()
}

fn idempotent_mutations(
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    const TOKENS: [&str; 8] = [
        "idempoten", "version", "dedup", "request_id", "client_token", "row_version",
        "if_match", "sequence",
    ];
    let mut diags = Vec::new();
    for h in m.captures.get("exports").into_iter().flatten() {
        let Some(decl) = h.metadata.get("decl") else {
            continue;
        };
        let Some((name, name_end)) = mutation_entry_name(decl) else {
            continue;
        };
        if !is_mutating_name(&name) {
            continue;
        }
        let Some(open) = decl[name_end..].find('(') else {
            continue;
        };
        let params_start = name_end + open + 1;
        let close = decl[params_start..]
            .find(')')
            .map(|c| params_start + c)
            .unwrap_or(decl.len());
        let params = &decl[params_start..close];
        if TOKENS.iter().any(|t| params.contains(t)) {
            continue;
        }
        diags.push(emit_with_code(
            def,
            "NON_IDEMPOTENT_MUTATION".into(),
            format!("mutating entrypoint `{name}` lacks an idempotency token / row version"),
            "take an idempotency_key or row_version parameter (or document the natural key)",
            kernel_ir::idl::telemetry::Severity::Error,
            &m.path,
            Some(h.span),
            m.domain.as_ref(),
            unit.map(|u| u.id.as_str()),
            phase,
            Some(name.to_string()),
            None,
        ));
    }
    diags
}

/// Extract a mutating entrypoint name from an `exports` @decl capture in
/// any language: Rust `pub fn create_x(`, TS `function createX(` /
/// `createX(` (method shorthand), Go `func (r *S) CreateX(` /
/// `func CreateX(`, Python `def create_x(` / `async def create_x(`.
/// Returns the name and its end offset in `decl`.
fn mutation_entry_name(decl: &str) -> Option<(String, usize)> {
    let mut rest = decl.trim_start();
    for prefix in ["export default ", "export ", "default ", "pub ", "async "] {
        while let Some(stripped) = rest.strip_prefix(prefix) {
            rest = stripped.trim_start();
        }
    }
    let base = decl.len() - rest.len();
    let name_start = if let Some(after) = rest.strip_prefix("function ") {
        base + (rest.len() - after.len())
    } else if let Some(after) = rest.strip_prefix("func ") {
        let mut at = base + (rest.len() - after.len());
        let tail = &decl[at..];
        if let Some(after_paren) = tail.strip_prefix('(') {
            if let Some(close) = after_paren.find(')') {
                let after_close = &after_paren[close + 1..];
                let skipped = after_close.len() - after_close.trim_start().len();
                at += 1 + close + 1 + skipped;
            }
        }
        at
    } else if let Some(after) = rest.strip_prefix("def ") {
        base + (rest.len() - after.len())
    } else if let Some(after) = rest.strip_prefix("fn ") {
        base + (rest.len() - after.len())
    } else {
        base
    };
    let tail = &decl[name_start..];
    let name_end = tail
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(tail.len());
    let name = &tail[..name_end];
    if name.is_empty() {
        return None;
    }
    Some((name.to_string(), name_start + name_end))
}

/// A mutating entrypoint name in snake_case (`create_charge`) or
/// camelCase (`createCharge`): the verb must be followed by `_`, an
/// uppercase letter, or the end of the name, so `creator` does not match.
fn is_mutating_name(name: &str) -> bool {
    const VERBS: [&str; 14] = [
        "post", "create", "insert", "update", "upsert", "delete", "remove", "charge", "pay",
        "refund", "transfer", "submit", "enqueue", "dispatch",
    ];
    VERBS.iter().any(|verb| match name.strip_prefix(verb) {
        Some(rest) => {
            rest.is_empty()
                || rest.starts_with('_')
                || rest.chars().next().is_some_and(|c| c.is_ascii_uppercase())
        }
        None => false,
    })
}

fn high_cardinality_labels(
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    const HIGH_CARDINALITY_KEYS: [&str; 10] = [
        "user_id", "request_id", "session_id", "trace_id", "span_id", "email", "ip_address",
        "account_id", "order_id", "url",
    ];
    const LABEL_SINKS: [&str; 6] = ["label(", "attr(", "attribute(", "tag(", "set_label(", "record("];
    let mut diags = Vec::new();
    for h in qid_hits(m, &["purity"]) {
        let text = call_text(h);
        let lowered = text.to_ascii_lowercase();
        let sink = LABEL_SINKS.iter().find(|s| lowered.contains(*s));
        let key = HIGH_CARDINALITY_KEYS.iter().find(|k| lowered.contains(&format!("\"{k}\"")));
        if sink.is_none() || key.is_none() {
            continue;
        }
        diags.push(emit_with_code(
            def,
            "HIGH_CARDINALITY_TELEMETRY".into(),
            format!("unhashed identifier `{}` as telemetry label key", key.unwrap_or(&"")),
            "hash or bucket the identifier before it becomes a label key",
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

fn insecure_dev_shortcuts(
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    const SHORTCUTS: [&str; 8] = [
        "debug_assert", "skip_auth", "allow_all", "dangerously_", "disable_auth",
        "bypass_auth", "catch_unwind", "unwrap_unchecked",
    ];
    const EXTERNAL_API_EXEMPT: [&str; 1] = ["dangerously_push_entry"];
    let mut diags = Vec::new();
    for h in qid_hits(m, &["purity"]) {
        let text = call_text(h);
        if EXTERNAL_API_EXEMPT.iter().any(|api| text.contains(api)) {
            continue;
        }
        let Some(hit) = SHORTCUTS.iter().find(|s| text.contains(*s)) else { continue };
        diags.push(emit_with_code(
            def,
            "INSECURE_DEV_SHORTCUT".into(),
            format!("dev shortcut `{hit}` in adapter {}", m.path.display()),
            "remove the debug/backdoor path or gate it behind a test-only fake",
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

fn flow_purity_leak(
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

const TRANSPARENT_ALIAS_RHS: [&str; 18] = [
    "string", "str", "String", "number", "int", "integer", "float", "double",
    "f32", "f64", "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64",
];

fn transparent_alias(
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

fn deterministic_tests(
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
        if text.contains("ignore") || text.contains("skip") || text.contains("Skip") {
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
