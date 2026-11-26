// lasagna-ignore: ctx-bpe/token-budget (reason: stage planning; split scope/graph/phase helpers at P4, until: P4, approved_by: p3-boot-slice)
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use kernel_ir::idl::lifecycle::{
    ApprovalPolicy, CiPhasePlan, ConfiguredRule, MountPolicy, PhaseId, PhaseSpec, QuarantineSpec,
};
use kernel_ir::idl::module_ir::{DomainGraph, DomainGraphEdge, ImportEdge, ParsedModule};
use kernel_ir::idl::reports::ContractDiffReport;
use kernel_ir::idl::telemetry::{
    Diagnostic, ExecutionScope, PipelineLayer, Severity, UnitScopeSpec,
};
use kernel_ir::idl::workspace::{
    ContractId, DomainId, LayerKind, UnitId, UnitState, WorkspaceSnapshot,
};
fn repo_relative<'a>(root: &Path, path: &'a Path) -> &'a Path {
    path.strip_prefix(root).unwrap_or(path)
}
const EXTERNAL_ROOT_MAX_DEPTH: usize = 8;
const EXTERNAL_ROOT_MAX_FILES: usize = 4096;
pub(crate) fn resolved_external_root(snap: &WorkspaceSnapshot, root: &Path) -> PathBuf {
    if root.is_absolute() || snap.repo_root.as_os_str().is_empty() {
        root.to_path_buf()
    } else {
        snap.repo_root.join(root)
    }
}
pub(crate) fn collect_root_files(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > EXTERNAL_ROOT_MAX_DEPTH || out.len() >= EXTERNAL_ROOT_MAX_FILES {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut children: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .collect();
    children.sort();
    for child in children {
        if out.len() >= EXTERNAL_ROOT_MAX_FILES {
            break;
        }
        let name = child.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        if name == ".git" {
            continue;
        }
        match std::fs::symlink_metadata(&child) {
            Ok(meta) if meta.is_dir() => collect_root_files(&child, depth + 1, out),
            Ok(meta) if meta.is_file() => out.push(child),
            _ => {}
        }
    }
}
pub(crate) fn external_root_files(snap: &WorkspaceSnapshot) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for root in snap.external_roots.values() {
        collect_root_files(&resolved_external_root(snap, root), 0, &mut out);
    }
    out.sort();
    out.dedup();
    out
}
pub(crate) fn extra_production_root_files(snap: &WorkspaceSnapshot) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for pattern in &snap.config.reachability.extra_production_roots {
        let prefix = pattern.trim_end_matches("/**").trim_end_matches('/');
        if prefix.is_empty() {
            continue;
        }
        collect_root_files(&resolved_external_root(snap, Path::new(prefix)), 0, &mut out);
    }
    out.sort();
    out.dedup();
    out
}
pub(crate) fn unit_of_path<'a>(
    snap: &'a WorkspaceSnapshot,
    path: &Path,
) -> Option<(&'a UnitId, &'a UnitState)> {
    let file = repo_relative(&snap.repo_root, path);
    let mut best: Option<(&'a UnitId, &'a UnitState, usize)> = None;
    for (uid, unit) in &snap.units {
        let unit_root = repo_relative(&snap.repo_root, &unit.root_dir);
        if unit_root.as_os_str().is_empty() {
            continue;
        }
        if file.starts_with(unit_root) {
            let depth = unit_root.components().count();
            let better = best
                .as_ref()
                .is_none_or(|(_, _, best_depth)| depth > *best_depth);
            if better {
                best = Some((uid, unit, depth));
            }
        }
    }
    best.map(|(uid, unit, _)| (uid, unit))
}
pub(crate) fn layer_of_segment(segment: &str) -> Option<LayerKind> {
    match segment {
        "flow" => Some(LayerKind::Flow),
        "core" => Some(LayerKind::Core),
        "ports" => Some(LayerKind::Ports),
        "adapters" => Some(LayerKind::Adapters),
        "assets" => Some(LayerKind::Assets),
        "tests" => Some(LayerKind::Tests),
        "idl" => Some(LayerKind::Idl),
        "gen" => Some(LayerKind::Gen),
        "routes" => Some(LayerKind::Routes),
        "workers" => Some(LayerKind::Workers),
        "wiring" => Some(LayerKind::Wiring),
        "components" => Some(LayerKind::Components),
        "hooks" => Some(LayerKind::Hooks),
        "manifests" => Some(LayerKind::Manifests),
        "charts" => Some(LayerKind::Charts),
        _ => None,
    }
}
pub(crate) fn path_segments(path: &Path) -> Vec<String> {
    path.to_string_lossy()
        .replace('\\', "/")
        .split('/')
        .filter(|segment| !segment.is_empty())
        .map(str::to_string)
        .collect()
}
pub(crate) fn layer_of_file_in_unit(unit: &UnitState, file: &Path) -> Option<LayerKind> {
    let file_str = file.to_str()?;
    let root_str = unit.root_dir.to_str()?;
    let file_normalized = file_str.replace('\\', "/");
    let root_normalized = root_str.replace('\\', "/");
    let file_segments: Vec<&str> = file_normalized
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect();
    let root_segments: Vec<&str> = root_normalized
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect();
    if root_segments.is_empty() || file_segments.len() <= root_segments.len() {
        return None;
    }
    for offset in 0..=file_segments.len() - root_segments.len() {
        if file_segments[offset..offset + root_segments.len()] == root_segments[..] {
            return layer_of_segment(file_segments[offset + root_segments.len()]);
        }
    }
    None
}
pub(crate) fn phase_rank(phase: &PhaseId) -> Option<u32> {
    phase.rank().map(u32::from)
}
pub(crate) fn layer_segment(layer: LayerKind) -> &'static str {
    match layer {
        LayerKind::Flow => "flow",
        LayerKind::Core => "core",
        LayerKind::Ports => "ports",
        LayerKind::Adapters => "adapters",
        LayerKind::Assets => "assets",
        LayerKind::Tests => "tests",
        LayerKind::Idl => "idl",
        LayerKind::Gen => "gen",
        LayerKind::Routes => "routes",
        LayerKind::Workers => "workers",
        LayerKind::Wiring => "wiring",
        LayerKind::Components => "components",
        LayerKind::Hooks => "hooks",
        LayerKind::Manifests => "manifests",
        LayerKind::Charts => "charts",
    }
}
fn diagnostic(
    rule_id: &str,
    severity: Severity,
    exit_code: u8,
    layer: PipelineLayer,
    file: PathBuf,
    message: String,
    hint: &str,
) -> Diagnostic {
    Diagnostic {
        rule_id: rule_id.to_string(),
        severity,
        domain: None,
        file,
        span: None,
        message,
        agent_fix_hint: hint.to_string(),
        exit_code,
        pipeline_layer: layer,
        unit: None,
        phase: None,
        symbol: None,
        snippet: None,
        actions: Vec::new(),
    }
}
pub fn compute_affected_units(snap: &WorkspaceSnapshot, dirty: &[String]) -> Vec<String> {
    let mut dependents: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (uid, unit) in &snap.units {
        let dependent = uid.0.clone();
        let mut pins: Vec<&ContractId> = unit
            .manifest
            .depends_on
            .iter()
            .map(|pin| &pin.contract_id)
            .collect();
        if let Some(implements) = &unit.manifest.implements {
            pins.push(implements);
        }
        for contract_id in pins {
            if let Some(contract) = snap.contracts.get(contract_id) {
                dependents
                    .entry(contract.owner_domain.0.clone())
                    .or_default()
                    .push(dependent.clone());
            }
        }
    }
    let mut affected: BTreeSet<String> = BTreeSet::new();
    for dirty_path in dirty {
        let path = Path::new(dirty_path);
        for (uid, unit) in &snap.units {
            let file = repo_relative(&snap.repo_root, path);
            let unit_root = repo_relative(&snap.repo_root, &unit.root_dir);
            let owned = !unit_root.as_os_str().is_empty() && file.starts_with(unit_root);
            if owned {
                affected.insert(uid.0.clone());
            }
        }
        for (alias, root) in &snap.external_roots {
            let resolved = resolved_external_root(snap, root);
            if resolved.as_os_str().is_empty() || !path.starts_with(&resolved) {
                continue;
            }
            for contract in snap.contracts.values() {
                if contract.external_root.as_deref() != Some(alias.as_str()) {
                    continue;
                }
                let owner_id = UnitId(contract.owner_domain.0.clone());
                if snap.units.contains_key(&owner_id) {
                    affected.insert(owner_id.0);
                }
            }
        }
    }
    let mut queue: Vec<String> = affected.iter().cloned().collect();
    while let Some(current) = queue.pop() {
        if let Some(next) = dependents.get(&current) {
            for dependent in next {
                if affected.insert(dependent.clone()) {
                    queue.push(dependent.clone());
                }
            }
        }
    }
    affected.into_iter().collect()
}
pub fn scoped_unit_ids(snap: &WorkspaceSnapshot, scope: &ExecutionScope) -> BTreeSet<UnitId> {
    match scope {
        ExecutionScope::Global => snap.units.keys().cloned().collect(),
        ExecutionScope::Wave { target } => snap
            .units
            .iter()
            .filter(|(_, unit)| unit.manifest.phase.0 == *target)
            .map(|(uid, _)| uid.clone())
            .collect(),
        ExecutionScope::Domain { target } | ExecutionScope::App { target } => snap
            .units
            .keys()
            .filter(|uid| uid.0 == *target)
            .cloned()
            .collect(),
    }
}
pub fn filter_diagnostics_by_scope(
    diags: Vec<Diagnostic>,
    snap: &WorkspaceSnapshot,
    scoped_units: &BTreeSet<UnitId>,
    strict: bool,
) -> Vec<Diagnostic> {
    let mut kept: Vec<Diagnostic> = diags
        .into_iter()
        .filter(|diag| match unit_of_path(snap, &diag.file) {
            None => true,
            Some((owner_id, _)) => {
                let file_in_scope = scoped_units.contains(owner_id);
                let unit_targets_scoped = diag
                    .unit
                    .as_ref()
                    .is_some_and(|u| scoped_units.contains(&UnitId(u.clone())));
                file_in_scope || unit_targets_scoped
            }
        })
        .collect();
    if strict {
        for diag in &mut kept {
            diag.severity = match diag.severity {
                Severity::Info => Severity::Warning,
                Severity::Warning => Severity::Error,
                Severity::Error => Severity::Error,
            };
        }
    }
    kept
}
#[allow(dead_code)]
pub fn filter_unit_diagnostics(diags: &[Diagnostic], unit: &UnitState) -> Vec<Diagnostic> {
    diags
        .iter()
        .filter(|diag| {
            let by_unit = diag.unit.as_deref() == Some(unit.manifest.id.0.as_str());
            let by_domain = diag
                .domain
                .as_ref()
                .is_some_and(|d| d.0 == unit.manifest.id.0);
            by_unit || by_domain || path_in_unit(&diag.file, unit)
        })
        .cloned()
        .collect()
}
#[allow(dead_code)]
fn path_in_unit(file: &Path, unit: &UnitState) -> bool {
    let root = &unit.root_dir;
    if root.as_os_str().is_empty() {
        return false;
    }
    if file.starts_with(root) {
        return true;
    }
    if file.as_os_str() == root.as_os_str() {
        return true;
    }
    let file_comps: Vec<std::path::Component<'_>> = file.components().collect();
    let root_comps: Vec<std::path::Component<'_>> = root.components().collect();
    if root_comps.is_empty() || root_comps.len() > file_comps.len() {
        return false;
    }
    (0..=file_comps.len() - root_comps.len())
        .any(|offset| file_comps[offset..].starts_with(&root_comps))
}
pub fn build_domain_graph(snap: &WorkspaceSnapshot, edges: &[ImportEdge]) -> DomainGraph {
    let nodes: BTreeSet<String> = snap
        .units
        .values()
        .map(|u| u.manifest.id.0.clone())
        .collect();
    let mut by_pair: BTreeMap<(String, String), BTreeSet<PathBuf>> = BTreeMap::new();
    for edge in edges {
        let Some(dst_domain) = &edge.dst_domain else {
            continue;
        };
        let Some((src_unit_id, _)) = unit_of_path(snap, &edge.src_file) else {
            continue;
        };
        let from = src_unit_id.0.clone();
        let to = dst_domain.0.clone();
        if from == to || !nodes.contains(&from) || !nodes.contains(&to) {
            continue;
        }
        by_pair
            .entry((from, to))
            .or_default()
            .insert(edge.src_file.clone());
    }
    DomainGraph {
        nodes: nodes.into_iter().map(DomainId).collect(),
        edges: by_pair
            .into_iter()
            .map(|((from, to), via)| DomainGraphEdge {
                from: DomainId(from),
                to: DomainId(to),
                via_files: via.into_iter().collect(),
            })
            .collect(),
    }
}
fn merged_phase_spec(snap: &WorkspaceSnapshot, phase: &PhaseId) -> Option<PhaseSpec> {
    let mut spec = snap
        .lifecycle_schema
        .phases
        .iter()
        .find(|candidate| &candidate.id == phase)?
        .clone();
    if let Some(delta) = snap.config.lifecycle.phase_overrides.get(phase) {
        if let Some(approval) = delta.approval {
            spec.approval = approval;
        }
        if let Some(escalate) = &delta.escalate_signed_if {
            spec.escalate_signed_if = escalate.clone();
        }
        if let Some(write_rules) = &delta.write_rules {
            spec.write_rules = write_rules.clone();
        }
        if let Some(rules) = &delta.rules {
            spec.rules = rules.clone();
        }
        if let Some(bans) = &delta.lexical_bans {
            spec.lexical_bans = bans.clone();
        }
        if let Some(quarantine) = &delta.quarantine {
            spec.quarantine = quarantine.clone();
        }
        if let Some(ci_plan) = &delta.ci_plan {
            spec.ci_plan = ci_plan.clone();
        }
    }
    Some(spec)
}
pub fn effective_phase_spec(snap: &WorkspaceSnapshot, phase: &PhaseId) -> Option<PhaseSpec> {
    let mut spec = merged_phase_spec(snap, phase)?;
    if !snap.config.lifecycle.inherit_lower_phase_rules {
        return Some(spec);
    }
    let target_rank = phase_rank(&spec.id).unwrap_or(spec.rank);
    let mut inherited_rules: Vec<ConfiguredRule> = Vec::new();
    let mut inherited_bans: Vec<(kernel_ir::idl::lifecycle::LayerGlob, Vec<String>)> = Vec::new();
    let mut lower: Vec<&kernel_ir::idl::lifecycle::PhaseSpec> = snap
        .lifecycle_schema
        .phases
        .iter()
        .filter(|candidate| phase_rank(&candidate.id).unwrap_or(candidate.rank) < target_rank)
        .collect();
    lower.sort_by_key(|candidate| candidate.rank);
    for lower_phase in lower {
        let merged =
            merged_phase_spec(snap, &lower_phase.id).unwrap_or_else(|| lower_phase.clone());
        for rule in &merged.rules {
            if rule.non_inheritable {
                continue;
            }
            match inherited_rules
                .iter_mut()
                .find(|existing| existing.rule_id == rule.rule_id)
            {
                Some(existing) => *existing = rule.clone(),
                None => inherited_rules.push(rule.clone()),
            }
        }
        for ban in &merged.lexical_bans {
            if !inherited_bans.contains(ban) {
                inherited_bans.push(ban.clone());
            }
        }
    }
    for own in &spec.rules {
        inherited_rules.retain(|inherited| inherited.rule_id != own.rule_id);
    }
    let mut rules = spec.rules.clone();
    rules.append(&mut inherited_rules);
    spec.rules = rules;
    spec.lexical_bans.append(&mut inherited_bans);
    Some(spec)
}
fn fallback_phase_spec(phase: &PhaseId) -> PhaseSpec {
    PhaseSpec {
        id: phase.clone(),
        rank: phase_rank(phase).unwrap_or(0),
        allowed_next: Vec::new(),
        approval: ApprovalPolicy::Auto,
        escalate_signed_if: Vec::new(),
        write_rules: Vec::new(),
        rules: Vec::new(),
        lexical_bans: Vec::new(),
        quarantine: QuarantineSpec {
            min_upstream_phase: None,
            allow_fake_fallback: false,
        },
        ci_plan: CiPhasePlan {
            stages: Vec::new(),
            test_globs: Vec::new(),
            app_mount_policy: MountPolicy::Forbidden,
            strict: false,
        },
    }
}
pub fn unit_stage_enabled(snap: &WorkspaceSnapshot, unit: &UnitState, stage: u8) -> bool {
    effective_phase_spec(snap, &unit.manifest.phase)
        .map(|spec| spec.ci_plan.stages.contains(&stage))
        .unwrap_or(false)
}
pub fn unit_scope_specs(snap: &WorkspaceSnapshot) -> Vec<UnitScopeSpec> {
    snap.units
        .iter()
        .map(|(uid, unit)| UnitScopeSpec {
            unit: uid.clone(),
            root_dir: unit.root_dir.clone(),
            phase: effective_phase_spec(snap, &unit.manifest.phase)
                .unwrap_or_else(|| fallback_phase_spec(&unit.manifest.phase)),
        })
        .collect()
}
pub fn global_rule_config(
    snap: &WorkspaceSnapshot,
    graph: &DomainGraph,
    import_edges: &[ImportEdge],
) -> serde_json::Value {
    let snapshot_value = serde_json::to_value(snap).unwrap_or(serde_json::Value::Null);
    let mut root = if snapshot_value.is_object() {
        snapshot_value
    } else {
        serde_json::json!({})
    };
    if let Some(obj) = root.as_object_mut() {
        obj.insert(
            "graph".to_string(),
            serde_json::to_value(graph).unwrap_or(serde_json::Value::Null),
        );
        let edges_value = serde_json::Value::Array(
            import_edges
                .iter()
                .map(|edge| {
                    serde_json::json!({
                        "src_file": edge.src_file.display().to_string(),
                        "dst_file": edge.dst_file.display().to_string(),
                        "dst_domain": edge.dst_domain.as_ref().map(|d| d.0.as_str()),
                    })
                })
                .collect(),
        );
        obj.insert("import_edges".to_string(), edges_value);
        let external_files: Vec<serde_json::Value> = external_root_files(snap)
            .iter()
            .map(|path| serde_json::Value::String(path.to_string_lossy().into_owned()))
            .collect();
        obj.insert(
            "external_root_files".to_string(),
            serde_json::Value::Array(external_files),
        );
        let extra_files: Vec<serde_json::Value> = extra_production_root_files(snap)
            .iter()
            .map(|path| serde_json::Value::String(path.to_string_lossy().into_owned()))
            .collect();
        obj.insert(
            "extra_production_root_files".to_string(),
            serde_json::Value::Array(extra_files),
        );
        let reachability =
            serde_json::to_value(&snap.config.reachability).unwrap_or(serde_json::Value::Null);
        obj.insert("reachability".to_string(), reachability);
        let lifecycle =
            serde_json::to_value(&snap.config.lifecycle).unwrap_or(serde_json::Value::Null);
        obj.insert("lifecycle".to_string(), lifecycle);
        let overrides = serde_json::to_value(&snap.config.lifecycle.phase_overrides)
            .unwrap_or(serde_json::Value::Null);
        obj.insert("phase_overrides".to_string(), overrides);
    }
    root
}
pub fn resolve_max_workers(spec: &str) -> usize {
    let trimmed = spec.trim();
    let lowered = trimmed.to_ascii_lowercase();
    if lowered == "num_cpus/2" || lowered == "num_cpus / 2" {
        let cpus = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1usize);
        return (cpus / 2).max(1);
    }
    if lowered == "num_cpus" {
        return std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1usize)
            .max(1);
    }
    if let Ok(parsed) = trimmed.parse::<usize>() {
        return parsed.max(1);
    }
    1
}
pub fn extract_published_contracts(snap: &WorkspaceSnapshot) -> BTreeSet<ContractId> {
    snap.contracts
        .values()
        .filter(|contract| contract.published_anchor.is_some())
        .map(|contract| contract.id.clone())
        .collect()
}
#[allow(dead_code)]
pub fn active_contract_ids(
    snap: &WorkspaceSnapshot,
    scoped: &BTreeSet<UnitId>,
    affected: Option<&BTreeSet<UnitId>>,
) -> BTreeSet<ContractId> {
    let mut out: BTreeSet<ContractId> = BTreeSet::new();
    for (uid, unit) in &snap.units {
        let active = scoped.contains(uid) && affected.is_none_or(|a| a.contains(uid));
        if !active {
            continue;
        }
        for contract in snap.contracts.values() {
            if contract.owner_domain == unit.manifest.id {
                out.insert(contract.id.clone());
            }
        }
        for pin in &unit.manifest.depends_on {
            out.insert(pin.contract_id.clone());
        }
        if let Some(implements) = &unit.manifest.implements {
            out.insert(implements.clone());
        }
    }
    out
}
pub fn unit_test_globs(snap: &WorkspaceSnapshot, unit: &UnitState) -> Vec<String> {
    effective_phase_spec(snap, &unit.manifest.phase)
        .map(|spec| spec.ci_plan.test_globs)
        .unwrap_or_default()
}
#[allow(dead_code)]
pub fn unit_phase<'a>(_snap: &'a WorkspaceSnapshot, unit: &'a UnitState) -> &'a PhaseId {
    &unit.manifest.phase
}
pub fn lifecycle_describe_config(snap: &WorkspaceSnapshot) -> serde_json::Value {
    let lifecycle = serde_json::to_value(&snap.config.lifecycle).unwrap_or(serde_json::Value::Null);
    serde_json::json!({ "lifecycle": lifecycle })
}
pub fn validate_frozen_snapshot(snap: &WorkspaceSnapshot) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let offline_enforced = snap.config.plugins.remote.enforce_offline_runtime;
    for (preset_id, preset) in &snap.locked_presets {
        if preset.sha256 == [0u8; 32] || preset.id.is_empty() {
            diags.push(diagnostic(
                "pipeline/frozen-lockfile-parity",
                Severity::Error,
                7,
                PipelineLayer::L0,
                PathBuf::from("lasagna.lock"),
                format!("locked preset `{preset_id}` carries an invalid sha256 pin"),
                "run `lasagna plugin fetch --frozen` to restore offline pins",
            ));
        }
    }
    for (plugin_id, plugin) in &snap.locked_plugins {
        if plugin.sha256 == [0u8; 32] {
            diags.push(diagnostic(
                "pipeline/frozen-lockfile-parity",
                Severity::Error,
                7,
                PipelineLayer::L0,
                PathBuf::from("lasagna.lock"),
                format!("locked plugin `{plugin_id}` carries an all-zero sha256 pin"),
                "run `lasagna plugin fetch --frozen` to restore offline pins",
            ));
        }
        let remote_source = !matches!(
            plugin.source,
            kernel_ir::idl::workspace::SourceUri::Local { .. }
        );
        if offline_enforced && remote_source && plugin.platform_binaries.is_none() {
            diags.push(diagnostic(
                "pipeline/frozen-lockfile-parity",
                Severity::Error,
                7,
                PipelineLayer::L0,
                PathBuf::from("lasagna.lock"),
                format!(
                    "remote plugin `{plugin_id}` has no platform_binaries for offline execution"
                ),
                "run `lasagna plugin fetch --frozen` to vendor platform binaries",
            ));
        }
    }
    for external in &snap.config.plugins.external_enabled {
        if !snap.locked_plugins.contains_key(&external.id) {
            diags.push(diagnostic(
                "pipeline/frozen-lockfile-parity",
                Severity::Error,
                7,
                PipelineLayer::L0,
                PathBuf::from("lasagna.lock"),
                format!(
                    "external plugin `{}` is enabled but missing from the lockfile",
                    external.id
                ),
                "run `lasagna plugin add` or `lasagna plugin fetch --frozen`",
            ));
        }
    }
    diags
}
pub(crate) const INVALID_PRAGMA_RULE_ID: &str = "pipeline/invalid-pragma";
pub(crate) const STUB_UNTIL_RULE_ID: &str = "stub-until";
pub fn build_pragma_fault_diagnostics(modules: &[ParsedModule]) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for module in modules {
        for pragma in &module.pragmas {
            if pragma.rule_id != INVALID_PRAGMA_RULE_ID {
                continue;
            }
            let mut diag = diagnostic(
                INVALID_PRAGMA_RULE_ID,
                Severity::Error,
                4,
                PipelineLayer::L2,
                module.path.clone(),
                format!("INVALID_PRAGMA: {} (line {})", pragma.reason, pragma.span.start_line),
                "complete the pragma as `// lasagna-ignore: <rule_id> (reason: <text>, until: P<n>)` or remove it",
            );
            diag.span = Some(pragma.span);
            diags.push(diag);
        }
    }
    diags
}
pub fn build_token_budget_diagnostics(
    snap: &WorkspaceSnapshot,
    modules: &[ParsedModule],
) -> Vec<Diagnostic> {
    let caps = &snap.config.token_budget.caps;
    let warn_threshold = snap.config.token_budget.warn_threshold;
    let mut diags = Vec::new();
    let mut unit_totals: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    for module in modules {
        let owner = unit_of_path(snap, &module.path);
        if let Some((uid, _)) = owner {
            let entry = unit_totals.entry(uid.0.clone()).or_insert((0u64, 0u64));
            entry.0 += module.bpe_tokens as u64;
            entry.1 += 1u64;
        }
        let override_cap = owner
            .and_then(|(_, unit_state)| unit_state.manifest.token_budget.as_ref())
            .and_then(|budget| budget.per_file)
            .filter(|cap| *cap != 0);
        let cap = override_cap.unwrap_or(caps.per_file);
        if cap == 0 {
            continue;
        }
        let tokens = module.bpe_tokens;
        let pct = ((tokens as u64 * 100) / cap as u64).min(u64::from(u32::MAX)) as u32;
        let severity = if tokens > cap {
            Severity::Error
        } else if (tokens as f64) >= (cap as f64) * (warn_threshold as f64) {
            Severity::Warning
        } else {
            continue;
        };
        diags.push(diagnostic(
            "pipeline/token-budget",
            severity,
            4,
            PipelineLayer::L2,
            module.path.clone(),
            format!("file holds {tokens} BPE tokens against per-file cap {cap} ({pct}%)"),
            "split the module or move code down a layer to fit the per-file cap",
        ));
    }
    for (unit_id, (tokens, files)) in unit_totals {
        if files == 0 {
            continue;
        }
        diags.push(diagnostic(
            "pipeline/token-budget-unit",
            Severity::Info,
            0,
            PipelineLayer::L2,
            snap.units
                .get(&UnitId(unit_id.clone()))
                .map(|unit| unit.root_dir.clone())
                .unwrap_or_else(|| PathBuf::from(&unit_id)),
            format!("unit `{unit_id}` holds {tokens} BPE tokens across {files} files"),
            "no action required (informational token breakdown)",
        ));
    }
    diags
}
#[allow(dead_code)]
pub fn contract_diff_diagnostics(report: &ContractDiffReport) -> Vec<Diagnostic> {
    let mut out: Vec<Diagnostic> = report
        .violations
        .iter()
        .map(|violation| {
            let mut diag = violation.clone();
            diag.pipeline_layer = PipelineLayer::L3;
            diag
        })
        .collect();
    out.sort_by(|a, b| {
        a.file
            .cmp(&b.file)
            .then_with(|| a.rule_id.cmp(&b.rule_id))
            .then_with(|| a.exit_code.cmp(&b.exit_code))
    });
    out
}
