
// lasagna-ignore: ctx-bpe/token-budget (reason: rule schedule engine; split ctx/glob/emit at P4, until: P4, approved_by: p3-boot-slice)
use std::collections::BTreeMap;
use std::path::Path;

use kernel_ir::idl::config::{NamespacesConfig, TopologyConfig};
use kernel_ir::idl::module_ir::{AstCaptureHit, ImportEdge, InlinePragma, LineColSpan, ParsedModule};
use kernel_ir::idl::module_ir::DomainGraph;
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer, Severity};
use kernel_ir::idl::workspace::{DomainId, LayerKind, WorkspaceSnapshot};
use plugin_abi::idl::hooks::RuleEvalInput;
use serde_json::Value;

pub(crate) const PLUGIN_ID: &str = "rule-dag-purity";
pub(crate) const PLUGIN_LAYER: PipelineLayer = PipelineLayer::L3;

pub(crate) const FOREIGN_KERNEL_INVARIANTS: [&str; 2] = ["ABI_PIN_MISMATCH", "CONTAINMENT_VIOLATION"];

#[derive(Clone, Copy)]
pub(crate) enum Gate {
    Always,
    AtMost(u8),
    AtLeast(u8),
    Exact(u8),
}

impl Gate {
    pub(crate) fn parse(text: &str) -> Option<Gate> {
        match text.split_once(':') {
            None => match text {
                "always" => Some(Gate::Always),
                _ => None,
            },
            Some((kind, rank)) => {
                let rank = rank.parse::<u8>().ok()?;
                match kind {
                    "at_most" => Some(Gate::AtMost(rank)),
                    "at_least" => Some(Gate::AtLeast(rank)),
                    "exact" => Some(Gate::Exact(rank)),
                    _ => None,
                }
            }
        }
    }
}

pub(crate) struct RuleDef {
    pub kebab: String,
    pub code: String,
    pub exit: u8,
    pub target: String,
    pub gate: Gate,
    pub hard: bool,
    pub soft: bool,
    pub per_module: bool,
    pub non_suppressible: bool,
}

fn default_non_suppressible() -> Vec<String> {
    rule_defs()
        .iter()
        .filter(|d| d.non_suppressible)
        .map(|d| d.code.clone())
        .chain(FOREIGN_KERNEL_INVARIANTS.iter().map(|s| (*s).to_string()))
        .collect()
}

pub(crate) fn find_def(kebab: &str) -> Option<&'static RuleDef> {
    rule_defs().iter().find(|d| d.kebab == kebab)
}

fn rule_name_form(def: &RuleDef) -> String {
    let name = def.kebab.rsplit('/').next().unwrap_or(def.kebab.as_str());
    name.chars()
        .map(|c| if c == '-' { '_' } else { c.to_ascii_uppercase() })
        .collect()
}

pub(crate) fn layer_str(layer: LayerKind) -> &'static str {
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

pub(crate) fn gate_allows(gate: Gate, rank: Option<u8>) -> bool {
    let r = match rank {
        Some(r) => r,
        None => return matches!(gate, Gate::Always),
    };
    match gate {
        Gate::Always => true,
        Gate::AtMost(max) => r <= max,
        Gate::AtLeast(min) => r >= min,
        Gate::Exact(want) => r == want,
    }
}

pub(crate) use crate::rule_defs;

pub(crate) use plugin_abi::idl::hooks::glob_match;

#[derive(Clone)]
pub(crate) struct RawRule {
    pub rule_id: String,
    pub target: Option<String>,
    pub exclude: Option<String>,
    pub non_inheritable: bool,
    pub params: Value,
}

impl RawRule {
    /// Typed `ConfiguredRule` (off the snapshot's lifecycle schema / config)
    /// down to the shared schedule shape.
    fn from_configured(configured: &kernel_ir::idl::lifecycle::ConfiguredRule) -> RawRule {
        RawRule {
            rule_id: configured.rule_id.0.clone(),
            target: Some(configured.target.clone()),
            exclude: configured.exclude.clone(),
            non_inheritable: configured.non_inheritable,
            params: configured.params.clone(),
        }
    }
}

