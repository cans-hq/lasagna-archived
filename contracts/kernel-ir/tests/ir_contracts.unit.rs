use std::collections::BTreeMap;
use std::path::PathBuf;

use kernel_ir::idl::config::{
    MaxDependents, ReportingConfig, ResolvedGlobalConfig, StateFooterSink, UnlimitedKeyword,
};
use kernel_ir::idl::lifecycle::{
    ApprovalPolicy, CapabilitySpec, CiPhasePlan, LifecycleSchema, MountPolicy, PhaseId, PhaseSpec,
    QuarantineSpec,
};
use kernel_ir::idl::telemetry::{
    AgentAction, AgentActionKind, BypassReason, CheckReport, CheckStateFooter, CrossPhaseCoupling,
    DiagnosticPage, ExecutionScope, FooterStatus, HygieneReport, LayerHealth, LayerStatus,
    LasagnaAgentScreenEnvelope, McpActionRef, PaginationState, PhaseStatus, PinStatus,
    PipelineLayer, ScreenId, ScreenItem, ScreenItemKind, ScreenLocation, ScreenOccurrence, Severity,
    UnitPhaseStatus, UnitSummary,
};
use kernel_ir::idl::workspace::{
    BaselineFile, ContractEpochPin, ContractId, ContractMode, ContractState, ContractTopologyMode,
    DiscoveryMode, DomainId, DomainManifest, LayerKind, LayoutOverride, LayoutStyle,
    LockfileManifest, LockedPreset, LockedPlugin, PluginHookKind, PluginIndex, ReachabilitySpec,
    SourceUri, TopologyLayout, UnitId, UnitKind, UnitState, WorkspaceSnapshot,
};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read_schema() -> serde_json::Value {
    let path = repo_root().join("docs/examples/screens/screen-envelope.schema.json");
    let raw = std::fs::read_to_string(&path).expect("read screen-envelope.schema.json");
    serde_json::from_str(&raw).expect("parse screen-envelope.schema.json")
}

fn enum_strings<T: serde::Serialize>(variants: &[T]) -> Vec<String> {
    variants
        .iter()
        .map(|v| serde_json::to_value(v).unwrap().as_str().unwrap().to_string())
        .collect()
}

fn schema_enum(schema: &serde_json::Value, path: &[&str]) -> Vec<String> {
    let pointer = "/".to_string() + &path.join("/");
    let node = schema
        .pointer(&pointer)
        .unwrap_or_else(|| panic!("schema path missing: {pointer}"));
    node.as_array()
        .unwrap_or_else(|| panic!("enum array missing: {pointer}"))
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect()
}

fn mode_of(p: &PaginationState) -> String {
    serde_json::to_value(p)
        .unwrap()
        .get("mode")
        .unwrap()
        .as_str()
        .unwrap()
        .to_string()
}

fn sample_agent_action() -> AgentAction {
    AgentAction {
        id: "act-1".to_string(),
        kind: AgentActionKind::Remediate,
        label: Some("Run scoped check".to_string()),
        safe_auto: true,
        requires_approval: Some(ApprovalPolicy::Auto),
        argv: vec![
            "lasagna".to_string(),
            "check".to_string(),
            "--scope".to_string(),
            "domains/pipeline".to_string(),
        ],
        mcp: Some(McpActionRef {
            tool: "lasagna_check".to_string(),
            args: serde_json::json!({ "scope": "domains/pipeline" }),
        }),
    }
}

