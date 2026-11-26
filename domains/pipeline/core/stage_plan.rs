//! Pure stage-planning core (P3): affected-unit closure, execution scoping,
//! `DomainGraph` assembly, effective `PhaseSpec` resolution (with inheritable
//! lower-phase rules), rule-plugin configuration snapshots, worker bounds,
//! token budgets, and frozen-lockfile validation.
//!
//! Purity: zero fs/net/env/time side effects and zero panicking APIs — every
//! input arrives as snapshot data and every output is derived deterministically.

// lasagna:waive ctx-bpe/token-budget until:P4 reason: stage planning; split scope/graph/phase helpers at P4 approved_by: p3-boot-slice
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use kernel_ir::idl::lifecycle::{
    ApprovalPolicy, CiPhasePlan, ConfiguredRule, MountPolicy, PhaseId, PhaseSpec, QuarantineSpec,
};
use kernel_ir::idl::module_ir::{DomainGraph, DomainGraphEdge, ImportEdge, ParsedModule};
use kernel_ir::idl::reports::ContractDiffReport;
use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, PipelineLayer, Severity, UnitScopeSpec};
use kernel_ir::idl::workspace::{
    ContractId, DomainId, LayerKind, UnitId, UnitState, WorkspaceSnapshot,
};

// ---------------------------------------------------------------------------
// Shared path / phase helpers
// ---------------------------------------------------------------------------

/// Repo-relative view of `path` (absolute paths under `root` are rebased;
/// already-relative paths pass through unchanged).
fn repo_relative<'a>(root: &Path, path: &'a Path) -> &'a Path {
    path.strip_prefix(root).unwrap_or(path)
}

/// Longest-prefix unit ownership lookup for a file path. Both the file and the
/// unit roots are normalized against the snapshot repo root so absolute and
/// repo-relative spellings resolve to the same unit.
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

/// `LayerKind` for a canonical layer directory segment (topology vocabulary,
/// not language syntax).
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

/// `/`-separated non-empty path segments (Windows separators normalized).
pub(crate) fn path_segments(path: &Path) -> Vec<String> {
    path.to_string_lossy()
        .replace('\\', "/")
        .split('/')
        .filter(|segment| !segment.is_empty())
        .map(str::to_string)
        .collect()
}