#[derive(Clone)]
pub(crate) struct UnitInfo {
    pub id: String,
    pub kind: String,
    pub root: String,
    pub phase: Option<String>,
    /// Rank of `phase` from the workspace lifecycle schema, resolved once
    /// at construction — phase ids carry no ordering by spelling.
    pub rank: Option<u8>,
    pub layers: BTreeMap<String, usize>,
    pub owns_tables: Vec<String>,
    pub reads_tables: Vec<String>,
    pub owns_events: Vec<String>,
    pub subscribes_events: Vec<String>,
    pub owns_routes: Vec<String>,
    pub owns_env: Vec<String>,
    pub owns_cache_prefixes: Vec<String>,
    pub entrypoint: Option<String>,
    pub rules: Vec<RawRule>,
    /// PhaseSpec.lexical_bans for the owning unit: (target glob, banned tokens).
    pub lexical_bans: Vec<(String, Vec<String>)>,
}

impl UnitInfo {
    pub(crate) fn phase_rank(&self) -> Option<u8> {
        self.rank
    }
}

/// Rule schedule (WO A2 task 1): phases ranked by the lifecycle schema,
/// each carrying the raw rule entries; the legacy JSON schedule shapes
/// (`active_rules`, bare `rules`, `phase_rules` maps) are gone — the
/// snapshot is the only schedule authority.
enum Schedule {
    Phases(Vec<(u8, Vec<RawRule>)>),
}

pub(crate) struct ActiveRule {
    pub target: String,
    pub exclude: Option<String>,
    pub params: Value,
}

pub(crate) struct RuleCtx<'a> {
    /// Typed rule input (WO A2 task 1): the snapshot, graph, and import
    /// edges ride the `RuleEvalInput` directly — no JSON re-serialization
    /// and no `cfg_section`/`plugin_section` fallback soup.
    pub snapshot: &'a WorkspaceSnapshot,
    pub graph: Option<&'a DomainGraph>,
    pub import_edges: &'a [ImportEdge],
    ranks: BTreeMap<String, u8>,
    pub units: BTreeMap<String, UnitInfo>,
    pub non_suppressible: Vec<String>,
    schedule: Schedule,
    inherit: bool,
    plugin_cfg: Option<&'a Value>,
    topology: &'a TopologyConfig,
    namespaces: &'a NamespacesConfig,
}

fn str_list(v: Option<&Value>) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(list) = v.and_then(Value::as_array) {
        for item in list {
            if let Some(s) = item.as_str() {
                out.push(s.to_string());
            }
        }
    }
    out
}

