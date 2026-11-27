use std::path::PathBuf;

use kernel_ir::idl::reports::{InitBaselineCluster, InitReport};
use kernel_ir::idl::lifecycle::ApprovalPolicy;
use kernel_ir::idl::telemetry::{
    AgentAction, AgentActionKind, Diagnostic, LayerStatus,
};
use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::workspace::{ContractMode, UnitKind, WorkspaceSnapshot};
use plugin_abi::idl::hooks::PluginErr;

use super::scaffold_plan::manifest_yaml_for;
use super::scaffold_plan::{
    augment_snapshot, schema_rank, BANNED_ID_SUFFIXES, BASELINE_REL, LOCKFILE_REL, REPO_MAP_REL,
};

/// Scaffold mass floor below which `init` emits the low-mass ROI warning
/// (ARCH §8.6: repos under 5,000 LOC).
pub const LOW_MASS_LOC_FLOOR: u64 = 5_000;

/// Render `REPO_MAP.md` from a `WorkspaceSnapshot`.
///
/// Byte-identical to `domains/pipeline`'s `build_repo_map_markdown`: the
/// strict parity check in the writer port compares the on-disk map against
/// that renderer, so both must agree line-for-line (both are pure functions
/// over the same IR; `cmd-scaffolder` cannot bind `domains/*` per the DAG
/// law, so the table format is mirrored here).
pub fn render_repo_map(snapshot: &WorkspaceSnapshot) -> String {
    let mut title_phase = snapshot
        .lifecycle_schema
        .phases
        .first()
        .map(|spec| spec.id.0.clone())
        .unwrap_or_else(|| snapshot.lifecycle_schema.initial_phase.0.clone());
    let mut rows: Vec<(String, &'static str, String, &'static str, String)> = Vec::new();
    for (uid, unit) in &snapshot.units {
        let phase = unit.manifest.phase.0.clone();
        if schema_rank(snapshot, &unit.manifest.phase)
            > schema_rank(snapshot, &PhaseId(title_phase.clone()))
        {
            title_phase = phase.clone();
        }
        let mode = match unit.manifest.contract_mode {
            ContractMode::Owned => "owned",
            ContractMode::Consumer => "consumer",
        };
        let deps = if unit.manifest.depends_on.is_empty() {
            "—".to_string()
        } else {
            unit.manifest
                .depends_on
                .iter()
                .map(|pin| pin.contract_id.0.clone())
                .collect::<Vec<String>>()
                .join(", ")
        };
        rows.push((uid.0.clone(), kind_str(unit.manifest.kind), phase, mode, deps));
    }
    rows.sort();
    let mut out = String::new();
    out.push_str(&format!("# REPO_MAP.md (Phase: {title_phase})\n\n"));
    out.push_str("| Unit | Kind | Phase | Mode | Depends On |\n");
    out.push_str("|---|---|---|---|---|\n");
    for (unit, kind, phase, mode, deps) in rows {
        out.push_str(&format!("| `{unit}` | `{kind}` | `{phase}` | `{mode}` | {deps} |\n"));
    }
    out
}

fn kind_str(kind: Option<UnitKind>) -> &'static str {
    match kind {
        Some(UnitKind::Domain) | None => "domain",
        Some(UnitKind::Kernel) => "kernel",
        Some(UnitKind::Plugin) => "plugin",
        Some(UnitKind::Contract) => "contract",
        Some(UnitKind::App) => "app",
        Some(UnitKind::Frontend) => "frontend",
        Some(UnitKind::Platform) => "platform",
        Some(UnitKind::Package) => "package",
        Some(UnitKind::Infra) => "infra",
    }
}

fn parse_init_flag_value(args: &[String], flag: &str) -> Result<Option<String>, PluginErr> {
    let mut iter = args.iter().enumerate();
    while let Some((idx, arg)) = iter.next() {
        if arg != flag {
            continue;
        }
        return match args.get(idx + 1) {
            Some(value) => Ok(Some(value.clone())),
            None => Err(PluginErr {
                code: "SCAFFOLD_USAGE".into(),
                message: format!("`{flag}` requires a value"),
            }),
        };
    }
    Ok(None)
}

fn parse_init_flag_list(args: &[String], flag: &str) -> Result<Vec<String>, PluginErr> {
    match parse_init_flag_value(args, flag)? {
        Some(raw) => Ok(raw.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect()),
        None => Ok(Vec::new()),
    }
}

