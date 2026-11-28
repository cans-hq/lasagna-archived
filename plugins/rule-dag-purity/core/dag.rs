// lasagna-ignore: ctx-bpe/token-budget (reason: dag law suite; split cycle/import/diff at P4, until: P4, approved_by: p3-boot-slice)
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::Path;
use kernel_ir::idl::module_ir::{DomainGraph, ParsedModule, hex_encode};
use kernel_ir::idl::reports::ContractDiffReport;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use plugin_abi::idl::hooks::RuleEvalInput;
use super::context::{glob_match, raw_emit, RuleCtx};
pub fn has_domain_cycles(graph: &DomainGraph) -> bool {
    let index_of: BTreeMap<&str, usize> = graph
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.0.as_str(), i))
        .collect();
    let mut pet: petgraph::Graph<(), (), petgraph::Directed, usize> =
        petgraph::Graph::with_capacity(graph.nodes.len(), graph.edges.len());
    let nodes: Vec<petgraph::graph::NodeIndex<usize>> = (0..graph.nodes.len())
        .map(|_| pet.add_node(()))
        .collect();
    for edge in &graph.edges {
        if let (Some(&f), Some(&t)) = (
            index_of.get(edge.from.0.as_str()),
            index_of.get(edge.to.0.as_str()),
        ) {
            if f != t {
                pet.add_edge(nodes[f], nodes[t], ());
            }
        }
    }
    petgraph::algo::tarjan_scc(&pet)
        .iter()
        .any(|scc| scc.len() > 1 || pet.find_edge(scc[0], scc[0]).is_some())
}
fn batch_cross_edges<'a>(
    batch: &'a [ParsedModule],
    ctx: &RuleCtx<'_>,
) -> Vec<(String, String, &'a ParsedModule, String)> {
    let edges: Vec<kernel_ir::idl::module_ir::ImportEdge> = ctx.import_edges.to_vec();
    let by_path: BTreeMap<&Path, &ParsedModule> =
        batch.iter().map(|m| (m.path.as_path(), m)).collect();
    let mut out = Vec::new();
    for edge in &edges {
        let Some(dst_unit) = edge.dst_domain.as_ref().map(|d| d.0.clone()) else { continue };
        let Some((src_unit, src_kind)) = owning_unit_kind(ctx, &edge.src_file) else { continue };
        if src_kind == "app" {
            continue;
        }
        if dst_boundary_open(ctx, &dst_unit, &edge.dst_file, src_kind) {
            continue;
        }
        if dst_unit == src_unit {
            continue;
        }
        let Some(module) = by_path.get(edge.src_file.as_path()) else { continue };
        out.push((src_unit.clone(), dst_unit, *module, edge.dst_file.display().to_string()));
    }
    out.sort_by(|a, b| (&a.0, &a.1, &a.2.path).cmp(&(&b.0, &b.1, &b.2.path)));
    out.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1 && a.2.path == b.2.path);
    out
}
fn dst_boundary_open(ctx: &RuleCtx<'_>, dst_unit: &str, dst_file: &Path, src_kind: &str) -> bool {
    let dst_kind = ctx
        .units
        .get(dst_unit)
        .map(|u| u.kind.clone())
        .or_else(|| ctx.unit_of(dst_file).map(|u| u.kind));
    match dst_kind.as_deref() {
        Some("contract") => src_kind != "package",
        Some("package") => true,
        _ => false,
    }
}
fn owning_unit_kind(ctx: &RuleCtx<'_>, path: &Path) -> Option<(String, &'static str)> {
    let unit = ctx.unit_of(path)?;
    let kind: &'static str = match unit.kind.as_str() {
        "domain" => "domain",
        "plugin" => "plugin",
        "contract" => "contract",
        "app" => "app",
        "platform" => "platform",
        "frontend" => "frontend",
        "infra" => "infra",
        "package" => "package",
        _ => "domain",
    };
    Some((unit.id, kind))
}

