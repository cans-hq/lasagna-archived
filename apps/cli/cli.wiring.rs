
// lasagna-ignore: ctx-bpe/token-budget (reason: flat app layout: one wiring file per unit; split blocked until app layer hybrid at P4, until: P4, approved_by: p3-boot-slice)
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Instant;
use kernel_ir::idl::config::{ReportFormat, ResolvedGlobalConfig, UnitRootRule};
use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::DomainGraph;
use kernel_ir::idl::reports::ScreenPayload;
use kernel_ir::idl::telemetry::{CheckStateFooter, CheckOptions, Diagnostic, ExecutionScope, ScreenId};
use kernel_ir::idl::workspace::{
    ContractId, ContractMode, ContractState, ControlFiles, DiscoveryMode, DomainId, DomainManifest,
    LayerKind, LayoutOverride, LockfileManifest, ReachabilitySpec, SourceUri, TopologyLayout,
    UnitId, UnitKind, UnitState, WorkspaceSnapshot,
};
use plugin_abi::idl::hooks::{
    ContextPlugin, ContextSlice, ContextTier, ContractDiffHook, DemoteMode, DemoteOpts,
    HookBundle, LifecyclePlugin, PromoteOpts, DemotionPlan, TransitionPlan, glob_match,
};
use domain_containment::adapters::gix_worktree::{GixWorktreeAdapter, SshSignerAdapter};
use domain_containment::flow::guard_scope::check_out_of_scope_output;
use domain_containment::flow::guard_scope::ContainmentPorts;
use domain_containment::flow::transition::{
    execute_demote, execute_promote, execute_promote_wave, PromoteOutcome,
};
use domain_containment::ContainmentScopeHook;
use plugin_abi::idl::hooks::ScopeVerifyHook;
use domain_pipeline::adapters::fs_workspace::{
    FsWorkspaceReader, FsWorkspaceWriter, OsDelegateRunner, RayonTreeSitterPool,
};
use domain_pipeline::flow::run_check::PipelinePorts;
use domain_pipeline::adapters::WorkspaceReaderPort;
use domain_pipeline::flow::run_check::execute_check_full;
use domain_plugin_registry::adapters::fs_registry::{FsRegistryStore, OfflineBlockedFetcher};
use domain_plugin_registry::flow::discover::{
    doctor_locked_plugins, RegistryPorts,
};
use plugin_ctx_bpe::CtxBpePlugin;
use plugin_lang_go::LangGoPlugin;
use plugin_lang_python::LangPythonPlugin;
use plugin_lang_rust::LangRustPlugin;
use plugin_lang_typescript::LangTypeScriptPlugin;
use plugin_sync_harnesses::SyncHarnessesPlugin;
use plugin_codegen_idl::CodegenIdlPlugin;
use plugin_abi::idl::hooks::CodegenPlugin as _CodegenHook;
use plugin_lifecycle_sdd::LifecycleSddPlugin;
use plugin_rule_dag_purity::{RuleDagPurityCstPlugin, RuleDagPurityPlugin};
use plugin_rule_topology::RuleTopologyPlugin;
use platform_cache::adapters::fs_store::{FsCacheStore, ModuleCacheStore};
use platform_telemetry::adapters::audit_jsonl::JsonlTelemetrySink;
const SNAPSHOT_CACHE_REL: &str = ".lasagna/cache/snapshot.json";
const RESOLVER_CONFIG_FILES: [&str; 5] = ["Cargo.toml", "Cargo.lock", "tsconfig.json", "go.mod", "pyproject.toml"];
const EXTERNAL_CONTRACT_PHASE: &str = "P4";
const EXIT_USAGE: u8 = 1;
const EXIT_LIFECYCLE: u8 = 2;
const EXIT_TOPOLOGY: u8 = 1;
const EXIT_FAULT: u8 = 7;
const KERNEL_ABI_VERSION: &str = "1.0.0";
pub(crate) fn die(code: u8, message: &str) -> ExitCode {
    eprintln!("lasagna: {message}");
    eprintln!("{}", state_footer_line(code));
    ExitCode::from(code)
}
fn state_footer_line(exit_code: u8) -> String {
    let footer = CheckStateFooter {
        exit_code,
        status: JsonlTelemetrySink::footer_status_for_exit_code(exit_code),
        token_count: 0,
        next_actions: Vec::new(),
        status_label: None,
    };
    JsonlTelemetrySink::render_footer(&footer)
}
fn enforce_yaml_strict(raw: &str, origin: &str) -> Result<(), String> {
    enum Frame {
        Map { seen: Vec<String>, expecting_key: bool, is_value: bool },
        Seq { is_value: bool },
    }
    fn frame_is_value(frame: &Frame) -> bool {
        match frame {
            Frame::Map { is_value, .. } | Frame::Seq { is_value } => *is_value,
        }
    }
    let mut parser = saphyr_parser::Parser::new_from_str(raw);
    let mut stack: Vec<Frame> = Vec::new();
    while let Some(item) = parser.next() {
        let (event, span) = item
            .map_err(|err| format!("{origin}: yaml_strict parse error: {err}"))?;
        let line = span.start.line();
        let reject_anchor = |origin: &str| -> String {
            let text = raw.lines().nth(line.saturating_sub(1)).unwrap_or_default();
            format!(
                "{origin}: yaml_strict rejects anchor/alias syntax at line {line} ({text}:) — plain values only"
            )
        };
        match event {
            saphyr_parser::Event::Alias(_) => return Err(reject_anchor(origin)),
            saphyr_parser::Event::Scalar(value, _style, anchor, _tag) => {
                if anchor != 0 {
                    return Err(reject_anchor(origin));
                }
                if let Some(Frame::Map { seen, expecting_key, .. }) = stack.last_mut() {
                    if *expecting_key {
                        if seen.iter().any(|known| known == value.as_ref()) {
                            return Err(format!(
                                "{origin}: yaml_strict rejects duplicate key `{value}` at line {line}",
                            ));
                        }
                        seen.push(value.into_owned());
                        *expecting_key = false;
                    } else {
                        *expecting_key = true;
                    }
                }
            }
            saphyr_parser::Event::MappingStart(anchor, _tag) => {
                if anchor != 0 {
                    return Err(reject_anchor(origin));
                }
                let is_value = matches!(
                    stack.last(),
                    Some(Frame::Map { expecting_key: false, .. })
                );
                stack.push(Frame::Map { seen: Vec::new(), expecting_key: true, is_value });
            }
            saphyr_parser::Event::SequenceStart(anchor, _tag) => {
                if anchor != 0 {
                    return Err(reject_anchor(origin));
                }
                let is_value = matches!(
                    stack.last(),
                    Some(Frame::Map { expecting_key: false, .. })
                );
                stack.push(Frame::Seq { is_value });
            }
            saphyr_parser::Event::MappingEnd | saphyr_parser::Event::SequenceEnd => {
                let popped = stack.pop();
                if popped.as_ref().is_some_and(frame_is_value) {
                    if let Some(Frame::Map { expecting_key, .. }) = stack.last_mut() {
                        *expecting_key = true;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}
fn load_config(root: &Path) -> Result<ResolvedGlobalConfig, String> {
    let raw = fs::read_to_string(root.join("lasagna.yaml"))
        .map_err(|err| format!("cannot read lasagna.yaml ({}): {err}", root.display()))?;
    enforce_yaml_strict(&raw, "lasagna.yaml")?;
    serde_yml::from_str(&raw).map_err(|err| format!("lasagna.yaml failed schema validation: {err}"))
}
fn layer_kind_of(name: &str) -> Option<LayerKind> {
    Some(match name {
        "flow" => LayerKind::Flow,
        "core" => LayerKind::Core,
        "ports" => LayerKind::Ports,
        "adapters" => LayerKind::Adapters,
        "assets" => LayerKind::Assets,
        "tests" => LayerKind::Tests,
        "idl" => LayerKind::Idl,
        "gen" => LayerKind::Gen,
        "routes" => LayerKind::Routes,
        "workers" => LayerKind::Workers,
        "wiring" => LayerKind::Wiring,
        "components" => LayerKind::Components,
        "hooks" => LayerKind::Hooks,
        "manifests" => LayerKind::Manifests,
        "charts" => LayerKind::Charts,
        _ => return None,
    })
}


fn topology_of(manifest: &DomainManifest) -> TopologyLayout {
    match &manifest.layout {
        Some(LayoutOverride::Uniform(kernel_ir::idl::workspace::LayoutStyle::Flat)) => TopologyLayout::Flat,
        Some(LayoutOverride::PerLayer(per)) => TopologyLayout::Hybrid(
            per.iter()
                .map(|(k, v)| {
                    (
                        *k,
                        match v {
                            kernel_ir::idl::workspace::LayoutStyle::Flat => kernel_ir::idl::workspace::LayoutStyle::Flat,
                            kernel_ir::idl::workspace::LayoutStyle::Dir => kernel_ir::idl::workspace::LayoutStyle::Dir,
                        },
                    )
                })
                .collect(),
        ),
        _ => TopologyLayout::Dir,
    }
}
fn collect_unit_files(root: &Path, dir: &Path, out: &mut Vec<PathBuf>, max_depth: usize) {
    let walker = ignore::WalkBuilder::new(dir)
        .hidden(false)
        .git_ignore(false)
        .git_global(false)
        .git_exclude(false)
        .ignore(false)
        .parents(false)
        .follow_links(false)
        .max_depth(Some(max_depth))
        .sort_by_file_path(|a, b| a.cmp(b))
        .build();
    for entry in walker.flatten() {
        if entry.file_type().is_some_and(|kind| kind.is_file()) {
            let rel = entry.path().strip_prefix(root).unwrap_or(entry.path());
            out.push(rel.to_path_buf());
        }
    }
}
fn contract_layer_files(root: &Path, contract_dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    let Ok(entries) = fs::read_dir(contract_dir) else { return files };
    let mut layer_dirs: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.is_dir())
        .collect();
    layer_dirs.sort();
    for dir in layer_dirs {
        let Some(name) = dir.file_name().and_then(|n| n.to_str()).map(str::to_string) else {
            continue;
        };
        if layer_kind_of(&name).is_none() {
            continue;
        }
        let mut rels: Vec<PathBuf> = Vec::new();
        collect_unit_files(root, &dir, &mut rels, 1);
        for rel in rels {
            if let Ok(bytes) = fs::read(root.join(&rel)) {
                files.push((rel, bytes));
            }
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    files
}
fn read_manifest(unit_root: &Path) -> Result<DomainManifest, String> {
    let path = unit_root.join("manifest.yaml");
    let raw = fs::read_to_string(&path)
        .map_err(|err| format!("missing manifest.yaml in {} ({err})", unit_root.display()))?;
    enforce_yaml_strict(&raw, &path.display().to_string())?;
    serde_yml::from_str(&raw).map_err(|err| format!("{} malformed: {err}", path.display()))
}
fn unit_root_rules(cfg: &ResolvedGlobalConfig) -> BTreeMap<String, UnitRootRule> {
    let mut roots: BTreeMap<String, UnitRootRule> = BTreeMap::new();
    let manifest_required = UnitRootRule { kind: None, from_manifest: Some(true) };
    for name in &cfg.topology.units.core {
        roots.insert(name.clone(), manifest_required.clone());
    }
    if let Some(ext) = &cfg.topology.units.extensions {
        if !ext.is_empty() {
            roots.insert(ext.clone(), manifest_required.clone());
        }
    }
    for (glob, rule) in &cfg.topology.units.unit_roots {
        let Some(root) = glob.strip_suffix("/*") else { continue };
        roots.insert(root.to_string(), rule.clone());
    }
    roots
}
fn synthesized_manifest(name: &str, kind: Option<UnitKind>) -> DomainManifest {
    DomainManifest {
        id: DomainId(name.to_string()),
        kind,
        language: String::from("rust"),
        contract_mode: if kind == Some(UnitKind::Contract) { ContractMode::Owned } else { ContractMode::Consumer },
        implements: None,
        reachability: ReachabilitySpec { discovery: DiscoveryMode::Static, entrypoint: None },
        allowed_layers: None,
        layout: None,
        phase: PhaseId("P0".into()),
        published_anchor: None,
        token_budget: None,
        layer_caps: None,
        owns: Vec::new(),
        owns_tables: Vec::new(),
        reads_tables: Vec::new(),
        owns_cache_prefixes: Vec::new(),
        owns_events: Vec::new(),
        subscribes_events: Vec::new(),
        owns_routes: Vec::new(),
        owns_env: Vec::new(),
        depends_on: Vec::new(),
        quarantined_fakes: BTreeMap::new(),
        phase_anchors: BTreeMap::new(),
    }
}
fn read_unit_manifest(unit_dir: &Path, rule: &UnitRootRule) -> Result<DomainManifest, String> {
    if unit_dir.join("manifest.yaml").is_file() {
        return read_manifest(unit_dir);
    }
    if rule.from_manifest.unwrap_or(false) {
        return Err(format!(
            "missing manifest.yaml in {} (unit_root rule requires from_manifest)",
            unit_dir.display()
        ));
    }
    let name = unit_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_string();
    Ok(synthesized_manifest(&name, rule.kind))
}
fn git_inventory_files(root: &Path) -> Vec<PathBuf> {
    let listings: [&[&str]; 2] = [
        &["ls-files", "-z"],
        &["ls-files", "-z", "--others", "--exclude-standard"],
    ];
    let mut seen: BTreeSet<PathBuf> = BTreeSet::new();
    for args in listings {
        let Ok(output) = Command::new("git").current_dir(root).args(args).output() else {
            continue;
        };
        if !output.status.success() {
            continue;
        }
        for chunk in output.stdout.split(|byte| *byte == 0).filter(|chunk| !chunk.is_empty()) {
            seen.insert(PathBuf::from(String::from_utf8_lossy(chunk).into_owned()));
        }
    }
    seen.into_iter().collect()
}
fn collect_root_files(dir: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_root_files(&path, out);
        } else if path.is_file() {
            if let Ok(bytes) = fs::read(&path) {
                out.push((path.clone(), bytes));
            }
        }
    }
}
fn external_contract_state(
    contract_id: &ContractId,
    owner: &str,
    alias: &str,
    content: &[u8],
    cfg: &ResolvedGlobalConfig,
) -> ContractState {
    ContractState {
        id: contract_id.clone(),
        owner_domain: DomainId(owner.to_string()),
        topology_mode: cfg.contracts.default_mode,
        max_dependents: Some(cfg.contracts.default_max_dependents),
        external_root: Some(alias.to_string()),
        version: String::from("0.1.0"),
        content_hash: hash_bytes(&[content]),
        abi_hash: hash_bytes(&[content, contract_id.0.as_bytes()]),
        exported_types: Vec::new(),
        const_decls: Vec::new(),
        phase: PhaseId(EXTERNAL_CONTRACT_PHASE.into()),
        published_anchor: None,
    }
}
fn collect_unmapped_files(
    root: &Path,
    cfg: &ResolvedGlobalConfig,
    macro_roots: &BTreeSet<String>,
    unit_roots: &BTreeSet<String>,
) -> Vec<PathBuf> {
    git_inventory_files(root)
        .into_iter()
        .filter(|rel| {
            let rel_str = rel.to_string_lossy().into_owned();
            // Living under a macro root is not enough: the file must sit
            // under a discovered unit (e.g. `domains/pipeline/**`). Stray
            // files directly under the macro root (`domains/stray.rs`) or
            // inside non-unit folders are unmapped.
            let mut segments = rel_str.split('/');
            let under_unit_root = segments
                .next()
                .is_some_and(|first| macro_roots.contains(first))
                && segments
                    .next()
                    .is_some_and(|second| unit_roots.contains(&format!("{}/{second}", rel_str.split('/').next().unwrap_or_default())));
            let allowlisted = cfg.topology.root_allowlist.iter().any(|glob| glob_match(glob, &rel_str));
            let legacy = cfg.topology.legacy_paths.iter().any(|glob| glob_match(glob, &rel_str));
            let hard_locked = cfg.containment.hard_control_locks.iter().any(|glob| glob_match(glob, &rel_str));
            !(under_unit_root || allowlisted || legacy || hard_locked)
        })
        .collect()
}
fn source_uri_of(raw: &str) -> Result<SourceUri, String> {
    domain_plugin_registry::flow::discover::parse_locked_source_uri(raw)
}
fn decode_hex32(raw: &str) -> Result<[u8; 32], String> {
    let mut out = [0u8; 32];
    hex::decode_to_slice(raw, &mut out)
        .map_err(|err| format!("malformed sha256 pin `{raw}`: {err}"))?;
    Ok(out)
}
fn hash_bytes(parts: &[&[u8]]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    for part in parts {
        hasher.update(part);
    }
    *hasher.finalize().as_bytes()
}
fn assemble_snapshot(root: &Path, cfg: &ResolvedGlobalConfig) -> Result<WorkspaceSnapshot, String> {
    let mut units: BTreeMap<UnitId, UnitState> = BTreeMap::new();
    let mut contracts: BTreeMap<ContractId, ContractState> = BTreeMap::new();
    let mut owned_contract_roots: BTreeSet<String> = BTreeSet::new();
    let macro_roots = unit_root_rules(cfg);
    for (macro_root, rule) in &macro_roots {
        let base = root.join(macro_root);
        if !base.is_dir() {
            continue;
        }
        let mut dirs: Vec<PathBuf> = fs::read_dir(&base)
            .map_err(|err| format!("cannot list {}: {err}", base.display()))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort();
        for unit_dir in dirs {
            let manifest = read_unit_manifest(&unit_dir, rule)?;
            let root_dir = PathBuf::from(format!("{}/{}", macro_root, unit_dir.file_name().and_then(|n| n.to_str()).unwrap_or_default()));
            let mut layers: BTreeMap<LayerKind, Vec<PathBuf>> = BTreeMap::new();
            let mut root_files = Vec::new();
            let mut entries: Vec<PathBuf> = fs::read_dir(&unit_dir)
                .map_err(|err| format!("cannot list {}: {err}", unit_dir.display()))?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .collect();
            entries.sort();
            for entry in entries {
                let name = entry.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
                if entry.is_dir() {
                    if let Some(kind) = layer_kind_of(&name) {
                        let mut files = Vec::new();
                        collect_unit_files(root, &entry, &mut files, 3);
                        layers.insert(kind, files);
                    }
                } else if entry.is_file() {
                    root_files.push(root_dir.join(&name));
                }
            }
            let control_files = if macro_root == "domains" {
                let agent_abs = unit_dir.join("AGENT.md");
                let bytes = fs::metadata(&agent_abs).map(|m| m.len()).unwrap_or(0);
                let has_negative = fs::read_to_string(&agent_abs)
                    .map(|body| body.contains("## Negative Invariants"))
                    .unwrap_or(false);
                if bytes > 0 {
                    Some(ControlFiles {
                        agent_md_path: root_dir.join("AGENT.md"),
                        agent_md_bytes: bytes,
                        has_negative_invariants: has_negative,
                    })
                } else {
                    None
                }
            } else {
                None
            };
            let unit_id = UnitId(manifest.id.0.clone());
            let state = UnitState {
                manifest: manifest.clone(),
                root_dir: root_dir.clone(),
                layers,
                root_files,
                control_files,
                topology_mode: topology_of(&manifest),
            };
            if manifest.contract_mode == ContractMode::Owned {
                let contract_dir = if macro_root.as_str() == "contracts" {
                    owned_contract_roots.insert(manifest.id.0.clone());
                    Some(unit_dir.clone())
                } else {
                    let sibling = root.join("contracts").join(&manifest.id.0);
                    if sibling.is_dir() && !owned_contract_roots.contains(&manifest.id.0) {
                        Some(sibling)
                    } else {
                        None
                    }
                };
                if let Some(source_dir) = contract_dir {
                    let contract_files = contract_layer_files(root, &source_dir);
                    let content: Vec<u8> = contract_files.iter().flat_map(|(_, b)| b.iter().copied()).collect();
                    let content_hash = hash_bytes(&[&content]);
                    let contract_id = ContractId(format!("contracts.{}", manifest.id.0));
                    let abi_hash = hash_bytes(&[&content, contract_id.0.as_bytes()]);
                    contracts.insert(
                        contract_id.clone(),
                        ContractState {
                            id: contract_id,
                            owner_domain: DomainId(manifest.id.0.clone()),
                            topology_mode: cfg.contracts.default_mode,
                            max_dependents: Some(cfg.contracts.default_max_dependents),
                            external_root: None,
                            version: String::from("0.1.0"),
                            content_hash,
                            abi_hash,
                            exported_types: Vec::new(),
                            const_decls: Vec::new(),
                            phase: manifest.phase.clone(),
                            published_anchor: manifest.published_anchor.clone(),
                        },
                    );
                }
            }
            units.insert(unit_id, state);
        }
    }
    let mut locked_presets = BTreeMap::new();
    let mut locked_plugins = BTreeMap::new();
    if let Ok(raw) = fs::read_to_string(root.join(&cfg.plugins.lockfile)) {
        if let Ok(lock) = serde_yml::from_str::<LockfileManifest>(&raw) {
            for (id, entry) in lock.presets {
                locked_presets.insert(
                    id.clone(),
                    kernel_ir::idl::workspace::LockedPreset {
                        id,
                        source: source_uri_of(&entry.source)?,
                        sha256: decode_hex32(&entry.sha256)?,
                    },
                );
            }
            for (id, entry) in lock.plugins {
                locked_plugins.insert(
                    id.clone(),
                    kernel_ir::idl::workspace::LockedPlugin {
                        id,
                        source: source_uri_of(&entry.source)?,
                        sha256: decode_hex32(&entry.sha256)?,
                        commit_sha: entry.commit_sha,
                        hooks: entry.hooks,
                    },
                );
            }
        }
    }
    let mut contract_bytes: Vec<u8> = Vec::new();
    for contract in contracts.values() {
        contract_bytes.extend_from_slice(&contract.abi_hash);
    }
    let mut external_roots: BTreeMap<String, PathBuf> = BTreeMap::new();
    for (alias, rel) in &cfg.reachability.external_roots {
        let resolved = if rel.is_absolute() { rel.clone() } else { root.join(rel) };
        if !resolved.is_dir() {
            continue;
        }
        let canonical = fs::canonicalize(&resolved).unwrap_or(resolved);
        let mut subdirs: Vec<PathBuf> = fs::read_dir(&canonical)
            .map_err(|err| format!("cannot list {}: {err}", canonical.display()))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .collect();
        subdirs.sort();
        let contracts_on_root: Vec<String> = if subdirs.is_empty() {
            vec![alias.clone()]
        } else {
            subdirs
                .iter()
                .map(|sub| {
                    sub.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string()
                })
                .collect()
        };
        external_roots.insert(alias.clone(), canonical.clone());
        for owner in contracts_on_root {
            let contract_dir = if subdirs.is_empty() {
                canonical.clone()
            } else {
                canonical.join(&owner)
            };
            let mut files: Vec<(PathBuf, Vec<u8>)> = Vec::new();
            collect_root_files(&contract_dir, &mut files);
            if files.is_empty() {
                continue;
            }
            for (path, bytes) in &files {
                contract_bytes.extend_from_slice(path.to_string_lossy().as_bytes());
                contract_bytes.extend_from_slice(bytes);
            }
            let content: Vec<u8> = files.iter().flat_map(|(_, b)| b.iter().copied()).collect();
            let contract_id = ContractId(format!("contracts.{}", owner));
            if contracts.contains_key(&contract_id) {
                continue;
            }
            contracts.insert(
                contract_id.clone(),
                external_contract_state(&contract_id, &owner, alias, &content, cfg),
            );
        }
    }
    let cfg_bytes = serde_json::to_vec(cfg).map_err(|err| format!("config serialize: {err}"))?;
    let mut resolver_parts: Vec<Vec<u8>> = vec![cfg_bytes];
    for name in RESOLVER_CONFIG_FILES {
        if let Ok(bytes) = fs::read(root.join(name)) {
            resolver_parts.push(bytes);
        }
    }
    let resolver_refs: Vec<&[u8]> = resolver_parts.iter().map(|bytes| bytes.as_slice()).collect();
    let root_names: BTreeSet<String> = macro_roots.keys().cloned().collect();
    let unit_roots: BTreeSet<String> = units
        .values()
        .map(|unit| unit.root_dir.to_string_lossy().into_owned())
        .collect();
    Ok(WorkspaceSnapshot {
        schema_version: cfg.schema_version,
        repo_root: root.to_path_buf(),
        config: cfg.clone(),
        legacy_paths: cfg.topology.legacy_paths.iter().map(PathBuf::from).collect(),
        lifecycle_schema: kernel_ir::idl::lifecycle::LifecycleSchema {
            plugin_id: cfg.lifecycle.plugin.clone(),
            initial_phase: PhaseId("P0".into()),
            phases: Vec::new(),
        },
        resolver_configs_hash: hash_bytes(&resolver_refs),
        external_contracts_hash: hash_bytes(&[&contract_bytes]),
        external_roots,
        units,
        contracts,
        locked_presets,
        locked_plugins,
        unmapped_files: collect_unmapped_files(root, cfg, &root_names, &unit_roots),
    })
}

fn persist_snapshot(root: &Path, snap: &WorkspaceSnapshot) -> Result<(), String> {
    let path = root.join(SNAPSHOT_CACHE_REL);
    let bytes = serde_json::to_vec(snap).map_err(|err| format!("snapshot serialize: {err}"))?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| format!("mkdir {}: {err}", parent.display()))?;
    }
    fs::write(&path, bytes).map_err(|err| format!("write {}: {err}", path.display()))
}

pub(crate) struct PrepFault(pub u8, pub String);

fn prepare(root: &Path) -> Result<(ResolvedGlobalConfig, WorkspaceSnapshot), PrepFault> {
    let (cfg, snap, l0_fault) = prepare_inner(root)?;
    match l0_fault {
        Some(fault) => Err(fault),
        None => Ok((cfg, snap)),
    }
}
fn prepare_for_check(root: &Path, fail_fast: bool) -> Result<(ResolvedGlobalConfig, WorkspaceSnapshot), PrepFault> {
    let (cfg, snap, l0_fault) = prepare_inner(root)?;
    match l0_fault {
        Some(fault) if !fail_fast => {
            eprintln!("lasagna: WARN {} (L0; --no-fail-fast continues through L1-L6 per ARCH \u{00a7}9.3)", fault.1);
            Ok((cfg, snap))
        }
        Some(fault) => Err(fault),
        None => Ok((cfg, snap)),
    }
}
fn prepare_inner(root: &Path) -> Result<(ResolvedGlobalConfig, WorkspaceSnapshot, Option<PrepFault>), PrepFault> {
    // L0 tamper check runs BEFORE parsing lasagna.yaml: a tampered control
    // plane must surface Exit 6 (HARD_LOCK_TAMPER) rather than a parse-driven
    // Exit 1, and nothing may be cached under .lasagna/ until L0 is clean.
    let scope_hook = ContainmentScopeHook;
    let default_locks = [
        ".git/**".to_string(),
        ".lasagna/**".to_string(),
        "lasagna.yaml".to_string(),
        "lasagna.lock".to_string(),
        "AGENTS.md".to_string(),
    ];
    let l0_probe = scope_hook
        .verify_l0_hard_locks(root, &default_locks)
        .map_err(|err| PrepFault(EXIT_FAULT, format!("L0 scope fault: {}", err.message)))?;
    let cfg = load_config(root).map_err(|err| PrepFault(EXIT_USAGE, err))?;
    let l0 = scope_hook
        .verify_l0_hard_locks(root, &cfg.containment.hard_control_locks)
        .map_err(|err| PrepFault(EXIT_FAULT, format!("L0 scope fault: {}", err.message)))?;
    let reader = FsWorkspaceReader;
    let l0_files = reader
        .verify_l0_lockfiles(root)
        .map_err(|err| PrepFault(EXIT_FAULT, format!("L0 lockfile fault: {err:?}")))?;
    let has_error = |diags: &[kernel_ir::idl::telemetry::Diagnostic]| {
        diags.iter().any(|d| d.severity == kernel_ir::idl::telemetry::Severity::Error)
    };
    let l0_fault = if has_error(&l0) || has_error(&l0_files) || has_error(&l0_probe) {
        let first = l0_probe
            .iter()
            .chain(l0.iter())
            .chain(l0_files.iter())
            .find(|d| d.severity == kernel_ir::idl::telemetry::Severity::Error);
        let code = first.map(|d| d.exit_code).unwrap_or(EXIT_FAULT);
        let msg = first.map(|d| d.message.clone()).unwrap_or_else(|| "L0 integrity fault".into());
        Some(PrepFault(code, msg))
    } else {
        None
    };
    let snap = assemble_snapshot(root, &cfg).map_err(|err| PrepFault(EXIT_USAGE, err))?;
    // Snapshot cache persists only after L0 is clean: persisting a snapshot for a
    // tampered tree would write .lasagna/** state that a failed L0 run must not touch.
    if l0_fault.is_none() {
        persist_snapshot(root, &snap).map_err(|err| PrepFault(EXIT_FAULT, err))?;
    }
    Ok((cfg, snap, l0_fault))
}

fn prep_die(err: PrepFault) -> ExitCode {
    die(err.0, &err.1)
}

fn hex_trace(trace: [u8; 16]) -> String {
    hex::encode(trace)
}

fn format_str(cfg: &ResolvedGlobalConfig, cli_format: Option<&str>) -> String {
    match cli_format {
        Some(f) => f.to_string(),
        None => match cfg.telemetry.default_format {
            ReportFormat::Tty => "tty".into(),
            ReportFormat::AgentJson => "agent-json".into(),
            ReportFormat::Sarif => "sarif".into(),
        },
    }
}

fn synthesize_filename(
    template: &str,
    command: &str,
    scope: &str,
    trace_id: &str,
    ext: &str,
) -> Result<String, String> {
    let known = ["command", "scope", "trace_id", "phase", "timestamp", "ext"];
    let mut out = template.to_string();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close_rel) = after.find('}') else { break };
        let var = &after[..close_rel];
        if !known.contains(&var) {
            return Err(format!("unknown filename_template variable `{var}` (allowed: {known:?})"));
        }
        rest = &after[close_rel + 1..];
        let value = match var {
            "command" => command.to_string(),
            "scope" => scope.to_string(),
            "trace_id" => trace_id.to_string(),
            "phase" => String::new(),
            "timestamp" => std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs().to_string())
                .unwrap_or_default(),
            "ext" => ext.to_string(),
            _ => String::new(),
        };
        out = out.replace(&format!("{{{var}}}"), &value);
    }
    Ok(out)
}