fn sample_screen_item(action: AgentAction) -> ScreenItem {
    ScreenItem {
        item_id: "diag-1".to_string(),
        kind: ScreenItemKind::Diagnostic,
        rule_id: Some("rule-dag-purity/abi-pin-mismatch".to_string()),
        severity: Some(Severity::Error),
        exit_code: Some(3),
        pipeline_layer: Some(PipelineLayer::L4),
        unit: Some("domains/pipeline".to_string()),
        phase: Some("P0".to_string()),
        next_phase: Some("P1".to_string()),
        location: Some(ScreenLocation {
            file: "domains/pipeline/manifest.yaml".to_string(),
            line: Some(4),
            col: Some(3),
        }),
        boundary_locks: Some(vec![]),
        tokens: Some(120),
        hash_before: Some("aaaaaaaa".to_string()),
        hash_after: Some("bbbbbbbb".to_string()),
        summary: "ABI pin mismatch for contracts.kernel-ir".to_string(),
        content: Some("pinned_abi_hash drifted from live surface".to_string()),
        evidence: Some(serde_json::json!({ "pinned": "aa", "live": "bb" })),
        actions: vec![action],
        occurrences: vec![ScreenOccurrence {
            file: "domains/pipeline/manifest.yaml".to_string(),
            line: 4,
            col: 3,
            symbol: Some("contracts.kernel-ir".to_string()),
            snippet: Some("pinned_abi_hash: \"0000...\"".to_string()),
        }],
    }
}

fn sample_envelope() -> LasagnaAgentScreenEnvelope {
    let action = sample_agent_action();
    let item = sample_screen_item(action.clone());
    LasagnaAgentScreenEnvelope {
        schema_version: "1.0".to_string(),
        screen_id: ScreenId::CheckGlobal,
        command: "lasagna check".to_string(),
        trace_id: "a1b2c3d4e5f6a7b8".to_string(),
        git_ref: Some("refs/heads/development".to_string()),
        git_sha: Some("0ef13becb42fdcf8650af0a3199bd2b41d9584ce".to_string()),
        offline: Some(false),
        elapsed_ms: Some(35),
        cache_hit_pct: Some(12.5),
        scope: ExecutionScope::Global,
        exit_code: 0,
        layer_health: Some([LayerStatus::Pass, LayerStatus::Pass, LayerStatus::Pass, LayerStatus::Pass, LayerStatus::Pass, LayerStatus::Warn, LayerStatus::Pass]),
        phase_posture: Some(BTreeMap::from([(PhaseId("P1".to_string()), 0u32)])),
        units: Some(vec![UnitPhaseStatus {
            unit: UnitId("domains/pipeline".to_string()),
            kind: UnitKind::Kernel,
            current_phase: PhaseId("P0".to_string()),
            phase_status: PhaseStatus::Incomplete,
            errors: Some(2),
            warnings: Some(1),
            layer_health: BTreeMap::from([(LayerKind::Flow, LayerHealth::Complete)]),
            boundary_locks: vec!["l0-governance-lock".to_string()],
            stubs_allowed: Some(0),
            stubs_illegal: Some(0),
            drill_down: Some(action),
        }]),
        unit_summary: Some(UnitSummary {
            total: 1,
            failing: 1,
            drifting: 0,
            nominal_hidden: 0,
        }),
        cross_phase_edges: Some(vec![CrossPhaseCoupling {
            consumer: UnitId("domains/pipeline".to_string()),
            consumer_phase: PhaseId("P0".to_string()),
            dependency: ContractId("contracts.kernel-ir".to_string()),
            dependency_phase: PhaseId("P1".to_string()),
            pin_status: PinStatus::Mismatch,
            pinned_abi_hash: Some("aaaaaaaa".to_string()),
            live_abi_hash: Some("bbbbbbbb".to_string()),
            fake_adapter: None,
            fake_drops_at: None,
        }]),
        hygiene: Some(HygieneReport {
            token_warn_files: vec![],
            active_pragmas: vec![],
            baseline_debt_count: 0,
            is_baseline_frozen: false,
            dirty_files_count: 0,
            hard_lock_violations: 0,
            zero_loc_violations: 0,
            scope_violations: 0,
        }),
        pagination: Some(PaginationState::PageLimit {
            page: 1,
            limit: 50,
            total_pages: 1,
            total_items: 1,
            bypassed: false,
            bypass_reason: None,
            next_argv: Some(vec!["--page".to_string(), "2".to_string()]),
        }),
        truncated: Some(false),
        items: vec![item],
        footer: Some(CheckStateFooter {
            exit_code: 0,
            status: FooterStatus::Pass,
            token_count: 42,
            next_actions: vec![sample_agent_action()],
        }),
    }
}