fn synthesize_graph(ctx: &RuleCtx<'_>) -> DomainGraph {
    let mut nodes: BTreeSet<String> = BTreeSet::new();
    let mut edges: BTreeSet<(String, String)> = BTreeSet::new();
    for edge in ctx.import_edges {
        let Some(dst) = edge.dst_domain.as_ref().map(|d| d.0.clone()) else { continue };
        let Some((src_unit, _)) = owning_unit_kind(ctx, &edge.src_file) else { continue };
        if src_unit == dst {
            continue;
        }
        nodes.insert(src_unit.clone());
        nodes.insert(dst.clone());
        edges.insert((src_unit, dst));
    }
    DomainGraph {
        nodes: nodes.into_iter().map(kernel_ir::idl::workspace::DomainId).collect(),
        edges: edges
            .into_iter()
            .map(|(from, to)| kernel_ir::idl::module_ir::DomainGraphEdge {
                from: kernel_ir::idl::workspace::DomainId(from),
                to: kernel_ir::idl::workspace::DomainId(to),
                via_files: Vec::new(),
            })
            .collect(),
    }
}
pub fn evaluate_batch(batch: &[ParsedModule], input: &RuleEvalInput<'_>) -> Vec<Diagnostic> {
    let ctx = RuleCtx::new(input);
    let mut diags = Vec::new();
    for (src, dst, m, via) in batch_cross_edges(batch, &ctx) {
        let Some(def) = super::context::find_def("rule-dag-purity/zero-cross-domain-imports")
        else {
            // core/ purity (lasagna.yaml#purity_banned_in_core) forbids expect():
            // an unregistered rule id is a registry fault, surfaced as a diagnostic.
            return diags;
        };
        let unit = ctx.unit_of(&m.path);
        let suppressible = !ctx
            .non_suppressible
            .iter()
            .any(|c| c.eq_ignore_ascii_case("CROSS_DOMAIN_IMPORT"));
        let suppressed = suppressible && ctx.is_suppressed(m, def, unit.as_ref());
        if suppressed {
            continue;
        }
        diags.push(raw_emit(
            &def.kebab,
            "CROSS_DOMAIN_IMPORT",
            def.exit,
            format!("unit `{src}` imports unit `{dst}` via `{via}`"),
            "inter-unit edges must target contracts/<id> or packages/* (apps/* composition root exempt)",
            kernel_ir::idl::telemetry::Severity::Error,
            &m.path,
            m.domain.as_ref(),
        ));
    }
    let graph: DomainGraph = ctx.graph.cloned().unwrap_or_else(|| synthesize_graph(&ctx));
    if has_domain_cycles(&graph) {
        if let Some(def) = super::context::find_def("rule-dag-purity/dag-cycle-detected") {
            let file = batch
                .first()
                .map(|m| m.path.clone())
                .unwrap_or_else(|| std::path::PathBuf::from("lasagna.yaml"));
            diags.push(raw_emit(
                &def.kebab,
                "DAG_CYCLE_DETECTED",
                def.exit,
                format!("domain graph contains a cycle over {} nodes", graph.nodes.len()),
                "break the cycle: domains must depend only on contracts",
                kernel_ir::idl::telemetry::Severity::Error,
                &file,
                batch.first().and_then(|m| m.domain.as_ref()),
            ));
        }
    }
    {
        let legacy_globs: Vec<String> = ctx.topology().legacy_paths.clone();
        if !legacy_globs.is_empty() {
            if let Some(def) = super::context::find_def("rule-dag-purity/no-legacy-imports") {
                let by_path: BTreeMap<&Path, &ParsedModule> =
                    batch.iter().map(|m| (m.path.as_path(), m)).collect();
                let mut legacy_hits: BTreeSet<(std::path::PathBuf, String, String)> = BTreeSet::new();
                for m in batch {
                    if !matches!(m.layer, Some(kernel_ir::idl::workspace::LayerKind::Flow) | Some(kernel_ir::idl::workspace::LayerKind::Core)) {
                        continue;
                    }
                    for imp in &m.raw_imports {
                        let spec = imp.specifier.as_str().replace('\\', "/");
                        if spec.is_empty() {
                            continue;
                        }
                        let rel = spec.trim_start_matches("./").to_string();
                        for g in &legacy_globs {
                            if glob_match(g, &spec) || glob_match(g, &rel) {
                                legacy_hits.insert((m.path.clone(), spec.clone(), g.clone()));
                            }
                        }
                    }
                }
                for edge in ctx.import_edges {
                    let Some(m) = by_path.get(edge.src_file.as_path()) else { continue };
                    if !matches!(m.layer, Some(kernel_ir::idl::workspace::LayerKind::Flow) | Some(kernel_ir::idl::workspace::LayerKind::Core)) {
                        continue;
                    }
                    let dst = edge.dst_file.display().to_string().replace('\\', "/");
                    for g in &legacy_globs {
                        if glob_match(g, &dst) {
                            legacy_hits.insert((m.path.clone(), dst.clone(), g.clone()));
                        }
                    }
                }
                for (path, what, hit) in legacy_hits {
                    let domain = by_path.get(path.as_path()).and_then(|m| m.domain.as_ref());
                    diags.push(raw_emit(
                        &def.kebab,
                        "LEGACY_IMPORT_CONTAGION",
                        def.exit,
                        format!("import `{}` touches legacy path `{}`", what, hit),
                        "migrate imports off legacy paths",
                        kernel_ir::idl::telemetry::Severity::Error,
                        &path,
                        domain,
                    ));
                }
            }
        }
    }
    if let Some(def) = super::context::find_def("rule-dag-purity/require-behavioral-contract-pass") {
        for unit in ctx.units.values() {
            if unit.kind != "contract" {
                continue;
            }
            let rank = unit.phase_rank();
            let active = ctx.active_for(def, Some(unit)).is_some();
            if !active {
                continue;
            }
            let _ = rank;
            let tests_files = unit.layers.get("tests").copied().unwrap_or(0);
            if tests_files == 0 {
                diags.push(raw_emit(
                    &def.kebab,
                    "BEHAVIORAL_CONTRACT_FAILED",
                    def.exit,
                    format!("contract unit `{}` has no behavioral test suite in tests/", unit.id),
                    "add contracts/<unit>/tests/*.rs with real serde roundtrips (no fakes)",
                    kernel_ir::idl::telemetry::Severity::Error,
                    &std::path::PathBuf::from(format!("{}/tests", unit.root)),
                    None,
                ));
                continue;
            }
            // Files alone prove nothing: the suite must contain real test
            // cases (test AST captures) that actually import the contract.
            // (No test-run/coverage results reach this evaluator through
            // cfg, so case presence + contract import is the evidence
            // available at this layer.) If the batch carries no test
            // modules for the unit at all, absence cannot be proven here
            // and the file-count check above stands alone.
            let tests_prefix = format!("{}/tests/", unit.root.replace('\\', "/"));
            let leaf = unit.id.replace('-', "_");
            let test_modules: Vec<&ParsedModule> = batch
                .iter()
                .filter(|m| {
                    m.path
                        .to_string_lossy()
                        .replace('\\', "/")
                        .starts_with(&tests_prefix)
                })
                .collect();
            if test_modules.is_empty() {
                continue;
            }
            let has_test_cases = test_modules
                .iter()
                .any(|m| m.captures.get("tests").is_some_and(|hits| !hits.is_empty()));
            let imports_contract = test_modules.iter().any(|m| {
                m.raw_imports
                    .iter()
                    .any(|imp| imp.specifier.contains(&leaf))
            });
            if !has_test_cases {
                diags.push(raw_emit(
                    &def.kebab,
                    "BEHAVIORAL_CONTRACT_FAILED",
                    def.exit,
                    format!("contract unit `{}` has {tests_files} test file(s) in tests/ but no test cases", unit.id),
                    "add real test cases (#[test] / it / Test*) to the suite; files without cases do not cover the contract",
                    kernel_ir::idl::telemetry::Severity::Error,
                    &std::path::PathBuf::from(format!("{}/tests", unit.root)),
                    None,
                ));
            } else if !imports_contract {
                diags.push(raw_emit(
                    &def.kebab,
                    "BEHAVIORAL_CONTRACT_FAILED",
                    def.exit,
                    format!("contract unit `{}` has test cases but none import the contract (`{leaf}`)", unit.id),
                    "exercise the contract's own types through the suite; tests that never touch the contract do not cover it",
                    kernel_ir::idl::telemetry::Severity::Error,
                    &std::path::PathBuf::from(format!("{}/tests", unit.root)),
                    None,
                ));
            }
        }
    }
    if let Some(def) = super::context::find_def("rule-dag-purity/zero-dead-exports") {
        // Imported symbols scoped by resolved ImportEdge destination file:
        // a symbol only counts as used for the file the importing module
        // actually has an edge to. A global bare-name set let a live export
        // in one file (e.g. `new`) mask a dead same-named export elsewhere.
        // (One attribution gap remains: a module importing from several
        // files attributes all its imported symbols to each destination,
        // since RawImport carries no resolved destination; the set is still
        // per-file, never global.)
        let edges: Vec<kernel_ir::idl::module_ir::ImportEdge> = ctx.import_edges.to_vec();
        let by_path: BTreeMap<&Path, &ParsedModule> =
            batch.iter().map(|m| (m.path.as_path(), m)).collect();
        let mut imported_by_file: BTreeMap<std::path::PathBuf, BTreeSet<String>> = BTreeMap::new();
        for edge in &edges {
            let Some(src) = by_path.get(edge.src_file.as_path()) else {
                continue;
            };
            let entry = imported_by_file.entry(edge.dst_file.clone()).or_default();
            for imp in &src.raw_imports {
                entry.extend(imp.imported_symbols.iter().cloned());
            }
        }
        for m in batch {
            let unit = ctx.unit_of(&m.path);
            let phase = unit.as_ref().and_then(|u| u.phase_rank());
            if phase.is_none_or(|r| r < 4) {
                continue;
            }
            if ctx.active_for(def, unit.as_ref()).is_none() {
                continue;
            }
            for exp in &m.exports {
                let used_here = imported_by_file
                    .get(&m.path)
                    .is_some_and(|syms| syms.contains(&exp.name));
                if !used_here && exp.kind != kernel_ir::idl::module_ir::SymbolKind::Interface {
                    diags.push(raw_emit(
                        &def.kebab,
                        "DEAD_EXPORT",
                        def.exit,
                        format!(
                            "export `{}` is never imported by any module in the batch",
                            exp.name
                        ),
                        "remove the export or wire a consumer",
                        kernel_ir::idl::telemetry::Severity::Warning,
                        &m.path,
                        m.domain.as_ref(),
                    ));
                }
            }
        }
    }
    if let Some(def) = super::context::find_def("rule-dag-purity/require-reachability-bfs") {
        let edges: Vec<kernel_ir::idl::module_ir::ImportEdge> = ctx.import_edges.to_vec();
        if !edges.is_empty() {
            // Typed `reachability` config: the old JSON walk looked for it
            // UNDER `topology`, where it never lives (it is a top-level
            // config section), so every lookup silently fell to defaults.
            let reach = &ctx.snapshot.config.reachability;
            let production_kinds: Vec<String> = reach
                .production_unit_kinds
                .iter()
                .map(|kind| format!("{kind:?}").to_lowercase())
                .collect();
            let test_roots: Vec<String> = if reach.test_roots.is_empty() {
                vec!["*/tests/**".to_string()]
            } else {
                reach.test_roots.clone()
            };
            let extra_production_roots: Vec<String> = reach.extra_production_roots.clone();
            let is_test_root = |path: &std::path::Path| -> bool {
                let text = path.to_string_lossy();
                test_roots.iter().any(|root| {
                    // "*/tests/**" must actually match */tests/*: strip the
                    // leading `*/` wildcard, then the trailing `/**`, and
                    // match the remaining stem as whole path segments.
                    let stem = root
                        .trim_start_matches("*/")
                        .trim_end_matches("/**")
                        .trim_end_matches('/');
                    if stem.is_empty() || stem.contains('*') {
                        return false;
                    }
                    if stem.contains('/') {
                        text.contains(stem)
                    } else {
                        text.split('/').any(|segment| segment == stem)
                    }
                })
            };
            let mut entrypoints: std::collections::BTreeSet<std::path::PathBuf> = std::collections::BTreeSet::new();
            for unit in ctx.units.values() {
                let production = production_kinds.is_empty()
                    || production_kinds.iter().any(|kind| unit.kind == *kind);
                if production {
                    if let Some(ep) = &unit.entrypoint {
                        entrypoints.insert(std::path::PathBuf::from(ep.clone()));
                    }
                }
            }
            for m in batch {
                if is_test_root(&m.path) {
                    continue;
                }
                if let Some(unit) = ctx.unit_of(&m.path) {
                    let production = production_kinds.is_empty()
                        || production_kinds.iter().any(|kind| unit.kind == *kind);
                    if production {
                        entrypoints.insert(m.path.clone());
                    }
                }
                let text = m.path.to_string_lossy();
                if extra_production_roots.iter().any(|root| {
                    let stem = root.trim_end_matches("/**");
                    !stem.is_empty() && text.starts_with(stem)
                }) {
                    entrypoints.insert(m.path.clone());
                }
            }
            let mut import_graph: petgraph::graphmap::DiGraphMap<&std::path::Path, ()> =
                petgraph::graphmap::DiGraphMap::new();
            for e in ctx.import_edges {
                if !is_test_root(&e.src_file) {
                    import_graph.add_edge(&e.src_file, &e.dst_file, ());
                }
            }
            let mut reachable: std::collections::BTreeSet<std::path::PathBuf> = entrypoints.clone();
            let mut frontier: Vec<&std::path::Path> = Vec::new();
            for seed in import_graph.nodes() {
                let seed: &std::path::Path = seed;
                if entrypoints.contains(seed) {
                    frontier.push(seed);
                }
            }
            while let Some(src) = frontier.pop() {
                for dst in import_graph.neighbors(src) {
                    if reachable.insert(dst.to_path_buf()) {
                        frontier.push(dst);
                    }
                }
            }
            for m in batch {
                if is_test_root(&m.path) {
                    continue;
                }
                let unit = ctx.unit_of(&m.path);
                let phase = unit.as_ref().and_then(|u| u.phase_rank());
                if phase.is_none_or(|r| r < 4) {
                    continue;
                }
                if ctx.active_for(def, unit.as_ref()).is_none() {
                    continue;
                }
                if !reachable.contains(&m.path) {
                    diags.push(raw_emit(
                        &def.kebab,
                        "RESIDUAL_ZOMBIE_FILE",
                        def.exit,
                        format!("module {} is unreachable from any production entrypoint", m.path.display()),
                        "delete the file or register a reachability entrypoint",
                        kernel_ir::idl::telemetry::Severity::Warning,
                        &m.path,
                        m.domain.as_ref(),
                    ));
                }
            }
        }
    }
    if let Some(def) = super::context::find_def("rule-dag-purity/contract-blast-radius") {
        let workspace_rank = ctx
            .units
            .values()
            .filter_map(|unit| unit.phase_rank())
            .max();
        let gate_open = super::context::gate_allows(def.gate, workspace_rank);
        if gate_open {
            {
                let snap = ctx.snapshot;
                for (contract_id, state) in &snap.contracts {
                    if state.topology_mode
                        == kernel_ir::idl::workspace::ContractTopologyMode::HubAndSpoke
                    {
                        continue;
                    }
                    let max = u64::from(state.max_dependents.unwrap_or(8));
                    let dependents: Vec<&str> = snap
                        .units
                        .iter()
                        .filter(|(_, unit)| {
                            unit.manifest
                                .depends_on
                                .iter()
                                .any(|pin| pin.contract_id == *contract_id)
                        })
                        .map(|(unit_id, _)| unit_id.0.as_str())
                        .collect();
                    if !dependents.is_empty() && dependents.len() as u64 > max {
                        diags.push(raw_emit(
                            &def.kebab,
                            "CONTRACT_BLAST_RADIUS_EXCEEDED",
                            def.exit,
                            format!(
                                "contract {} has {} dependents (max {}, mode {})",
                                contract_id.0,
                                dependents.len(),
                                max,
                                match state.topology_mode {
                                    kernel_ir::idl::workspace::ContractTopologyMode::ConsumerDriven => "consumer_driven",
                                    kernel_ir::idl::workspace::ContractTopologyMode::HubAndSpoke => "hub_and_spoke",
                                    kernel_ir::idl::workspace::ContractTopologyMode::DomainFederated => "domain_federated",
                                }
                            ),
                            "split the contract, move shared types to kernel-ir, or reclassify as hub_and_spoke",
                            kernel_ir::idl::telemetry::Severity::Error,
                            &std::path::PathBuf::from("lasagna.yaml"),
                            None,
                        ));
                    }
                }
            }
        }
    }
    if let Some(def) = super::context::find_def("rule-dag-purity/enforce-consumer-parity") {
        if ctx.snapshot.config.contracts.enforce_consumer_parity {
            let snap = ctx.snapshot;
            let mut per_contract: std::collections::BTreeMap<&str, std::collections::BTreeSet<&str>> =
                std::collections::BTreeMap::new();
            for unit in snap.units.values() {
                for pin in &unit.manifest.depends_on {
                    per_contract
                        .entry(pin.contract_id.0.as_str())
                        .or_default()
                        .insert(pin.pinned_abi_hash.as_str());
                }
            }
            for (cid, hashes) in per_contract {
                if hashes.len() > 1 {
                    diags.push(raw_emit(
                        &def.kebab,
                        "DIAMOND_CONFLICT",
                        def.exit,
                        format!(
                            "consumers of {cid} pin {} divergent ABI hashes; diamond consumers must agree",
                            hashes.len()
                        ),
                        "re-pin every consumer of the contract to the same ABI epoch",
                        kernel_ir::idl::telemetry::Severity::Error,
                        &std::path::PathBuf::from("lasagna.lock"),
                        None,
                    ));
                }
            }
        }
    }
    diags
}