fn ext_of(format: &str) -> &'static str {
    match format {
        "sarif" => "sarif",
        "agent-json" => "json",
        _ => "txt",
    }
}

#[allow(clippy::too_many_arguments)]
fn write_report(
    root: &Path,
    cfg: &ResolvedGlobalConfig,
    cli_format: Option<&str>,
    command: &str,
    scope: &str,
    trace_id: &str,
    rendered: &str,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
    strip_ansi: bool,
    live_unit_files: &[PathBuf],
) -> Option<u8> {
    let format = format_str(cfg, cli_format);
    let cli_target = output_path
        .filter(|raw| *raw != "-")
        .map(|raw| raw.to_string())
        .or_else(|| cfg.reporting.output.clone());
    let Some(raw_target) = cli_target else {
        println!("{rendered}");
        return None;
    };
    let target: PathBuf = if raw_target.ends_with('/') {
        let filename = synthesize_filename(
            &cfg.reporting.filename_template,
            command,
            scope,
            trace_id,
            ext_of(&format),
        )
        .map_err(|err| {
            eprintln!("lasagna: {err}");
            err
        })
        .ok()?;
        Path::new(&raw_target).join(filename)
    } else if Path::new(&raw_target).is_dir() {
        let filename = synthesize_filename(
            &cfg.reporting.filename_template,
            command,
            scope,
            trace_id,
            ext_of(&format),
        )
        .map_err(|err| {
            eprintln!("lasagna: {err}");
            err
        })
        .ok()?;
        Path::new(&raw_target).join(filename)
    } else {
        PathBuf::from(raw_target)
    };
    if let Err(err) = check_out_of_scope_output(
        root,
        &target,
        &root.join(&cfg.reporting.output_dir),
        &cfg.containment.hard_control_locks,
        live_unit_files,
        &cfg.reporting.filename_template,
        allow_out_of_scope,
    ) {
        return match err {
            domain_containment::flow::guard_scope::ContainmentError::LiveSourceOutputTarget(p) => {
                eprintln!("lasagna: live-source output target rejected: {}", p.display());
                Some(1)
            }
            domain_containment::flow::guard_scope::ContainmentError::InvalidFilenameTemplate(t) => {
                eprintln!("lasagna: invalid filename template {t}");
                Some(1)
            }
            domain_containment::flow::guard_scope::ContainmentError::HardLockTamper(p) => {
                eprintln!("lasagna: hard-lock output target rejected: {}", p.display());
                Some(6)
            }
            domain_containment::flow::guard_scope::ContainmentError::ScopeViolation(p) => {
                eprintln!("lasagna: out-of-scope output target rejected: {} (use --allow-out-of-scope-write)", p.display());
                Some(6)
            }
            other => {
                let (code, message) = containment_exit(other);
                eprintln!("lasagna: {message}");
                Some(code)
            }
        };
    }
    match JsonlTelemetrySink::write_report_atomic(
        &target,
        rendered,
        strip_ansi,
        cfg.reporting.atomic_write,
        cfg.reporting.create_parent_dirs,
        cfg.reporting.max_bytes,
    ) {
        Ok(truncated) => {
            if truncated {
                eprintln!(
                    "lasagna: WARN report truncated at max_bytes {} (marked \"truncated\": true)",
                    cfg.reporting.max_bytes
                );
            }
            None
        }
        Err(err) => {
            eprintln!("lasagna: report sink fault: {err:?}");
            Some(7)
        }
    }
}