/// `LayerKind` of a file inside a unit: the first path segment under the
/// unit root (`flow`, `core`, …). Handles absolute and repo-relative file
/// spellings via component-aligned matching.
pub(crate) fn layer_of_file_in_unit(unit: &UnitState, file: &Path) -> Option<LayerKind> {
    let file_str = file.to_str()?;
    let root_str = unit.root_dir.to_str()?;
    let file_normalized = file_str.replace('\\', "/");
    let root_normalized = root_str.replace('\\', "/");
    let file_segments: Vec<&str> =
        file_normalized.split('/').filter(|segment| !segment.is_empty()).collect();
    let root_segments: Vec<&str> =
        root_normalized.split('/').filter(|segment| !segment.is_empty()).collect();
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

/// Numeric rank of a `P<n>` phase id (`None` when unparsable).
pub(crate) fn phase_rank(phase: &PhaseId) -> Option<u32> {
    let digits = phase.0.strip_prefix('P')?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse::<u32>().ok()
}

/// Short lowercase layer name (mirrors the topology segment vocabulary).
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

// ---------------------------------------------------------------------------
// Affected-unit closure (reverse topological over the manifest dependency DAG)
// ---------------------------------------------------------------------------

/// Reverse topological closure over the unit dependency graph: seed with every
/// unit owning a dirty path, then add every unit depending (transitively) on a
/// seed unit. Dependencies come from `manifest.depends_on` / `manifest
/// .implements` contract pins resolved through `snap.contracts` owner domains.
pub fn compute_affected_units(snap: &WorkspaceSnapshot, dirty: &[String]) -> Vec<String> {
    // dependency unit -> dependents (reverse edges).
    let mut dependents: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (uid, unit) in &snap.units {
        let dependent = uid.0.clone();
        let mut pins: Vec<&ContractId> =
            unit.manifest.depends_on.iter().map(|pin| &pin.contract_id).collect();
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
    }

    // Breadth-first closure over dependents (bounded by unit count).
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

// ---------------------------------------------------------------------------
// Execution scoping
// ---------------------------------------------------------------------------

/// Units selected by an `ExecutionScope`: `Global` = all units, `Wave` = all
/// units at the target phase, `Domain`/`App` = the unit with the matching id
/// (app targets resolve regardless of declared kind so non-`apps/*` roots
/// like `crates/api` still scope correctly; the `app:<id>` spelling is
/// validated upstream by the CLI parser).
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

/// Keep diagnostics visible under the active scope while preserving
/// cross-unit violations: a diagnostic survives when its evidence file
/// belongs to a scoped unit, when its `unit` field names a scoped unit (the
/// flagged side of a cross-unit violation), or when it is repo-level (no
/// owning unit — governance locks, legacy roots, containment). Unattributed
/// diagnostics on out-of-scope units are dropped. `strict` escalates
/// surviving severities (`Info -> Warning -> Error`).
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

/// Diagnostics belonging to a single `UnitState`: matched by the `unit` /
/// `domain` diagnostic fields, by the evidence file living under the unit
/// root (component-aligned, so absolute and repo-relative spellings match),
/// or by the unit's declared root files.
///
/// Consumed by the per-unit semantic evaluation chain and the apps/cli
/// promote/demote wiring.
#[allow(dead_code)]
pub fn filter_unit_diagnostics(diags: &[Diagnostic], unit: &UnitState) -> Vec<Diagnostic> {
    diags
        .iter()
        .filter(|diag| {
            let by_unit = diag.unit.as_deref() == Some(unit.manifest.id.0.as_str());
            let by_domain = diag.domain.as_ref().is_some_and(|d| d.0 == unit.manifest.id.0);
            by_unit || by_domain || path_in_unit(&diag.file, unit)
        })
        .cloned()
        .collect()
}

/// Component-aligned containment of `file` under the unit root: handles both
/// `file.starts_with(root)` and the absolute-file / repo-relative-root mix
/// (the root components must appear as a contiguous aligned prefix).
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

// ---------------------------------------------------------------------------
// Domain graph
// ---------------------------------------------------------------------------

/// `DomainGraph` from resolved `ImportEdge`s: nodes are every unit domain in
/// the snapshot; an edge `from -> to` aggregates the source files of every
/// import whose `dst_domain` resolves to a known unit. Self-edges and edges
/// touching unknown domains are dropped.
pub fn build_domain_graph(snap: &WorkspaceSnapshot, edges: &[ImportEdge]) -> DomainGraph {
    let nodes: BTreeSet<String> = snap.units.values().map(|u| u.manifest.id.0.clone()).collect();
    let mut by_pair: BTreeMap<(String, String), BTreeSet<PathBuf>> = BTreeMap::new();
    for edge in edges {
        let Some(dst_domain) = &edge.dst_domain else { continue };
        let Some((src_unit_id, _)) = unit_of_path(snap, &edge.src_file) else { continue };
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

// ---------------------------------------------------------------------------
// Effective phase resolution (preset schema + monotonic overrides + inheritance)
// ---------------------------------------------------------------------------

/// Base `PhaseSpec` from the resolved `lifecycle_schema` with the repo-local
/// `phase_overrides` delta applied field-by-field (deltas replace whole
/// fields; the lifecycle plugin already enforced monotonic tightening).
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

/// Resolve the effective `PhaseSpec` for a phase: schema + override delta, and
/// — when `lifecycle.inherit_lower_phase_rules` is active — the union of
/// inheritable rules and lexical bans of every strictly-lower phase
/// (`P_k` enforces the cumulative `P_0..P_k` rule set; `non_inheritable`
/// rules apply only at their declaring phase; a same-id rule declared at the
/// target phase supersedes the inherited declaration).
pub fn effective_phase_spec(snap: &WorkspaceSnapshot, phase: &PhaseId) -> Option<PhaseSpec> {
    let mut spec = merged_phase_spec(snap, phase)?;
    if !snap.config.lifecycle.inherit_lower_phase_rules {
        return Some(spec);
    }
    let target_rank = phase_rank(&spec.id).unwrap_or(spec.rank);
    let mut inherited_rules: Vec<ConfiguredRule> = Vec::new();
    let mut inherited_bans: Vec<(kernel_ir::idl::lifecycle::LayerGlob, Vec<String>)> = Vec::new();
    // Ascending rank: later (tighter) declarations replace earlier ones.
    let mut lower: Vec<&kernel_ir::idl::lifecycle::PhaseSpec> = snap
        .lifecycle_schema
        .phases
        .iter()
        .filter(|candidate| phase_rank(&candidate.id).unwrap_or(candidate.rank) < target_rank)
        .collect();
    lower.sort_by_key(|candidate| candidate.rank);
    for lower_phase in lower {
        let merged = merged_phase_spec(snap, &lower_phase.id)
            .unwrap_or_else(|| lower_phase.clone());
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
    // Target-phase declarations win over inherited ones with the same rule id.
    for own in &spec.rules {
        inherited_rules.retain(|inherited| inherited.rule_id != own.rule_id);
    }
    let mut rules = spec.rules.clone();
    rules.append(&mut inherited_rules);
    spec.rules = rules;
    spec.lexical_bans.append(&mut inherited_bans);
    Some(spec)
}

/// Fallback `PhaseSpec` for units whose phase has no schema entry: stage
/// planning stays conservative (no L4/L5 stages, no test globs, forbidden
/// app mounts) instead of failing closed on the whole pipeline.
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
        quarantine: QuarantineSpec { min_upstream_phase: None, allow_fake_fallback: false },
        ci_plan: CiPhasePlan {
            stages: Vec::new(),
            test_globs: Vec::new(),
            app_mount_policy: MountPolicy::Forbidden,
            strict: false,
        },
    }
}

/// Whether the effective `ci_plan.stages` for the unit's phase enables the
/// given pipeline stage (0..=6).
pub fn unit_stage_enabled(snap: &WorkspaceSnapshot, unit: &UnitState, stage: u8) -> bool {
    effective_phase_spec(snap, &unit.manifest.phase)
        .map(|spec| spec.ci_plan.stages.contains(&stage))
        .unwrap_or(false)
}

/// `UnitScopeSpec`s (unit, root, effective phase) for the L6 containment guard.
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

// ---------------------------------------------------------------------------
// Rule-plugin configuration snapshot
// ---------------------------------------------------------------------------

/// Single-batch rule-evaluation configuration: the serialized
/// `WorkspaceSnapshot` (units with manifests/layers/phase, contracts, locked
/// pins, `lifecycle_schema`, full `ResolvedGlobalConfig` under `config`) plus
/// a top-level `graph` (`{nodes, edges:[{from,to,via_files}]}`) and `lifecycle`
/// / `phase_overrides` mirrors so tolerant rule plugins resolve phase
/// schedules from either nesting.
pub fn global_rule_config(snap: &WorkspaceSnapshot, graph: &DomainGraph) -> serde_json::Value {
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
        let lifecycle =
            serde_json::to_value(&snap.config.lifecycle).unwrap_or(serde_json::Value::Null);
        obj.insert("lifecycle".to_string(), lifecycle);
        let overrides = serde_json::to_value(&snap.config.lifecycle.phase_overrides)
            .unwrap_or(serde_json::Value::Null);
        obj.insert("phase_overrides".to_string(), overrides);
    }
    root
}

// ---------------------------------------------------------------------------
// Worker bounds
// ---------------------------------------------------------------------------

/// Parse `pipeline.l4_l5_max_workers`: `"1"`, an integer, or `"num_cpus/2"`.
/// The result is always bounded `>= 1` (unparsable specs degrade to serial
/// execution rather than spawning an unbounded pool). CPU discovery uses
/// `std::thread::available_parallelism` — a pure OS scheduling query with no
/// environment-variable or filesystem mutation.
pub fn resolve_max_workers(spec: &str) -> usize {
    let trimmed = spec.trim();
    let lowered = trimmed.to_ascii_lowercase();
    if lowered == "num_cpus/2" || lowered == "num_cpus / 2" {
        let cpus = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1usize);
        return (cpus / 2).max(1);
    }
    if lowered == "num_cpus" {
        return std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1usize).max(1);
    }
    if let Ok(parsed) = trimmed.parse::<usize>() {
        return parsed.max(1);
    }
    1
}