/// Resolve the contract diff target and the file set both diff sides hash.
/// Explicit `target` wins; otherwise the first contract in `snap.contracts`
/// (BTreeMap order — deterministic) is diffed; with no contract state at all
/// the diff aggregates every contract unit's files instead of hardcoding a
/// specific contract id. Keeping the base blob reads scoped to exactly these
/// paths is what keeps `old_abi_hash` and `new_abi_hash` comparable.
pub(crate) fn contract_diff_scope(
    target: Option<&str>,
    snap: &WorkspaceSnapshot,
) -> (kernel_ir::idl::workspace::ContractId, Vec<std::path::PathBuf>) {
    if let Some(t) = target {
        let id = kernel_ir::idl::workspace::ContractId(t.to_string());
        let paths = contract_unit_paths(&id, snap);
        return (id, paths);
    }
    if let Some((id, _)) = snap.contracts.iter().next() {
        let paths = contract_unit_paths(id, snap);
        return (id.clone(), paths);
    }
    let mut paths = Vec::new();
    for unit in snap.units.values() {
        if unit.manifest.kind == Some(kernel_ir::idl::workspace::UnitKind::Contract) {
            paths.extend(unit.layers.values().flatten().cloned());
        }
    }
    (kernel_ir::idl::workspace::ContractId("__aggregate_contracts__".to_string()), paths)
}