fn emit_state_footer(format: &str, output_path: Option<&str>, footer: Option<&kernel_ir::idl::telemetry::CheckStateFooter>) {
    let file_sink = output_path.is_some();
    let structured_stdout = output_path.is_none() && (format == "agent-json" || format == "sarif");
    if !(file_sink || structured_stdout) {
        return;
    }
    if let Some(footer) = footer {
        // `--output -` streams the report body to stdout; the deterministic
        // footer must ride the same stream so pipe consumers never have to
        // scrape stderr for it.
        if output_path == Some("-") {
            println!("{}", JsonlTelemetrySink::render_footer(footer));
        } else {
            eprintln!("{}", JsonlTelemetrySink::render_footer(footer));
        }
    }
}


fn mounted_hooks<'a>(
    cfg: &ResolvedGlobalConfig,
    telemetry: &'a JsonlTelemetrySink,
    languages: &'a [&'a dyn plugin_abi::idl::hooks::LanguagePlugin],
    rules: &'a [&'a dyn plugin_abi::idl::hooks::RulePlugin],
    lifecycle: &'a LifecycleSddPlugin,
    contract_diff: &'a RuleDagPurityPlugin,
) -> HookBundle<'a> {
    let _ = cfg;
    HookBundle {
        languages,
        rules,
        lifecycle: Some(lifecycle),
        telemetry: Some(telemetry),
        sync: Some(&SyncHarnessesPlugin),
        contract_diff: Some(contract_diff),
    }
}
#[allow(clippy::too_many_arguments)]
pub fn run_check_command(
    root: &Path, scope: ExecutionScope, fail_fast: bool, strict: bool, base_ref: Option<String>,
    tokens: bool, prune_baseline: bool, prune_reason: Option<String>, no_sync: bool, frozen: bool,
    all: bool, units_page: u32, cli_format: Option<&str>, output_path: Option<&str>,
    allow_out_of_scope: bool, page: u32, limit: Option<u32>,
) -> ExitCode {
    let (cfg, snap) = match prepare_for_check(root, fail_fast) {
        Ok(pair) => pair,
        Err(err) => return prep_die(err),
    };
    let reader = FsWorkspaceReader;
    let runner = OsDelegateRunner;
    let cst_pool = RayonTreeSitterPool;
    let writer = FsWorkspaceWriter;
    let ports = PipelinePorts::new(&reader, &runner, Some(&cst_pool), Some(&writer), Some(snap.clone()));
    let cache = FsCacheStore::new(root.join(&cfg.platform.cache_dir))
        .with_invalidation_triggers(root, &cfg.platform.invalidation_triggers);
    let scope_hook = ContainmentScopeHook;
    let languages: [&dyn plugin_abi::idl::hooks::LanguagePlugin; 4] =
        [&LangRustPlugin, &LangTypeScriptPlugin, &LangGoPlugin, &LangPythonPlugin];
    let rules: [&dyn plugin_abi::idl::hooks::RulePlugin; 4] =
        [&RuleTopologyPlugin, &RuleDagPurityPlugin, &RuleDagPurityCstPlugin, &CtxBpePlugin];
    let lifecycle = LifecycleSddPlugin;
    let contract_diff = RuleDagPurityPlugin;
    let telemetry = JsonlTelemetrySink::new(root.join(&cfg.telemetry.audit_log));
    let hooks = mounted_hooks(&cfg, &telemetry, &languages, &rules, &lifecycle, &contract_diff);
    let format = format_str(&cfg, cli_format);
    let is_file_sink = output_path.is_some();
    let pagination = &cfg.reporting.pagination;
    let effective_limit = limit
        .unwrap_or(pagination.default_page_size)
        .clamp(1, pagination.max_page_size.max(1));
    let bypass_pagination = (pagination.bypass_for_sarif && format == "sarif")
        || (pagination.bypass_on_file_output && is_file_sink);
    let opts = CheckOptions {
        scope,
        fail_fast,
        strict,
        base_ref,
        page,
        limit: effective_limit,
        tokens,
        all,
        units_page: units_page.max(1),
        bypass_pagination,
        no_sync,
        frozen,
        trace_id: JsonlTelemetrySink::new_trace_id(),
        prune_baseline,
        prune_reason,
        hard_control_locks: cfg.containment.hard_control_locks.clone(),
    };
    match execute_check_full(root, &opts, &ports, &hooks, Some(&scope_hook), Some(&cache)) {
        Ok(mut report) => {
            let resolved = JsonlTelemetrySink::resolve_pagination(
                page,
                limit,
                report.diagnostics_page.total_pages,
                report.diagnostics_page.total_diagnostics,
                &format,
                is_file_sink,
                pagination,
            );
            for warning in &resolved.warnings {
                eprintln!("lasagna: WARN {warning}");
            }
            JsonlTelemetrySink::apply_pagination(&mut report.pagination, &resolved);
            let screen = match &opts.scope {
                ExecutionScope::Global => ScreenId::CheckGlobal,
                _ => ScreenId::CheckScoped,
            };
            let rendered = match JsonlTelemetrySink::render_check_output(
                &report, screen, &format, &cfg.telemetry.sarif_taxonomies,
            ) {
                Ok(text) => text,
                Err(err) => return die(EXIT_FAULT, &format!("report render fault: {err:?}")),
            };
            let strip = output_path.is_some();
            let live_files: Vec<PathBuf> = snap
                .units
                .values()
                .flat_map(|u| u.layers.values().flatten().chain(u.root_files.iter()).cloned())
                .collect();
            let scope_label = scope_label(&opts.scope);
            if let Some(code) = write_report(
                root,
                &cfg,
                cli_format,
                "check",
                &scope_label,
                &hex_trace(opts.trace_id),
                &rendered,
                output_path,
                allow_out_of_scope,
                strip,
                &live_files,
            ) {
                return die(code, "report sink rejected the output target");
            }
            emit_state_footer(&format, output_path, Some(&report.footer));
            ExitCode::from(report.exit_code)
        }
        Err(err) => {
            let code = match err {
                domain_pipeline::flow::run_check::PipelineError::SnapshotFault(msg) => {
                    return die(EXIT_USAGE, &format!("snapshot fault: {msg}"))
                }
                domain_pipeline::flow::run_check::PipelineError::LockTamper(msg) => {
                    return die(6, &format!("hard-lock tamper: {msg}"))
                }
                domain_pipeline::flow::run_check::PipelineError::RepoMapDrift(msg) => {
                    return die(EXIT_TOPOLOGY, &format!("REPO_MAP drift under --strict: {msg}"))
                }
                domain_pipeline::flow::run_check::PipelineError::DelegateFault(msg) => {
                    return die(5, &format!("compiler delegate fault: {msg}"))
                }
                domain_pipeline::flow::run_check::PipelineError::NotImplemented => 7,
            };
            die(code, "pipeline fault")
        }
    }
}
#[allow(clippy::too_many_arguments)]
pub fn run_ctx_command(
    root: &Path, dom: Option<&str>, contracts_all: bool, app: Option<&str>, layer: Option<&str>, tier: &str,
    budget: bool, cursor: Option<&str>, cli_format: Option<&str>, output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    let target = match (dom, app) {
        (Some(_), Some(_)) => {
            return die(EXIT_USAGE, "ctx accepts either a positional <dom> or --app <id>, not both (ARCH §4)")
        }
        (Some(dom), None) => Some(dom.to_string()),
        (None, Some(app)) => Some(app.to_string()),
        (None, None) if contracts_all => None,
        (None, None) => {
            return die(EXIT_USAGE, "ctx requires a positional <dom> (or --app <id> / --contracts-all) target (ARCH §4)")
        }
    };
    let (cfg, snap) = match prepare(root) {
        Ok(pair) => pair,
        Err(err) => return prep_die(err),
    };
    let reader = FsWorkspaceReader;
    let runner = OsDelegateRunner;
    let cst_pool = RayonTreeSitterPool;
    let languages: [&dyn plugin_abi::idl::hooks::LanguagePlugin; 4] =
        [&LangRustPlugin, &LangTypeScriptPlugin, &LangGoPlugin, &LangPythonPlugin];
    let hooks = HookBundle {
        languages: &languages,
        rules: &[],
        lifecycle: None,
        telemetry: None,
        sync: None,
        contract_diff: None,
    };
    let ports = PipelinePorts::new(&reader, &runner, Some(&cst_pool), None, Some(snap.clone()));
    let baseline = match reader.load_baseline(root) {
        Ok(baseline) => baseline,
        Err(err) => return die(EXIT_USAGE, &format!("baseline read fault: {err:?}")),
    };
    let baseline_digest = *blake3::hash(&serde_json::to_vec(&baseline).unwrap_or_default()).as_bytes();
    let modules = match domain_pipeline::flow::stage_dispatch::collect_cst_modules(
        &ports, &hooks, &snap, None, Some(baseline_digest),
    ) {
        Ok((modules, _)) => modules,
        Err(err) => return die(EXIT_USAGE, &format!("module staging fault: {err:?}")),
    };
    let tier = match tier {
        "full" => ContextTier::Full,
        "sigs" => ContextTier::Sigs,
        "used" => ContextTier::Used,
        _ => ContextTier::Auto,
    };
    let layer_kind = layer.and_then(layer_kind_of);
    let contracts: Vec<ContractState> = if contracts_all {
        snap.contracts.values().cloned().collect()
    } else {
        Vec::new()
    };
    let slice = ContextSlice {
        trace_id: JsonlTelemetrySink::new_trace_id(),
        target_domain: target.clone().map(|target| DomainId(target)),
        layer: layer_kind,
        tier,
        budget_only: budget,
        cursor: cursor.map(str::to_string),
        config: cfg.clone(),
        modules,
        contracts,
        root: root.to_path_buf(),
    };
    match CtxBpePlugin.serialize(&slice) {
        Ok(report) => {
            let format = format_str(&cfg, cli_format);
            let payload = ScreenPayload::Ctx(&report);
            let rendered = match JsonlTelemetrySink::render_screen_output(&payload, "lasagna ctx", ScreenId::CtxPack, &format) {
                Ok(text) => text,
                Err(err) => return die(EXIT_FAULT, &format!("ctx render fault: {err:?}")),
            };
            let trace = JsonlTelemetrySink::new_trace_id();
            if let Some(code) = write_report(
                root,
                &cfg,
                cli_format,
                "ctx",
                target.as_deref().unwrap_or("contracts"),
                &hex_trace(trace),
                &rendered,
                output_path,
                allow_out_of_scope,
                output_path.is_some(),
                &[],
            ) {
                return die(code, "report sink rejected the output target");
            }
            ExitCode::from(report.exit_code)
        }
        Err(err) => die(EXIT_FAULT, &format!("ctx-bpe serialize fault: {} ({})", err.message, err.code)),
    }
}
fn graph_of(snap: &WorkspaceSnapshot) -> DomainGraph {
    let mut nodes: Vec<DomainId> = Vec::new();
    let mut edges: Vec<kernel_ir::idl::module_ir::DomainGraphEdge> = Vec::new();
    for unit in snap.units.values() {
        let consumer = DomainId(unit.manifest.id.0.clone());
        nodes.push(consumer.clone());
        for pin in &unit.manifest.depends_on {
            edges.push(kernel_ir::idl::module_ir::DomainGraphEdge {
                from: consumer.clone(),
                to: DomainId(pin.contract_id.0.clone()),
                via_files: Vec::new(),
            });
        }
    }
    DomainGraph { nodes, edges }
}
fn resolve_lifecycle_schema(snap: &mut WorkspaceSnapshot) -> Result<(), String> {
    let lifecycle = LifecycleSddPlugin;
    let cfg_value = serde_json::to_value(&snap.config).map_err(|err| format!("config serialize: {err}"))?;
    let cache = FsCacheStore::new(snap.repo_root.join(&snap.config.platform.cache_dir));
    let mut key_parts: Vec<u8> = Vec::new();
    key_parts.extend_from_slice(snap.config.lifecycle.plugin.as_bytes());
    key_parts.extend_from_slice(snap.config.lifecycle.preset.as_bytes());
    if let Ok(section) = serde_json::to_vec(&snap.config.lifecycle) {
        key_parts.extend_from_slice(&section);
    }
    let key = blake3::hash(&key_parts);
    if let Ok(Some(schema)) = cache.get_lifecycle(key.as_bytes()) {
        snap.lifecycle_schema = schema;
        return Ok(());
    }
    let schema = lifecycle
        .describe(&cfg_value)
        .map_err(|err| err.message)?;
    let _ = cache.put_lifecycle(key.as_bytes(), &schema);
    snap.lifecycle_schema = schema;
    Ok(())
}
fn containment_exit(err: domain_containment::flow::guard_scope::ContainmentError) -> (u8, String) {
    use domain_containment::flow::guard_scope::ContainmentError as E;
    match err {
        E::NotImplemented => (7, "containment adapter not implemented".into()),
        E::HardLockTamper(p) => (6, format!("hard-lock tamper at {}", p.display())),
        E::ScopeViolation(p) => (6, format!("scope violation at {}", p.display())),
        E::LiveSourceOutputTarget(p) => (1, format!("live-source output target {}", p.display())),
        E::InvalidFilenameTemplate(t) => (1, format!("invalid filename template {t}")),
        E::DirtyTreeRequiresForce => (2, "dirty tree requires --force".into()),
        E::GateBlocked(diags) => {
            let first = diags.first().map(|d| d.message.clone()).unwrap_or_default();
            (2, format!("gate blocked: {first}"))
        }
        E::PromoteGateBlocked { blockers, exit_code, .. } => {
            let first = blockers.first().map(|d| d.message.clone()).unwrap_or_default();
            (exit_code, format!("promote gate blocked: {first}"))
        }
        E::PromoteSignatureDenied { reason, .. } => (2, format!("signature denied: {reason}")),
        E::DemoteGateBlocked { blockers, exit_code, .. } => {
            let first = blockers.first().map(|d| d.message.clone()).unwrap_or_default();
            (exit_code, format!("demote gate blocked: {first}"))
        }
        E::DemoteSignatureDenied { reason, .. } => (2, format!("signature denied: {reason}")),
        E::SignatureRequired(reason) => (2, format!("signature required: {reason}")),
        E::SignatureInvalid(reason) => (2, format!("signature invalid: {reason}")),
        E::GitFault(msg) => (7, format!("git fault: {msg}")),
        E::LockBusy => (7, "containment lock busy".into()),
    }
}
#[allow(clippy::too_many_arguments)]
pub fn run_promote_command(
    root: &Path,
    unit_id: Option<&str>,
    phase: Option<&str>,
    wave: Option<&str>,
    dry_run: bool,
    sign: bool,
    sig: Option<&str>,
    cli_format: Option<&str>,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    let started = Instant::now();
    let (cfg, mut snap) = match prepare(root) {
        Ok(pair) => pair,
        Err(err) => return prep_die(err),
    };
    if let Err(err) = resolve_lifecycle_schema(&mut snap) {
        return die(EXIT_LIFECYCLE, &err);
    }
    let Some(phase_raw) = phase else {
        return die(
            EXIT_USAGE,
            "promote requires a target phase (lasagna promote <unit> <phase>|--wave <phase>)",
        );
    };
    let target = PhaseId(phase_raw.to_string());
    let lock_path = root.join(".lasagna/.lock");
    let lifecycle = LifecycleSddPlugin;
    let graph = graph_of(&snap);
    let worktree = GixWorktreeAdapter;
    let signer = SshSignerAdapter;
    let ports = ContainmentPorts::new(&worktree, &signer);
    let telemetry = JsonlTelemetrySink::new(root.join(&cfg.telemetry.audit_log));
    let opts = PromoteOpts {
        wave: wave.map(|w| PhaseId(w.to_string())),
        dry_run,
    };

    enum Transition {
        Done(PromoteOutcome),
        Blocked(Box<TransitionPlan>, Vec<Diagnostic>, u8),
        SignatureDenied(Box<TransitionPlan>, String),
    }

    let result: Result<Transition, domain_containment::flow::guard_scope::ContainmentError> =
        if wave.is_some() {
            let target_rank = lifecycle_phase_rank(&snap, &target).unwrap_or(u32::MAX);
            for unit in snap.units.values() {
                if lifecycle_phase_rank(&snap, &unit.manifest.phase).is_some_and(|rank| rank >= target_rank) {
                    continue;
                }
                if let Err((code, blockers)) = verify_unit_before_promote(root, &cfg, &snap, unit, &target) {
                    return promote_verify_failure(
                        root, &cfg, unit, &target, code, blockers, dry_run, started,
                        cli_format, output_path, allow_out_of_scope,
                    );
                }
            }
            execute_promote_wave(
                root,
                &lock_path,
                &target,
                &opts,
                sign,
                sig.map(Path::new),
                &lifecycle,
                &graph,
                &snap,
                &ports,
                Some(&telemetry),
                None,
            )
            .map(|mut outcomes| match outcomes.pop() {
                Some(outcome) => Transition::Done(outcome),
                None => Transition::Done(PromoteOutcome {
                    plan: bare_promote_plan(UnitId(String::new()), PhaseId("P0".into()), &target),
                    signer: None,
                }),
            })
        } else {
            let Some(unit_raw) = unit_id else {
                return die(EXIT_USAGE, "promote requires <unit> or --wave <phase>");
            };
            let unit = match snap.units.get(&UnitId(unit_raw.to_string())) {
                Some(unit) => unit,
                None => return die(EXIT_USAGE, &format!("unknown unit `{unit_raw}`")),
            };
            if let Err((code, blockers)) = verify_unit_before_promote(root, &cfg, &snap, unit, &target) {
                return promote_verify_failure(
                    root, &cfg, unit, &target, code, blockers, dry_run, started,
                    cli_format, output_path, allow_out_of_scope,
                );
            }
            execute_promote(
                root,
                &lock_path,
                unit,
                &target,
                &opts,
                sign,
                sig.map(Path::new),
                &lifecycle,
                &graph,
                &snap,
                &ports,
                Some(&telemetry),
                None,
            )
            .map(Transition::Done)
        };

    let report = match result {
        Ok(Transition::Done(outcome)) => promote_report(
            &outcome.plan,
            outcome.signer.as_deref(),
            Vec::new(),
            0,
            dry_run,
            started,
        ),
        Ok(Transition::Blocked(plan, blockers, exit_code)) => {
            promote_report(&plan, None, blockers, exit_code, dry_run, started)
        }
        Ok(Transition::SignatureDenied(plan, reason)) => {
            promote_signature_denied(&plan, &reason, &snap, started)
        }
        Err(err) => match err {
            domain_containment::flow::guard_scope::ContainmentError::PromoteGateBlocked {
                plan,
                blockers,
                exit_code,
            } => promote_report(&plan, None, blockers, exit_code, dry_run, started),
            domain_containment::flow::guard_scope::ContainmentError::PromoteSignatureDenied {
                plan,
                reason,
            } => promote_signature_denied(&plan, &reason, &snap, started),
            other => {
                let (code, message) = containment_exit(other);
                return die(code, &message);
            }
        },
    };
    let exit_code = report.exit_code;
    let screen_id = if exit_code == 0 && !dry_run {
        ScreenId::PromoteReceipt
    } else {
        ScreenId::PromotePlan
    };
    emit_screen_report(
        root,
        &cfg,
        ScreenPayload::Promote(&report),
        "lasagna promote",
        screen_id,
        cli_format,
        output_path,
        allow_out_of_scope,
        exit_code,
    )
}

