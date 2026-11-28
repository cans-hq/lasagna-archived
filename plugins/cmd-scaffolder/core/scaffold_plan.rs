// lasagna-ignore: ctx-bpe/token-budget (reason: 2PC scaffold plan builder (domains/contracts/apps in one transaction module); split blocked until P4, until: P4, approved_by: p3-remediation)
use std::collections::BTreeMap;
use std::path::PathBuf;

use kernel_ir::idl::config::UnitDefaultConfig;
use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::workspace::{
    ContractMode, ControlFiles, DomainManifest, LayerKind, LayoutOverride, LayoutStyle,
    ReachabilitySpec, TopologyLayout, UnitId, UnitKind, UnitState, WorkspaceSnapshot,
};
use plugin_abi::idl::hooks::{ExitCode, PluginErr};

use super::repo_map::unit_id_is_legal;

pub const REPO_MAP_REL: &str = "REPO_MAP.md";
pub const BASELINE_REL: &str = ".lasagna/baseline.json";
pub const LOCKFILE_REL: &str = "lasagna.lock";

const DEFAULT_LANGUAGE: &str = "rust";

/// Trailing identifier patterns refused at scaffold time, mirroring
/// `topology.banned_patterns` defaults (`_vN`, `_old`, `_copy`, `.bak`,
/// `.tmp`).
pub const BANNED_ID_SUFFIXES: [&str; 4] = ["_old", "_copy", ".bak", ".tmp"];

/// Rank of a phase from the workspace lifecycle schema — the only rank
/// authority when the schema knows the phase. Scaffolder flows run on the
/// assembled snapshot, whose schema is still the placeholder (empty phases;
/// `describe` runs later in check, never in pin/init), so a phase the
/// schema does not know falls back to its `P<n>` spelling — the same
/// ordering the pre-migration `phase_rank` produced.
pub fn schema_rank(snapshot: &WorkspaceSnapshot, phase: &PhaseId) -> u32 {
    if let Some(rank) = snapshot.lifecycle_schema.phase_rank(phase) {
        return rank;
    }
    phase_rank_of(phase).map(u32::from).unwrap_or(0)
}

fn phase_rank_of(phase: &PhaseId) -> Option<u8> {
    let digits = phase.0.strip_prefix('P')?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse::<u8>().ok()
}

pub fn parse_kind(raw: &str) -> Option<UnitKind> {
    Some(match raw.to_ascii_lowercase().as_str() {
        "domain" => UnitKind::Domain,
        "kernel" => UnitKind::Kernel,
        "plugin" => UnitKind::Plugin,
        "contract" => UnitKind::Contract,
        "app" => UnitKind::App,
        "frontend" => UnitKind::Frontend,
        "platform" => UnitKind::Platform,
        "package" => UnitKind::Package,
        "infra" => UnitKind::Infra,
        _ => return None,
    })
}

fn kind_root(kind: UnitKind) -> &'static str {
    match kind {
        UnitKind::Domain | UnitKind::Kernel => "domains",
        UnitKind::Plugin => "plugins",
        UnitKind::Contract => "contracts",
        UnitKind::App => "apps",
        UnitKind::Frontend => "frontend",
        UnitKind::Platform => "platform",
        UnitKind::Package => "packages",
        UnitKind::Infra => "infra",
    }
}

pub fn kind_str(kind: UnitKind) -> &'static str {
    match kind {
        UnitKind::Domain => "domain",
        UnitKind::Kernel => "kernel",
        UnitKind::Plugin => "plugin",
        UnitKind::Contract => "contract",
        UnitKind::App => "app",
        UnitKind::Frontend => "frontend",
        UnitKind::Platform => "platform",
        UnitKind::Package => "package",
        UnitKind::Infra => "infra",
    }
}

fn root_is_configured(snapshot: &WorkspaceSnapshot, root: &str) -> bool {
    let units = &snapshot.config.topology.units.unit_roots;
    units.contains_key(&format!("{root}/*")) || units.contains_key(root)
}

fn kind_defaults<'a>(snapshot: &'a WorkspaceSnapshot, kind: UnitKind) -> Result<&'a UnitDefaultConfig, PluginErr> {
    snapshot
        .config
        .topology
        .defaults
        .get(kind_str(kind))
        .ok_or_else(|| PluginErr {
            code: "SCAFFOLD_TOPOLOGY".into(),
            message: format!("topology.defaults lacks a `{}` entry", kind_str(kind)),
        })
}

/// Validate + synthesize the `UnitState` for a brand-new unit (P0 skeleton).
pub fn plan_new_unit(
    snapshot: &WorkspaceSnapshot,
    kind_raw: &str,
    id: &str,
    language: Option<&str>,
) -> Result<UnitState, PluginErr> {
    plan_new_unit_with_layout(snapshot, kind_raw, id, language, None)
}

