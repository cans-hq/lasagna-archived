use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use domain_sandbox::adapters::fakes::fake_sandbox::FakeStdioSandbox;
use domain_sandbox::adapters::stdio_sandbox::SandboxError;
use domain_sandbox::flow::dispatch_rule::run_rule_plugin_batch;
use kernel_ir::idl::config::{
    ContainmentConfig, ContextPackingConfig, ContractsGlobalConfig, DirLayerLimits,
    FileLimitsConfig, IsolationConfig, LifecycleConfig, McpConfig, NamespaceLocksConfig,
    NamespacesConfig, NamingConfig, NegativeInvariantsConfig, PaginationConfig, PipelineConfig,
    PlatformConfig, PluginsConfig, ReachabilityConfig, RemotePluginsConfig, ReportFormat,
    ReportingConfig, ResolvedGlobalConfig, SandboxConfig, StateFooterSink, SweepConfig,
    SymlinkConfig, SyncConfig, TelemetryConfig, TokenBudgetConfig, TokenCapsConfig,
    TopologyConfig, UnitsTopologyConfig, YamlStrictConfig,
};
use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::workspace::{ContractTopologyMode, PluginHookKind};
use plugin_abi::idl::wire::InitRequest;

fn sample_init() -> InitRequest {
    InitRequest {
        abi_version: "1.0.0".into(),
        repo_root: PathBuf::from("."),
        resolved_config: ResolvedGlobalConfig {
            schema_version: 1,
            topology: TopologyConfig {
                max_depth: 3, enforce_strict_whitelist: true, reject_zero_loc_files: true, banned_filenames: vec![],
                reject_symlinks_and_hardlinks: SymlinkConfig { enabled: true, scope: "git_tracked_only".into() },
                case_insensitive_collision_check: true, barrel_policy: "domain_root_only".into(), root_allowlist: vec![], legacy_paths: vec![],
                flat_max_loc: 500, dir_required_loc: 800, max_loc_per_unit: 8000,
                yaml_strict: YamlStrictConfig { deny_unknown_fields: true, reject_duplicate_keys: true, reject_anchors_aliases: true },
                file_limits: FileLimitsConfig { dir_layer: DirLayerLimits { min: 2, min_exempt_layers: vec![], max: 8 }, contract_max: 8, tests_max: 20 },
                units: UnitsTopologyConfig { unit_roots: BTreeMap::new(), core: vec![], extensions: None },
                naming: NamingConfig { flat_pattern: "{unit}.{layer}.{ext}".into(), fakes_dir: "adapters/fakes".into(), test_tiers: BTreeMap::new() },
                defaults: BTreeMap::new(), banned_stems: vec![], banned_patterns: vec![], exemptions: None,
            },
            contracts: ContractsGlobalConfig { default_mode: ContractTopologyMode::DomainFederated, default_max_dependents: 8, enforce_consumer_parity: true, modes: BTreeMap::new() },
            namespaces: NamespacesConfig { enforce_ownership: true, locks: NamespaceLocksConfig { tables: true, cache_prefix: true, events: true, routes: true, env: true, reject_phantom_claims: true }, forbidden_targets: vec![] },
            reachability: ReachabilityConfig { production_unit_kinds: vec![], extra_production_roots: vec![], test_roots: vec![], honor_dynamic_entrypoints: true, external_roots: BTreeMap::new() },
            token_budget: TokenBudgetConfig { tokenizer: "cl100k_base".into(), warn_threshold: 0.8, caps: TokenCapsConfig { per_file: 3000, agent_spec: 600, task_pack: 12000, state_footer: 250, sync_fence: 400 }, context_packing: ContextPackingConfig { default_tier: "auto".into(), tier_fallback: true, allow_focus_tree_shake: true, strip_unreferenced_symbols: true, strip_private_impls: true, overflow_action: "error".into() } },
            lifecycle: LifecycleConfig { plugin: "lifecycle-sdd".into(), preset: "local:builtin/sdd-5".into(), enforce_monotonic_tightening: true, promote_requires_full_completion: true, inherit_lower_phase_rules: true, phase_overrides: BTreeMap::new() },
            containment: ContainmentConfig { isolation: IsolationConfig { env_scrub: vec![] }, negative_invariants: NegativeInvariantsConfig { required: true, anchor: "Negative Invariants".into() }, hard_control_locks: vec![], sync: SyncConfig { fence_begin: "<!-- lasagna:begin -->".into(), fence_end: "<!-- lasagna:end -->".into(), targets: vec![] }, sweep: SweepConfig { non_destructive: true, quarantine_dir: PathBuf::from(".lasagna/quarantine"), revert_out_of_scope: true, auto_purge_patterns: vec![] } },
            plugins: PluginsConfig { lockfile: PathBuf::from("lasagna.lock"), index_cache: PathBuf::from(".lasagna/plugins.idx"), remote: RemotePluginsConfig { allowed_schemes: vec![], require_immutable_rev: true, enforce_offline_runtime: true, timeout_ms: 15000, download_dir: PathBuf::from(".lasagna/cache/sources") }, sandbox: SandboxConfig { stdio_process_timeout_ms: 10000 }, builtin_enabled: vec![], external_enabled: vec![] },
            pipeline: PipelineConfig { fail_fast: true, l4_l5_max_workers: "1".into(), affected_pruning: true, baseline_ratchet: PathBuf::from(".lasagna/baseline.json") },
            platform: PlatformConfig { cache_dir: PathBuf::from(".lasagna/cache"), hash_algorithm: "blake3".into(), serialization: "bincode".into(), invalidation_triggers: vec![] },
            telemetry: TelemetryConfig { default_format: ReportFormat::Tty, sarif_taxonomies: vec![], mcp: McpConfig { transport: "stdio".into(), sse_bind: "127.0.0.1:7420".into() }, audit_log: PathBuf::from(".lasagna/audit/events.jsonl"), allowed_signers: PathBuf::from(".lasagna/allowed_signers") },
            reporting: ReportingConfig { output: None, output_dir: PathBuf::from(".lasagna/reports"), filename_template: "report.json".into(), atomic_write: true, create_parent_dirs: true, max_bytes: 10485760, allow_out_of_scope: false, pagination: PaginationConfig { default_page_size: 50, max_page_size: 500, bypass_on_file_output: true, bypass_for_sarif: true }, state_footer: StateFooterSink::Auto },
            plugin_configs: BTreeMap::new(),
        },
        active_domains: vec![],
    }
}

#[test]
fn rule_plugin_denies_net_and_allows_ro_batch() {
    let fake = FakeStdioSandbox::default();
    let init = sample_init();
    let bad_caps = CapabilitySpec { fs_read: vec![], fs_write: vec![], exec: vec![], net: true };
    let denied = run_rule_plugin_batch(Path::new("bin"), &bad_caps, &[], 10000, &init, vec![], serde_json::Value::Null, &fake);
    assert!(matches!(denied, Err(SandboxError::CapabilityDenied { hook: PluginHookKind::RulePlugin, .. })));

    let ok_caps = CapabilitySpec { fs_read: vec!["domains/**".into()], fs_write: vec![], exec: vec![], net: false };
    let passed = run_rule_plugin_batch(Path::new("bin"), &ok_caps, &[], 10000, &init, vec![], serde_json::Value::Null, &fake);
    assert_eq!(passed, Ok(vec![]));
}