fn bare_promote_plan(unit: UnitId, from_phase: PhaseId, target: &PhaseId) -> TransitionPlan {
    TransitionPlan {
        unit,
        from_phase,
        to_phase: target.clone(),
        approval: kernel_ir::idl::lifecycle::ApprovalPolicy::Auto,
        stages: Vec::new(),
        test_globs: Vec::new(),
        requires_signature: false,
        gate_checks: Vec::new(),
        e2e_passed: 0,
        e2e_total: 0,
        upstream_floor: None,
        allow_fake_fallback: false,
        mutability_shift: None,
        ledger: Vec::new(),
    }
}

#[allow(clippy::too_many_arguments)]
fn promote_verify_failure(
    root: &Path,
    cfg: &ResolvedGlobalConfig,
    unit: &UnitState,
    target: &PhaseId,
    code: u8,
    blockers: Vec<Diagnostic>,
    dry_run: bool,
    started: Instant,
    cli_format: Option<&str>,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    let plan = bare_promote_plan(UnitId(unit.manifest.id.0.clone()), unit.manifest.phase.clone(), target);
    let report = promote_report(&plan, None, blockers, code, dry_run, started);
    let exit_code = report.exit_code;
    emit_screen_report(
        root,
        cfg,
        ScreenPayload::Promote(&report),
        "lasagna promote",
        ScreenId::PromotePlan,
        cli_format,
        output_path,
        allow_out_of_scope,
        exit_code,
    )
}

