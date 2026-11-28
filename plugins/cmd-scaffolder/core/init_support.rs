use std::path::PathBuf;

use kernel_ir::idl::config::UnitRootRule;
use kernel_ir::idl::workspace::{BaselineEntry, BaselineFile, ContractMode, UnitKind, UnitState, WorkspaceSnapshot};

/// p3stab A4-T2: the `lasagna init` topology flags (`--unit-root`, `--allow`,
/// `--legacy`, `--adopt`), parsed once and applied to both the augmented
/// `WorkspaceSnapshot` plan and the synthesized control plane so they stop
/// being silently ignored after validation.
#[derive(Debug, Clone, Default)]
pub struct InitFlagPlan {
    /// Extra `topology.units.unit_roots` glob keys (`--unit-root <glob>`).
    pub unit_roots: Vec<String>,
    /// Extra `topology.root_allowlist` entries (`--allow <path>`).
    pub allow: Vec<String>,
    /// Extra `topology.legacy_paths` entries (`--legacy <dir>`).
    pub legacy: Vec<String>,
    /// `--adopt`: explicit acknowledgment that existing snapshot units are
    /// adopted at their snapshot phases (day-1 posture stays truthful).
    pub adopt: bool,
}

impl InitFlagPlan {
    pub fn is_default(&self) -> bool {
        self.unit_roots.is_empty() && self.allow.is_empty() && self.legacy.is_empty() && !self.adopt
    }
}

/// Parse the topology flags off a raw `lasagna init` argv (comma lists and
/// repeated occurrences both accumulate; every flag already passed the
/// unknown-flag whitelist in `build_init_report`).
pub fn parse_init_flag_plan(args: &[String]) -> Result<InitFlagPlan, PluginErr> {
    let collect = |flag: &str| -> Result<Vec<String>, PluginErr> {
        let mut out = Vec::new();
        let mut idx = 0;
        while idx < args.len() {
            if args[idx] == flag {
                let Some(value) = args.get(idx + 1) else {
                    return Err(PluginErr {
                        code: "SCAFFOLD_USAGE".into(),
                        message: format!("`{flag}` requires a value"),
                    });
                };
                for part in value.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    if !out.contains(&part.to_string()) {
                        out.push(part.to_string());
                    }
                }
                idx += 2;
                continue;
            }
            idx += 1;
        }
        Ok(out)
    };
    Ok(InitFlagPlan {
        unit_roots: collect("--unit-root")?,
        allow: collect("--allow")?,
        legacy: collect("--legacy")?,
        adopt: args.iter().any(|arg| arg == "--adopt"),
    })
}

/// Normalize a `--unit-root` glob into a `unit_roots` map key: a bare root
/// (`services`) gains the `/*` suffix; an already-globbed key passes through.
fn normalize_unit_root_key(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.contains('*') {
        trimmed.to_string()
    } else {
        format!("{trimmed}/*")
    }
}

/// Apply the flag plan to a snapshot clone: the augmented snapshot (REPO_MAP,
/// day-1 baseline, posture) and the scaffold planner then see the exact
/// topology the flags requested instead of the silent no-op.
pub fn apply_init_flags_to_snapshot(
    snapshot: &WorkspaceSnapshot,
    plan: &InitFlagPlan,
) -> WorkspaceSnapshot {
    let mut flagged = snapshot.clone();
    for entry in &plan.allow {
        if !flagged.config.topology.root_allowlist.contains(entry) {
            flagged.config.topology.root_allowlist.push(entry.clone());
        }
    }
    for dir in &plan.legacy {
        if !flagged.config.topology.legacy_paths.contains(dir) {
            flagged.config.topology.legacy_paths.push(dir.clone());
        }
    }
    for glob in &plan.unit_roots {
        flagged
            .config
            .topology
            .units
            .unit_roots
            .entry(normalize_unit_root_key(glob))
            .or_insert_with(|| UnitRootRule { kind: None, from_manifest: true });
    }
    flagged
}