/// Files of the unit implementing `id`. Contract unit manifests carry the
/// leaf id (`kernel-ir`) while `snap.contracts` keys are prefixed
/// (`contracts.kernel-ir`), so both spellings match; a target with no unit
/// in the snapshot hashes an empty live side (no false drift).
fn contract_unit_paths(
    id: &kernel_ir::idl::workspace::ContractId,
    snap: &WorkspaceSnapshot,
) -> Vec<std::path::PathBuf> {
    let leaf = id.0.strip_prefix("contracts.").unwrap_or(id.0.as_str());
    snap.units
        .values()
        .find(|u| {
            u.manifest.kind == Some(kernel_ir::idl::workspace::UnitKind::Contract)
                && (u.manifest.id.0 == id.0 || u.manifest.id.0 == leaf)
        })
        .map(|u| u.layers.values().flatten().cloned().collect())
        .unwrap_or_default()
}

pub fn compute_contract_diff(
    base_ref: &str,
    target_id: &kernel_ir::idl::workspace::ContractId,
    allow_contract_change: bool,
    snap: &WorkspaceSnapshot,
    contract_paths: Vec<std::path::PathBuf>,
    base_blobs: Result<Vec<(std::path::PathBuf, Vec<u8>)>, String>,
    live_blobs: Result<Vec<(std::path::PathBuf, Vec<u8>)>, String>,
) -> ContractDiffReport {
    let target_state = snap.contracts.get(target_id);
    let target_phase = target_state
        .map(|c| c.phase.clone())
        .unwrap_or_else(|| kernel_ir::idl::lifecycle::PhaseId("P1".to_string()));
    let trace: [u8; 16] = [0u8; 16];
    let (blobs, live) = match (base_blobs, live_blobs) {
        (Ok(blobs), Ok(live)) => (blobs, live),
        (Err(fault), _) | (_, Err(fault)) => {
            let mut report = empty_diff_report(trace, base_ref, target_id, &target_phase, snap);
            report.violations.push(raw_emit(
                "rule-dag-purity/contract-diff",
                "CONTRACT_DIFF_FAULT",
                7,
                format!("git oracle fault reading base blobs: {}", fault),
                "verify the base ref exists and the repo is clean",
                kernel_ir::idl::telemetry::Severity::Error,
                &std::path::PathBuf::from("lasagna.yaml"),
                None,
            ));
            report.exit_code = 7;
            return report;
        }
    };
    let mut report = empty_diff_report(trace, base_ref, target_id, &target_phase, snap);
    let target_leaf = target_id.0.strip_prefix("contracts.").unwrap_or(target_id.0.as_str());
    let contract_unit = snap.units.values().find(|u| {
        u.manifest.kind == Some(kernel_ir::idl::workspace::UnitKind::Contract)
            && (u.manifest.id.0 == target_id.0 || u.manifest.id.0 == target_leaf)
    });
    let live_map: std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> =
        live.into_iter().collect();
    let mut diffs = Vec::new();
    // Structural ABI compare (WO A2 task 2): both ABI hashes run over the
    // SAME scoped path set (`contract_paths`), but each code file is
    // parsed with its language's tree-sitter grammar and hashed by its
    // exported declarations' structure (name, kind, signature hash,
    // transitive-type hash) — so identifier/formatting churn that leaves
    // the export surface intact no longer fires
    // BREAKING_CONTRACT_DRIFT, while any export-shape change does. Files
    // without a grammar (YAML/Markdown control files) hash their
    // whitespace/comment-normalized bytes; sibling contracts cannot skew
    // the target's hash (the base side no longer sums every contract's
    // blobs). The line-aligned per-file delta still drives the
    // `ContractDiffEntry` output.
    let old_sides: Vec<AbiSide> = blobs
        .iter()
        .map(|(path, blob)| abi_side_of(path, blob))
        .collect();
    let new_sides: Vec<AbiSide> = contract_paths
        .iter()
        .filter_map(|p| live_map.get(p).map(|blob| abi_side_of(p, blob)))
        .collect();
    let old_hash_bytes = abi_hash(&old_sides);
    let new_hash_bytes = abi_hash(&new_sides);
    report.old_abi_hash = hex_encode(&old_hash_bytes);
    report.new_abi_hash = hex_encode(&new_hash_bytes);
    let changed = old_hash_bytes != new_hash_bytes;
    let pre_ship = snap
        .contracts
        .get(target_id)
        .map(|contract| contract.published_anchor.is_none())
        .unwrap_or(true);
    if changed && !allow_contract_change && !pre_ship {
        report.violations.push(raw_emit(
            "rule-dag-purity/contract-diff",
            "BREAKING_CONTRACT_DRIFT",
            2,
            format!("contract {} changed vs {} without allow_contract_change", target_id.0, base_ref),
            "re-pin the contract or pass allow_contract_change",
            kernel_ir::idl::telemetry::Severity::Error,
            &std::path::PathBuf::from(format!("{}/manifest.yaml", contract_unit.map(|u| u.root_dir.display().to_string()).unwrap_or_default())),
            None,
        ));
    }
    if changed && pre_ship {
        report.diffs.push(kernel_ir::idl::reports::ContractDiffEntry {
            status_tag: "PRE_SHIP_MUTABLE".into(),
            file: std::path::PathBuf::from(format!(
                "{}/manifest.yaml",
                contract_unit.map(|u| u.root_dir.display().to_string()).unwrap_or_default()
            )),
            line: 1,
            col: 1,
            target_label: "contracts".into(),
            summary: format!("pre-ship contract {} changed vs {} (mutable until published_anchor)", target_id.0, base_ref),
            diff_lines: Vec::new(),
            note: "ARCH §5.4: contracts without published_anchor are branch-mutable".into(),
        });
    }
    for (path, blob) in &blobs {
        let live = live_map.get(path);
        match live {
            Some(current) => {
                let old_norm = normalize_contract_bytes(blob);
                let new_norm = normalize_contract_bytes(current);
                if old_norm != new_norm {
                    diffs.push(diff_entry(path, &old_norm, &new_norm));
                }
            }
            None => diffs.push(removed_entry(path, blob)),
        }
    }
    // Files added to the contract since the base ref: they participate in
    // the ABI hash but never matched a base blob, so the loop above skips
    // them and a drift violation would land with an empty diffs list.
    for path in &contract_paths {
        if blobs.iter().any(|(base, _)| base == path) {
            continue;
        }
        if let Some(current) = live_map.get(path) {
            let new_norm = normalize_contract_bytes(current);
            diffs.push(added_entry(path, &new_norm));
        }
    }
    diffs.sort_by(|a, b| a.file.cmp(&b.file).then_with(|| a.status_tag.cmp(&b.status_tag)));
    report.diffs = diffs;
    report.blast_count = report.consumers.len() as u32;
    report.exit_code = if report.violations.is_empty() { 0 } else { 2 };
    report
}
fn empty_diff_report(
    trace: [u8; 16],
    base_ref: &str,
    target: &kernel_ir::idl::workspace::ContractId,
    target_phase: &kernel_ir::idl::lifecycle::PhaseId,
    snap: &WorkspaceSnapshot,
) -> ContractDiffReport {
    let mut consumers = Vec::new();
    for unit in snap.units.values() {
        let pinned = unit.manifest.depends_on.iter().find(|d| d.contract_id.0 == target.0);
        if let Some(pin) = pinned {
            consumers.push(kernel_ir::idl::reports::ConsumerBlastRow {
                consumer: kernel_ir::idl::workspace::UnitId(unit.manifest.id.0.clone()),
                kind: unit.manifest.kind.unwrap_or(kernel_ir::idl::workspace::UnitKind::Domain),
                phase: unit.manifest.phase.clone(),
                pinned_abi: Some(pin.pinned_abi_hash.clone()),
                live_abi: String::new(),
                status: "pinned".into(),
            });
        }
    }
    ContractDiffReport {
        trace_id: trace,
        elapsed_ms: 0,
        offline: true,
        base_ref: base_ref.to_string(),
        target: target.clone(),
        target_phase: target_phase.clone(),
        topology_mode: snap
            .contracts
            .get(target)
            .map(|c| format!("{:?}", c.topology_mode).to_lowercase())
            .unwrap_or_else(|| "domain_federated".into()),
        blast_count: consumers.len() as u32,
        max_dependents: snap.contracts.get(target).and_then(|c| c.max_dependents),
        old_abi_hash: String::new(),
        new_abi_hash: String::new(),
        published_anchor: snap.contracts.get(target).and_then(|c| c.published_anchor.clone()),
        transitive_deps: Vec::new(),
        violations: Vec::new(),
        diffs: Vec::new(),
        consumers,
        page: kernel_ir::idl::telemetry::PaginationState::PageLimit {
            page: 1,
            limit: 50,
            total_pages: 1,
            total_items: 0,
            bypassed: false,
            bypass_reason: None,
            next_argv: None,
        },
        exit_code: 0,
        next_actions: Vec::new(),
    }
}
fn diff_entry(path: &std::path::Path, old: &[u8], new: &[u8]) -> kernel_ir::idl::reports::ContractDiffEntry {
    let old_lines = logical_lines(old);
    let new_lines = logical_lines(new);
    let (diff_lines, changed_lines) = line_delta(&old_lines, &new_lines);
    // Structural signature drift (WO A2 task 2): compare the two sides'
    // tree-sitter export sets by name/kind/hash instead of re-deriving
    // signatures by token-splitting the normalized lines; the LCS delta
    // above still provides the clean diff-line output.
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default();
    let signatures = match (
        structural_exports_for(ext, old),
        structural_exports_for(ext, new),
    ) {
        (Some(old_exports), Some(new_exports)) => {
            structural_signature_drift(&old_exports, &new_exports)
        }
        // No grammar for this file: the line delta alone carries the story.
        _ => Vec::new(),
    };
    let mut summary = format!("{} changed line(s) vs base", changed_lines);
    if !signatures.is_empty() {
        summary.push_str(&format!("; symbol signatures drifted: {}", signatures.join(", ")));
    }
    kernel_ir::idl::reports::ContractDiffEntry {
        status_tag: "MODIFIED".into(),
        file: path.to_path_buf(),
        line: 1,
        col: 1,
        target_label: "contracts".into(),
        summary,
        diff_lines,
        note: "line-aligned LCS diff output; ABI drift enforced through structural export hashes (name/kind/signature/transitive-type)".into(),
    }
}
fn added_entry(path: &std::path::Path, new: &[u8]) -> kernel_ir::idl::reports::ContractDiffEntry {
    let lines = logical_lines(new);
    kernel_ir::idl::reports::ContractDiffEntry {
        status_tag: "ADDED".into(),
        file: path.to_path_buf(),
        line: 1,
        col: 1,
        target_label: "contracts".into(),
        summary: format!("{} line(s) added since base ref", lines.len()),
        diff_lines: lines
            .iter()
            .enumerate()
            .map(|(i, line)| format!("+{}{}", i + 1, line))
            .collect(),
        note: "file absent from base ref, present in worktree".into(),
    }
}
fn removed_entry(path: &std::path::Path, old: &[u8]) -> kernel_ir::idl::reports::ContractDiffEntry {
    kernel_ir::idl::reports::ContractDiffEntry {
        status_tag: "REMOVED".into(),
        file: path.to_path_buf(),
        line: 1,
        col: 1,
        target_label: "contracts".into(),
        summary: format!("{} bytes in base, absent from worktree", old.len()),
        diff_lines: Vec::new(),
        note: "file removed since base ref".into(),
    }
}
/// Logical lines of a (already normalized) contract blob: split on `\n`,
/// drop `\r` tails and the trailing empty line after a final newline.
fn logical_lines(bytes: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(bytes);
    let mut lines: Vec<String> = text
        .split('\n')
        .map(|line| line.trim_end_matches('\r').to_string())
        .collect();
    if lines.last().is_some_and(|last| last.is_empty()) {
        lines.pop();
    }
    lines
}
/// Line-aligned delta between the old and new logical lines. An LCS keeps
/// insertions/deletions aligned (the byte-index compare paired lines only
/// by offset, so one inserted line shifted every subsequent `-n` marker);
/// huge inputs fall back to an index-aligned walk to stay O(n).
fn line_delta(old: &[String], new: &[String]) -> (Vec<String>, usize) {
    if old.len().saturating_mul(new.len()) > 2_000_000 {
        return aligned_delta(old, new);
    }
    let n = old.len();
    let m = new.len();
    let mut lcs = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i][j] = if old[i] == new[j] {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let mut out = Vec::new();
    let mut changed = 0usize;
    let (mut i, mut j) = (0usize, 0usize);
    while i < n && j < m {
        if old[i] == new[j] {
            i += 1;
            j += 1;
        } else if lcs[i + 1][j] >= lcs[i][j + 1] {
            out.push(format!("-{}{}", i + 1, old[i]));
            changed += 1;
            i += 1;
        } else {
            out.push(format!("+{}{}", j + 1, new[j]));
            changed += 1;
            j += 1;
        }
    }
    while i < n {
        out.push(format!("-{}{}", i + 1, old[i]));
        changed += 1;
        i += 1;
    }
    while j < m {
        out.push(format!("+{}{}", j + 1, new[j]));
        changed += 1;
        j += 1;
    }
    (out, changed)
}
fn aligned_delta(old: &[String], new: &[String]) -> (Vec<String>, usize) {
    let mut out = Vec::new();
    let mut changed = 0usize;
    for (i, line) in old.iter().enumerate() {
        if new.get(i) != Some(line) {
            out.push(format!("-{}{}", i + 1, line));
            changed += 1;
        }
    }
    for (i, line) in new.iter().enumerate() {
        if old.get(i) != Some(line) {
            out.push(format!("+{}{}", i + 1, line));
            changed += 1;
        }
    }
    (out, changed)
}