fn promote_report(
    plan: &TransitionPlan,
    signer: Option<&str>,
    blockers: Vec<Diagnostic>,
    exit_code: u8,
    dry_run: bool,
    started: Instant,
) -> kernel_ir::idl::reports::PromoteReport {
    let healthy = blockers.is_empty() && exit_code == 0;
    let mut next_actions = Vec::new();
    if healthy {
        next_actions.push(next_action("check", &["lasagna", "check"]));
    } else {
        next_actions.push(next_action("ctx", &["lasagna", "ctx", &plan.unit.0]));
        next_actions.push(next_action(
            "check",
            &["lasagna", "check", "--scope", &plan.unit.0],
        ));
    }
    kernel_ir::idl::reports::PromoteReport {
        trace_id: JsonlTelemetrySink::new_trace_id(),
        elapsed_ms: started.elapsed().as_millis() as u64,
        unit: plan.unit.clone(),
        from_phase: plan.from_phase.clone(),
        to_phase: plan.to_phase.clone(),
        dry_run,
        strict: false,
        approval: plan.approval,
        signer: signer.map(str::to_string),
        verifier_label: None,
        e2e_passed: plan.e2e_passed,
        e2e_total: plan.e2e_total,
        upstream_floor: plan.upstream_floor.clone(),
        allow_fake_fallback: plan.allow_fake_fallback,
        test_globs: plan.test_globs.clone(),
        layer_health: if healthy {
            [kernel_ir::idl::telemetry::LayerStatus::Pass; 7]
        } else {
            [kernel_ir::idl::telemetry::LayerStatus::Fail; 7]
        },
        gates: plan.gate_checks.clone(),
        blockers,
        mutability_shift: plan.mutability_shift.clone(),
        ledger: plan.ledger.clone(),
        exit_code,
        next_actions,
    }
}