/// Splice the flag plan into a control-plane YAML (the bootstrap synthesis
/// writes this text as `lasagna.yaml`): `root_allowlist` gains the `--allow`
/// entries, `legacy_paths` the `--legacy` dirs, and `unit_roots` the
/// `--unit-root` globs (as `from_manifest: true` rules). A default plan
/// returns the template untouched.
pub fn apply_init_flags_to_control_plane(raw: &str, plan: &InitFlagPlan) -> String {
    if plan.is_default() {
        return raw.to_string();
    }
    let mut out_lines: Vec<String> = Vec::new();
    let mut in_allowlist = false;
    for line in raw.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("- \"") && in_allowlist {
            out_lines.push(line.to_string());
            // Insert extra allowlist entries after the last list item of the
            // block: the template's root_allowlist ends with `- "docs/**"`.
            if trimmed == "- \"docs/**\"" {
                for entry in &plan.allow {
                    out_lines.push(format!("    - \"{entry}\""));
                }
            }
            continue;
        }
        in_allowlist = line.trim_start().starts_with("root_allowlist:");
        if line.trim_start() == "legacy_paths: []" {
            let quoted: Vec<String> = plan.legacy.iter().map(|d| format!("\"{d}\"")).collect();
            let indent = line[..line.find("legacy_paths").unwrap_or(0)].to_string();
            out_lines.push(format!("{indent}legacy_paths: [{}]", quoted.join(", ")));
            continue;
        }
        if trimmed.starts_with("\"infra/*\":") {
            out_lines.push(line.to_string());
            for glob in &plan.unit_roots {
                let key = normalize_unit_root_key(glob);
                out_lines.push(format!("      \"{key}\": {{ from_manifest: true }}"));
            }
            continue;
        }
        out_lines.push(line.to_string());
    }
    let mut out = out_lines.join("\n");
    if raw.ends_with('\n') {
        out.push('\n');
    }
    out
}


/// Day-1 baseline entries from in-memory L1–L3 static checks over the
/// snapshot (no pipeline binding: `cmd-scaffolder` cannot call
/// `domains/*`). Only findings whose `rule_id` names a diagnostic the
/// pipeline itself emits become entries, so every entry can ratchet-match
/// a real diagnostic later:
/// - L3 `lifecycle-sdd/anchor-missing`: unit has no phase anchor for its
///   current phase.
/// - L3 `lifecycle-sdd/missing-contract`: a `depends_on` pin names a
///   contract absent from the snapshot.
/// - L1 `rule-topology/zero-phantom-ownership`: a domain/kernel unit with
///   `contract_mode: owned` collides with a `contracts/<id>` unit.
/// `normalized_ast_hash` is empty: the entry is a debt marker for the
/// (rule, file) pair, matching any AST state until pruned.
pub fn day1_baseline_entries(snapshot: &WorkspaceSnapshot) -> Vec<BaselineEntry> {
    let mut entries: Vec<BaselineEntry> = Vec::new();
    let mut units: Vec<&UnitState> = snapshot.units.values().collect();
    units.sort_by(|a, b| a.manifest.id.0.cmp(&b.manifest.id.0));
    for unit in units {
        let manifest_path = unit.root_dir.join("manifest.yaml");
        if !unit.manifest.phase_anchors.contains_key(&unit.manifest.phase) {
            entries.push(BaselineEntry {
                rule_id: "lifecycle-sdd/anchor-missing".into(),
                file: manifest_path.clone(),
                normalized_ast_hash: String::new(),
            });
        }
        for pin in &unit.manifest.depends_on {
            if !snapshot.contracts.contains_key(&pin.contract_id) {
                entries.push(BaselineEntry {
                    rule_id: "lifecycle-sdd/missing-contract".into(),
                    file: manifest_path.clone(),
                    normalized_ast_hash: String::new(),
                });
            }
        }
        if unit.manifest.contract_mode == ContractMode::Owned
            && matches!(unit.manifest.kind, Some(UnitKind::Domain) | Some(UnitKind::Kernel))
        {
            let contract_root = format!("contracts/{}", unit.manifest.id.0);
            if snapshot
                .units
                .values()
                .any(|other| other.root_dir.to_string_lossy() == contract_root)
            {
                entries.push(BaselineEntry {
                    rule_id: "rule-topology/zero-phantom-ownership".into(),
                    file: PathBuf::from(&contract_root).join("manifest.yaml"),
                    normalized_ast_hash: String::new(),
                });
            }
        }
    }
    entries
}

