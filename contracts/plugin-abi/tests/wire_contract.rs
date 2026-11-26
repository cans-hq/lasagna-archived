
// lasagna-ignore: ctx-bpe/token-budget (reason: wire family roundtrips in one suite; split by payload family at P4, until: P4, approved_by: p3-boot-slice)
use std::collections::BTreeMap;
use std::path::PathBuf;
use kernel_ir::idl::lifecycle::{CapabilitySpec, PhaseId};
use kernel_ir::idl::module_ir::{DomainGraph, ImportEdge};
use kernel_ir::idl::reports::{GateCheckItem, MutabilityShift};
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer, Severity};
use kernel_ir::idl::workspace::{DomainId, PluginHookKind};
use plugin_abi::idl::hooks::{
    CommandSpec, CompilerSpec, DemoteBlocked, DemoteMode, DemoteOpts, DemotionPlan,
    GrammarSource, LanguageGrammar, PromoteBlocked, PromoteOpts, TransitionPlan,
};
use plugin_abi::idl::wire::{
    BatchRuleEvalRequest, BatchRuleEvalResponse, BuildManifestsResponse, CommandExecRequest,
    CommandExecResponse, InitRequest, JsonRpcError, JsonRpcRequest, JsonRpcResponse,
    PlanDemoteRequest, PlanDemoteResponse, PlanPromoteRequest, PlanPromoteResponse,
    PluginManifest, TransitionEventRequest,
};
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
        method: "rule/evaluate_batch".into(),
        params: json!({ "modules": [] }),
    };
    let doc = serde_json::to_value(&request).expect("serialize");
    assert_eq!(doc.get("jsonrpc").and_then(Value::as_str), Some("2.0"));
    roundtrip(&request);
    let response = JsonRpcResponse {
        jsonrpc: "2.0".into(),
        id: json!(1),
        result: Some(json!({ "diagnostics": [] })),
        error: Some(JsonRpcError { code: -32000, message: "sandbox fault".into(), data: None }),
    };
    roundtrip(&response);
}
#[test]
fn init_request_and_manifest_roundtrip() {
    let init = InitRequest {
        abi_version: "1".into(),
        repo_root: PathBuf::from("/repo"),
        plugin_config: json!({ "token_multiplier": 1.4 }),
        active_domains: vec![DomainId("pipeline".into())],
    };
    roundtrip(&init);
    let manifest = PluginManifest {
        id: "rule-dag-purity".into(),
        abi_version: "1".into(),
        hooks: vec![PluginHookKind::RulePlugin],
        commands: vec![CommandSpec {
            name: "dag".into(),
            about: "DAG purity diagnostics".into(),
            plugin_id: "rule-dag-purity".into(),
            supports_report: false,
            supports_scope: true,
        }],
        requested_caps: CapabilitySpec {
            fs_read: vec!["**".into()],
            fs_write: vec![],
            exec: vec![],
            net: false,
        },
    };
    let back = roundtrip(&manifest);
    assert_eq!(back.hooks, vec![PluginHookKind::RulePlugin]);
    assert!(!back.requested_caps.net);
    assert_eq!(back.commands.len(), 1);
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
fn parsed_module() -> kernel_ir::idl::module_ir::ParsedModule {
    kernel_ir::idl::module_ir::ParsedModule {
        path: "domains/pipeline/core/stage_plan.rs".into(),
        domain: Some(DomainId("pipeline".into())),
        layer: Some(kernel_ir::idl::workspace::LayerKind::Core),
        blake3_hash: [7u8; 32],
        bpe_tokens: 64,
        has_impl_bodies: true,
        is_fake_adapter: false,
        exports: vec![],
        raw_imports: vec![],
        pragmas: vec![],
        captures: BTreeMap::new(),
        cache_key: [0u8; 32],
    }
}
#[test]
fn batch_rule_eval_payload_roundtrips() {
    let request = BatchRuleEvalRequest {
        modules: vec![parsed_module()],
        config: json!({ "max": 15 }),
    };
    let back = roundtrip(&request);
    assert_eq!(back.modules.len(), 1);
    assert_eq!(back.modules[0].bpe_tokens, 64);
    let response = BatchRuleEvalResponse { diagnostics: vec![diagnostic("rule-dag-purity/zero-stubs")] };
    let back = roundtrip(&response);
    assert_eq!(back.diagnostics[0].exit_code, 3);
}
#[test]
fn command_exec_payload_roundtrips() {
    let request = CommandExecRequest { command: "scaffold".into(), args: vec!["init".into()] };
    roundtrip(&request);
    let response = CommandExecResponse { exit_code: 0 };
    let back = roundtrip(&response);
    assert_eq!(back.exit_code, 0);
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
fn plan_promote_response_roundtrips_result_variants() {
    let ok = PlanPromoteResponse { result: Ok(transition_plan()) };
    let back = roundtrip(&ok);
    assert!(back.result.is_ok());
    assert_eq!(back.result.as_ref().expect("plan").stages.len(), 7);
    let blocked = PromoteBlocked {
        plan: transition_plan(),
        blockers: vec![diagnostic("rule-dag-purity/zero-stubs")],
        exit_code: 3,
    };
    let err = PlanPromoteResponse { result: Err(blocked) };
    let back = roundtrip(&err);
    let blocked = back.result.expect_err("blocked");
    assert_eq!(blocked.exit_code, 3);
    assert_eq!(blocked.blockers.len(), 1);
}
#[test]
fn plan_demote_request_response_roundtrip() {
    let request = PlanDemoteRequest {
        unit: kernel_ir::idl::workspace::UnitState {
            manifest: minimal_manifest(),
            root_dir: "domains/pipeline".into(),
            layers: BTreeMap::new(),
            root_files: vec![],
            control_files: None,
            topology_mode: kernel_ir::idl::workspace::TopologyLayout::Dir,
        },
        target: PhaseId("P2".into()),
        opts: DemoteOpts {
            mode: DemoteMode::Soft { cascade: true },
            reason: "rollback bad wave".into(),
            forced: false,
        },
        graph: DomainGraph { nodes: vec![], edges: vec![] },
        snap: workspace_snapshot(),
    };
    let back = roundtrip(&request);
    assert_eq!(back.opts.reason, "rollback bad wave");
    assert!(matches!(back.opts.mode, DemoteMode::Soft { cascade: true }));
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
    let response = PlanDemoteResponse { result: Ok(plan) };
    let back = roundtrip(&response);
    match &back.result {
        Ok(plan) => assert_eq!(plan.cascaded_domains.len(), 1),
        Err(_) => panic!("expected demotion plan"),
    }
    let recovered = back.result;
    let blocked = DemoteBlocked { plan: recovered.expect("plan"), blockers: vec![], exit_code: 2 };
    roundtrip(&PlanDemoteResponse { result: Err(blocked) });
}
fn workspace_snapshot() -> kernel_ir::idl::workspace::WorkspaceSnapshot {
    kernel_ir::idl::workspace::WorkspaceSnapshot {
        schema_version: 1,
        repo_root: PathBuf::from("/repo"),
        config: minimal_config(),
        legacy_paths: vec![],
        lifecycle_schema: kernel_ir::idl::lifecycle::LifecycleSchema {
            plugin_id: "lifecycle-sdd".into(),
            initial_phase: PhaseId("P0".into()),
            phases: vec![],
        },
        resolver_configs_hash: [1u8; 32],
        external_contracts_hash: [2u8; 32],
        external_roots: BTreeMap::new(),
        units: BTreeMap::new(),
        contracts: BTreeMap::new(),
        locked_presets: BTreeMap::new(),
        locked_plugins: BTreeMap::new(),
        unmapped_files: vec![],
    }
}
fn minimal_config() -> kernel_ir::idl::config::ResolvedGlobalConfig {
    serde_json::from_value(json!({
        "schema_version": 1,
        "topology": {
            "max_depth": 3,
            "enforce_strict_whitelist": true,
            "reject_zero_loc_files": true,
            "banned_filenames": [".gitkeep"],
            "reject_symlinks_and_hardlinks": { "enabled": true, "scope": "git_tracked_only" },
            "case_insensitive_collision_check": true,
            "barrel_policy": "domain_root_only",
            "root_allowlist": ["lasagna.yaml"],
            "legacy_paths": [],
            "flat_max_loc": 500,
            "dir_required_loc": 800,
            "max_loc_per_unit": 8000,
            "yaml_strict": { "deny_unknown_fields": true, "reject_duplicate_keys": true, "reject_anchors_aliases": true },
            "file_limits": { "dir_layer": { "min": 2, "min_exempt_layers": ["ports"], "max": 8 }, "contract_max": 8, "tests_max": 20 },
            "units": { "unit_roots": { "domains/*": { "from_manifest": true } }, "core": ["domains"] },
            "naming": { "flat_pattern": "{unit}.{layer}.{ext}", "fakes_dir": "adapters/fakes", "test_tiers": {} },
            "defaults": {},
            "banned_stems": ["utils"],
            "banned_patterns": ["^.*\\.tmp$"]
        },
        "contracts": { "default_mode": "domain_federated", "default_max_dependents": 8, "enforce_consumer_parity": true, "modes": {} },
        "namespaces": { "enforce_ownership": true, "locks": { "tables": true, "cache_prefix": true, "events": true, "routes": true, "env": true, "reject_phantom_claims": true }, "forbidden_targets": [] },
        "reachability": { "production_unit_kinds": ["app"], "extra_production_roots": [], "test_roots": ["*/tests/**"], "honor_dynamic_entrypoints": true, "external_roots": {} },
        "token_budget": {
            "tokenizer": "cl100k_base", "warn_threshold": 0.8,
            "caps": { "per_file": 3000, "agent_spec": 600, "agent_spec_slim": 300, "task_pack": 12000, "state_footer": 250, "sync_fence": 400 },
            "context_packing": { "default_tier": "auto", "tier_fallback": true, "allow_focus_tree_shake": true, "strip_unreferenced_symbols": true, "strip_private_impls": true, "overflow_action": "error" }
        },
        "lifecycle": { "plugin": "lifecycle-sdd", "preset": "local:builtin/sdd-5", "enforce_monotonic_tightening": true, "promote_requires_full_completion": true, "inherit_lower_phase_rules": true, "phase_overrides": {} },
        "containment": {
            "isolation": { "env_scrub": ["LD_*"] },
            "negative_invariants": { "required": true, "anchor": "Negative Invariants" },
            "hard_control_locks": ["lasagna.yaml"],
            "sync": { "fence_begin": "<!-- lasagna:begin -->", "fence_end": "<!-- lasagna:end -->", "targets": [{ "file": "AGENTS.md", "strategy": "fenced_replace" }] },
            "sweep": { "non_destructive": true, "quarantine_dir": ".lasagna/quarantine", "revert_out_of_scope": true, "auto_purge_patterns": [] }
        },
        "plugins": {
            "lockfile": "lasagna.lock", "index_cache": ".lasagna/plugins.idx",
            "remote": { "allowed_schemes": ["github"], "require_immutable_rev": true, "enforce_offline_runtime": true, "timeout_ms": 15000, "download_dir": ".lasagna/cache/sources" },
            "sandbox": { "stdio_process_timeout_ms": 10000 },
            "builtin_enabled": [], "external_enabled": []
        },
        "pipeline": { "fail_fast": true, "l4_l5_max_workers": "1", "affected_pruning": true, "baseline_ratchet": ".lasagna/baseline.json" },
        "platform": { "cache_dir": ".lasagna/cache", "hash_algorithm": "blake3", "serialization": "bincode", "invalidation_triggers": ["lasagna.yaml"] },
        "telemetry": { "default_format": "tty", "sarif_taxonomies": ["CWE"], "mcp": { "transport": "stdio", "sse_bind": "127.0.0.1:7420" }, "audit_log": ".lasagna/audit/events.jsonl", "allowed_signers": ".lasagna/allowed_signers" },
        "reporting": {
            "output": null, "output_dir": ".lasagna/reports", "filename_template": "report-{command}-{scope}-{trace_id}.{ext}",
            "atomic_write": true, "create_parent_dirs": true, "max_bytes": 10485760, "allow_out_of_scope": false,
            "pagination": { "default_page_size": 50, "max_page_size": 500, "bypass_on_file_output": true, "bypass_for_sarif": true },
            "state_footer": "auto"
        },
        "plugins_config": {}
    }))
    .expect("minimal config must satisfy schema")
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
fn transition_event_request_roundtrips() {
    let request = TransitionEventRequest {
        event: plugin_abi::idl::hooks::TransitionEvent {
            unit: kernel_ir::idl::workspace::UnitId("pipeline".into()),
            from_phase: PhaseId("P2".into()),
            to_phase: PhaseId("P3".into()),
            anchor_sha: "aeda259".into(),
        },
    };
    let back = roundtrip(&request);
    assert_eq!(back.event.anchor_sha, "aeda259");
}
#[test]
fn build_manifests_response_roundtrips() {
    let response = BuildManifestsResponse { updates: vec![(PathBuf::from("domains/pipeline/manifest.yaml"), minimal_manifest())] };
    let back = roundtrip(&response);
    assert_eq!(back.updates.len(), 1);
}
fn minimal_manifest() -> kernel_ir::idl::workspace::DomainManifest {
    kernel_ir::idl::workspace::DomainManifest {
        id: DomainId("pipeline".into()),
        kind: Some(kernel_ir::idl::workspace::UnitKind::Domain),
        language: "rust".into(),
        contract_mode: kernel_ir::idl::workspace::ContractMode::Owned,
        implements: None,
        reachability: kernel_ir::idl::workspace::ReachabilitySpec {
            discovery: kernel_ir::idl::workspace::DiscoveryMode::Static,
            entrypoint: None,
        },
        allowed_layers: None,
        layout: None,
        phase: PhaseId("P3".into()),
        published_anchor: None,
        token_budget: None,
        layer_caps: None,
        owns: vec![],
        owns_tables: vec![],
        reads_tables: vec![],
        owns_cache_prefixes: vec![],
        owns_events: vec![],
        subscribes_events: vec![],
        owns_routes: vec![],
        owns_env: vec![],
        depends_on: vec![],
        quarantined_fakes: BTreeMap::new(),
        phase_anchors: BTreeMap::new(),
    }
}
#[test]
fn manifest_tolerates_unknown_fields_for_additive_abi_growth() {
    let manifest = PluginManifest {
        id: "ctx-bpe".into(),
        abi_version: "1".into(),
        hooks: vec![PluginHookKind::ContextPlugin],
        commands: vec![],
        requested_caps: CapabilitySpec { fs_read: vec![], fs_write: vec![], exec: vec![], net: false },
    };
    let mut doc = serde_json::to_value(&manifest).expect("serialize");
    doc.as_object_mut().expect("object").insert("future_hook".into(), json!(true));
    let parsed: PluginManifest = serde_json::from_value(doc).expect("additive parse");
    assert_eq!(parsed.id, "ctx-bpe");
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
