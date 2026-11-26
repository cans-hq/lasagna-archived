//! Per-module rule evaluation for `rule-dag-purity` (P3).
//!
//! Every detector is phase-scoped by the rule schedule (cfg) and driven by
//! tree-sitter captures staged on `ParsedModule` — pure data-in/data-out.

// lasagna:waive ctx-bpe/token-budget until:P4 reason: purity rule suite; split detector families at P4 approved_by: p3-boot-slice
use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use serde_json::Value;

use super::context::{emit_with_code, find_def, hit_text, qid_hits, snippet_of, target_applies, RuleCtx};

const STUB_MARKERS: [&str; 3] = ["todo!(", "unimplemented!(", "NotImplemented"];
const BANNED_PURE_CALLS: [&str; 7] = [
    "std::fs", "std::net", "std::time", "std::env", "std::process", "std::thread", "static mut",
];
const DEBUG_NOISE: [&str; 4] = ["println!", "eprintln!", "dbg!", "print!"];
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
        match def.kebab {
            "rule-dag-purity/stubs-with-sentinels"
            | "rule-dag-purity/zero-stubs"
            | "rule-dag-purity/stub-only-impl"
            | "rule-dag-purity/max-stubs-per-file" => {
                diags.extend(stub_rules(&ctx, module, def, unit.as_ref(), phase.as_deref(), layer));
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
            "rule-dag-purity/no-premature-tests" | "rule-dag-purity/no-premature-domain-tests" => {
                diags.extend(premature_tests(module, def, unit.as_ref(), phase.as_deref()));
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
                diags.extend(debug_noise(&ctx, module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/no-lossy-primitives" => {
                diags.extend(lossy_primitives(&ctx, module, def, unit.as_ref(), phase.as_deref(), layer));
            }
            "rule-dag-purity/no-shared-mutable-test-state" => {
                diags.extend(shared_mutable_test_state(&ctx, module, def, unit.as_ref(), phase.as_deref()));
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
                diags.extend(untyped_escape_hatches(module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/no-pre-ship-compat-shims" | "rule-dag-purity/no-wire-aliases" => {
                diags.extend(compat_shims(module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/no-proxy-hop" => {
                diags.extend(proxy_hop(module, def, unit.as_ref(), phase.as_deref()));
            }
            _ => {}
        }
    }
    diags
}

fn stub_rules(
    ctx: &RuleCtx<'_>,
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
    layer: Option<&'static str>,
) -> Vec<Diagnostic> {
    let stub_hits = qid_hits(m, &["stub"]);
    let stub_count = stub_hits.len() as u32;
    let mut diags = Vec::new();
    let is_stubbed_layer = matches!(layer, Some("core") | Some("adapters") | Some("routes") | Some("workers") | Some("wiring"));
    match def.kebab {
        "rule-dag-purity/stubs-with-sentinels" => {
            // A stub hit must carry a loud sentinel marker in its text.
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
            if is_stubbed_layer && m.has_impl_bodies && stub_count == 0 && layer == Some("core") {
                diags.push(emit_with_code(
                    def,
                    "IMPL_FORBIDDEN_IN_P2".into(),
                    "real implementation bodies in core/ during P2".into(),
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

fn stub_active(ctx: &RuleCtx<'_>, unit: Option<&super::context::UnitInfo>) -> super::context::ActiveRule {
    let def = find_def("rule-dag-purity/max-stubs-per-file").expect("registered");
    ctx.active_for(def, unit).unwrap_or(super::context::ActiveRule {
        target: def.target.to_string(),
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
        if text.trim().is_empty() {
            continue;
        }
        if text.contains("()") || text.contains("None") || text.contains("default") {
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
    _ctx: &RuleCtx<'_>,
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
    for h in qid_hits(m, &["purity"]) {
        let text = hit_text(h);
        if let Some(banned) = BANNED_PURE_CALLS.iter().find(|b| text.contains(*b)) {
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
        }
    }
    diags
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
    let fires = match def.kebab {
        "rule-dag-purity/no-premature-tests" => {
            // P0-P2 forbid any test file in the unit.
            phase.is_none_or(|p| super::context::phase_rank_of(p).is_none_or(|r| r <= 2))
        }
        "rule-dag-purity/no-premature-domain-tests" => {
            (kind == "domain" || kind == "plugin")
                && phase.and_then(|p| super::context::phase_rank_of(p)).is_some_and(|r| r <= 3)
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
    let hits = qid_hits(m, &["flow_math"]).len() as u32;
    if hits > per_fn {
        diags.push(emit_with_code(
            def,
            "COGNITIVE_COMPLEXITY_EXCEEDED".into(),
            format!("{} branch/math operators in one module (max {})", hits, per_fn),
            "extract helpers or table-drive the branching",
            kernel_ir::idl::telemetry::Severity::Warning,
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

fn error_erasure(
    _ctx: &RuleCtx<'_>,
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for h in qid_hits(m, &["error", "slop"]) {
        let text = hit_text(h);
        if text.contains(".ok()") || text.contains("let _ =") {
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

fn debug_noise(
    _ctx: &RuleCtx<'_>,
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for h in qid_hits(m, &["slop", "stubs", "stems"]) {
        let text = hit_text(h);
        if let Some(noise) = DEBUG_NOISE.iter().find(|n| text.contains(*n)) {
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
    if layer != Some("core") {
        return diags;
    }
    for h in qid_hits(m, &["primitives"]) {
        let text = hit_text(h);
        if text.is_empty() {
            continue;
        }
        if LOSSY_PRIMITIVES.iter().any(|p| text == *p) {
            diags.push(emit_with_code(
                def,
                "LOSSY_PRIMITIVE_TYPE".into(),
                format!("narrow primitive `{}` used as domain identity", text),
                "wrap ids in newtype structs (UnitId/DomainId)",
                kernel_ir::idl::telemetry::Severity::Info,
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

fn shared_mutable_test_state(
    _ctx: &RuleCtx<'_>,
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    if m.layer != Some(kernel_ir::idl::workspace::LayerKind::Tests) {
        return diags;
    }
    for h in qid_hits(m, &["purity", "stems"]) {
        let text = hit_text(h);
        if text.contains("static mut") || text.contains("lazy_static") || text.contains("OnceLock") || text.contains("Mutex::new") {
            diags.push(emit_with_code(
                def,
                "SHARED_MUTABLE_TEST_STATE".into(),
                format!("shared mutable state in tests: {}", snippet_of(text)),
                "isolate state per test case (TempDir per case)",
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

fn export_aliasing(
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for h in qid_hits(m, &["exports"]) {
        let text = hit_text(h);
        if text.contains(" as ") {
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
    for h in qid_hits(m, &["primitives", "exports"]) {
        let text = hit_text(h);
        if text.contains("dyn Any") || text.contains("Box<dyn Any>") {
            diags.push(emit_with_code(
                def,
                "UNTYPED_ESCAPE_HATCH".into(),
                format!("untyped escape hatch `{}` in contract", snippet_of(text)),
                "use a typed enum or serde_json::Value (explicitly allowed)",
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

fn proxy_hop(
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for h in qid_hits(m, &["slop"]) {
        let text = hit_text(h);
        if text.contains("delegate") || text.contains("forward") || text.contains("pass-through") {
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
    }
    diags
}