/// `plan_new_unit` with an explicit `--layout` override: the manifest
/// `layout` and the snapshot `topology_mode` both follow the flag instead
/// of the kind default.
pub fn plan_new_unit_with_layout(
    snapshot: &WorkspaceSnapshot,
    kind_raw: &str,
    id: &str,
    language: Option<&str>,
    layout: Option<LayoutStyle>,
) -> Result<UnitState, PluginErr> {
    let kind = parse_kind(kind_raw).ok_or_else(|| PluginErr {
        code: "SCAFFOLD_USAGE".into(),
        message: format!("unknown unit kind `{kind_raw}` (domain|kernel|plugin|contract|app|frontend|platform|package|infra)"),
    })?;
    unit_id_is_legal(id, snapshot)?;
    if snapshot.units.contains_key(&UnitId(id.to_string())) {
        return Err(PluginErr {
            code: "SCAFFOLD_USAGE".into(),
            message: format!("unit `{id}` already exists in the workspace snapshot"),
        });
    }
    let root = kind_root(kind);
    if !root_is_configured(snapshot, root) {
        return Err(PluginErr {
            code: "SCAFFOLD_TOPOLOGY".into(),
            message: format!("`{root}/*` is not a configured unit root (topology.units.unit_roots)"),
        });
    }
    let defaults = kind_defaults(snapshot, kind)?;
    let layout = layout
        .map(LayoutOverride::Uniform)
        .unwrap_or_else(|| defaults.layout.clone());
    let manifest = DomainManifest {
        id: kernel_ir::idl::workspace::DomainId(id.to_string()),
        kind: Some(kind),
        language: language.unwrap_or(DEFAULT_LANGUAGE).to_string(),
        contract_mode: if kind == UnitKind::Contract { ContractMode::Owned } else { ContractMode::Consumer },
        implements: None,
        reachability: ReachabilitySpec { discovery: kernel_ir::idl::workspace::DiscoveryMode::Static, entrypoint: None },
        allowed_layers: Some(defaults.allowed_layers.clone()),
        layout: Some(layout.clone()),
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
    };
    let control_files = matches!(kind, UnitKind::Domain | UnitKind::Kernel).then(|| ControlFiles {
        agent_md_path: PathBuf::from(format!("{root}/{id}/AGENT.md")),
        agent_md_bytes: 0,
        has_negative_invariants: true,
    });
    Ok(UnitState {
        manifest,
        root_dir: PathBuf::from(format!("{root}/{id}")),
        layers: BTreeMap::new(),
        root_files: Vec::new(),
        control_files,
        topology_mode: topology_of(&layout),
    })
}

/// Clone the snapshot with planned units inserted so REPO_MAP.md regen sees
/// the post-commit topology.
pub fn augment_snapshot(snapshot: &WorkspaceSnapshot, planned: &[UnitState]) -> WorkspaceSnapshot {
    let mut augmented = snapshot.clone();
    for unit in planned {
        augmented
            .units
            .insert(UnitId(unit.manifest.id.0.clone()), unit.clone());
    }
    augmented
}

pub fn flag_value(args: &[String], flag: &str) -> Result<Option<String>, PluginErr> {
    match args.iter().position(|arg| arg == flag) {
        Some(idx) => match args.get(idx + 1) {
            Some(value) => Ok(Some(value.clone())),
            None => Err(PluginErr {
                code: "SCAFFOLD_USAGE".into(),
                message: format!("`{flag}` requires a value"),
            }),
        },
        None => Ok(None),
    }
}

pub(crate) fn lang_flag(args: &[String]) -> Result<Option<String>, PluginErr> {
    // p3stab A4-T2: `--language` was an undocumented alias — rejected
    // loudly (never silently ignored) in favor of the canonical `--lang`
    // (no smoke test pins the old spelling).
    if args.iter().any(|arg| arg == "--language") {
        return Err(PluginErr {
            code: "SCAFFOLD_USAGE".into(),
            message: "`--language` is retired; pass `--lang <l>`".into(),
        });
    }
    flag_value(args, "--lang")
}

/// `lasagna scaffold <kind> <id> [--language <l>]`: P0 skeleton writes.
pub fn plan_scaffold(args: &[String], snapshot: &WorkspaceSnapshot) -> Result<Vec<(PathBuf, String)>, ExitCode> {
    let (Some(kind), Some(id)) = (args.first(), args.get(1)) else {
        return Err(usage_exit("scaffold requires <kind> <id> (lasagna scaffold domain payments)"));
    };
    let language = match lang_flag(args) {
        Ok(lang) => lang,
        Err(err) => return Err(usage_exit(&err.message)),
    };
    let unit = plan_new_unit(snapshot, kind, id, language.as_deref()).map_err(|err| usage_exit(&err.message))?;
    unit_writes(snapshot, &[unit])
}