#[test]
fn parses_root_lasagna_yaml_and_lockfile() {
    let root = repo_root();

    let yaml = std::fs::read_to_string(root.join("lasagna.yaml")).expect("read lasagna.yaml");
    let cfg: ResolvedGlobalConfig = serde_yml::from_str(&yaml).expect("parse lasagna.yaml");
    assert_eq!(cfg.schema_version, 1);
    assert_eq!(cfg.reporting.state_footer, StateFooterSink::Auto);
    assert_eq!(
        cfg.contracts.modes["hub_and_spoke"].max_dependents,
        Some(MaxDependents::Unlimited(UnlimitedKeyword::Unlimited))
    );

    let lock = std::fs::read_to_string(root.join("lasagna.lock")).expect("read lasagna.lock");
    let lockfile: LockfileManifest = serde_yml::from_str(&lock).expect("parse lasagna.lock");
    assert_eq!(lockfile.schema_version, 1);
    assert!(lockfile.presets.contains_key("sdd-5"));
}

#[test]
fn parses_control_plane_state_and_contract_manifests() {
    let root = repo_root();

    let baseline = std::fs::read_to_string(root.join(".lasagna/baseline.json")).unwrap();
    let baseline: BaselineFile = serde_json::from_str(&baseline).unwrap();
    assert_eq!(baseline.schema_version, 1);

    let idx = std::fs::read_to_string(root.join(".lasagna/plugins.idx")).unwrap();
    let idx: PluginIndex = serde_json::from_str(&idx).unwrap();
    assert_eq!(idx.schema_version, 1);

    for rel in [
        "contracts/kernel-ir/manifest.yaml",
        "contracts/plugin-abi/manifest.yaml",
    ] {
        let raw = std::fs::read_to_string(root.join(rel)).unwrap();
        let m: DomainManifest = serde_yml::from_str(&raw).unwrap();
        assert_eq!(m.kind, Some(UnitKind::Contract));
        assert_eq!(m.phase.0, "P1");
    }

    for group in ["domains", "plugins", "apps", "platform", "frontend", "infra"] {
        for entry in std::fs::read_dir(root.join(group)).unwrap() {
            let manifest_path = entry.unwrap().path().join("manifest.yaml");
            let raw = std::fs::read_to_string(&manifest_path).unwrap();
            let _: DomainManifest = serde_yml::from_str(&raw)
                .unwrap_or_else(|e| panic!("failed {}: {e}", manifest_path.display()));
        }
    }
}