pub fn render_baseline(entries: &[BaselineEntry]) -> String {
    let baseline = BaselineFile { schema_version: 1, entries: entries.to_vec() };
    serde_json::to_string_pretty(&baseline).unwrap_or_else(|_| "{\n  \"schema_version\": 1,\n  \"entries\": []\n}".into())
}

/// AGENTS.md fence body for `init`, byte-identical in shape to
/// `sync-harnesses`' `render_summary_fence` (mirrored here because the DAG
/// law forbids `cmd-scaffolder` binding that plugin).
pub fn render_init_fence_body(snapshot: &WorkspaceSnapshot) -> String {
    let mut phases: Vec<(String, usize)> = Vec::new();
    for unit in snapshot.units.values() {
        match phases.iter_mut().find(|(p, _)| *p == unit.manifest.phase.0) {
            Some((_, count)) => *count += 1,
            None => phases.push((unit.manifest.phase.0.clone(), 1)),
        }
    }
    phases.sort();
    let posture: Vec<String> = phases
        .iter()
        .map(|(p, c)| format!("{p}:{c}"))
        .collect();
    let top = posture
        .last()
        .map(|p| p.split(':').next().unwrap_or("P0").to_string())
        .unwrap_or_else(|| "P0".into());
    let total: usize = phases.iter().map(|(_, c)| c).sum();
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("- **Active Phase:** `{top}` ({total} unit(s) at the top phase)."));
    lines.push(format!("- **Phase Posture:** `{}`.", posture.join(" ")));
    lines.push("- **DAG Law:** `domains/*` and `plugins/*` bind ONLY via `contracts/kernel-ir` and `contracts/plugin-abi`.".into());
    lines.push("- **Resource Profile:** Default `LASAGNA_RES=min` (`just check`, `just build`).".into());
    lines.join("\n")
}

/// Inject (or append) the `<!-- lasagna:begin -->` fenced body into
/// `AGENTS.md`, mirroring `sync-harnesses`' fence injection.
pub fn inject_fence(existing: &str, fence_body: &str) -> String {
    const BEGIN: &str = "<!-- lasagna:begin -->";
    const END: &str = "<!-- lasagna:end -->";
    match (existing.find(BEGIN), existing.find(END)) {
        (Some(b), Some(e)) if e > b => {
            let head = &existing[..b + BEGIN.len()];
            let tail = &existing[e..];
            format!("{head}\n{fence_body}\n{tail}")
        }
        _ => {
            let mut out = existing.trim_end().to_string();
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&format!("\n{BEGIN}\n{fence_body}\n{END}\n"));
            out
        }
    }
}

/// Canonical default control plane for bootstrap `lasagna init` on a repo
/// with no prior `lasagna.yaml` (ARCH §8.7 step 3): the embedded
/// schema-valid template (`assets/lasagna.yaml.tmpl`) — anchor-free,
/// duplicate-free — written alongside `lasagna.lock` and the day-1
/// baseline, and parsed into the resolved config for the CLI's
/// synthesized bootstrap snapshot.
pub const DEFAULT_CONTROL_PLANE_YAML: &str = include_str!("../assets/lasagna.yaml.tmpl");

pub fn default_control_plane_yaml() -> &'static str {
    DEFAULT_CONTROL_PLANE_YAML
}

pub fn default_control_plane() -> Result<kernel_ir::idl::config::ResolvedGlobalConfig, String> {
    serde_yml::from_str(DEFAULT_CONTROL_PLANE_YAML)
        .map_err(|err| format!("default control plane template is not schema-valid: {err}"))
}