// ---------------------------------------------------------------------------
// Contract selection
// ---------------------------------------------------------------------------

/// Contracts with a `published_anchor` (cryptographically published `P4`
/// surfaces); semantic evaluation must never fake these.
pub fn extract_published_contracts(snap: &WorkspaceSnapshot) -> BTreeSet<ContractId> {
    snap.contracts
        .values()
        .filter(|contract| contract.published_anchor.is_some())
        .map(|contract| contract.id.clone())
        .collect()
}

/// Contract ids owned by or depended on by active units (`scoped` intersected
/// with `affected` when affected pruning is active).
///
/// Consumed by the apps/cli contract-diff and promote wiring (P4).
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

/// Active `PhaseSpec.ci_plan.test_globs` for a unit (empty when the phase has
/// no entry — no tests run for unknown phases).
pub fn unit_test_globs(snap: &WorkspaceSnapshot, unit: &UnitState) -> Vec<String> {
    effective_phase_spec(snap, &unit.manifest.phase)
        .map(|spec| spec.ci_plan.test_globs)
        .unwrap_or_default()
}

/// The unit's active `PhaseId` — the manifest is the single source of truth.
/// Consumed by the apps/cli transition wiring.
#[allow(dead_code)]
pub fn unit_phase<'a>(_snap: &'a WorkspaceSnapshot, unit: &'a UnitState) -> &'a PhaseId {
    &unit.manifest.phase
}