#[test]
fn screen_envelope_matches_json_schema() {
    let schema = read_schema();
    let envelope = sample_envelope();
    let json = serde_json::to_value(&envelope).unwrap();

    // Top-level keys == schema properties exactly (additionalProperties: false).
    let obj = json.as_object().unwrap();
    let props = schema.get("properties").unwrap().as_object().unwrap();
    let keys: Vec<_> = obj.keys().collect();
    for k in &keys {
        assert!(props.contains_key(*k), "envelope key `{k}` not in schema");
    }
    for req in schema.get("required").unwrap().as_array().unwrap() {
        let r = req.as_str().unwrap();
        assert!(obj.contains_key(r), "required `{r}` missing");
    }
    assert_eq!(keys.len(), props.len(), "envelope must populate every schema property");

    // Enum parity: IR enums serialize to exactly the schema enum values, in order.
    assert_eq!(
        enum_strings(&[
            ScreenId::InitReceipt,
            ScreenId::PresetList,
            ScreenId::PresetReceipt,
            ScreenId::DomainAddReceipt,
            ScreenId::ContractAddReceipt,
            ScreenId::ContractExtractReceipt,
            ScreenId::ContractCodegenReport,
            ScreenId::ContractDiffReport,
            ScreenId::ContractPinReceipt,
            ScreenId::CheckGlobal,
            ScreenId::CheckScoped,
            ScreenId::CtxPack,
            ScreenId::SweepReceipt,
            ScreenId::DemotePlan,
            ScreenId::PromotePlan,
            ScreenId::PromoteReceipt,
            ScreenId::PluginListDoctor,
            ScreenId::PluginReceipt,
            ScreenId::PluginDynamicCmd,
        ]),
        schema_enum(&schema, &["properties", "screen_id", "enum"])
    );
    assert_eq!(
        enum_strings(&[
            ScreenItemKind::Diagnostic,
            ScreenItemKind::CtxChunk,
            ScreenItemKind::ContractDiff,
            ScreenItemKind::TransitionStep,
            ScreenItemKind::ArtifactMutation,
            ScreenItemKind::PluginStatus,
        ]),
        schema_enum(&schema, &["$defs", "ScreenItem", "properties", "kind", "enum"])
    );
    assert_eq!(
        enum_strings(&[
            AgentActionKind::Inspect,
            AgentActionKind::Context,
            AgentActionKind::Remediate,
            AgentActionKind::Promote,
            AgentActionKind::Demote,
            AgentActionKind::Sweep,
            AgentActionKind::Paginate,
        ]),
        schema_enum(&schema, &["$defs", "AgentAction", "properties", "kind", "enum"])
    );
    assert_eq!(
        enum_strings(&[Severity::Error, Severity::Warning, Severity::Info]),
        schema_enum(&schema, &["$defs", "ScreenItem", "properties", "severity", "enum"])
    );
    assert_eq!(
        enum_strings(&[LayerStatus::Pass, LayerStatus::Warn, LayerStatus::Fail, LayerStatus::Skip]),
        schema_enum(&schema, &["properties", "layer_health", "items", "enum"])
    );
    assert_eq!(
        enum_strings(&[
            FooterStatus::Pass,
            FooterStatus::PhaseIncomplete,
            FooterStatus::GateBlocked,
            FooterStatus::ScopeViolation,
            FooterStatus::ContainmentFault,
            FooterStatus::InternalFault,
            FooterStatus::TokenCapBreached,
            FooterStatus::CompilerFault,
            FooterStatus::BreakingContractDrift,
        ]),
        schema_enum(&schema, &["$defs", "CheckStateFooter", "properties", "status", "enum"])
    );
    assert_eq!(
        enum_strings(&[PhaseStatus::Complete, PhaseStatus::Incomplete, PhaseStatus::DriftWarn]),
        schema_enum(&schema, &["$defs", "UnitPhaseStatus", "properties", "phase_status", "enum"])
    );
    assert_eq!(
        enum_strings(&[PinStatus::Nominal, PinStatus::Mismatch]),
        schema_enum(&schema, &["$defs", "CrossPhaseCoupling", "properties", "pin_status", "enum"])
    );
    assert_eq!(
        enum_strings(&[BypassReason::FileOutput, BypassReason::Sarif]),
        schema_enum(
            &schema,
            &["$defs", "PaginationState", "oneOf", "0", "properties", "bypass_reason", "enum"]
        )
    );
    assert_eq!(
        enum_strings(&[
            PipelineLayer::L0,
            PipelineLayer::L1,
            PipelineLayer::L2,
            PipelineLayer::L3,
            PipelineLayer::L4,
            PipelineLayer::L5,
            PipelineLayer::L6,
        ]),
        schema_enum(&schema, &["$defs", "ScreenItem", "properties", "pipeline_layer", "enum"])
    );
    assert_eq!(
        enum_strings(&[ApprovalPolicy::Auto, ApprovalPolicy::Signed]),
        schema_enum(
            &schema,
            &["$defs", "AgentAction", "properties", "requires_approval", "enum"]
        )
    );
    assert_eq!(
        vec![
            mode_of(&PaginationState::PageLimit {
                page: 1,
                limit: 1,
                total_pages: 1,
                total_items: 0,
                bypassed: false,
                bypass_reason: None,
                next_argv: None,
            }),
            mode_of(&PaginationState::Cursor {
                cursor: None,
                next_cursor: None,
                has_more: false,
                tokens_used: None,
                tokens_budget: None,
                next_argv: None,
            }),
            mode_of(&PaginationState::None),
        ],
        vec!["page_limit", "cursor", "none"]
    );

    // UnitSummary key parity.
    let summary = serde_json::to_value(UnitSummary { total: 0, failing: 0, drifting: 0, nominal_hidden: 0 })
        .unwrap();
    let unit_summary_props = schema
        .pointer("/properties/unit_summary/properties")
        .unwrap()
        .as_object()
        .unwrap();
    assert_eq!(
        summary.as_object().unwrap().keys().collect::<Vec<_>>(),
        unit_summary_props.keys().collect::<Vec<_>>()
    );

    // Structural constraints on the sample.
    let trace_id = obj.get("trace_id").unwrap().as_str().unwrap();
    assert!(trace_id.len() >= 8 && trace_id.len() <= 32);
    assert!(trace_id.chars().all(|c| c.is_ascii_hexdigit()));
    for action in &envelope.footer.as_ref().unwrap().next_actions {
        assert!(action.argv.len() >= 2, "argv minItems: 2");
    }
    assert!(envelope.exit_code <= 7, "exit_code enum 0..7");
    // allOf: check.global screens require layer_health, footer, pagination.
    assert!(envelope.layer_health.is_some());
    assert!(envelope.footer.is_some());
    assert!(envelope.pagination.is_some());

    // Roundtrip stability.
    let decoded: LasagnaAgentScreenEnvelope =
        serde_json::from_str(&serde_json::to_string(&envelope).unwrap()).unwrap();
    assert_eq!(decoded, envelope);
}