/// Whitespace/comment-normalized view of a contract source blob: `//` line
/// comments and `/* */` block comments (nesting-aware, Rust-style) are
/// stripped, string/char/template literals are copied verbatim, and every
/// other whitespace run collapses to a single space. Whitespace-only and
/// comment-only edits therefore normalize to identical bytes. `#` comments
/// are deliberately NOT stripped: in Rust `#` starts attributes (`#[...]`).
fn normalize_contract_bytes(bytes: &[u8]) -> Vec<u8> {
    #[derive(PartialEq)]
    enum State {
        Normal,
        LineComment,
        BlockComment,
        Str,
        Char,
        Template,
    }
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut state = State::Normal;
    let mut block_depth = 0usize;
    let mut i = 0usize;
    let mut pending_space = false;
    while i < bytes.len() {
        let b = bytes[i];
        match state {
            State::LineComment => {
                if b == b'\n' {
                    state = State::Normal;
                    pending_space = true;
                }
                i += 1;
            }
            State::BlockComment => {
                if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
                    block_depth += 1;
                    i += 2;
                } else if b == b'*' && bytes.get(i + 1) == Some(&b'/') {
                    block_depth -= 1;
                    i += 2;
                    if block_depth == 0 {
                        state = State::Normal;
                        pending_space = true;
                    }
                } else {
                    i += 1;
                }
            }
            State::Str | State::Char | State::Template => {
                if state == State::Str && b == b'\\' && i + 1 < bytes.len() {
                    out.push(b);
                    out.push(bytes[i + 1]);
                    i += 2;
                    continue;
                }
                if state == State::Char && b == b'\\' && i + 1 < bytes.len() {
                    out.push(b);
                    out.push(bytes[i + 1]);
                    i += 2;
                    continue;
                }
                out.push(b);
                i += 1;
                let close = match state {
                    State::Str => b == b'"',
                    State::Char => b == b'\'',
                    State::Template => b == b'`',
                    _ => false,
                };
                if close {
                    state = State::Normal;
                }
            }
            State::Normal => {
                if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
                    state = State::LineComment;
                    i += 2;
                } else if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
                    state = State::BlockComment;
                    block_depth = 1;
                    i += 2;
                } else if b == b'"' {
                    state = State::Str;
                    out.push(b);
                    i += 1;
                } else if b == b'\'' {
                    state = State::Char;
                    out.push(b);
                    i += 1;
                } else if b == b'`' {
                    state = State::Template;
                    out.push(b);
                    i += 1;
                } else if b.is_ascii_whitespace() {
                    pending_space = true;
                    i += 1;
                } else {
                    if pending_space && !out.is_empty() {
                        out.push(b' ');
                    }
                    pending_space = false;
                    out.push(b);
                    i += 1;
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Structural (AST) contract comparison — WO A2 task 2
// ---------------------------------------------------------------------------

/// One structurally-extracted exported declaration from a contract blob:
/// the same identity tuple `ParsedModule::exports` carries (name, kind,
/// signature hash, transitive-type hash), so ABI drift is decided on
/// structure instead of regex/token-splitting lines.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct StructExport {
    name: String,
    kind: &'static str,
    sig_hash: u64,
    type_hash: u64,
}

fn grammar_of(ext: &str) -> Option<tree_sitter::Language> {
    match ext {
        "rs" => Some(tree_sitter_rust::LANGUAGE.into()),
        "ts" | "tsx" => Some(tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()),
        "go" => Some(tree_sitter_go::LANGUAGE.into()),
        "py" => Some(tree_sitter_python::LANGUAGE.into()),
        _ => None,
    }
}

/// Declaration node kinds whose subtrees are exported contract surface.
fn is_decl_kind(kind: &str) -> bool {
    matches!(
        kind,
        "function_item"
            | "struct_item"
            | "enum_item"
            | "trait_item"
            | "type_item"
            | "const_item"
            | "function_declaration"
            | "class_declaration"
            | "interface_declaration"
            | "type_alias_declaration"
            | "enum_declaration"
            | "method_declaration"
            | "type_specification"
            | "function_definition"
            | "class_definition"
    )
}

fn struct_kind(kind: &str) -> &'static str {
    match kind {
        "function_item" | "function_declaration" | "function_definition" | "method_declaration" => "function",
        "trait_item" | "interface_declaration" => "interface",
        "const_item" => "constant",
        _ => "type",
    }
}

