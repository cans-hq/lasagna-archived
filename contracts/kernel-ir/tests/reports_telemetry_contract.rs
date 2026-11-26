//! Behavioral contract suite for `kernel-ir` reports / telemetry / audit wire
//! shapes: tagged enums, serde renames, envelope invariants.

// lasagna:waive ctx-bpe/token-budget until:P4 reason: behavioral contract suite breadth; split by report family at P4 approved_by: p3-boot-slice
use std::collections::BTreeMap;

use kernel_ir::idl::audit::{
    ArtifactRef, ActorIdentity, AuditCategory, AuditEvent, AuditOutcome, RepoContext,
    TransitionAuditDetail, TransitionKind,
};
use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::reports::{
    CheckReport, ContextPackReport, ContractDiffReport, DiagnosticCluster, InitReport,
    PromoteReport, SweepReport,
};
use kernel_ir::idl::telemetry::{
    AgentAction, AgentActionKind, BypassReason, CheckStateFooter, CrossPhaseCoupling,
    Diagnostic, DiagnosticPage, ExecutionScope, FooterStatus, HygieneReport, LayerStatus,
    PaginationState, PhaseStatus, PinStatus, PipelineLayer, ScreenId, ScreenItem,
    ScreenItemKind, Severity, UnitPhaseStatus, UnitSummary,
};
use kernel_ir::idl::workspace::{ContractId, DomainId, UnitId, UnitKind};
use serde_json::json;

fn roundtrip<T>(value: &T) -> T
where
    T: serde::Serialize + serde::de::DeserializeOwned,
{
    let bytes = serde_json::to_vec(value).expect("serialize must succeed");
    let back: T = serde_json::from_slice(&bytes).expect("deserialize must succeed");
    let bytes_again = serde_json::to_vec(&back).expect("re-serialize must succeed");
    assert_eq!(bytes, bytes_again, "IR roundtrip must be byte-stable");
    back
}

fn diagnostic(rule_id: &str) -> Diagnostic {
    Diagnostic {
        rule_id: rule_id.into(),
        severity: Severity::Error,
        domain: None,
        file: "domains/pipeline/flow/run_check.rs".into(),
        span: None,
        message: "pipeline stage failed".into(),
        agent_fix_hint: "run just build".into(),
        exit_code: 3,
        pipeline_layer: PipelineLayer::L3,
        unit: Some("pipeline".into()),
        phase: Some(PhaseId("P3".into())),
        symbol: Some("run_check".into()),
        snippet: None,
        actions: vec![],
    }
}

#[test]
fn diagnostic_serializes_with_expected_field_names() {
    let doc = serde_json::to_value(&diagnostic("rule-dag-purity/no-silent-slop")).expect("serialize");
    let obj = doc.as_object().expect("object");
    for field in [
        "rule_id", "severity", "file", "message", "agent_fix_hint", "exit_code",
        "pipeline_layer", "actions",
    ] {
        assert!(obj.contains_key(field), "Diagnostic must expose `{field}`");
    }
    assert_eq!(obj.get("severity").and_then(serde_json::Value::as_str), Some("error"));
    assert_eq!(obj.get("pipeline_layer").and_then(serde_json::Value::as_str), Some("L3"));
    roundtrip(&diagnostic("rule-dag-purity/zero-stubs"));
}

#[test]
fn execution_scope_is_kind_tagged() {
    let scope = ExecutionScope::Domain { target: "pipeline".into() };
    let doc = serde_json::to_value(&scope).expect("serialize");
    assert_eq!(doc.get("kind").and_then(serde_json::Value::as_str), Some("domain"));
    assert_eq!(doc.get("target").and_then(serde_json::Value::as_str), Some("pipeline"));
    roundtrip(&ExecutionScope::Global);
    roundtrip(&ExecutionScope::Wave { target: "wave-1".into() });
}

#[test]
fn pagination_state_is_mode_tagged_with_snake_case() {
    let state = PaginationState::PageLimit {
        page: 2,
        limit: 50,
        total_pages: 4,
        total_items: 173,
        bypassed: true,
        bypass_reason: Some(BypassReason::Sarif),
        next_argv: Some(vec!["--page".into(), "3".into()]),
    };
    let doc = serde_json::to_value(&state).expect("serialize");
    assert_eq!(doc.get("mode").and_then(serde_json::Value::as_str), Some("page_limit"));
    assert_eq!(doc.get("bypass_reason").and_then(serde_json::Value::as_str), Some("sarif"));
    let cursor = PaginationState::Cursor {
        cursor: Some("c0".into()),
        next_cursor: Some("c1".into()),
        has_more: true,
        tokens_used: Some(900),
        tokens_budget: Some(12000),
        next_argv: None,
    };
    let doc = serde_json::to_value(&cursor).expect("serialize");
    assert_eq!(doc.get("mode").and_then(serde_json::Value::as_str), Some("cursor"));
    roundtrip(&state);
    roundtrip(&cursor);
    roundtrip(&PaginationState::None);
}