/// Plan the 2PC `lasagna init` write batch (ARCH §8.7): lockfile pin,
/// day-1 baseline, REPO_MAP.md regen, and `--domain` P0 skeletons, plus the
/// matching `InitReport` for the report sink.
///
/// `sniffed` carries the build manifests the flow auto-sniffed at the repo
/// root (`"Cargo.toml (rust)"`, …): they name the detected languages when
/// the snapshot holds no units yet and are reported in the commit steps.
/// Existing snapshot units are adopted at their snapshot phases — init
/// never fabricates a phase for them.
pub fn build_init_report(
    args: &[String],
    snapshot: &WorkspaceSnapshot,
    sniffed: &[String],
) -> Result<(InitReport, Vec<(PathBuf, String)>), PluginErr> {
    let cfg = &snapshot.config;
    let domains = parse_init_flag_list(args, "--domain")?;
    let preset_override = parse_init_flag_value(args, "--preset")?;
    let languages = parse_init_flag_list(args, "--lang")?;
    let unknown = args.iter().skip(1).filter(|a| a.starts_with("--")).find(|a| {
        !matches!(a.as_str(), "--yes" | "--domain" | "--preset" | "--lang" | "--unit-root" | "--allow" | "--legacy" | "--adopt")
    });
    if let Some(flag) = unknown {
        return Err(PluginErr {
            code: "SCAFFOLD_USAGE".into(),
            message: format!("unknown init flag `{flag}`"),
        });
    }
    let mut planned_units = Vec::new();
    let mut writes: Vec<(PathBuf, String)> = Vec::new();
    for domain in &domains {
        let unit = super::scaffold_plan::plan_new_unit(snapshot, "domain", domain, languages.first().map(String::as_str))?;
        planned_units.push(unit);
    }
    for unit in &planned_units {
        let root = PathBuf::from(&unit.root_dir);
        writes.push((root.join("manifest.yaml"), manifest_yaml_for(snapshot, unit)?));
        if matches!(unit.manifest.kind, Some(UnitKind::Domain) | Some(UnitKind::Kernel)) {
            writes.push((root.join("AGENT.md"), super::templates::render_domain_agent(&unit.manifest.id.0)?));
        }
    }
    let augmented = augment_snapshot(snapshot, &planned_units);
    writes.push((PathBuf::from(REPO_MAP_REL), render_repo_map(&augmented)));
    let baseline_entries = super::init_support::day1_baseline_entries(&augmented);
    writes.push((PathBuf::from(BASELINE_REL), super::init_support::render_baseline(&baseline_entries)));
    let lock_text = super::preset_plan::render_lockfile(&augmented)?;
    writes.push((PathBuf::from(LOCKFILE_REL), lock_text));
    let preset_ref = preset_override
        .or_else(|| Some(cfg.lifecycle.preset.clone()))
        .unwrap_or_default();
    let existing_units = augmented.units.len() - planned_units.len();
    let mut phase_posture = std::collections::BTreeMap::new();
    for unit in augmented.units.values() {
        *phase_posture.entry(unit.manifest.phase.clone()).or_insert(0u32) += 1;
    }
    let posture = phase_posture
        .iter()
        .map(|(phase, count)| format!("{}:{count}", phase.0))
        .collect::<Vec<_>>()
        .join(" ");
    let baseline_frozen = baseline_entries
        .iter()
        .filter(|entry| {
            augmented
                .units
                .values()
                .find(|unit| entry.file.starts_with(&unit.root_dir))
                .map(|unit| schema_rank(snapshot, &unit.manifest.phase) >= 3)
                .unwrap_or(false)
        })
        .count() as u32;
    let mut commit_steps = vec![
        format!("Pinned preset `{preset_ref}` + {} plugins → lasagna.lock", augmented.locked_plugins.len()),
        format!("Adopted {existing_units} existing unit(s) at their snapshot phases ({posture})"),
        format!("Wrote day-1 baseline (.lasagna/baseline.json; {} real L1–L3 entries; existing baselines are never clobbered by the adapter)", baseline_entries.len()),
        "Synced REPO_MAP.md from the workspace snapshot".into(),
    ];
    if !sniffed.is_empty() {
        commit_steps.push(format!("Auto-sniffed build manifests: {}", sniffed.join(", ")));
    }
    if !planned_units.is_empty() {
        commit_steps.insert(
            2,
            format!("Scaffolded {} P0 domain skeleton(s) (manifest.yaml + AGENT.md)", planned_units.len()),
        );
    }
    let rollback_steps = vec![
        "Purged staging dir .lasagna/tmp/init/".to_string(),
        "Renamed pre-init originals back from .lasagna/tmp/init/backup/ (2PC rollback)".to_string(),
    ];
    let unmapped = augmented.unmapped_files.len() as u32;
    let clusters = if unmapped > 0 {
        vec![InitBaselineCluster {
            cluster: "unmapped-files".into(),
            count: unmapped,
            worst_unit: "(repo-root)".into(),
            impact: "files outside unit roots/root_allowlist; map or allowlist them".into(),
        }]
    } else {
        Vec::new()
    };
    let failures: Vec<Diagnostic> = Vec::new();
    let report = InitReport {
        trace_id: trace_id_of(&augmented),
        // The wall clock lives in the flow layer: core/ stays pure (no
        // std::time), so the flow stamps elapsed_ms around this call.
        elapsed_ms: 0,
        preset_ref,
        flags_summary: Some(args[1..].join(" ")).filter(|s| !s.is_empty()),
        brownfield_loc: file_mass(&augmented),
        detected_lang: if augmented.units.is_empty() {
            sniffed.first().cloned().unwrap_or_else(|| "unknown".into())
        } else {
            dominant_language(&augmented)
        },
        harness_count: augmented.units.values().filter(|u| u.control_files.is_some()).count() as u32,
        aborted: false,
        low_mass_warning: file_mass(&augmented) < LOW_MASS_LOC_FLOOR,
        commit_steps,
        rollback_steps,
        baseline_clusters: clusters,
        failures,
        layer_health: [LayerStatus::Pass; 7],
        phase_posture,
        legacy_dirs: augmented.legacy_paths.len() as u32,
        legacy_loc: 0,
        baseline_total: baseline_entries.len() as u32,
        baseline_frozen,
        repro_command: Some(format!("lasagna init {}", args[1..].join(" "))).filter(|s| s.trim() != "lasagna init"),
        exit_code: 0,
        next_actions: vec![
            AgentAction {
                id: "ctx".into(),
                kind: AgentActionKind::Context,
                label: Some("Pack workspace context".into()),
                safe_auto: true,
                requires_approval: None,
                argv: vec!["lasagna".into(), "ctx".into(), "--contracts-all".into()],
                mcp: None,
            },
            AgentAction {
                id: "check".into(),
                kind: AgentActionKind::Inspect,
                label: Some("Run the L0-L6 gate".into()),
                safe_auto: true,
                requires_approval: Some(ApprovalPolicy::Auto),
                argv: vec!["lasagna".into(), "check".into()],
                mcp: None,
            },
        ],
    };
    Ok((report, writes))
}

