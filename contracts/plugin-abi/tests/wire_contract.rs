// lasagna-ignore: ctx-bpe/token-budget (reason: wire + hooks family roundtrips in one suite; split by payload family at P4, until: P4, approved_by: p3-boot-slice)
use std::collections::BTreeMap;
use std::path::PathBuf;
use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::reports::{GateCheckItem, MutabilityShift};
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer, Severity};
use kernel_ir::idl::workspace::{DomainId, PluginHookKind};
use plugin_abi::idl::hooks::{
    CommandSpec, CompilerSpec, DemoteBlocked, DemoteMode, DemoteOpts, DemotionPlan,
    GrammarSource, LanguageGrammar, PromoteBlocked, PromoteOpts, TransitionEvent,
    TransitionPlan,
};
use plugin_abi::idl::wire::{JsonRpcError, JsonRpcRequest, JsonRpcResponse};
use serde_json::{json, Value};
fn roundtrip<T>(value: &T) -> T
where
    T: serde::Serialize + serde::de::DeserializeOwned,
{
    let bytes = serde_json::to_vec(value).expect("serialize must succeed");
    let back: T = serde_json::from_slice(&bytes).expect("deserialize must succeed");
    let bytes_again = serde_json::to_vec(&back).expect("re-serialize must succeed");
    assert_eq!(bytes, bytes_again, "wire roundtrip must be byte-stable");
    back
}
#[test]
fn json_rpc_2_0_envelope_roundtrips() {
    let request = JsonRpcRequest {
        jsonrpc: "2.0".into(),
        id: json!(1),
        method: "tools/call".into(),
        params: json!({ "name": "lasagna_check" }),
    };
    let doc = serde_json::to_value(&request).expect("serialize");
    assert_eq!(doc.get("jsonrpc").and_then(Value::as_str), Some("2.0"));
    roundtrip(&request);
    let response = JsonRpcResponse {
        jsonrpc: "2.0".into(),
        id: json!(1),
        result: Some(json!({ "exit_code": 0 })),
        error: Some(JsonRpcError { code: -32000, message: "transport fault".into(), data: None }),
    };
    roundtrip(&response);
}
fn diagnostic(rule_id: &str) -> Diagnostic {
    Diagnostic {
        rule_id: rule_id.into(),
        severity: Severity::Error,
        domain: Some(DomainId("pipeline".into())),
        file: "domains/pipeline/core/stage_plan.rs".into(),
        span: None,
        message: "cross-domain import".into(),
        agent_fix_hint: "move adapter".into(),
        exit_code: 3,
        pipeline_layer: PipelineLayer::L3,
        unit: Some("pipeline".into()),
        phase: Some(PhaseId("P3".into())),
        symbol: None,
        snippet: None,
        actions: vec![],
    }
}
fn transition_plan() -> TransitionPlan {
    TransitionPlan {
        unit: kernel_ir::idl::workspace::UnitId("pipeline".into()),
        from_phase: PhaseId("P2".into()),
        to_phase: PhaseId("P3".into()),
        approval: kernel_ir::idl::lifecycle::ApprovalPolicy::Auto,
        stages: vec![0, 1, 2, 3, 4, 5, 6],
        test_globs: vec!["contracts/*/tests/**".into()],
        requires_signature: false,
        gate_checks: vec![GateCheckItem {
            label: "upstream floor".into(),
            passed: true,
            detail: "contracts >= P3".into(),
        }],
        e2e_passed: 0,
        e2e_total: 0,
        upstream_floor: Some(PhaseId("P3".into())),
        allow_fake_fallback: false,
        mutability_shift: Some(MutabilityShift {
            writable_now: vec!["domains/pipeline/**".into()],
            locked: vec!["contracts/**".into()],
            app_mount: "Staging".into(),
        }),
        ledger: vec![],
    }
}
#[test]
fn promote_result_variants_roundtrip() {
    let ok = transition_plan();
    let back = roundtrip(&ok);
    assert_eq!(back.stages.len(), 7);
    let blocked = PromoteBlocked {
        plan: transition_plan(),
        blockers: vec![diagnostic("rule-dag-purity/zero-stubs")],
        exit_code: 3,
    };
    let back = roundtrip(&blocked);
    assert_eq!(back.exit_code, 3);
    assert_eq!(back.blockers.len(), 1);
}
#[test]
fn demote_opts_and_plan_roundtrip() {
    let opts = DemoteOpts {
        mode: DemoteMode::Soft { cascade: true },
        reason: "rollback bad wave".into(),
        forced: false,
    };
    let back = roundtrip(&opts);
    assert_eq!(back.reason, "rollback bad wave");
    assert!(matches!(back.mode, DemoteMode::Soft { cascade: true }));
    let plan = DemotionPlan {
        unit: kernel_ir::idl::workspace::UnitId("pipeline".into()),
        from_phase: PhaseId("P3".into()),
        to_phase: PhaseId("P2".into()),
        approval_label: "Auto".into(),
        cascaded_domains: vec![DomainId("containment".into())],
        restore_anchor_sha: Some("aeda259".into()),
        requires_signature: false,
        impact_rows: vec![],
        pre_restore_diff_hash: Some("blake3:ab12".into()),
    };
    let back = roundtrip(&plan);
    assert_eq!(back.cascaded_domains.len(), 1);
    let blocked = DemoteBlocked { plan, blockers: vec![], exit_code: 2 };
    roundtrip(&blocked);
}
#[test]
fn promote_opts_and_transition_event_roundtrip() {
    let opts = PromoteOpts { dry_run: true, wave: None };
    let back = roundtrip(&opts);
    assert!(back.dry_run);
    assert!(back.wave.is_none());
    let event = TransitionEvent {
        unit: kernel_ir::idl::workspace::UnitId("pipeline".into()),
        from_phase: PhaseId("P2".into()),
        to_phase: PhaseId("P3".into()),
        anchor_sha: "aeda259".into(),
    };
    let back = roundtrip(&event);
    assert_eq!(back.anchor_sha, "aeda259");
}
#[test]
fn language_grammar_roundtrips_with_queries() {
    let grammar = LanguageGrammar {
        language_id: "rust".into(),
        grammar_source: GrammarSource::BuiltIn,
        queries_scm: BTreeMap::from([("imports".into(), "(use_declaration)".into())]),
    };
    let back = roundtrip(&grammar);
    assert_eq!(back.language_id, "rust");
    assert!(back.queries_scm.contains_key("imports"));
}
#[test]
fn compiler_spec_roundtrips() {
    let spec = CompilerSpec {
        program: "cargo".into(),
        args: vec!["check".into(), "--workspace".into()],
        env: BTreeMap::from([("CARGO_INCREMENTAL".into(), "0".into())]),
        cwd: PathBuf::from("/repo"),
    };
    roundtrip(&spec);
}
#[test]
fn command_spec_roundtrips() {
    let spec = CommandSpec {
        name: "scaffold".into(),
        about: "scaffold domain skeletons".into(),
        plugin_id: "cmd-scaffolder".into(),
        supports_report: true,
        supports_scope: false,
    };
    let back = roundtrip(&spec);
    assert_eq!(back.name, "scaffold");
    assert!(back.supports_report);
}
#[test]
fn glob_semantics_pinned_to_globset() {
    use plugin_abi::idl::hooks::glob_match;
    assert!(glob_match("**", "domains/containment/adapters/gix_worktree.rs"));
    assert!(glob_match("contracts/*/tests/**", "contracts/plugin-abi/tests/wire_contract.rs"));
    assert!(!glob_match("contracts/*/tests/**", "contracts/plugin-abi/idl/hooks.rs"));
    assert!(glob_match("apps/*", "apps/cli"));
    assert!(!glob_match("apps/*", "apps/cli/cli.wiring.rs"), "* must not cross a path separator");
    assert!(!glob_match("docs/*.md", "docs/test-plan/README.md"), "* must not cross a path separator");
    assert!(glob_match("docs/*.md", "docs/README.md"));
    assert!(glob_match("lang-?/main.go", "lang-g/main.go"), "? matches exactly one character");
    assert!(!glob_match("lang-?/main.go", "lang-go/main.go"), "? must not match two characters");
    assert!(glob_match(".github/**", ".github/workflows/ci.yml"));
    assert!(glob_match("cli.wiring.rs", "cli.wiring.rs"), "literal patterns match verbatim");
    assert!(!glob_match("cli.wiring.rs", "cli.wiring.rs.bak"));
    assert!(!glob_match("[unclosed", "x"), "unbuildable globs never match");
}