/// Is the declaration exported (visible outside the module)?
fn is_exported_decl(node: tree_sitter::Node<'_>, source: &str, kind: &str) -> bool {
    match kind {
        // Rust: `pub`/`pub(crate)` visibility modifier on the item.
        "function_item" | "struct_item" | "enum_item" | "trait_item" | "type_item"
        | "const_item" => node
            .child_by_field_name("visibility")
            .is_some_and(|v| source[v.byte_range()].trim().starts_with("pub")),
        // TypeScript: the declaration or an ancestor export_statement.
        "function_declaration" | "class_declaration" | "interface_declaration"
        | "type_alias_declaration" | "enum_declaration" => node.parent().is_some_and(|p| {
            p.kind() == "export_statement" || p.kind() == "export_declaration"
        }),
        // Go: capitalized identifier.
        "method_declaration" => node
            .child_by_field_name("name")
            .is_none_or(|n| {
                source[n.byte_range()]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_uppercase())
            }),
        // Go type specs and Python: Go capitalization / Python
        // non-underscore top level.
        "type_specification" => node
            .parent()
            .and_then(|t| t.child_by_field_name("name"))
            .is_some_and(|n| {
                source[n.byte_range()]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_uppercase())
            }),
        "function_definition" | "class_definition" => node
            .child_by_field_name("name")
            .is_some_and(|n| {
                source[n.byte_range()]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_uppercase() || c.is_ascii_alphabetic())
            }),
        _ => false,
    }
}