#[test]
fn screen_dag_flow_invariants_hold() {
    let path = repo_root().join("docs/examples/screens/screen_dag_flow.json");
    let flow: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let nodes = flow.get("nodes").unwrap().as_object().unwrap();

    // Every agent-json envelope screen exists as a flow node, and the
    // tty-only / json-rpc screens are NOT envelope screens.
    for screen in [
        ScreenId::InitReceipt,
        ScreenId::PresetList,
        ScreenId::PresetReceipt,
        ScreenId::DomainAddReceipt,
        ScreenId::ContractAddReceipt,
        ScreenId::ContractExtractReceipt,
        ScreenId::ContractCodegenReport,
        ScreenId::ContractDiffReport,
        ScreenId::ContractPinReceipt,
        ScreenId::CheckGlobal,
        ScreenId::CheckScoped,
        ScreenId::CtxPack,
        ScreenId::SweepReceipt,
        ScreenId::DemotePlan,
        ScreenId::PromotePlan,
        ScreenId::PromoteReceipt,
        ScreenId::PluginListDoctor,
        ScreenId::PluginReceipt,
        ScreenId::PluginDynamicCmd,
    ] {
        let name = serde_json::to_value(screen).unwrap().as_str().unwrap().to_string();
        assert!(nodes.contains_key(&name), "envelope screen `{name}` missing from flow");
    }
    let schema = read_schema();
    let screen_ids = schema_enum(&schema, &["properties", "screen_id", "enum"]);
    for tty_only in ["init.wizard", "mcp.server"] {
        assert!(!screen_ids.iter().any(|s| s == tty_only));
    }

    // Entry and terminal screens are nodes.
    for key in ["entry_screens", "terminal_screens"] {
        for s in flow.get(key).unwrap().as_array().unwrap() {
            let name = s.as_str().unwrap();
            assert!(nodes.contains_key(name), "{key} screen `{name}` missing");
        }
    }

    // Exit precedence covers 0..=7 exactly.
    let precedence: Vec<u8> = flow
        .get("exit_precedence")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap() as u8)
        .collect();
    let mut sorted = precedence.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, vec![0, 1, 2, 3, 4, 5, 6, 7]);

    // Edges form a closed graph over nodes (strict forward DAG inputs).
    for node in nodes.values() {
        for edge in node.get("edges").unwrap().as_array().unwrap() {
            let to = edge.get("to").unwrap().as_str().unwrap();
            assert!(nodes.contains_key(to), "edge target `{to}` missing from nodes");
        }
    }
    for cycle in flow.get("remediation_cycles").unwrap().as_array().unwrap() {
        for key in ["from", "to"] {
            let name = cycle.get(key).unwrap().as_str().unwrap();
            assert!(nodes.contains_key(name), "cycle {key} `{name}` missing");
        }
    }

    // check.* screens bind to the CheckReport json contract with a required footer.
    for screen in ["check.global", "check.scoped"] {
        let node = nodes.get(screen).unwrap();
        assert_eq!(node.get("json_contract").unwrap().as_str().unwrap(), "CheckReport");
        assert_eq!(node.get("footer_required").unwrap().as_bool().unwrap(), true);
    }
}