impl<'a> RuleCtx<'a> {
    pub(crate) fn new(input: &'a RuleEvalInput<'_>) -> RuleCtx<'a> {
        let snapshot = input.snapshot;
        let ranks: BTreeMap<String, u8> = snapshot
            .lifecycle_schema
            .phases
            .iter()
            .map(|spec| (spec.id.0.clone(), spec.rank.min(u8::MAX as u32) as u8))
            .collect();
        let units = Self::parse_units(snapshot, &ranks);
        let non_suppressible = Self::parse_non_suppressible(snapshot);
        let (schedule, inherit) = Self::parse_schedule(snapshot, &ranks);
        let plugin_cfg = snapshot.config.plugin_configs.get(PLUGIN_ID);
        RuleCtx {
            snapshot,
            graph: Some(input.graph),
            import_edges: input.import_edges,
            ranks,
            units,
            non_suppressible,
            schedule,
            inherit,
            plugin_cfg,
            topology: &snapshot.config.topology,
            namespaces: &snapshot.config.namespaces,
        }
    }

    /// Rank of a phase id from the workspace lifecycle schema (the only
    /// rank authority).
    pub(crate) fn phase_rank(&self, id: &str) -> Option<u8> {
        self.ranks.get(id).copied()
    }

    fn parse_non_suppressible(snapshot: &WorkspaceSnapshot) -> Vec<String> {
        let from_cfg = str_list(
            snapshot
                .config
                .plugin_configs
                .get(PLUGIN_ID)
                .and_then(|p| p.get("non_suppressible_rules")),
        );
        if from_cfg.is_empty() {
            return default_non_suppressible();
        }
        from_cfg
    }

    /// Units come off the typed `WorkspaceSnapshot` directly. Fakes and
    /// unknown shapes simply do not appear.
    fn parse_units(
        snapshot: &WorkspaceSnapshot,
        ranks: &BTreeMap<String, u8>,
    ) -> BTreeMap<String, UnitInfo> {
        let mut out = BTreeMap::new();
        for (uid, us) in &snapshot.units {
            let phase = us.manifest.phase.0.clone();
            let rank = ranks.get(&phase).copied();
            let mut layers = BTreeMap::new();
            for (kind, files) in &us.layers {
                layers.insert(layer_str(*kind).to_string(), files.len());
            }
            out.insert(
                uid.0.clone(),
                UnitInfo {
                    id: uid.0.clone(),
                    kind: match us.manifest.kind {
                        Some(kernel_ir::idl::workspace::UnitKind::Domain) | None => "domain",
                        Some(kernel_ir::idl::workspace::UnitKind::Kernel) => "kernel",
                        Some(kernel_ir::idl::workspace::UnitKind::Plugin) => "plugin",
                        Some(kernel_ir::idl::workspace::UnitKind::Contract) => "contract",
                        Some(kernel_ir::idl::workspace::UnitKind::App) => "app",
                        Some(kernel_ir::idl::workspace::UnitKind::Frontend) => "frontend",
                        Some(kernel_ir::idl::workspace::UnitKind::Platform) => "platform",
                        Some(kernel_ir::idl::workspace::UnitKind::Package) => "package",
                        Some(kernel_ir::idl::workspace::UnitKind::Infra) => "infra",
                    }
                    .to_string(),
                    root: normalize_slashes(&us.root_dir.to_string_lossy()),
                    phase: Some(phase.clone()),
                    rank,
                    layers,
                    owns_tables: us.manifest.owns_tables.clone(),
                    reads_tables: us.manifest.reads_tables.clone(),
                    owns_events: us.manifest.owns_events.clone(),
                    subscribes_events: us.manifest.subscribes_events.clone(),
                    owns_routes: us.manifest.owns_routes.clone(),
                    owns_env: us.manifest.owns_env.clone(),
                    owns_cache_prefixes: us.manifest.owns_cache_prefixes.clone(),
                    entrypoint: us
                        .manifest
                        .reachability
                        .entrypoint
                        .as_ref()
                        .map(|p| p.to_string_lossy().into_owned()),
                    rules: Vec::new(),
                    lexical_bans: Self::effective_bans(snapshot, &phase, ranks),
                },
            );
        }
        out
    }

    /// Effective `lexical_bans` for a unit phase: own-phase bans (preset
    /// schema merged with the `phase_overrides` delta) plus inherited
    /// lower-phase bans when `inherit_lower_phase_rules` is set.
    fn effective_bans(
        snapshot: &WorkspaceSnapshot,
        phase: &str,
        ranks: &BTreeMap<String, u8>,
    ) -> Vec<(String, Vec<String>)> {
        let mut out: Vec<(String, Vec<String>)> = Vec::new();
        let mut push = |bans: &[(kernel_ir::idl::lifecycle::LayerGlob, Vec<String>)]| {
            for (glob, tokens) in bans {
                let entry = (glob.0.clone(), tokens.clone());
                if !out.contains(&entry) {
                    out.push(entry);
                }
            }
        };
        let spec_bans = |id: &str| -> Vec<(kernel_ir::idl::lifecycle::LayerGlob, Vec<String>)> {
            let mut base = snapshot
                .lifecycle_schema
                .phases
                .iter()
                .find(|spec| spec.id.0 == id)
                .map(|spec| spec.lexical_bans.clone())
                .unwrap_or_default();
            if let Some(delta) = snapshot.config.lifecycle.phase_overrides.get(&kernel_ir::idl::lifecycle::PhaseId(id.to_string())) {
                if let Some(bans) = &delta.lexical_bans {
                    for ban in bans {
                        if !base.contains(ban) {
                            base.push(ban.clone());
                        }
                    }
                }
            }
            base
        };
        push(&spec_bans(phase));
        if snapshot.config.lifecycle.inherit_lower_phase_rules {
            let target = ranks.get(phase).copied();
            for lower in &snapshot.lifecycle_schema.phases {
                if target.is_none_or(|rank| lower.rank >= u32::from(rank)) {
                    continue;
                }
                push(&spec_bans(&lower.id.0));
            }
        }
        out
    }

    /// Rule schedule: the snapshot's own lifecycle schema phases merged
    /// with `phase_overrides` (the previous `cfg.get("active_rules")` /
    /// `phase_rules` JSON fallback soup is gone — the snapshot is the only
    /// schedule authority).
    fn parse_schedule(
        snapshot: &WorkspaceSnapshot,
        ranks: &BTreeMap<String, u8>,
    ) -> (Schedule, bool) {
        let inherit = snapshot.config.lifecycle.inherit_lower_phase_rules;
        let mut phases: Vec<(u8, Vec<RawRule>)> = snapshot
            .config
            .lifecycle
            .phase_overrides
            .iter()
            .filter_map(|(phase, delta)| {
                let rank = ranks.get(&phase.0)?;
                let rules = delta
                    .rules
                    .as_ref()
                    .map(|configured| configured.iter().map(RawRule::from_configured).collect())
                    .unwrap_or_default();
                Some((*rank, rules))
            })
            .collect();
        if phases.is_empty() {
            phases = snapshot
                .lifecycle_schema
                .phases
                .iter()
                .map(|spec| {
                    (
                        spec.rank.min(u8::MAX as u32) as u8,
                        spec.rules.iter().map(RawRule::from_configured).collect(),
                    )
                })
                .collect();
        }
        phases.sort_by_key(|(rank, _)| *rank);
        (Schedule::Phases(phases), inherit)
    }

    /// Owning unit of a mapped path (snapshot unit by root prefix, then
    /// the contract overlay for `contracts/<leaf>` paths). Unmapped paths
    /// return `None` — the retired `synthesize_unit` path-guessing fallback
    /// minted a fake unit (`domains/<seg>` -> id `<seg>`, kind domain,
    /// rank None) for any two-segment path, so files outside every unit
    /// impersonated real units in rule gating and {unit_root} expansion.
    pub(crate) fn unit_of(&self, path: &Path) -> Option<UnitInfo> {
        // Windows paths arrive with `\` separators; the unit roots in cfg
        // use `/`, so normalize before any prefix comparison.
        let path_str = normalize_slashes(path.to_string_lossy().as_ref());
        let path_str = path_str.as_str();
        for unit in self.units.values() {
            let root = normalize_slashes(&unit.root);
            if root.is_empty() {
                if let Some(seg) = path_str.split('/').nth(1) {
                    if seg == unit.id {
                        return Some(unit.clone());
                    }
                }
                continue;
            }
            if path_str == root || path_str.starts_with(&format!("{}/", root)) {
                return Some(unit.clone());
            }
        }
        self.contract_unit_of(path_str)
    }

    fn contract_unit_of(&self, path_str: &str) -> Option<UnitInfo> {
        let snap = self.snapshot;
        snap.contracts
            .iter()
            .find_map(|(cid, cv)| {
                let leaf = cid.0.strip_prefix("contracts.")?;
                if leaf.is_empty() {
                    return None;
                }
                let root = format!("contracts/{}", leaf);
                let prefix = format!("{}/", root);
                (path_str == root || path_str.starts_with(prefix.as_str())).then_some((root, cv))
            })
            .map(|(root, cv)| UnitInfo {
                id: cv.owner_domain.0.clone(),
                kind: "contract".to_string(),
                root,
                phase: Some(cv.phase.0.clone()),
                rank: self.phase_rank(&cv.phase.0),
                layers: BTreeMap::new(),
                owns_tables: Vec::new(),
                reads_tables: Vec::new(),
                owns_events: Vec::new(),
                subscribes_events: Vec::new(),
                owns_routes: Vec::new(),
                owns_env: Vec::new(),
                owns_cache_prefixes: Vec::new(),
                entrypoint: None,
                rules: Vec::new(),
                lexical_bans: Vec::new(),
            })
    }

    pub(crate) fn topology(&self) -> &'a TopologyConfig {
        self.topology
    }

    /// A `namespaces.locks.<key>` gate (e.g. `events`, `routes`, `env`,
    /// `cache_prefix`): on unless the config explicitly disables it.
    pub(crate) fn namespaces_lock(&self, key: &str) -> bool {
        // Typed `namespaces.locks` (the config is the single authority; on
        // unless the config explicitly disables a gate).
        match key {
            "tables" => self.namespaces.locks.tables,
            "cache_prefix" => self.namespaces.locks.cache_prefix,
            "events" => self.namespaces.locks.events,
            "routes" => self.namespaces.locks.routes,
            "env" => self.namespaces.locks.env,
            _ => true,
        }
    }

    fn scheduled_entry(&self, def: &RuleDef, unit: Option<&UnitInfo>) -> Option<RawRule> {
        if let Some(u) = unit {
            if let Some(r) = u.rules.iter().find(|r| rule_id_matches(&r.rule_id, def)) {
                return Some(r.clone());
            }
        }
        match &self.schedule {
            Schedule::Phases(phases) => {
                let phase = match unit
                    .and_then(|u| u.phase_rank())
                    
                {
                    Some(p) => p,
                    None => return None,
                };
                for (rule_phase, rules) in phases.iter().rev() {
                    if *rule_phase > phase {
                        continue;
                    }
                    if *rule_phase < phase && !self.inherit {
                        continue;
                    }
                    for r in rules {
                        if !rule_id_matches(&r.rule_id, def) {
                            continue;
                        }
                        if *rule_phase < phase && r.non_inheritable {
                            continue;
                        }
                        return Some(r.clone());
                    }
                }
                None
            }
        }
    }

    fn scheduled_active(&self, def: &RuleDef, unit: Option<&UnitInfo>) -> Option<ActiveRule> {
        let entry = self.scheduled_entry(def, unit)?;
        let target = match entry.target {
            Some(t) => t,
            None => def.target.to_string(),
        };
        Some(ActiveRule {
            target,
            exclude: entry.exclude,
            params: entry.params,
        })
    }

    fn non_inheritable_declined(&self, def: &RuleDef, unit: Option<&UnitInfo>) -> bool {
        let phase = match unit
            .and_then(|u| u.phase_rank())
            
        {
            Some(p) => p,
            None => return false,
        };
        match &self.schedule {
            Schedule::Phases(phases) => phases.iter().any(|(rule_phase, rules)| {
                *rule_phase < phase
                    && rules
                        .iter()
                        .any(|r| rule_id_matches(&r.rule_id, def) && r.non_inheritable)
            }),
        }
    }

    pub(crate) fn active_for(&self, def: &RuleDef, unit: Option<&UnitInfo>) -> Option<ActiveRule> {
        if def.hard {
            if let Some(active) = self.scheduled_active(def, unit) {
                return Some(active);
            }
            if self.non_inheritable_declined(def, unit) {
                return None;
            }
            return Some(ActiveRule {
                target: def.target.to_string(),
                exclude: None,
                params: Value::Null,
            });
        }
        let rank = unit
            .and_then(|u| u.phase_rank())
            ;
        if let Some(active) = self.scheduled_active(def, unit) {
            return Some(active);
        }
        match &self.schedule {
            // Scheduled rule sets are authoritative: a rule that the
            // schedule never declares for any phase does not activate
            // (soft rules still run for files outside every known unit,
            // where no phase rank applies).
            Schedule::Phases(_) => {
                if def.soft && rank.is_none() {
                    return Some(ActiveRule {
                        target: def.target.to_string(),
                        exclude: None,
                        params: Value::Null,
                    });
                }
                None
            }
        }
    }

    pub(crate) fn is_suppressed(&self, m: &ParsedModule, def: &RuleDef, unit: Option<&UnitInfo>) -> bool {
        if self.non_suppressible_target(def) {
            return false;
        }
        let cur = unit
            .and_then(|u| u.phase_rank())
            ;
        m.pragmas.iter().any(|p| {
            if !rule_id_matches(&p.rule_id, def) {
                return false;
            }
            if p.reason.trim().is_empty() {
                return false;
            }
            let until = self.phase_rank(&p.until.0);
            match (cur, until) {
                (Some(c), Some(u)) => c < u && u <= c.saturating_add(self.pragma_horizon()),
                (Some(_), None) => false,
                _ => true,
            }
        })
    }

    pub(crate) fn pragma_violations(
        &self,
        m: &ParsedModule,
        def: &RuleDef,
        unit: Option<&UnitInfo>,
    ) -> Vec<Diagnostic> {
        if m.pragmas.is_empty() {
            return Vec::new();
        }
        let cur = unit
            .and_then(|u| u.phase_rank())
            ;
        let mut out = Vec::new();
        for p in &m.pragmas {
            if !rule_id_matches(&p.rule_id, def) {
                continue;
            }
            if let Some(detail) = self.pragma_violation(p, def, cur) {
                out.push(pragma_emit(
                    def,
                    detail,
                    &m.path,
                    Some(p.span.clone()),
                    m.domain.as_ref(),
                    unit,
                ));
            }
        }
        out
    }

    fn pragma_violation(&self, p: &InlinePragma, def: &RuleDef, cur: Option<u8>) -> Option<String> {
        if p.reason.trim().is_empty() {
            return Some(format!("missing non-empty `reason:` for rule `{}`", def.kebab));
        }
        if self.non_suppressible_target(def) {
            return Some(format!("pragma targets non-suppressible rule `{}`", def.code));
        }
        let until = self.phase_rank(&p.until.0);
        match (cur, until) {
            (Some(c), Some(u)) if c >= u => Some(format!(
                "pragma for `{}` expired: current phase rank {} >= until rank {}",
                def.kebab,
                c,
                u
            )),
            (Some(c), Some(u)) if u > c.saturating_add(self.pragma_horizon()) => Some(format!(
                "pragma for `{}` exceeds max_pragma_horizon_phases: until rank {} > current {} + {}",
                def.kebab,
                u,
                c,
                self.pragma_horizon()
            )),
            (Some(_), None) => Some(format!(
                "pragma for `{}` carries unparseable `until: {}`",
                def.kebab,
                p.until.0
            )),
            _ => None,
        }
    }

    fn non_suppressible_target(&self, def: &RuleDef) -> bool {
        def.non_suppressible
            || self.non_suppressible.iter().any(|c| {
                c.eq_ignore_ascii_case(&def.code) || c.eq_ignore_ascii_case(&rule_name_form(def))
            })
    }

    fn pragma_horizon(&self) -> u8 {
        self.plugin_cfg
            .and_then(|p| p.get("max_pragma_horizon_phases"))
            .and_then(Value::as_u64)
            .unwrap_or(1)
            .clamp(1, u8::MAX as u64) as u8
    }

    pub(crate) fn param_u32(&self, active: &ActiveRule, key: &str, default: u32) -> u32 {
        if let Some(v) = active.params.get(key).and_then(Value::as_u64) {
            return clamp_u32(v, default);
        }
        if let Some(v) = self.plugin_cfg.and_then(|p| p.get(key)).and_then(Value::as_u64) {
            return clamp_u32(v, default);
        }
        default
    }

}

