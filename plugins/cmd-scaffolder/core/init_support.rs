// lasagna-ignore: ctx-bpe/token-budget (reason: init flag parsing + control-plane synthesis + baseline/fence rendering support; split blocked until P4, until: P4, approved_by: p3-remediation)
use std::path::PathBuf;

use kernel_ir::idl::config::UnitRootRule;
use kernel_ir::idl::workspace::{BaselineEntry, BaselineFile, ContractMode, UnitKind, UnitState, WorkspaceSnapshot};
use plugin_abi::idl::hooks::{PluginErr, RepoMapSummary, RepoMapUnitEntry};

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

/// Pure structural splice of the flag plan into a control-plane YAML
/// (the bootstrap synthesis writes this text as `lasagna.yaml`):
/// `root_allowlist` gains the `--allow` entries, `legacy_paths` the
/// `--legacy` dirs, and `unit_roots` the `--unit-root` globs (as
/// `from_manifest: true` rules). A default plan returns the template
/// untouched.
///
/// p3 (WO Agent 2): the splice is a `serde_yml::Value` STRUCTURAL transform
/// (parse → mutate mappings/sequences → re-serialize → re-parse guard) —
/// the old line-matcher keyed on brittle template literals like
/// `- "docs/**"`, `legacy_paths: []` and `"infra/*":`. The transform honors
/// `yaml_strict` (reject anchors/aliases and duplicate mapping keys before
/// parsing; the serializer never emits any). A raw text that fails the
/// strict parse is an `Err` — the caller decides whether to pass it through
/// untouched (never a partial, line-level guess).
pub fn apply_init_flags_structural(raw: &str, plan: &InitFlagPlan) -> Result<String, String> {
    if plan.is_default() {
        return Ok(raw.to_string());
    }
    apply_init_flags_to_value(raw, plan)
}

/// Strict YAML parse for control-plane edits: rejects anchor/alias tokens
/// and duplicate mapping keys (`yaml_strict`) before `serde_yml` resolves
/// them, then parses the document.
fn parse_strict_yaml(raw: &str, label: &str) -> Result<serde_yml::Value, String> {
    reject_anchor_alias_tokens(raw, label)?;
    reject_duplicate_mapping_keys(raw, label)?;
    serde_yml::from_str(raw).map_err(|err| format!("{label} is not valid YAML: {err}"))
}

/// Strict parse used by the consumer-manifest splices
/// (`core/contract_pin`): one shared `yaml_strict` gate for every control
/// document the scaffolder mutates (no duplicated checks per splice).
pub fn parse_strict_value(text: &str) -> Result<serde_yml::Value, String> {
    parse_strict_yaml(text, "manifest")
}

/// `yaml_strict.reject_anchors_aliases`: any anchor (`&name`) or alias
/// (`*name`) token outside quoted scalars and comments rejects the
/// document — anchors would let one blob alias control-plane state that
/// the kernel cannot attribute to a single source.
fn reject_anchor_alias_tokens(raw: &str, label: &str) -> Result<(), String> {
    for line in raw.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with('#') {
            continue;
        }
        // Strip quoted spans so glob keys like "infra/*" or strings
        // containing `&`/`*` do not false-positive.
        let unquoted = strip_quoted_spans(line);
        let mut chars = unquoted.char_indices();
        while let Some((idx, ch)) = chars.next() {
            if (ch == '&' || ch == '*')
                && unquoted[idx + 1..]
                    .chars()
                    .next()
                    .is_some_and(|next| next.is_alphanumeric() || next == '_')
                && (idx == 0 || {
                    let prev = unquoted[..idx].chars().next_back().unwrap_or(' ');
                    prev.is_whitespace() || prev == ':' || prev == '-'
                })
            {
                return Err(format!(
                    "{label} uses YAML anchors/aliases (`{}`), rejected by yaml_strict",
                    unquoted.trim()
                ));
            }
        }
    }
    Ok(())
}

fn strip_quoted_spans(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut quote: Option<char> = None;
    let mut chars = line.chars();
    while let Some(ch) = chars.next() {
        match quote {
            Some(q) => {
                if ch == q {
                    quote = None;
                }
            }
            None => {
                if ch == '"' || ch == '\'' {
                    quote = Some(ch);
                } else {
                    out.push(ch);
                }
            }
        }
    }
    out
}

/// `yaml_strict.reject_duplicate_keys`: the same mapping key under the
/// same parent rejects the document (`serde_yml` silently keeps the last
/// one, which would let a duplicated pin or allowlist entry shadow its
/// twin — the old line-splicer never looked). Parent-aware: a stack tracks
/// the enclosing block keys so `defaults.<kind>.allowed_layers` repeating
/// across sibling kinds is legal, and sequence items get unique sentinels
/// so identical keys inside different `depends_on` entries are too.
fn reject_duplicate_mapping_keys(raw: &str, label: &str) -> Result<(), String> {
    // (indent, parent-path) of every mapping key seen, keyed by parent path.
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut stack: Vec<(usize, String)> = Vec::new();
    let mut item_seq = 0usize;
    for line in raw.lines() {
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = line.len() - trimmed.len();
        if trimmed.starts_with("- ") || trimmed == "-" {
            // A new sequence item: unique sentinel so the item's inner keys
            // never collide across entries at the same indent.
            item_seq += 1;
            while stack.last().is_some_and(|(item_indent, _)| *item_indent >= indent) {
                stack.pop();
            }
            stack.push((indent, format!("#item{item_seq}")));
            continue;
        }
        let Some((key, _rest)) = trimmed.split_once(':') else {
            continue;
        };
        let key = key.trim();
        if key.is_empty() {
            continue;
        }
        while stack.last().is_some_and(|(item_indent, _)| *item_indent >= indent) {
            stack.pop();
        }
        let parent: String = stack
            .iter()
            .map(|(_, key)| key.as_str())
            .collect::<Vec<_>>()
            .join("/");
        let occurrence = format!("{parent}/{key}");
        if !seen.insert(occurrence) {
            return Err(format!(
                "{label} declares mapping key `{key}` twice under `{parent}`, rejected by yaml_strict",
            ));
        }
        stack.push((indent, key.to_string()));
    }
    Ok(())
}