/// `lasagna domain add <id> [--language <l>] [--layout <flat|dir>]`: atomic
/// P0 domain skeleton (manifest.yaml, AGENT.md, REPO_MAP.md regen).
pub fn plan_domain_add(args: &[String], snapshot: &WorkspaceSnapshot) -> Result<Vec<(PathBuf, String)>, ExitCode> {
    // `lasagna domain add <id>` carries an `add` verb; a bare
    // `lasagna scaffold domain <id>` reaches here without it.
    let id = match args.first().map(String::as_str) {
        Some("add") => args.get(1),
        Some(_) => args.first(),
        None => None,
    };
    let Some(id) = id else {
        return Err(usage_exit("domain add requires <id> (lasagna domain add payments)"));
    };
    let language = match lang_flag(args) {
        Ok(lang) => lang,
        Err(err) => return Err(usage_exit(&err.message)),
    };
    let layout = match layout_flag(args) {
        Ok(layout) => layout,
        Err(code) => return Err(code),
    };
    let unit = plan_new_unit_with_layout(snapshot, "domain", id, language.as_deref(), layout)
        .map_err(|err| usage_exit(&err.message))?;
    unit_writes(snapshot, &[unit])
}

/// `--layout <flat|dir>`: overrides the kind default layout for the planned
/// unit (manifest `layout` + snapshot `topology_mode`).
fn layout_flag(args: &[String]) -> Result<Option<LayoutStyle>, ExitCode> {
    match flag_value(args, "--layout") {
        Ok(None) => Ok(None),
        Ok(Some(raw)) => match raw.as_str() {
            "flat" => Ok(Some(LayoutStyle::Flat)),
            "dir" => Ok(Some(LayoutStyle::Dir)),
            other => Err(usage_exit(&format!("--layout must be flat|dir (got `{other}`)"))),
        },
        Err(err) => Err(usage_exit(&err.message)),
    }
}

fn unit_writes(snapshot: &WorkspaceSnapshot, planned: &[UnitState]) -> Result<Vec<(PathBuf, String)>, ExitCode> {
    let mut writes = Vec::new();
    for unit in planned {
        let root = unit.root_dir.clone();
        writes.push((root.join("manifest.yaml"), manifest_yaml_for(snapshot, unit).map_err(|err| usage_exit(&err.message))?));
        if unit.control_files.is_some() {
            let agent = super::templates::render_domain_agent(&unit.manifest.id.0).map_err(|err| usage_exit(&err.message))?;
            writes.push((root.join("AGENT.md"), agent));
        }
    }
    let augmented = augment_snapshot(snapshot, planned);
    writes.push((PathBuf::from(REPO_MAP_REL), super::repo_map::render_repo_map(&augmented)));
    Ok(writes)
}

pub fn usage_exit(message: &str) -> ExitCode {
    eprintln!("lasagna: {message}");
    ExitCode(1)
}

fn layout_yaml_text(layout: &LayoutOverride) -> String {
    match layout {
        LayoutOverride::Uniform(style) => style_str(style).to_string(),
        LayoutOverride::PerLayer(map) => {
            let inner = map
                .iter()
                .map(|(kind, style)| format!("{}: {}", layer_name(*kind), style_str(style)))
                .collect::<Vec<_>>()
                .join(", ");
            format!("{{ {inner} }}")
        }
    }
}

fn style_str(style: &LayoutStyle) -> &'static str {
    match style {
        LayoutStyle::Flat => "flat",
        LayoutStyle::Dir => "dir",
    }
}

fn layer_name(kind: LayerKind) -> String {
    format!("{kind:?}").to_lowercase()
}

pub fn topology_of(layout: &LayoutOverride) -> TopologyLayout {
    match layout {
        LayoutOverride::Uniform(LayoutStyle::Flat) => TopologyLayout::Flat,
        LayoutOverride::Uniform(LayoutStyle::Dir) => TopologyLayout::Dir,
        LayoutOverride::PerLayer(map) => TopologyLayout::Hybrid(map.clone()),
    }
}
/// Canonical manifest.yaml text for a planned unit (strict-parseable, no
/// anchors; the P0 skeleton carries metadata only per ARCH §9.1).
pub fn manifest_yaml_for(_snapshot: &WorkspaceSnapshot, unit: &UnitState) -> Result<String, PluginErr> {
    let manifest = &unit.manifest;
    let allowed = manifest
        .allowed_layers
        .as_ref()
        .map(|layers| layers.iter().map(|kind| layer_name(*kind)).collect::<Vec<_>>().join(", "))
        .unwrap_or_default();
    let layout = manifest.layout.as_ref().map(|l| layout_yaml_text(l)).unwrap_or_else(|| "dir".into());
    let mode = if manifest.contract_mode == ContractMode::Owned { "owned" } else { "consumer" };
    let mut out = String::new();
    out.push_str(&format!("id: {}\n", manifest.id.0));
    out.push_str(&format!("kind: {}\n", manifest.kind.map(super::scaffold_plan::kind_str).unwrap_or("domain")));
    out.push_str(&format!("language: {}\n", manifest.language));
    out.push_str(&format!("contract_mode: {mode}\n"));
    out.push_str("reachability:\n  discovery: static\n");
    out.push_str(&format!("allowed_layers: [{allowed}]\n"));
    out.push_str(&format!("layout: {layout}\n"));
    out.push_str(&format!("phase: {}\n", manifest.phase.0));
    out.push_str("owns: []\ndepends_on: []\nquarantined_fakes: {}\n");
    Ok(out)
}