fn clamp_u32(v: u64, default: u32) -> u32 {
    if v <= u32::MAX as u64 {
        v as u32
    } else {
        default
    }
}

fn rule_id_matches(rule_id: &str, def: &RuleDef) -> bool {
    rule_id == def.kebab
        || rule_id.ends_with(&format!("/{}", def.kebab))
        || rule_id.eq_ignore_ascii_case(&def.code)
}

/// On Windows a unit root in cfg (`contracts/kernel-ir`) and a module
/// path from the OS (`contracts\kernel-ir\...`) use different separators;
/// compare on the `/` form everywhere.
fn normalize_slashes(path: &str) -> String {
    path.replace('\\', "/")
}

pub(crate) fn target_applies(active: &ActiveRule, path: &Path, unit: Option<&UnitInfo>) -> bool {
    let path_str = match path.to_str() {
        Some(s) => normalize_slashes(s),
        None => return false,
    };
    let path_str = path_str.as_str();
    // No unit means no `{unit_root}`/`{unit}` substitution: the raw path
    // is matched verbatim (soft rules still run for files outside every
    // unit, where no phase rank applies) — the retired `synthesize_unit`
    // fallback used to mint a fake unit root from the first two path
    // segments, letting unmapped paths impersonate real units.
    let root = unit.map(|u| u.root.clone()).unwrap_or_default();
    let id = unit.map(|u| u.id.clone()).unwrap_or_default();
    let prefix = format!("{}/", root);
    let rel = if !root.is_empty() && path_str.starts_with(&prefix) {
        match path_str.strip_prefix(prefix.as_str()) {
            Some(r) => r.to_string(),
            None => path_str.to_string(),
        }
    } else {
        path_str.to_string()
    };
    let matched = active
        .target
        .split('|')
        .filter(|p| !p.trim().is_empty())
        .any(|raw| {
            let pat = raw
                .trim()
                .replace("{unit_root}", root.as_str())
                .replace("{unit}", id.as_str());
            glob_match(&pat, &rel) || glob_match(&pat, path_str)
        });
    if !matched {
        return false;
    }
    match &active.exclude {
        Some(ex) => {
            let excluded = ex
                .split('|')
                .filter(|p| !p.trim().is_empty())
                .any(|raw| {
                    let pat = raw
                        .trim()
                        .replace("{unit_root}", root.as_str())
                        .replace("{unit}", id.as_str());
                    glob_match(&pat, &rel) || glob_match(&pat, path_str)
                });
            !excluded
        }
        None => true,
    }
}

