use std::collections::BTreeMap;
use std::path::PathBuf;

use kernel_ir::idl::config::UnitDefaultConfig;
use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::workspace::{
    ContractMode, ControlFiles, DomainManifest, ReachabilitySpec, UnitId,
    UnitKind, UnitState, WorkspaceSnapshot,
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

pub fn phase_rank(phase: &PhaseId) -> Option<u32> {
    let raw = phase.0.as_str();
    let digits = raw.strip_prefix('P')?;
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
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
    let manifest = DomainManifest {
        id: kernel_ir::idl::workspace::DomainId(id.to_string()),
        kind: Some(kind),
        language: language.unwrap_or(DEFAULT_LANGUAGE).to_string(),
        contract_mode: if kind == UnitKind::Contract { ContractMode::Owned } else { ContractMode::Consumer },
        implements: None,
        reachability: ReachabilitySpec { discovery: kernel_ir::idl::workspace::DiscoveryMode::Static, entrypoint: None },
        allowed_layers: Some(defaults.allowed_layers.clone()),
        layout: Some(defaults.layout.clone()),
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
        topology_mode: super::manifest_text::topology_of(&defaults.layout),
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

fn lang_flag(args: &[String]) -> Result<Option<String>, PluginErr> {
    flag_value(args, "--language").or_else(|_| flag_value(args, "--lang"))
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

/// `lasagna domain add <id> [--language <l>]`: atomic P0 domain skeleton
/// (manifest.yaml, AGENT.md, REPO_MAP.md regen).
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
    let unit = plan_new_unit(snapshot, "domain", id, language.as_deref()).map_err(|err| usage_exit(&err.message))?;
    unit_writes(snapshot, &[unit])
}

fn unit_writes(snapshot: &WorkspaceSnapshot, planned: &[UnitState]) -> Result<Vec<(PathBuf, String)>, ExitCode> {
    let mut writes = Vec::new();
    for unit in planned {
        let root = unit.root_dir.clone();
        writes.push((root.join("manifest.yaml"), super::manifest_text::manifest_yaml_for(snapshot, unit).map_err(|err| usage_exit(&err.message))?));
        if unit.control_files.is_some() {
            let agent = super::templates::render_domain_agent(&unit.manifest.id.0).map_err(|err| usage_exit(&err.message))?;
            writes.push((root.join("AGENT.md"), agent));
        }
    }
    let augmented = augment_snapshot(snapshot, planned);
    writes.push((PathBuf::from(REPO_MAP_REL), super::repo_map::render_repo_map(&augmented)));
    Ok(writes)
}

/// `lasagna contract add <ids>... [--language <l>]`: batch-scaffold owned
/// contract units (ARCH §4.1); `extract` plans the P1 contract + the owner
/// re-pin (splice targets resolved by the flow via the IO port).
pub fn plan_contract_cmd(args: &[String], snapshot: &WorkspaceSnapshot) -> Result<Vec<(PathBuf, String)>, ExitCode> {
    let verb = args.first().map(String::as_str).unwrap_or_default();
    match verb {
        "add" => {
            let ids = args[1..].iter().filter(|arg| !arg.starts_with("--")).cloned().collect::<Vec<_>>();
            if ids.is_empty() {
                return Err(usage_exit("contract add requires <ids>... (lasagna contract add billing-events)"));
            }
            let language = match lang_flag(args) {
                Ok(lang) => lang,
                Err(err) => return Err(usage_exit(&err.message)),
            };
            let mut writes = Vec::new();
            for id in &ids {
                let unit = plan_new_unit(snapshot, "contract", id, language.as_deref()).map_err(|err| usage_exit(&err.message))?;
                writes.push((unit.root_dir.join("manifest.yaml"), super::manifest_text::manifest_yaml_for(snapshot, &unit).map_err(|err| usage_exit(&err.message))?));
            }
            Ok(writes)
        }
        "extract" => {
            let (from, out) = (match flag_value(args, "--from") {
                Ok(value) => value,
                Err(err) => return Err(usage_exit(&err.message)),
            }, match flag_value(args, "--out") {
                Ok(value) => value,
                Err(err) => return Err(usage_exit(&err.message)),
            });
            let (Some(from_dom), Some(out_id)) = (from, out) else {
                return Err(usage_exit("contract extract requires --from <dom> --out <id> (ARCH §4.1)"));
            };
            let owner = UnitId(from_dom.clone());
            if !snapshot.units.contains_key(&owner) {
                return Err(usage_exit(&format!("contract extract source unit `{from_dom}` not found")));
            }
            let mut unit = plan_new_unit(snapshot, "contract", &out_id, None).map_err(|err| usage_exit(&err.message))?;
            unit.manifest.phase = PhaseId("P1".into());
            let mut writes = vec![(unit.root_dir.join("manifest.yaml"), super::manifest_text::manifest_yaml_for(snapshot, &unit).map_err(|err| usage_exit(&err.message))?)];
            let augmented = augment_snapshot(snapshot, &[unit]);
            writes.push((PathBuf::from(REPO_MAP_REL), super::repo_map::render_repo_map(&augmented)));
            Ok(writes)
        }
        "pin" => Err(usage_exit("contract pin is dispatched by the flow (consumer pin splices)")),
        other => Err(usage_exit(&format!("unknown contract subcommand `{other}` (add|extract|pin)"))),
    }
}

pub fn usage_exit(message: &str) -> ExitCode {
    eprintln!("lasagna: {message}");
    ExitCode(1)
}