#[test]
fn screen_id_uses_dotted_schema_renames() {
    let doc = serde_json::to_value(&ScreenId::CheckGlobal).expect("serialize");
    assert_eq!(doc, json!("check.global"));
    assert_eq!(serde_json::to_value(&ScreenId::CtxPack).expect("serialize"), json!("ctx.pack"));
    assert_eq!(
        serde_json::to_value(&ScreenId::ContractDiffReport).expect("serialize"),
        json!("contract.diff.report")
    );
    let back: ScreenId = serde_json::from_value(json!("promote.receipt")).expect("deserialize");
    assert_eq!(back, ScreenId::PromoteReceipt);
}

fn check_report() -> CheckReport {
    CheckReport {
        trace_id: [3u8; 16],
        scope: ExecutionScope::Global,
        layer_health: [LayerStatus::Pass; 7],
        phase_posture: BTreeMap::from([(PhaseId("P3".into()), 4)]),
        units: vec![UnitPhaseStatus {
            unit: UnitId("pipeline".into()),
            kind: UnitKind::Domain,
            current_phase: PhaseId("P3".into()),
            phase_status: PhaseStatus::Complete,
            errors: Some(0),
            warnings: None,
            layer_health: Default::default(),
            boundary_locks: vec![],
            stubs_allowed: None,
            stubs_illegal: None,
            drill_down: None,
        }],
        cross_phase_edges: vec![CrossPhaseCoupling {
            consumer: UnitId("pipeline".into()),
            consumer_phase: PhaseId("P3".into()),
            dependency: ContractId("contracts.kernel-ir".into()),
            dependency_phase: PhaseId("P3".into()),
            pin_status: PinStatus::Nominal,
            pinned_abi_hash: Some("abc123".into()),
            live_abi_hash: Some("abc123".into()),
            fake_adapter: None,
            fake_drops_at: None,
        }],
        diagnostics_page: DiagnosticPage {
            page: 1,
            total_pages: 1,
            total_diagnostics: 1,
            items: vec![diagnostic("rule-dag-purity/no-silent-slop")],
            next_cursor: None,
        },
        hygiene: HygieneReport {
            token_warn_files: vec![],
            active_pragmas: vec![],
            baseline_debt_count: 0,
            is_baseline_frozen: false,
            dirty_files_count: 2,
            hard_lock_violations: 0,
            zero_loc_violations: 0,
            scope_violations: 0,
        },
        footer: CheckStateFooter {
            exit_code: 0,
            status: FooterStatus::Pass,
            token_count: 42,
            next_actions: vec![AgentAction {
                id: "next".into(),
                kind: AgentActionKind::Inspect,
                label: Some("inspect unit".into()),
                safe_auto: true,
                requires_approval: None,
                argv: vec!["lasagna".into(), "check".into()],
                mcp: None,
            }],
        },
        exit_code: 0,
        clusters: vec![DiagnosticCluster {
            rule_id: "rule-dag-purity/no-silent-slop".into(),
            exit_code: 3,
            pipeline_layer: PipelineLayer::L3,
            total_hits: 1,
            unit_count: 1,
            fix_hint: "silence nothing".into(),
            samples: vec![diagnostic("rule-dag-purity/no-silent-slop")],
        }],
        wave_label: None,
        unit_details: vec![],
        units_page: 1,
        units_total_pages: 1,
        units_hidden_count: 0,
        total_couplings_count: 1,
        hygiene_ext: None,
        precedence_winner: Some(0),
        precedence_over: vec![],
        fail_fast_stopped_at: None,
        unit_summary: Some(UnitSummary { total: 1, failing: 0, drifting: 0, nominal_hidden: 0 }),
        pagination: Some(PaginationState::PageLimit {
            page: 1, limit: 50, total_pages: 1, total_items: 1,
            bypassed: false, bypass_reason: None, next_argv: None,
        }),
        truncated: false,
        git_ref: Some("development".into()),
        git_sha: Some("aeda259".into()),
        offline: true,
        elapsed_ms: 12,
        cache_hit_pct: Some(66.6),
    }
}