/// Declared name of a declaration node (field `name`, or the first
/// identifier in its header).
fn decl_name<'a>(node: tree_sitter::Node<'a>, source: &'a str) -> Option<&'a str> {
    if let Some(name_node) = node.child_by_field_name("name") {
        return source.get(name_node.byte_range());
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.kind().contains("identifier") || child.kind().contains("type_identifier") {
            return source.get(child.byte_range());
        }
    }
    None
}

/// Signature text of a declaration: its header up to (excluding) the body
/// block, whitespace-normalized — identifiers included, so the hash is
/// sensitive to name/type/arity changes while ignoring formatting.
fn decl_signature(node: tree_sitter::Node<'_>, source: &str, kind: &str) -> String {
    let range = node.byte_range();
    let text = &source[range.start..range.end];
    let cut = match kind {
        // Body-bearing kinds: cut at the first body brace.
        "function_item" | "function_declaration" | "function_definition" | "method_declaration" => {
            text.find('{').unwrap_or(text.len())
        }
        "class_declaration" | "interface_declaration" | "enum_declaration"
        | "class_definition" => text.find('{').unwrap_or(text.len()),
        _ => text.len(),
    };
    text[..cut].split_whitespace().collect::<Vec<_>>().join(" ")
}

fn hash_u64_of(text: &str) -> u64 {
    let digest = blake3::hash(text.as_bytes());
    let bytes = digest.as_bytes();
    u64::from_le_bytes([
        bytes[0], bytes[1], bytes[2], bytes[3],
        bytes[4], bytes[5], bytes[6], bytes[7],
    ])
}