fn unit_manifest_file(snap: &WorkspaceSnapshot, unit: &UnitId) -> PathBuf {
    snap.units
        .get(unit)
        .map(|state| state.root_dir.join("manifest.yaml"))
        .unwrap_or_else(|| PathBuf::from(format!("domains/{}/manifest.yaml", unit.0)))
}

fn promote_signature_denied(
    plan: &TransitionPlan,
    reason: &str,
    snap: &WorkspaceSnapshot,
    started: Instant,
) -> kernel_ir::idl::reports::PromoteReport {
    let blocker = Diagnostic {
        rule_id: "MISSING_CRYPTO_SIGNATURE".to_string(),
        severity: kernel_ir::idl::telemetry::Severity::Error,
        domain: None,
        file: unit_manifest_file(snap, &plan.unit),
        span: Some(kernel_ir::idl::module_ir::LineColSpan {
            start_line: 1,
            start_col: 1,
            end_line: 1,
            end_col: 1,
        }),
        message: reason.to_string(),
        agent_fix_hint: format!(
            "Pass `--sign` (FIDO2/SSH key) or `--sig <path>` matching `.lasagna/allowed_signers`."
        ),
        exit_code: 2,
        pipeline_layer: kernel_ir::idl::telemetry::PipelineLayer::L6,
        unit: Some(plan.unit.0.clone()),
        phase: Some(plan.from_phase.clone()),
        symbol: None,
        snippet: None,
        actions: Vec::new(),
    };
    let mut report = promote_report(plan, None, vec![blocker], 2, false, started);
    report.next_actions = vec![next_action(
        "promote",
        &[
            "lasagna",
            "promote",
            &plan.unit.0,
            &plan.to_phase.0,
            "--sign",
        ],
    )];
    report
}

fn next_action(id: &str, argv: &[&str]) -> kernel_ir::idl::telemetry::AgentAction {
    kernel_ir::idl::telemetry::AgentAction {
        id: id.to_string(),
        kind: kernel_ir::idl::telemetry::AgentActionKind::Inspect,
        label: None,
        safe_auto: true,
        requires_approval: None,
        argv: argv.iter().map(|s| s.to_string()).collect(),
        mcp: None,
    }
}

fn emit_screen_report(
    root: &Path,
    cfg: &ResolvedGlobalConfig,
    payload: ScreenPayload<'_>,
    command: &str,
    screen_id: ScreenId,
    cli_format: Option<&str>,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
    exit_code: u8,
) -> ExitCode {
    let format = format_str(cfg, cli_format);
    let rendered =
        match JsonlTelemetrySink::render_screen_output(&payload, command, screen_id, &format) {
            Ok(text) => text,
            Err(err) => return die(EXIT_FAULT, &format!("render fault: {err:?}")),
        };
    let trace = JsonlTelemetrySink::new_trace_id();
    if let Some(code) = write_report(
        root,
        cfg,
        cli_format,
        command,
        "-",
        &hex_trace(trace),
        &rendered,
        output_path,
        allow_out_of_scope,
        output_path.is_some(),
        &[],
    ) {
        return die(code, "report sink rejected the output target");
    }
    ExitCode::from(exit_code)
}

fn verify_fault_blocker(message: String) -> Diagnostic {
    Diagnostic {
        rule_id: "PROMOTE_VERIFY_FAULT".to_string(),
        severity: kernel_ir::idl::telemetry::Severity::Error,
        domain: None,
        file: PathBuf::new(),
        span: None,
        message,
        agent_fix_hint: "re-run `lasagna check` and inspect the pipeline fault before promoting".to_string(),
        exit_code: EXIT_FAULT,
        pipeline_layer: kernel_ir::idl::telemetry::PipelineLayer::L6,
        unit: None,
        phase: None,
        symbol: None,
        snippet: None,
        actions: Vec::new(),
    }
}
fn current_complete_blocker(unit: &UnitState, target: &PhaseId, errors: usize) -> Diagnostic {
    Diagnostic {
        rule_id: "PROMOTE_REQUIRES_CURRENT_COMPLETE".to_string(),
        severity: kernel_ir::idl::telemetry::Severity::Error,
        domain: Some(unit.manifest.id.clone()),
        file: unit.root_dir.join("manifest.yaml"),
        span: Some(kernel_ir::idl::module_ir::LineColSpan {
            start_line: 1,
            start_col: 1,
            end_line: 1,
            end_col: 1,
        }),
        message: format!(
            "unit `{}` must complete phase {} before entering {} ({} blocking error(s))",
            unit.manifest.id.0,
            unit.manifest.phase.0,
            target.0,
            errors
        ),
        agent_fix_hint: "run `lasagna check --scope <unit>` and fix every error before promoting".to_string(),
        exit_code: EXIT_LIFECYCLE,
        pipeline_layer: kernel_ir::idl::telemetry::PipelineLayer::L6,
        unit: Some(unit.manifest.id.0.clone()),
        phase: Some(unit.manifest.phase.clone()),
        symbol: None,
        snippet: None,
        actions: Vec::new(),
    }
}
fn lifecycle_phase_rank(snap: &WorkspaceSnapshot, id: &PhaseId) -> Option<u32> {
    snap.lifecycle_schema.phases.iter().find(|p| &p.id == id).map(|p| p.rank)
}
fn verify_unit_before_promote(
    root: &Path,
    cfg: &ResolvedGlobalConfig,
    snap: &WorkspaceSnapshot,
    unit: &UnitState,
    target: &PhaseId,
) -> Result<(), (u8, Vec<Diagnostic>)> {
    let reader = FsWorkspaceReader;
    let runner = OsDelegateRunner;
    let cst_pool = RayonTreeSitterPool;
    let ports = PipelinePorts::new(&reader, &runner, Some(&cst_pool), None, Some(snap.clone()));
    let cache = FsCacheStore::new(root.join(&cfg.platform.cache_dir))
        .with_invalidation_triggers(root, &cfg.platform.invalidation_triggers);
    let scope_hook = ContainmentScopeHook;
    let languages: [&dyn plugin_abi::idl::hooks::LanguagePlugin; 4] =
        [&LangRustPlugin, &LangTypeScriptPlugin, &LangGoPlugin, &LangPythonPlugin];
    let rules: [&dyn plugin_abi::idl::hooks::RulePlugin; 4] =
        [&RuleTopologyPlugin, &RuleDagPurityPlugin, &RuleDagPurityCstPlugin, &CtxBpePlugin];
    let lifecycle = LifecycleSddPlugin;
    let contract_diff = RuleDagPurityPlugin;
    let telemetry = JsonlTelemetrySink::new(root.join(&cfg.telemetry.audit_log));
    let hooks = mounted_hooks(&cfg, &telemetry, &languages, &rules, &lifecycle, &contract_diff);
    let opts = CheckOptions {
        scope: ExecutionScope::Domain { target: unit.manifest.id.0.clone() },
        fail_fast: true,
        strict: false,
        base_ref: None,
        page: 1,
        limit: cfg.reporting.pagination.default_page_size,
        tokens: false,
        all: true,
        units_page: 1,
        bypass_pagination: false,
        no_sync: true,
        frozen: false,
        trace_id: JsonlTelemetrySink::new_trace_id(),
        prune_baseline: false,
        prune_reason: None,
        hard_control_locks: cfg.containment.hard_control_locks.clone(),
    };
    let mut blockers: Vec<Diagnostic> = Vec::new();
    let mut exit_code: Option<u8> = None;
    match execute_check_full(root, &opts, &ports, &hooks, Some(&scope_hook), Some(&cache)) {
        Ok(report) if report.exit_code == 0 => {}
        Ok(report) => {
            for diag in &report.diagnostics_page.items {
                if diag.severity == kernel_ir::idl::telemetry::Severity::Error {
                    blockers.push(diag.clone());
                }
            }
            if !blockers.is_empty() {
                exit_code = Some(report.exit_code);
            }
        }
        Err(err) => {
            return Err((
                EXIT_FAULT,
                vec![verify_fault_blocker(format!("promote verification fault: {err:?}"))],
            ))
        }
    }
    let modules = match domain_pipeline::flow::stage_dispatch::collect_cst_modules(
        &ports,
        &hooks,
        snap,
        Some(&cache),
        None,
    ) {
        Ok((modules, _)) => modules,
        Err(err) => {
            return Err((
                EXIT_FAULT,
                vec![verify_fault_blocker(format!("target-phase module staging fault: {err:?}"))],
            ))
        }
    };
    let graph = graph_of(snap);
    let input = plugin_abi::idl::hooks::LifecycleEvalInput {
        unit,
        modules: &modules,
        graph: &graph,
        snapshot: snap,
    };
    for diag in lifecycle.evaluate_target_phase_entry(&input, target) {
        if diag.severity == kernel_ir::idl::telemetry::Severity::Error {
            exit_code = exit_code.or(Some(diag.exit_code));
            blockers.push(diag);
        }
    }
    if blockers.is_empty() {
        return Ok(());
    }
    let mut report_blockers = vec![current_complete_blocker(unit, target, blockers.len())];
    report_blockers.append(&mut blockers);
    Err((exit_code.unwrap_or(EXIT_LIFECYCLE), report_blockers))
}

