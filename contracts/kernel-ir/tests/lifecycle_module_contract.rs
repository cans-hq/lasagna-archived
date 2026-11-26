use kernel_ir::idl::lifecycle::{
    ApprovalPolicy, CapabilitySpec, CiPhasePlan, ConfiguredRule, LifecycleSchema, MountPolicy,
    PhaseId, PhaseSpec, QuarantineSpec, RuleId, WriteAccess, WriteRule,
};
use kernel_ir::idl::module_ir::{
    AstCaptureHit, ByteSpan, DomainGraph, DomainGraphEdge, ExportedSymbol, ImportEdge,
    InlinePragma, LineColSpan, ModuleCacheKey, ParsedModule, RawImport, SymbolKind,
};
use kernel_ir::idl::workspace::{DomainId, LayerKind};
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
fn phase_spec(id: &str, rank: u32) -> PhaseSpec {
    PhaseSpec {
        id: PhaseId(id.into()),
        rank,
        allowed_next: vec![PhaseId(format!("P{}", rank + 1))],
        approval: ApprovalPolicy::Auto,
        escalate_signed_if: vec![],
        write_rules: vec![WriteRule {
            target: "{unit_root}/**".into(),
            access: WriteAccess::Writable,
        }],
        rules: vec![ConfiguredRule {
            rule_id: RuleId("rule-dag-purity/zero-stubs".into()),
            target: "flow/**".into(),
            exclude: None,
            non_inheritable: false,
            params: json!({ "max": 8 }),
        }],
        lexical_bans: vec![],
        quarantine: QuarantineSpec {
            min_upstream_phase: None,
            allow_fake_fallback: true,
        },
        ci_plan: CiPhasePlan {
            stages: vec![0, 1, 2, 6],
            test_globs: vec![],
            app_mount_policy: MountPolicy::Forbidden,
            strict: false,
        },
    }
}
#[test]
fn phase_id_orders_lexicographically_and_roundtrips() {
    assert!(PhaseId("P2".into()) < PhaseId("P3".into()));
    assert!(PhaseId("P10".into()) < PhaseId("P9".into()));
    roundtrip(&PhaseId("P3".into()));
}
#[test]
fn lifecycle_schema_roundtrips_with_all_phases() {
    let schema = LifecycleSchema {
        plugin_id: "lifecycle-sdd".into(),
        initial_phase: PhaseId("P0".into()),
        phases: vec![
            phase_spec("P0", 0),
            phase_spec("P2", 2),
            phase_spec("P3", 3),
        ],
    };
    let back = roundtrip(&schema);
    assert_eq!(back.phases.len(), 3);
    assert_eq!(back.phases[1].rank, 2);
    assert_eq!(back.phases[2].quarantine.allow_fake_fallback, true);
}
#[test]
fn phase_spec_rejects_unknown_fields() {
    let spec = phase_spec("P1", 1);
    let mut doc = serde_json::to_value(&spec).expect("serialize");
    doc.as_object_mut()
        .expect("object")
        .insert("mystery_field".into(), json!(true));
    let err = serde_json::from_value::<PhaseSpec>(doc);
    assert!(
        err.is_err(),
        "deny_unknown_fields must reject unknown PhaseSpec keys"
    );
}
#[test]
fn quarantine_roundtrips_min_upstream_phase() {
    let q = QuarantineSpec {
        min_upstream_phase: Some(PhaseId("P3".into())),
        allow_fake_fallback: false,
    };
    let back = roundtrip(&q);
    assert_eq!(back.min_upstream_phase, Some(PhaseId("P3".into())));
    assert!(!back.allow_fake_fallback);
}
#[test]
fn capability_spec_roundtrips_default_deny_surface() {
    let caps = CapabilitySpec {
        fs_read: vec!["contracts/kernel-ir/**".into()],
        fs_write: vec![],
        exec: vec![],
        net: false,
    };
    let back = roundtrip(&caps);
    assert!(back.fs_write.is_empty());
    assert!(!back.net);
    let doc = serde_json::to_value(&caps).expect("serialize");
    assert!(
        doc.get("net").is_some(),
        "net flag must serialize (default-deny evidence)"
    );
}
fn parsed_module(path: &str) -> ParsedModule {
    ParsedModule {
        path: path.into(),
        domain: Some(DomainId("pipeline".into())),
        layer: Some(LayerKind::Core),
        blake3_hash: [7u8; 32],
        bpe_tokens: 128,
        has_impl_bodies: true,
        is_fake_adapter: false,
        exports: vec![ExportedSymbol {
            name: "run_check".into(),
            kind: SymbolKind::Function,
            signature_span: ByteSpan { start: 0, end: 12 },
            body_span: Some(ByteSpan { start: 12, end: 80 }),
            normalized_sig_hash: 0xdead_beef,
            transitive_type_hash: 0xfeed_face,
        }],
        raw_imports: vec![RawImport {
            specifier: "kernel_ir::idl::telemetry".into(),
            imported_symbols: vec!["Diagnostic".into()],
            span: LineColSpan {
                start_line: 1,
                start_col: 1,
                end_line: 1,
                end_col: 40,
            },
        }],
        pragmas: vec![InlinePragma {
            rule_id: "rule-dag-purity/no-silent-slop".into(),
            reason: "waived for audit emit".into(),
            until: PhaseId("P4".into()),
            approved_by: Some("release-manager".into()),
            span: LineColSpan {
                start_line: 3,
                start_col: 1,
                end_line: 3,
                end_col: 60,
            },
        }],
        captures: [(
            "purity".to_string(),
            vec![AstCaptureHit {
                query_id: "purity".into(),
                span: LineColSpan {
                    start_line: 10,
                    start_col: 5,
                    end_line: 10,
                    end_col: 25,
                },
                symbol: Some("dispatch".into()),
                payload: None,
                metadata: Default::default(),
            }],
        )]
        .into_iter()
        .collect(),
        cache_key: [0u8; 32],
    }
}
#[test]
fn parsed_module_roundtrips_with_captures_and_pragmas() {
    let m = parsed_module("domains/pipeline/core/stage_plan.rs");
    let back = roundtrip(&m);
    assert_eq!(back.blake3_hash, [7u8; 32]);
    assert_eq!(back.pragmas.len(), 1);
    assert_eq!(back.pragmas[0].until, PhaseId("P4".into()));
    assert!(back.captures.contains_key("purity"));
    assert_eq!(back.exports[0].kind, SymbolKind::Function);
}
#[test]
fn import_edge_and_domain_graph_roundtrip() {
    let graph = DomainGraph {
        nodes: vec![DomainId("pipeline".into()), DomainId("containment".into())],
        edges: vec![DomainGraphEdge {
            from: DomainId("pipeline".into()),
            to: DomainId("containment".into()),
            via_files: vec!["domains/pipeline/flow/run_check.rs".into()],
        }],
    };
    let back = roundtrip(&graph);
    assert_eq!(back.edges[0].via_files.len(), 1);
    let edge = ImportEdge {
        src_file: "domains/pipeline/core/stage_plan.rs".into(),
        dst_file: "contracts/kernel-ir/idl/telemetry.rs".into(),
        dst_domain: Some(DomainId("contracts.kernel-ir".into())),
        dst_layer: Some(LayerKind::Idl),
    };
    roundtrip(&edge);
}
#[test]
fn module_cache_key_is_32_byte_stable_identity() {
    let key = ModuleCacheKey([9u8; 32]);
    let back = roundtrip(&key);
    assert_eq!(back.0, [9u8; 32]);
}