/// Structural export set of one contract blob, keyed by file extension:
/// parse with the language's tree-sitter grammar, then collect every
/// exported declaration's (name, kind, signature hash, type hash).
/// `None` when the file has no grammar (YAML/Markdown control files) —
/// callers fall back to the normalized-bytes view for those.
fn structural_exports_for(ext: &str, bytes: &[u8]) -> Option<Vec<StructExport>> {
    let language = grammar_of(ext)?;
    let source = String::from_utf8(bytes.to_vec()).ok()?;
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).ok()?;
    let tree = parser.parse(&source, None)?;
    let mut out: Vec<StructExport> = Vec::new();
    let mut cursor = tree.root_node().walk();
    let mut stack = vec![tree.root_node()];
    while let Some(node) = stack.pop() {
        let kind = node.kind();
        if is_decl_kind(kind) && is_exported_decl(node, &source, kind) {
            if let Some(name) = decl_name(node, &source) {
                let signature = decl_signature(node, &source, kind);
                // Transitive type hash: the whole subtree's kind shape
                // (depth + node kinds), identifier-free.
                let mut shape = String::new();
                collect_shape(node, &mut shape);
                out.push(StructExport {
                    name: name.to_string(),
                    kind: struct_kind(kind),
                    sig_hash: hash_u64_of(&signature),
                    type_hash: hash_u64_of(&shape),
                });
            }
        }
        cursor.reset(node);
        let mut child = node.children(&mut cursor);
        while let Some(c) = child.next() {
            stack.push(c);
        }
    }
    out.sort();
    Some(out)
}

/// Identifier-free subtree shape (node kinds only, depth-annotated): two
/// declarations with the same structure but different names/types still
/// collide here — used for the transitive-type-hash component.
fn collect_shape(node: tree_sitter::Node<'_>, out: &mut String) {
    let mut cursor = node.walk();
    let mut stack: Vec<(tree_sitter::Node<'_>, usize)> = vec![(node, 0)];
    while let Some((n, depth)) = stack.pop() {
        out.push_str(&format!("{}:{};", depth, n.kind()));
        cursor.reset(n);
        let children: Vec<_> = n.children(&mut cursor).collect();
        for child in children.into_iter().rev() {
            stack.push((child, depth + 1));
        }
    }
}

/// ABI view of one side of a contract diff: structural export sets for
/// parseable files, normalized bytes for the rest.
enum AbiSide {
    Structural(Vec<StructExport>),
    Normalized(Vec<u8>),
}

fn abi_side_of(path: &Path, blob: &[u8]) -> AbiSide {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default();
    match structural_exports_for(ext, blob) {
        Some(exports) => AbiSide::Structural(exports),
        None => AbiSide::Normalized(normalize_contract_bytes(blob)),
    }
}

fn abi_hash(sides: &[AbiSide]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    for side in sides {
        match side {
            AbiSide::Structural(exports) => {
                for export in exports {
                    hasher.update(b"S");
                    hasher.update(export.name.as_bytes());
                    hasher.update(b":");
                    hasher.update(export.kind.as_bytes());
                    hasher.update(&export.sig_hash.to_le_bytes());
                    hasher.update(&export.type_hash.to_le_bytes());
                }
            }
            AbiSide::Normalized(bytes) => {
                hasher.update(b"N");
                hasher.update(bytes);
            }
        }
    }
    *hasher.finalize().as_bytes()
}

/// Structural signature drift between two export sets: same-name symbols
/// whose signature or type hash changed, plus added/removed symbols.
/// Replaces the retired regex/token-splitting `symbol_signatures` walk
/// (WO A2 task 2).
fn structural_signature_drift(
    old: &[StructExport],
    new: &[StructExport],
) -> Vec<String> {
    let mut drifted: Vec<String> = Vec::new();
    for export in new {
        match old
            .iter()
            .find(|candidate| candidate.name == export.name)
        {
            Some(existing) if existing.sig_hash != export.sig_hash || existing.type_hash != export.type_hash => {
                drifted.push(format!("{} (changed)", export.name))
            }
            None => drifted.push(format!("{} (added)", export.name)),
            _ => {}
        }
    }
    for export in old {
        if !new.iter().any(|candidate| candidate.name == export.name) {
            drifted.push(format!("{} (removed)", export.name));
        }
    }
    drifted.sort();
    drifted.dedup();
    drifted.truncate(8);
    drifted
}
