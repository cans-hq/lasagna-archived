//! Stub / slop detector family (WO A2 task 3): sentinels, zero-stubs,
//! max-stubs-per-file accounting, silent literal slop, tail call hops,
//! pre-ship compat shims and wire aliases. Split out of the retired
//! purity monolith; the detectors keep their original behavior except
//! where the workorder mandates a fix.

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;

use super::context::{emit_with_code, hit_text, qid_hits, snippet_of, RuleCtx};



pub(crate) fn stub_rules(
    ctx: &RuleCtx<'_>,
    active: &super::context::ActiveRule,
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
    _layer: Option<&'static str>,
) -> Vec<Diagnostic> {
    let stub_hits = qid_hits(m, &["stubs"]);
    let mut diags = Vec::new();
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
        "rule-dag-purity/max-stubs-per-file" => {
            // Restored (WO A2 task 3): the rules registry and the sdd-5
            // preset (`params.max: 15`) mandate per-file stub accounting;
            // the retired heuristic lint is a real cap again. Params ride
            // the active rule entry (`params.max`), the plugin section, or
            // the preset default.
            let max = ctx.param_u32(active, "max", 15);
            let mut stub_count = 0usize;
            for h in &stub_hits {
                let text = hit_text(h);
                if STUB_MARKERS.iter().any(|marker| text.contains(marker)) {
                    stub_count += 1;
                }
            }
            if stub_count > max as usize {
                diags.push(emit_with_code(
                    def,
                    "MAX_STUBS_PER_FILE".into(),
                    format!(
                        "file carries {} stub marker(s) (max {})",
                        stub_count, max
                    ),
                    "implement the real logic; stubbed sites exceed the per-file budget",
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


fn first_marker(text: &str) -> &str {
    STUB_MARKERS.iter().find(|m| text.contains(*m)).copied().unwrap_or("todo!()")
}


pub(crate) fn silent_slop(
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


pub(crate) fn pre_ship_shims(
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


pub(crate) fn wire_aliases(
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


pub(crate) fn proxy_hop(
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


pub(crate) fn call_text(h: &kernel_ir::idl::module_ir::AstCaptureHit) -> &str {
    h.metadata
        .get("purity_call")
        .map(String::as_str)
        .unwrap_or_else(|| hit_text(h))
}


const STUB_MARKERS: [&str; 4] = ["todo!(", "unimplemented!(", "NotImplemented", "panic("];


pub(crate) const TTY_NOISE_MARKERS: [&str; 4] = ["println!", "eprintln!", "dbg!", "print!"];