pub(crate) fn qid_hits<'a>(m: &'a ParsedModule, needles: &[&str]) -> Vec<&'a AstCaptureHit> {
    let mut out = Vec::new();
    for (qid, list) in &m.captures {
        let lower = qid.to_lowercase();
        if needles.iter().any(|n| lower.contains(n)) {
            out.extend(list.iter());
        }
    }
    out
}

pub(crate) fn hit_text(h: &AstCaptureHit) -> &str {
    match (&h.payload, &h.symbol) {
        (Some(p), _) => p.as_str(),
        (None, Some(s)) => s.as_str(),
        (None, None) => "",
    }
}

pub(crate) fn snippet_of(text: &str) -> String {
    let first_line = match text.lines().next() {
        Some(l) => l,
        None => return String::new(),
    };
    let trimmed = first_line.trim();
    let mut out = String::new();
    for c in trimmed.chars().take(96) {
        out.push(c);
    }
    if trimmed.chars().count() > 96 {
        out.push('…');
    }
    out
}

#[allow(clippy::too_many_arguments)]

#[allow(clippy::too_many_arguments)]
pub(crate) fn emit_with_code(
    def: &RuleDef,
    code: &str,
    detail: String,
    hint: &str,
    severity: Severity,
    file: &Path,
    span: Option<LineColSpan>,
    domain: Option<&DomainId>,
    unit: Option<&str>,
    phase: Option<&str>,
    symbol: Option<String>,
    snippet: Option<String>,
) -> Diagnostic {
    Diagnostic {
        rule_id: def.kebab.to_string(),
        severity,
        domain: domain.cloned(),
        file: file.to_path_buf(),
        span,
        message: format!("{} ({})", code, detail),
        agent_fix_hint: hint.to_string(),
        exit_code: def.exit,
        pipeline_layer: PLUGIN_LAYER,
        unit: unit.map(str::to_string),
        phase: phase.map(|p| kernel_ir::idl::lifecycle::PhaseId(p.to_string())),
        symbol,
        snippet,
        actions: Vec::new(),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn raw_emit(
    rule_id: &str,
    code: &str,
    exit: u8,
    detail: String,
    hint: &str,
    severity: Severity,
    file: &Path,
    domain: Option<&DomainId>,
) -> Diagnostic {
    Diagnostic {
        rule_id: rule_id.to_string(),
        severity,
        domain: domain.cloned(),
        file: file.to_path_buf(),
        span: None,
        message: format!("{} ({})", code, detail),
        agent_fix_hint: hint.to_string(),
        exit_code: exit,
        pipeline_layer: PLUGIN_LAYER,
        unit: None,
        phase: None,
        symbol: None,
        snippet: None,
        actions: Vec::new(),
    }
}

pub(crate) fn pragma_emit(
    def: &RuleDef,
    detail: String,
    file: &Path,
    span: Option<LineColSpan>,
    domain: Option<&DomainId>,
    unit: Option<&UnitInfo>,
) -> Diagnostic {
    Diagnostic {
        rule_id: def.kebab.to_string(),
        severity: Severity::Error,
        domain: domain.cloned(),
        file: file.to_path_buf(),
        span,
        message: format!("INVALID_PRAGMA ({})", detail),
        agent_fix_hint: "delete the pragma or re-scope until: within current + 1 phase".to_string(),
        exit_code: 4,
        pipeline_layer: PLUGIN_LAYER,
        unit: unit.map(|u| u.id.clone()),
        phase: unit
            .and_then(|u| u.phase.clone())
            .map(kernel_ir::idl::lifecycle::PhaseId),
        symbol: None,
        snippet: None,
        actions: Vec::new(),
    }
}

// ---- Pure tokenizer (merged from the retired core/lex.rs, p3 finish:
// the core dir-layer file cap is 8; this file is token-pragma-exempt) ----

pub(crate) fn code_tokens(text: &str, hash_comments: bool) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut tokens: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i += 2;
            let mut depth = 1usize;
            while i + 1 < bytes.len() && depth > 0 {
                if bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        if hash_comments && b == b'#' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'"' || b == b'\'' || b == b'`' {
            let quote = b;
            let triple = bytes.get(i + 1) == Some(&quote) && bytes.get(i + 2) == Some(&quote);
            i += if triple { 3 } else { 1 };
            while i < bytes.len() {
                if triple {
                    if bytes[i] == quote
                        && bytes.get(i + 1) == Some(&quote)
                        && bytes.get(i + 2) == Some(&quote)
                    {
                        i += 3;
                        break;
                    }
                    i += 1;
                } else if quote != b'`' && bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                } else if bytes[i] == quote || bytes[i] == b'\n' && quote != b'`' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        if b == b'{' || b == b'}' || b == b'(' || b == b')' || b == b'[' || b == b']' {
            tokens.push((b as char).to_string());
            i += 1;
            continue;
        }
        if (b == b'&' && bytes.get(i + 1) == Some(&b'&'))
            || (b == b'|' && bytes.get(i + 1) == Some(&b'|'))
        {
            tokens.push(if b == b'&' { "&&".to_string() } else { "||".to_string() });
            i += 2;
            continue;
        }
        if b == b'?' && bytes.get(i + 1) != Some(&b'.') && bytes.get(i + 1) != Some(&b'?') {
            tokens.push("?".to_string());
            i += 1;
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            tokens.push(text[start..i].to_string());
            continue;
        }
        i += 1;
    }
    tokens
}

/// Does `text` contain an ` as ` alias token at ANY bracket depth (still
/// outside comments and literals)? Import/export clause aliases live
/// inside brace groups (`use a::{b as c}`, `export { a as b }`), so this
/// probe ignores depth but keeps the literal exclusion — the substring
/// probe `.contains(" as ")` matched aliases inside string payloads.
pub(crate) fn has_as_alias(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        match b {
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                i += 2;
                let mut depth = 1usize;
                while i + 1 < bytes.len() && depth > 0 {
                    if bytes[i] == b'/' && bytes[i + 1] == b'*' {
                        depth += 1;
                        i += 2;
                    } else if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                        depth -= 1;
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
            }
            b'"' | b'\'' | b'`' => {
                let quote = b;
                i += 1;
                while i < bytes.len() && bytes[i] != quote && bytes[i] != b'\n' {
                    i += if quote != b'`' && bytes[i] == b'\\' { 2 } else { 1 };
                }
            }
            b' ' if text[i..].starts_with(" as ") => {
                return true;
            }
            _ => {}
        }
        i += 1;
    }
    false
}

/// Does `text` alias an import/export binding with a top-level ` as `
/// token (outside braces, brackets, and literals)? The retired substring
/// probe `.contains(" as ")` matched aliases inside string payloads
/// (`export const x = "use a as b"`) and inside brace groups; the token
/// stream cannot contain those by construction.
pub(crate) fn has_top_level_as_alias(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        match b {
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'"' | b'\'' | b'`' => {
                let quote = b;
                i += 1;
                while i < bytes.len() && bytes[i] != quote && bytes[i] != b'\n' {
                    i += if quote != b'`' && bytes[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'{' | b'(' | b'[' => depth += 1,
            b'}' | b')' | b']' => depth = depth.saturating_sub(1),
            b' ' if depth == 0 && text[i..].starts_with(" as ") => {
                return true;
            }
            _ => {}
        }
        i += 1;
    }
    false
}