#[test]
fn check_report_roundtrip_is_stable() {
    let action = sample_agent_action();
    let report = CheckReport {
        trace_id: [0xab; 16],
        scope: ExecutionScope::Domain { target: "domains/pipeline".to_string() },
        layer_health: [LayerStatus::Pass, LayerStatus::Pass, LayerStatus::Pass, LayerStatus::Pass, LayerStatus::Pass, LayerStatus::Fail, LayerStatus::Skip],
        phase_posture: BTreeMap::from([(PhaseId("P0".to_string()), 2u32)]),
        units: vec![UnitPhaseStatus {
            unit: UnitId("domains/pipeline".to_string()),
            kind: UnitKind::Kernel,
            current_phase: PhaseId("P0".to_string()),
            phase_status: PhaseStatus::DriftWarn,
            errors: Some(2),
            warnings: None,
            layer_health: BTreeMap::from([(LayerKind::Flow, LayerHealth::Stubbed)]),
            boundary_locks: vec![],
            stubs_allowed: Some(3),
            stubs_illegal: Some(1),
            drill_down: Some(action.clone()),
        }],
        cross_phase_edges: vec![],
        diagnostics_page: DiagnosticPage {
            page: 1,
            total_pages: 1,
            total_diagnostics: 2,
            items: vec![],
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
            exit_code: 3,
            status: FooterStatus::BreakingContractDrift,
            token_count: 42,
            next_actions: vec![action],
        },
        exit_code: 3,
        unit_summary: Some(UnitSummary { total: 1, failing: 1, drifting: 1, nominal_hidden: 0 }),
        pagination: Some(PaginationState::Cursor {
            cursor: Some("cur-1".to_string()),
            next_cursor: Some("cur-2".to_string()),
            has_more: true,
            tokens_used: Some(512),
            tokens_budget: Some(600),
            next_argv: Some(vec!["--cursor".to_string(), "cur-2".to_string()]),
        }),
        truncated: false,
        git_ref: Some("refs/heads/development".to_string()),
        git_sha: Some("0ef13becb42fdcf8650af0a3199bd2b41d9584ce".to_string()),
        offline: false,
        elapsed_ms: 35,
        cache_hit_pct: Some(12.5),
    };

    let json = serde_json::to_value(&report).unwrap();
    let obj = json.as_object().unwrap();
    for key in [
        "unit_summary",
        "pagination",
        "truncated",
        "git_ref",
        "git_sha",
        "offline",
        "elapsed_ms",
        "cache_hit_pct",
    ] {
        assert!(obj.contains_key(key), "CheckReport missing `{key}`");
    }
    assert_eq!(obj.get("scope").unwrap().get("kind").unwrap().as_str().unwrap(), "domain");

    let decoded: CheckReport = serde_json::from_str(&serde_json::to_string(&report).unwrap()).unwrap();
    assert_eq!(decoded, report);
}

