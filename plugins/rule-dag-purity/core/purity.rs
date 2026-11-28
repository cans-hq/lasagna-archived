//! Purity rule dispatcher (WO A2 task 3): routes each scheduled rule to
//! its detector family module — `stub_rules`, `slop_purity`,
//! `contract_rules`, `namespace_rules` — and applies the batch-level
//! dedup. The retired 2100-line monolith lives on only as this schedule
//! loop.

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;

use super::context::{layer_str, target_applies, RuleCtx};

use super::contract_rules::{
    cognitive_complexity, contract_bodies, contract_branching, expand_contract_ddl,
    export_aliasing, flow_purity_leak, in_memory_ports, io_in_loops, lexical_ban_violations,
    premature_caching, pure_only, pure_signatures, transparent_alias, untyped_escape_hatches,
};
use super::namespace_rules::namespace_ownership;
use super::slop_purity::{
    deterministic_tests, error_erasure, lossy_primitives, test_state_guards, tty_noise,
};
use super::stub_rules::{
    pre_ship_shims, proxy_hop, silent_slop, stub_rules, wire_aliases,
};

/// One `RuleCtx` is built per batch by the flow layer and reused across
/// every module: the typed snapshot/graph/import-edge view is built once
/// per `evaluate` call, not once per module.
pub fn evaluate_module_purity(ctx: &RuleCtx<'_>, module: &ParsedModule) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let unit = ctx.unit_of(&module.path);
    let layer = module.layer.map(layer_str);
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
            "rule-dag-purity/stubs-with-sentinels" | "rule-dag-purity/zero-stubs" => {
                diags.extend(stub_rules(&ctx, &active, module, def, unit.as_ref(), phase.as_deref(), layer));
            }
            "rule-dag-purity/max-stubs-per-file" => {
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
            "rule-dag-purity/no-premature-caching" => {
                diags.extend(premature_caching(module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/require-valid-port-boundaries" => {
                diags.extend(in_memory_ports(module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/enforce-namespace-ownership" => {
                diags.extend(namespace_ownership(&ctx, module, def, unit.as_ref(), phase.as_deref()));
            }
            "rule-dag-purity/enforce-expand-and-contract-ddl" => {
                diags.extend(expand_contract_ddl(module, def, unit.as_ref(), phase.as_deref()));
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
                diags.extend(pre_ship_shims(module, def, unit.as_ref(), phase.as_deref()));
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