fn trace_id_of(snapshot: &WorkspaceSnapshot) -> [u8; 16] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(snapshot.repo_root.to_string_lossy().as_bytes());
    hasher.update(&snapshot.units.len().to_le_bytes());
    hasher.update(&snapshot.contracts.len().to_le_bytes());
    let mut out = [0u8; 16];
    out.copy_from_slice(&hasher.finalize().as_bytes()[..16]);
    out
}

/// Inspection mass available from the snapshot: tracked unit file count
/// (root files + layer files). The flow layer overlays the adapter-measured
/// LOC before the report is sunk.
pub fn file_mass(snapshot: &WorkspaceSnapshot) -> u64 {
    snapshot
        .units
        .values()
        .map(|unit| unit.root_files.len() as u64 + unit.layers.values().map(Vec::len).sum::<usize>() as u64)
        .sum()
}

fn dominant_language(snapshot: &WorkspaceSnapshot) -> String {
    let mut counts = std::collections::BTreeMap::new();
    for unit in snapshot.units.values() {
        *counts.entry(unit.manifest.language.clone()).or_insert(0u32) += 1;
    }
    counts
        .into_iter()
        .max_by_key(|(_, count)| *count)
        .map(|(lang, count)| format!("{lang} ({count} units)"))
        .unwrap_or_else(|| "unknown".into())
}

pub fn init_low_mass_report_fixup(report: &mut InitReport, measured_loc: u64) {
    report.brownfield_loc = measured_loc;
    report.low_mass_warning = measured_loc < LOW_MASS_LOC_FLOOR;
}

/// Legal unit id per `topology.banned_stems` / `banned_patterns` (the
/// trailing-suffix pattern family `...(_vN|_old|_copy|\.bak)$` etc.).
pub fn unit_id_is_legal(id: &str, snapshot: &WorkspaceSnapshot) -> Result<(), PluginErr> {
    let cfg = &snapshot.config;
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        return Err(PluginErr {
            code: "SCAFFOLD_USAGE".into(),
            message: format!("unit id `{id}` must be lowercase kebab-case"),
        });
    }
    if cfg.topology.banned_stems.iter().any(|stem| stem == id) {
        return Err(PluginErr {
            code: "SCAFFOLD_USAGE".into(),
            message: format!("unit id `{id}` matches topology.banned_stems"),
        });
    }
    for suffix in BANNED_ID_SUFFIXES {
        if id.ends_with(suffix) {
            return Err(PluginErr {
                code: "SCAFFOLD_USAGE".into(),
                message: format!("unit id `{id}` matches a banned trailing pattern ({suffix})"),
            });
        }
    }
    Ok(())
}