#[test]
fn workspace_snapshot_roundtrip_is_stable() {
    let root = repo_root();
    let yaml = std::fs::read_to_string(root.join("lasagna.yaml")).unwrap();
    let cfg: ResolvedGlobalConfig = serde_yml::from_str(&yaml).unwrap();

    let manifest = DomainManifest {
        id: DomainId("contracts.kernel-ir".to_string()),
        kind: Some(UnitKind::Contract),
        language: "rust".to_string(),
        contract_mode: ContractMode::Owned,
        implements: None,
        reachability: ReachabilitySpec { discovery: DiscoveryMode::Static, entrypoint: None },
        allowed_layers: Some(vec![LayerKind::Idl, LayerKind::Gen, LayerKind::Tests]),
        layout: Some(LayoutOverride::Uniform(LayoutStyle::Dir)),
        phase: PhaseId("P1".to_string()),
        published_anchor: None,
        token_budget: None,
        layer_caps: None,
        owns: vec!["workspace-snapshot-ir".to_string()],
        owns_tables: vec![],
        reads_tables: vec![],
        owns_cache_prefixes: vec![],
        owns_events: vec![],
        subscribes_events: vec![],
        owns_routes: vec![],
        owns_env: vec![],
        depends_on: vec![ContractEpochPin {
            contract_id: ContractId("contracts.kernel-ir".to_string()),
            external_root: None,
            pinned_abi_hash: "0".repeat(64),
            min_phase: None,
        }],
        quarantined_fakes: BTreeMap::new(),
        phase_anchors: BTreeMap::from([(
            PhaseId("P0".to_string()),
            "9deeb56dc70330d5f7e027891c8b5fbfbfabcb67".to_string(),
        )]),
    };

    let snapshot = WorkspaceSnapshot {
        schema_version: 1,
        repo_root: root.clone(),
        config: cfg,
        legacy_paths: vec![],
        lifecycle_schema: LifecycleSchema {
            plugin_id: "lifecycle-sdd".to_string(),
            initial_phase: PhaseId("P0".to_string()),
            phases: vec![PhaseSpec {
                id: PhaseId("P0".to_string()),
                rank: 0,
                allowed_next: vec![PhaseId("P1".to_string())],
                approval: ApprovalPolicy::Auto,
                escalate_signed_if: vec![],
                write_rules: vec![],
                rules: vec![],
                lexical_bans: vec![],
                quarantine: QuarantineSpec { min_upstream_phase: None, allow_fake_fallback: true },
                ci_plan: CiPhasePlan {
                    stages: vec![0, 1, 2, 6],
                    test_globs: vec![],
                    app_mount_policy: MountPolicy::Forbidden,
                    strict: false,
                },
            }],
        },
        resolver_configs_hash: [0u8; 32],
        external_contracts_hash: [0u8; 32],
        external_roots: BTreeMap::new(),
        units: BTreeMap::from([(
            UnitId("contracts/kernel-ir".to_string()),
            UnitState {
                manifest: manifest.clone(),
                root_dir: root.join("contracts/kernel-ir"),
                layers: BTreeMap::new(),
                root_files: vec![],
                control_files: None,
                topology_mode: TopologyLayout::Dir,
            },
        )]),
        contracts: BTreeMap::from([(
            ContractId("contracts.kernel-ir".to_string()),
            ContractState {
                id: ContractId("contracts.kernel-ir".to_string()),
                owner_domain: DomainId("lasagna".to_string()),
                topology_mode: ContractTopologyMode::DomainFederated,
                max_dependents: None,
                external_root: None,
                version: "0.1.0".to_string(),
                content_hash: [0u8; 32],
                abi_hash: [0u8; 32],
                exported_types: vec![],
                constants: vec![],
                phase: PhaseId("P1".to_string()),
                published_anchor: None,
            },
        )]),
        locked_presets: BTreeMap::from([(
            "sdd-5".to_string(),
            LockedPreset {
                id: "sdd-5".to_string(),
                source: SourceUri::Local { path: PathBuf::from("local:builtin/sdd-5") },
                sha256: [0u8; 32],
            },
        )]),
        locked_plugins: BTreeMap::from([(
            "lang-rust".to_string(),
            LockedPlugin {
                id: "lang-rust".to_string(),
                source: SourceUri::Local { path: PathBuf::from("builtin/lang-rust") },
                sha256: [0u8; 32],
                commit_sha: None,
                hooks: vec![PluginHookKind::LanguagePlugin],
                capabilities: CapabilitySpec {
                    fs_read: vec![],
                    fs_write: vec![],
                    exec: vec![],
                    net: false,
                },
                platform_binaries: None,
            },
        )]),
        unmapped_files: vec![],
    };

    let json1 = serde_json::to_string(&snapshot).unwrap();
    let decoded: WorkspaceSnapshot = serde_json::from_str(&json1).unwrap();
    let json2 = serde_json::to_string(&decoded).unwrap();
    assert_eq!(json1, json2, "WorkspaceSnapshot roundtrip must be stable");
    assert_eq!(decoded.schema_version, 1);
    assert_eq!(decoded.units.len(), 1);
    assert_eq!(decoded.config.schema_version, 1);
    assert_eq!(
        decoded
            .units
            .get(&UnitId("contracts/kernel-ir".to_string()))
            .unwrap()
            .manifest
            .phase
            .0,
        "P1"
    );
}