#[allow(clippy::too_many_arguments)]
pub fn run_demote_command(
    root: &Path,
    unit_id: &str,
    phase: &str,
    reason: &str,
    restore: bool,
    soft: bool,
    cascade: bool,
    forced: bool,
    sign: bool,
    sig: Option<&str>,
    cli_format: Option<&str>,
    output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    let started = Instant::now();
    let (cfg, mut snap) = match prepare(root) {
        Ok(pair) => pair,
        Err(err) => return prep_die(err),
    };
    if let Err(err) = resolve_lifecycle_schema(&mut snap) {
        return die(EXIT_LIFECYCLE, &err);
    }
    let target = PhaseId(phase.to_string());
    let lock_path = root.join(".lasagna/.lock");
    let lifecycle = LifecycleSddPlugin;
    let graph = graph_of(&snap);
    let worktree = GixWorktreeAdapter;
    let signer = SshSignerAdapter;
    let ports = ContainmentPorts::new(&worktree, &signer);
    let telemetry = JsonlTelemetrySink::new(root.join(&cfg.telemetry.audit_log));
    let opts = DemoteOpts {
        mode: if restore {
            DemoteMode::Restore
        } else {
            DemoteMode::Soft { cascade: cascade || !soft }
        },
        reason: reason.to_string(),
        forced,
    };
    let unit = match snap.units.get(&UnitId(unit_id.to_string())) {
        Some(unit) => unit,
        None => return die(EXIT_USAGE, &format!("unknown unit `{unit_id}`")),
    };
    let result = execute_demote(
        root,
        &lock_path,
        unit,
        &target,
        &opts,
        sign,
        sig.map(Path::new),
        &lifecycle,
        &graph,
        &snap,
        &ports,
        Some(&telemetry),
        None,
    );
    let report = match result {
        Ok(plan) => demote_report(&plan, Vec::new(), 0, soft, cascade, reason, started),
        Err(err) => match err {
            domain_containment::flow::guard_scope::ContainmentError::DemoteGateBlocked {
                plan,
                blockers,
                exit_code,
            } => demote_report(&plan, blockers, exit_code, soft, cascade, reason, started),
            domain_containment::flow::guard_scope::ContainmentError::DemoteSignatureDenied {
                plan,
                reason: why,
            } => demote_signature_denied(&plan, &why, &snap, soft, cascade, reason, started),
            other => {
                let (code, message) = containment_exit(other);
                return die(code, &message);
            }
        },
    };
    let exit_code = report.exit_code;
    emit_screen_report(
        root,
        &cfg,
        ScreenPayload::Demote(&report),
        "lasagna demote",
        ScreenId::DemotePlan,
        cli_format,
        output_path,
        allow_out_of_scope,
        exit_code,
    )
}

fn demote_report(
    plan: &DemotionPlan,
    blockers: Vec<Diagnostic>,
    exit_code: u8,
    soft: bool,
    cascade: bool,
    reason: &str,
    started: Instant,
) -> kernel_ir::idl::reports::DemoteReport {
    let mut next_actions = Vec::new();
    if exit_code == 0 {
        next_actions.push(next_action(
            "check",
            &["lasagna", "check", "--scope", &plan.unit.0],
        ));
    } else {
        let mut argv = vec![
            "lasagna".to_string(),
            "demote".to_string(),
            plan.unit.0.clone(),
            plan.to_phase.0.clone(),
        ];
        if soft {
            argv.push("--soft".to_string());
        }
        if cascade {
            argv.push("--cascade".to_string());
        }
        argv.push("--reason".to_string());
        argv.push(reason.to_string());
        argv.push("--sign".to_string());
        next_actions.push(kernel_ir::idl::telemetry::AgentAction {
            id: "demote".to_string(),
            kind: kernel_ir::idl::telemetry::AgentActionKind::Demote,
            label: None,
            safe_auto: false,
            requires_approval: None,
            argv,
            mcp: None,
        });
    }
    kernel_ir::idl::reports::DemoteReport {
        trace_id: JsonlTelemetrySink::new_trace_id(),
        elapsed_ms: started.elapsed().as_millis() as u64,
        unit: plan.unit.clone(),
        from_phase: plan.from_phase.clone(),
        to_phase: plan.to_phase.clone(),
        soft,
        cascade,
        denied: exit_code != 0,
        approval_label: plan.approval_label.clone(),
        impact_rows: plan.impact_rows.clone(),
        blockers,
        reason: reason.to_string(),
        pre_restore_diff_hash: plan.pre_restore_diff_hash.clone(),
        exit_code,
        next_actions,
    }
}

fn demote_signature_denied(
    plan: &DemotionPlan,
    why: &str,
    snap: &WorkspaceSnapshot,
    soft: bool,
    cascade: bool,
    reason: &str,
    started: Instant,
) -> kernel_ir::idl::reports::DemoteReport {
    let blocker = Diagnostic {
        rule_id: "MISSING_CRYPTO_SIGNATURE".to_string(),
        severity: kernel_ir::idl::telemetry::Severity::Error,
        domain: None,
        file: unit_manifest_file(snap, &plan.unit),
        span: Some(kernel_ir::idl::module_ir::LineColSpan {
            start_line: 1,
            start_col: 1,
            end_line: 1,
            end_col: 1,
        }),
        message: why.to_string(),
        agent_fix_hint: "Re-run with `--sign` matching `.lasagna/allowed_signers`.".to_string(),
        exit_code: 2,
        pipeline_layer: kernel_ir::idl::telemetry::PipelineLayer::L6,
        unit: Some(plan.unit.0.clone()),
        phase: Some(plan.from_phase.clone()),
        symbol: None,
        snippet: None,
        actions: Vec::new(),
    };
    demote_report(plan, vec![blocker], 2, soft, cascade, reason, started)
}



#[allow(clippy::too_many_arguments)]
pub fn run_sweep_command(
    root: &Path, scope: ExecutionScope, restore: Option<&str>, force: bool, reason: Option<&str>,
    cli_format: Option<&str>, output_path: Option<&str>, allow_out_of_scope: bool,
) -> ExitCode {
    let (cfg, _snap) = match prepare(root) {
        Ok(pair) => pair,
        Err(err) => return prep_die(err),
    };
    let lock_path = root.join(".lasagna/.lock");
    let quarantine_dir = root.join(&cfg.containment.sweep.quarantine_dir);
    let worktree = GixWorktreeAdapter;
    let signer = SshSignerAdapter;
    let ports = ContainmentPorts::new(&worktree, &signer);
    let telemetry = JsonlTelemetrySink::new(root.join(&cfg.telemetry.audit_log));
    let patterns = cfg.containment.sweep.auto_purge_patterns.clone();
    let legacy_paths: Vec<PathBuf> = cfg.topology.legacy_paths.iter().map(PathBuf::from).collect();
    let hard_locks = cfg.containment.hard_control_locks.clone();
    let unit_specs = domain_pipeline::flow::stage_dispatch::unit_specs_of(&_snap);
    match domain_containment::flow::guard_scope::run_sweep_report(
        root,
        &lock_path,
        &quarantine_dir,
        &scope,
        &patterns,
        &legacy_paths,
        &hard_locks,
        &unit_specs,
        restore,
        JsonlTelemetrySink::new_trace_id(),
        &ports,
        force,
        reason,
        Some(&telemetry),
    ) {
        Ok(report) => {
            let format = format_str(&cfg, cli_format);
            let payload = ScreenPayload::Sweep(&report);
            let rendered = match JsonlTelemetrySink::render_screen_output(&payload, "lasagna sweep", ScreenId::SweepReceipt, &format) {
                Ok(text) => text,
                Err(err) => return die(EXIT_FAULT, &format!("sweep render fault: {err:?}")),
            };
            let trace = JsonlTelemetrySink::new_trace_id();
            if let Some(code) = write_report(
                root,
                &cfg,
                cli_format,
                "sweep",
                &scope_label(&scope),
                &hex_trace(trace),
                &rendered,
                output_path,
                allow_out_of_scope,
                output_path.is_some(),
                &[],
            ) {
                return die(code, "report sink rejected the output target");
            }
            ExitCode::from(report.exit_code)
        }
        Err(err) => {
            let (code, message) = containment_exit(err);
            die(code, &message)
        }
    }
}