#[test]
fn check_report_roundtrips_with_footer_and_clusters() {
    let report = check_report();
    let back = roundtrip(&report);
    assert_eq!(back.exit_code, 0);
    assert_eq!(back.footer.status, FooterStatus::Pass);
    assert_eq!(back.clusters.len(), 1);
    assert_eq!(back.layer_health.len(), 7);
    assert_eq!(back.units[0].current_phase, PhaseId("P3".into()));
}

#[test]
fn check_report_ignores_unknown_top_level_fields() {
    // CheckReport is an evolving output envelope (not a config surface): it
    // must tolerate unknown fields for forward compatibility with newer
    // emitters, unlike deny_unknown_fields config/pin surfaces.
    let mut doc = serde_json::to_value(&check_report()).expect("serialize");
    doc.as_object_mut().expect("object").insert("future_field".into(), json!(1));
    let parsed: CheckReport = serde_json::from_value(doc).expect("forward-compat parse");
    assert_eq!(parsed.exit_code, 0);
}

fn context_pack_report() -> ContextPackReport {
    ContextPackReport {
        trace_id: [4u8; 16],
        elapsed_ms: 5,
        scope: ExecutionScope::Domain { target: "pipeline".into() },
        phase: PhaseId("P3".into()),
        tier_trace: "auto>sigs".into(),
        compile_check_passed: true,
        compile_check_detail: "cargo check green".into(),
        tokens_used: 8500,
        tokens_budget: 12000,
        total_files: 9,
        chunk_index: 1,
        total_chunks: 1,
        cursor: None,
        next_cursor: None,
        writable_now: vec!["domains/pipeline/**".into()],
        locked: vec!["contracts/**".into()],
        excluded: vec![],
        files: vec![kernel_ir::idl::reports::ContextFileEntry {
            tier: "sigs".into(),
            path: "domains/pipeline/ports/pipeline_ports.rs".into(),
            mode: "sigs".into(),
            tokens: 120,
            cap: Some(3000),
            status: "ok".into(),
            snippet: None,
        }],
        deferred: vec![],
        overflow_remediation: None,
        exit_code: 0,
        next_actions: vec![],
    }
}

#[test]
fn context_pack_report_roundtrips() {
    let back = roundtrip(&context_pack_report());
    assert_eq!(back.tokens_budget, 12000);
    assert_eq!(back.files.len(), 1);
    assert_eq!(back.tier_trace, "auto>sigs");
}

#[test]
fn sweep_and_contract_diff_reports_roundtrip() {
    let sweep = SweepReport {
        trace_id: [1u8; 16],
        elapsed_ms: 2,
        scope: ExecutionScope::Global,
        non_destructive: true,
        base_sha: "aeda259".into(),
        quarantine_id: "q-1".into(),
        quarantine_dir: ".lasagna/quarantine".into(),
        tamper_detected: false,
        total_artifacts: 1,
        total_bytes: 10,
        rows: vec![kernel_ir::idl::reports::SweepArtifactRow {
            violation: kernel_ir::idl::reports::SweepViolationKind::HardLockTamper,
            path: "lasagna.yaml".into(),
            pre_blake3_short: "ab12cd".into(),
            disposition: "quarantined".into(),
            count: 1,
        }],
        post_sweep_warning: None,
        exit_code: 6,
        next_actions: vec![],
    };
    let back = roundtrip(&sweep);
    assert_eq!(back.exit_code, 6);
    assert_eq!(back.rows[0].violation, kernel_ir::idl::reports::SweepViolationKind::HardLockTamper);

    let diff = ContractDiffReport {
        trace_id: [2u8; 16],
        elapsed_ms: 3,
        offline: true,
        base_ref: "origin/development".into(),
        target: ContractId("contracts.kernel-ir".into()),
        target_phase: PhaseId("P3".into()),
        topology_mode: "domain_federated".into(),
        blast_count: 2,
        max_dependents: Some(8),
        old_abi_hash: "old".into(),
        new_abi_hash: "new".into(),
        published_anchor: None,
        transitive_deps: vec![],
        violations: vec![],
        diffs: vec![],
        consumers: vec![],
        page: PaginationState::PageLimit {
            page: 1, limit: 50, total_pages: 1, total_items: 0,
            bypassed: false, bypass_reason: None, next_argv: None,
        },
        exit_code: 0,
        next_actions: vec![],
    };
    roundtrip(&diff);
}