// ---------------------------------------------------------------------------
// Lifecycle describe / frozen validation
// ---------------------------------------------------------------------------

/// Serialized `lifecycle` section (plugin, preset, monotonic tightening flags,
/// `phase_overrides` deltas) handed to `LifecyclePlugin::describe`.
pub fn lifecycle_describe_config(snap: &WorkspaceSnapshot) -> serde_json::Value {
    let lifecycle = serde_json::to_value(&snap.config.lifecycle).unwrap_or(serde_json::Value::Null);
    serde_json::json!({ "lifecycle": lifecycle })
}

/// `--frozen` lockfile parity validation (L0, exit 7): preset/plugin pins must
/// carry non-zero digests, every `external_enabled` plugin must be locked, and
/// remote stdio plugins must carry offline `platform_binaries` when the
/// offline runtime is enforced.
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
        let remote_source = !matches!(plugin.source, kernel_ir::idl::workspace::SourceUri::Local { .. });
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
                format!("external plugin `{}` is enabled but missing from the lockfile", external.id),
                "run `lasagna plugin add` or `lasagna plugin fetch --frozen`",
            ));
        }
    }
    diags
}

// ---------------------------------------------------------------------------
// Token budgets
// ---------------------------------------------------------------------------

/// `--tokens` breakdown diagnostics: per-file violations against
/// `token_budget.caps.per_file` (unit manifest `token_budget.per_file`
/// overrides win when tighter-or-equal and non-zero) at the configured
/// `warn_threshold`, plus per-unit informational totals (exit `0` — the
/// breakdown never fails a run by itself).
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

// ---------------------------------------------------------------------------
// Contract-diff projection
// ---------------------------------------------------------------------------

/// Project `ContractDiffReport` violations onto L3 pipeline diagnostics:
/// cloned verbatim with `pipeline_layer` normalized to L3 and a deterministic
/// (file, rule, exit-code) ordering. Consumed by the apps/cli
/// `lasagna contract diff` wiring.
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