fn append_unique_strings(sequence: &mut serde_yml::Value, entries: &[String]) {
    let Some(list) = sequence.as_sequence_mut() else { return };
    for entry in entries {
        let value = serde_yml::Value::String(entry.clone());
        if !list.contains(&value) {
            list.push(value);
        }
    }
}

fn apply_init_flags_to_value(raw: &str, plan: &InitFlagPlan) -> Result<String, String> {
    // Value semantics (p3 finish: the purity rule fires on `&mut` tokens
    // in core/ call texts — the topology mapping is cloned out, edited as
    // an owned value, and re-inserted before serialization).
    let doc = parse_strict_yaml(raw, "control plane")?;
    let mut topology = doc
        .get("topology")
        .and_then(serde_yml::Value::as_mapping)
        .cloned()
        .ok_or_else(|| "control plane has no `topology` mapping".to_string())?;
    // `--allow` → topology.root_allowlist (sequence, appended when new).
    if !plan.allow.is_empty() {
        if let Some(allowlist) = topology.get_mut("root_allowlist") {
            append_unique_strings(allowlist, &plan.allow);
        }
    }
    // `--legacy` → topology.legacy_paths (empty `[]` becomes the entries).
    if !plan.legacy.is_empty() {
        let entries: Vec<serde_yml::Value> = plan
            .legacy
            .iter()
            .map(|dir| serde_yml::Value::String(dir.clone()))
            .collect();
        match topology.get_mut("legacy_paths") {
            Some(legacy) => {
                if let Some(list) = legacy.as_sequence_mut() {
                    for entry in entries {
                        if !list.contains(&entry) {
                            list.push(entry);
                        }
                    }
                }
            }
            None => {
                topology.insert(
                    serde_yml::Value::String("legacy_paths".into()),
                    serde_yml::Value::Sequence(entries),
                );
            }
        }
    }
    // `--unit-root` → topology.units.unit_roots (new `from_manifest: true`
    // rule keys; an existing key is left untouched — its rule wins).
    if !plan.unit_roots.is_empty() {
        if let Some(roots) = topology
            .get_mut("units")
            .and_then(|units| units.as_mapping_mut())
            .and_then(|units| units.get_mut("unit_roots"))
            .and_then(|roots| roots.as_mapping_mut())
        {
            for glob in &plan.unit_roots {
                let key = normalize_unit_root_key(glob);
                let key_value = serde_yml::Value::String(key);
                if !roots.contains_key(&key_value) {
                    let mut rule = serde_yml::Mapping::new();
                    rule.insert(
                        serde_yml::Value::String("from_manifest".into()),
                        serde_yml::Value::Bool(true),
                    );
                    roots.insert(key_value, serde_yml::Value::Mapping(rule));
                }
            }
        }
    }
    let mut doc = doc;
    if let Some(root) = doc.as_mapping_mut() {
        root.insert(
            serde_yml::Value::String("topology".into()),
            serde_yml::Value::Mapping(topology),
        );
    }
    let out = serde_yml::to_string(&doc)
        .map_err(|err| format!("control plane re-serialization failed: {err}"))?;
    // Round-trip guard: the synthesized text must strict-parse again (and
    // therefore load under ResolvedGlobalConfig's deny_unknown_fields).
    parse_strict_yaml(&out, "synthesized control plane")?;
    Ok(out)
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

/// Fenced summary body for `init`, rendered by the parity-mirrored
/// `core/templates` module (single cmd-scaffolder copy of the
/// `sync-harnesses::render_summary_fence` bytes; the DAG law forbids
/// binding that plugin).
pub fn render_init_fence_body(snapshot: &WorkspaceSnapshot) -> String {
    let units: Vec<RepoMapUnitEntry> = snapshot
        .units
        .values()
        .map(|unit| RepoMapUnitEntry {
            unit: kernel_ir::idl::workspace::UnitId(unit.manifest.id.0.clone()),
            phase: unit.manifest.phase.clone(),
            depends_on: unit.manifest.depends_on.iter().map(|pin| pin.contract_id.clone()).collect(),
        })
        .collect();
    super::templates::render_summary_fence_body(&RepoMapSummary {
        units,
        config: snapshot.config.clone(),
    })
}

/// Inject (or append) the `<!-- lasagna:begin -->` fenced body into
/// `AGENTS.md`, via the parity-mirrored single copy in
/// `core/templates` (byte-identical to `sync-harnesses`
/// injection).
pub fn inject_fence(existing: &str, fence_body: &str) -> String {
    super::templates::inject_fence(existing, fence_body)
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