fn scope_label(scope: &ExecutionScope) -> String {
    match scope {
        ExecutionScope::Global => "global".into(),
        ExecutionScope::Domain { target } => target.clone(),
        ExecutionScope::App { target } => format!("app:{target}"),
        ExecutionScope::Wave { target } => format!("wave:{target}"),
    }
}



pub fn run_plugin_command(
    root: &Path, args: &[String], cli_format: Option<&str>, output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    let (cfg, _snap) = match prepare(root) {
        Ok(pair) => pair,
        Err(err) => return prep_die(err),
    };
    let verb = args.first().map(String::as_str).unwrap_or("list");
    let store = FsRegistryStore;
    let fetcher = OfflineBlockedFetcher;
    let ports = RegistryPorts::new(&store, Some(&fetcher));
    let lockfile_path = root.join(&cfg.plugins.lockfile);
    let download_dir = root.join(&cfg.plugins.remote.download_dir);
    let lock = match domain_plugin_registry::flow::discover::read_lockfile_manifest(&ports, &lockfile_path) {
        Ok(lock) => lock,
        Err(err) => return die(EXIT_FAULT, &format!("lockfile read fault: {err:?}")),
    };
    match verb {
        "list" | "doctor" => {
            match doctor_locked_plugins(
                &lockfile_path,
                KERNEL_ABI_VERSION,
                "pin plugin sources and re-run lasagna plugin doctor",
                JsonlTelemetrySink::new_trace_id(),
                &ports,
            ) {
                Ok(report) => {
                    let format = format_str(&cfg, cli_format);
                    let payload = ScreenPayload::PluginDoctor(&report);
                    let rendered = match JsonlTelemetrySink::render_screen_output(
                        &payload, "lasagna plugin", ScreenId::PluginListDoctor, &format,
                    ) {
                        Ok(text) => text,
                        Err(err) => return die(EXIT_FAULT, &format!("plugin render fault: {err:?}")),
                    };
                    let trace = JsonlTelemetrySink::new_trace_id();
                    if let Some(code) = write_report(
                        root,
                        &cfg,
                        cli_format,
                        "plugin",
                        "list",
                        &hex_trace(trace),
                        &rendered,
                        output_path,
                        allow_out_of_scope,
                        output_path.is_some(),
                        &[],
                    ) {
                        return die(code, "report sink rejected the output target");
                    }
                    ExitCode::from(report.exit_code)
                }
                Err(err) => die(EXIT_FAULT, &format!("plugin doctor fault: {err:?}")),
            }
        }
        "add" | "update" | "remove" => die(
            EXIT_FAULT,
            "plugin add/update/remove require network egress; offline runtime refuses (plugins.remote.enforce_offline_runtime)",
        ),
        "fetch" => {
            let uris = match domain_plugin_registry::flow::fetch::resolve_locked_fetch_uris(&lock) {
                Ok(uris) => uris,
                Err(err) => return die(EXIT_FAULT, &format!("lockfile uri fault: {err:?}")),
            };
            match domain_plugin_registry::flow::fetch::fetch_locked_batch(
                &lockfile_path,
                &download_dir,
                cfg.plugins.remote.enforce_offline_runtime,
                &uris,
                &ports,
            ) {
                Ok(_) => {
                    eprintln!("lasagna: plugin fetch completed; re-run lasagna plugin doctor");
                    ExitCode::SUCCESS
                }
                Err(domain_plugin_registry::flow::discover::RegistryError::OfflineNetworkForbidden) => {
                    die(EXIT_FAULT, "plugin fetch requires network egress; offline runtime refuses (plugins.remote.enforce_offline_runtime)")
                }
                Err(err) => die(EXIT_FAULT, &format!("plugin fetch fault: {err:?}")),
            }
        }
        other => die(EXIT_USAGE, &format!("unknown plugin subcommand `{other}` (list|doctor|add|fetch|update|remove)")),
    }
}
pub fn run_external_command(
    root: &Path,
    args: &[String],
    scope: ExecutionScope,
    output_path: Option<&str>,
) -> ExitCode {
    let Some(verb) = args.first() else {
        return die(EXIT_USAGE, "external command requires a verb");
    };
    let (cfg, _snap) = match prepare(root) {
        Ok(pair) => pair,
        Err(err) => return prep_die(err),
    };
    let _ = &cfg;
    let Some(spec) = builtin_command_specs()
        .into_iter()
        .find(|spec| spec.name == *verb)
    else {
        return die(EXIT_USAGE, &format!("unknown command `{verb}`; run `lasagna plugin list`"));
    };
    if output_path.is_some() && !spec.supports_report {
        return die(
            EXIT_USAGE,
            &format!("command `{verb}` does not opt into --output (supports_report: false)"),
        );
    }
    if !matches!(scope, ExecutionScope::Global) && !spec.supports_scope {
        return die(
            EXIT_USAGE,
            &format!("command `{verb}` does not opt into --scope (supports_scope: false)"),
        );
    }
    dispatch_builtin_command(&spec, root, args, &scope, output_path)
}
fn builtin_command_specs() -> Vec<plugin_abi::idl::hooks::CommandSpec> {
    Vec::new()
}
fn dispatch_builtin_command(
    spec: &plugin_abi::idl::hooks::CommandSpec,
    _root: &Path,
    _args: &[String],
    _scope: &ExecutionScope,
    _output_path: Option<&str>,
) -> ExitCode {
    p2_refusal(&spec.plugin_id, &spec.name)
}
fn p2_refusal(plugin: &str, command: &str) -> ExitCode {
    die(
        EXIT_FAULT,
        &format!(
            "`{command}` is backed by {plugin}, which is still P2 (todo!() cores); \
             promote {plugin} to P3 before mounting it (ARCH §10.3 boot order)"
        ),
    )
}
#[allow(clippy::too_many_arguments)]
pub fn run_init_command(
    _root: &Path, _args: &[String], _yes: bool, _is_tty: bool, _cli_format: Option<&str>,
    _output_path: Option<&str>, _allow_out_of_scope: bool,
) -> ExitCode {
    p2_refusal("plugins/cmd-scaffolder", "lasagna init")
}
pub fn run_scaffold_command(
    _root: &Path, _args: &[String], _cli_format: Option<&str>, _output_path: Option<&str>,
    _allow_out_of_scope: bool,
) -> ExitCode {
    p2_refusal("plugins/cmd-scaffolder", "lasagna scaffold")
}
pub fn run_domain_command(
    _root: &Path, _args: &[String], _cli_format: Option<&str>, _output_path: Option<&str>,
    _allow_out_of_scope: bool,
) -> ExitCode {
    p2_refusal("plugins/cmd-scaffolder", "lasagna domain")
}
pub fn run_preset_command(
    _root: &Path, _args: &[String], _cli_format: Option<&str>, _output_path: Option<&str>,
    _allow_out_of_scope: bool,
) -> ExitCode {
    p2_refusal("plugins/lifecycle-sdd preset + plugins/cmd-scaffolder", "lasagna preset")
}
pub fn run_contract_command(
    root: &Path, args: &[String], cli_format: Option<&str>, output_path: Option<&str>,
    allow_out_of_scope: bool,
) -> ExitCode {
    let (cfg, snap) = match prepare(root) {
        Ok(pair) => pair,
        Err(err) => return prep_die(err),
    };
    let verb = args.first().map(String::as_str).unwrap_or("diff");
    match verb {
        "codegen" => {
            let Some(id) = args.get(1) else {
                return die(EXIT_USAGE, "codegen requires a contract id (`lasagna contract codegen <id> [--strict]`)");
            };
            let strict = args.iter().any(|arg| arg == "--strict");
            let unit_dir = format!("contracts/{id}");
            let idl_dir = root.join(&unit_dir).join("idl");
            let Some(idl_path) = std::fs::read_dir(&idl_dir)
                .ok()
                .and_then(|entries| {
                    entries
                        .flatten()
                        .map(|entry| entry.path())
                        .find(|path| {
                            path.extension()
                                .and_then(|ext| ext.to_str())
                                .is_some_and(|ext| matches!(ext, "proto" | "yaml" | "yml" | "json"))
                        })
                })
            else {
                return die(EXIT_USAGE, &format!("no supported IDL found under {}", idl_dir.display()));
            };
            let out_dir = root.join(".lasagna").join("tmp").join("codegen").join(id);
            let report = match CodegenIdlPlugin.compile_idl(&idl_path, &out_dir, strict) {
                Ok(report) => report,
                Err(err) => return die(EXIT_FAULT, &format!("codegen fault: {} ({})", err.message, err.code)),
            };
            let format = format_str(&cfg, cli_format);
            let payload = ScreenPayload::Codegen(&report);
            let rendered = match JsonlTelemetrySink::render_screen_output(
                &payload, "lasagna contract", ScreenId::ContractCodegenReport, &format,
            ) {
                Ok(text) => text,
                Err(err) => return die(EXIT_FAULT, &format!("codegen render fault: {err:?}")),
            };
            let trace = JsonlTelemetrySink::new_trace_id();
            if let Some(code) = write_report(
                root,
                &cfg,
                cli_format,
                "contract",
                "codegen",
                &hex_trace(trace),
                &rendered,
                output_path,
                allow_out_of_scope,
                output_path.is_some(),
                &[],
            ) {
                return die(code, "report sink rejected the output target");
            }
            ExitCode::from(report.exit_code)
        }
        "diff" => {
            let base_ref = args.get(1).cloned().unwrap_or_else(|| "HEAD".into());
            let target = args.get(2).cloned();
            let report = RuleDagPurityPlugin.diff_contracts(
                &base_ref,
                target.as_deref(),
                false,
                &snap,
            );
            let format = format_str(&cfg, cli_format);
            let payload = ScreenPayload::ContractDiff(&report);
            let rendered = match JsonlTelemetrySink::render_screen_output(
                &payload, "lasagna contract", ScreenId::ContractDiffReport, &format,
            ) {
                Ok(text) => text,
                Err(err) => return die(EXIT_FAULT, &format!("contract render fault: {err:?}")),
            };
            let trace = JsonlTelemetrySink::new_trace_id();
            if let Some(code) = write_report(
                root,
                &cfg,
                cli_format,
                "contract",
                "diff",
                &hex_trace(trace),
                &rendered,
                output_path,
                allow_out_of_scope,
                output_path.is_some(),
                &[],
            ) {
                return die(code, "report sink rejected the output target");
            }
            ExitCode::from(report.exit_code)
        }
        "pin" => die(EXIT_LIFECYCLE, "contract pin requires the promote flow with signed approval"),
        other => die(EXIT_USAGE, &format!("unknown contract subcommand `{other}` (diff|pin)")),
    }
}
pub fn run_mcp_command(_stdio: bool, _sse: Option<&str>) -> ExitCode {
    p2_refusal("apps/mcp-server", "lasagna mcp")
}