#[test]
fn init_report_and_promote_report_roundtrip() {
    let init = InitReport {
        trace_id: [5u8; 16],
        elapsed_ms: 100,
        preset_ref: "local:builtin/sdd-5".into(),
        flags_summary: None,
        brownfield_loc: 0,
        detected_lang: "rust".into(),
        harness_count: 0,
        aborted: false,
        low_mass_warning: false,
        commit_steps: vec!["write lasagna.yaml".into()],
        rollback_steps: vec!["delete lasagna.yaml".into()],
        baseline_clusters: vec![],
        failures: vec![],
        layer_health: [LayerStatus::Pass; 7],
        phase_posture: BTreeMap::new(),
        legacy_dirs: 0,
        legacy_loc: 0,
        baseline_total: 0,
        baseline_frozen: 0,
        repro_command: Some("lasagna check --scope global".into()),
        exit_code: 0,
        next_actions: vec![],
    };
    let back = roundtrip(&init);
    assert!(!back.aborted);

    let promote = PromoteReport {
        trace_id: [6u8; 16],
        elapsed_ms: 50,
        unit: UnitId("pipeline".into()),
        from_phase: PhaseId("P2".into()),
        to_phase: PhaseId("P3".into()),
        dry_run: true,
        approval: kernel_ir::idl::lifecycle::ApprovalPolicy::Auto,
        signer: None,
        verifier_label: None,
        e2e_passed: 0,
        e2e_total: 0,
        upstream_floor: Some(PhaseId("P3".into())),
        allow_fake_fallback: false,
        test_globs: vec!["contracts/*/tests/**".into()],
        layer_health: [LayerStatus::Pass; 7],
        gates: vec![kernel_ir::idl::reports::GateCheckItem {
            label: "upstream floor".into(),
            passed: true,
            detail: "contracts >= P3".into(),
        }],
        blockers: vec![],
        mutability_shift: None,
        ledger: vec![],
        exit_code: 0,
        next_actions: vec![],
    };
    let back = roundtrip(&promote);
    assert!(back.dry_run);
    assert_eq!(back.gates.len(), 1);
}

#[test]
fn screen_item_roundtrips_with_kind_snake_case() {
    let item = ScreenItem {
        item_id: "d-1".into(),
        kind: ScreenItemKind::Diagnostic,
        rule_id: Some("rule-dag-purity/zero-stubs".into()),
        severity: Some(Severity::Error),
        exit_code: Some(3),
        pipeline_layer: Some(PipelineLayer::L3),
        unit: Some("pipeline".into()),
        phase: Some("P3".into()),
        next_phase: None,
        location: None,
        boundary_locks: None,
        tokens: None,
        hash_before: None,
        hash_after: None,
        summary: "stub found".into(),
        content: None,
        evidence: None,
        actions: vec![],
        occurrences: vec![],
    };
    let doc = serde_json::to_value(&item).expect("serialize");
    assert_eq!(doc.get("kind").and_then(serde_json::Value::as_str), Some("diagnostic"));
    roundtrip(&item);
}

fn audit_event() -> AuditEvent {
    AuditEvent {
        event_id: [8u8; 16],
        timestamp_utc_ns: 1_000_000_000,
        trace_id: [7u8; 16],
        span_id: [9u8; 8],
        actor: ActorIdentity { key_fingerprint: Some("SHA256:abcd".into()) },
        repo_state: RepoContext {
            repo_id: "cans-hq/lasagna".into(),
            branch: "development".into(),
            head_sha: "aeda259".into(),
            worktree: "/lasagna".into(),
            lock_hash: [2u8; 32],
        },
        category: AuditCategory::LifecycleTransition(TransitionKind::Promote),
        outcome: AuditOutcome::Allow,
        exit_code: 0,
        forced: false,
        reason: Some("wave promotion".into()),
        target_domain: Some(DomainId("pipeline".into())),
        transition: Some(TransitionAuditDetail {
            from_phase: PhaseId("P2".into()),
            to_phase: PhaseId("P3".into()),
            cascaded_domains: vec![],
            quarantined_paths: vec![],
            restored_from_sha: None,
            pre_restore_diff_hash: None,
        }),
        supply_chain: None,
        artifacts: vec![ArtifactRef {
            path: "lasagna.yaml".into(),
            pre_blake3: Some([1u8; 32]),
            post_blake3: Some([3u8; 32]),
        }],
    }
}

#[test]
fn audit_event_roundtrips_non_repudiation_fields() {
    let back = roundtrip(&audit_event());
    assert_eq!(back.exit_code, 0);
    assert!(back.transition.is_some());
    assert_eq!(back.artifacts.len(), 1);
    assert_eq!(back.category, AuditCategory::LifecycleTransition(TransitionKind::Promote));
    assert_eq!(back.outcome, AuditOutcome::Allow);
    let doc = serde_json::to_value(&audit_event()).expect("serialize");
    assert!(doc.get("repo_state").is_some());
    assert!(doc.get("timestamp_utc_ns").is_some());
}