#[test]
fn reporting_config_rejects_none_footer_and_unknown_fields() {
    let bad_footer = r#"
output: null
output_dir: .lasagna/reports
filename_template: "r.{ext}"
atomic_write: true
create_parent_dirs: true
max_bytes: 1024
allow_out_of_scope: false
pagination:
  default_page_size: 50
  max_page_size: 500
  bypass_on_file_output: true
  bypass_for_sarif: true
state_footer: none
"#;
    assert!(serde_yml::from_str::<ReportingConfig>(bad_footer).is_err());

    let unknown_field = bad_footer.replace("state_footer: none", "state_footer: auto\nextra: 1");
    assert!(serde_yml::from_str::<ReportingConfig>(&unknown_field).is_err());
}

#[test]
fn idl_sources_have_zero_function_bodies_and_no_dyn_any() {
    let root = repo_root();
    let mut scanned = 0usize;
    for idl_dir in [
        "contracts/kernel-ir/idl",
        "contracts/plugin-abi/idl",
    ] {
        for entry in std::fs::read_dir(root.join(idl_dir)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            let content = std::fs::read_to_string(&path).unwrap();
            assert!(
                !content.contains("dyn Any"),
                "untyped escape hatch `dyn Any` in {}",
                path.display()
            );
            assert_no_fn_bodies(&content, &path);
            scanned += 1;
        }
    }
    assert_eq!(scanned, 7, "expected all 7 idl modules to be scanned");
}

fn assert_no_fn_bodies(content: &str, path: &std::path::Path) {
    let bytes = content.as_bytes();
    let mut cursor = 0usize;
    while let Some(found) = content[cursor..].find("fn ") {
        let start = cursor + found;
        let boundary_ok = start == 0
            || !(bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_');
        let next = start + 3;
        if !boundary_ok {
            cursor = next;
            continue;
        }
        let rest = &content[next..];
        let brace = rest.find('{');
        let semi = rest.find(';');
        match (brace, semi) {
            (Some(b), Some(s)) if b < s => {
                panic!("function body detected in {}", path.display())
            }
            (Some(_), None) => panic!("function body detected in {}", path.display()),
            _ => {}
        }
        cursor = match semi {
            Some(s) => next + s,
            None => next,
        };
    }
}
