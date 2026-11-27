
// lasagna-ignore: ctx-bpe/token-budget (reason: rule schedule engine; split ctx/glob/emit at P4, until: P4, approved_by: p3-boot-slice)
use std::collections::BTreeMap;
use std::path::Path;

use kernel_ir::idl::lifecycle::schema_phase_rank;
use kernel_ir::idl::module_ir::{AstCaptureHit, InlinePragma, LineColSpan, ParsedModule};
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer, Severity};
use kernel_ir::idl::workspace::{DomainId, LayerKind};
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
    fn from_value(v: &Value) -> Option<RawRule> {
        let rule_id = v.get("rule_id").and_then(Value::as_str)?;
        if rule_id.is_empty() {
            return None;
        }
        Some(RawRule {
            rule_id: rule_id.to_string(),
            target: v.get("target").and_then(Value::as_str).map(str::to_string),
            exclude: v.get("exclude").and_then(Value::as_str).map(str::to_string),
            non_inheritable: matches!(v.get("non_inheritable").and_then(Value::as_bool), Some(true)),
            params: match v.get("params") {
                Some(p) => p.clone(),
                None => Value::Null,
            },
        })
    }
}

fn rules_from_value(v: &Value) -> Vec<RawRule> {
    let mut out = Vec::new();
    if let Some(list) = v.as_array() {
        for entry in list {
            if let Some(r) = RawRule::from_value(entry) {
                out.push(r);
            }
        }
    }
    out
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
    pub allowed_layers: Vec<String>,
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

enum Schedule {
    Bare,
    Explicit(Vec<RawRule>),
    Phases(Vec<(u8, Vec<RawRule>)>),
}

pub(crate) struct ActiveRule {
    pub target: String,
    pub exclude: Option<String>,
    pub params: Value,
}

pub(crate) struct RuleCtx<'a> {
    pub raw: &'a Value,
    pub units: BTreeMap<String, UnitInfo>,
    pub non_suppressible: Vec<String>,
    schedule: Schedule,
    inherit: bool,
    plugin_cfg: Option<&'a Value>,
    phase_fallback: Option<String>,
    topology: Option<&'a Value>,
    namespaces: Option<&'a Value>,
}

fn cfg_section<'a>(cfg: &'a Value, key: &str) -> Option<&'a Value> {
    if let Some(v) = cfg.get(key) {
        if !v.is_null() {
            return Some(v);
        }
    }
    if let Some(inner) = cfg.get("config").and_then(|c| c.get(key)) {
        if !inner.is_null() {
            return Some(inner);
        }
    }
    if let Some(snap) = cfg.get("snapshot") {
        if let Some(v) = snap.get(key) {
            if !v.is_null() {
                return Some(v);
            }
        }
        if let Some(inner) = snap.get("config").and_then(|c| c.get(key)) {
            if !inner.is_null() {
                return Some(inner);
            }
        }
    }
    None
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
    pub(crate) fn new(cfg: &'a Value) -> RuleCtx<'a> {
        let units = Self::parse_units(cfg);
        let non_suppressible = Self::parse_non_suppressible(cfg);
        let (schedule, inherit) = Self::parse_schedule(cfg);
        let plugin_cfg = cfg_section(cfg, "plugins_config")
            .and_then(|p| p.get(PLUGIN_ID))
            .or_else(|| cfg.get(PLUGIN_ID));
        let phase_fallback = ["current_phase", "phase"]
            .iter()
            .find_map(|k| cfg.get(*k).and_then(Value::as_str))
            .map(str::to_string);
        RuleCtx {
            raw: cfg,
            units,
            non_suppressible,
            schedule,
            inherit,
            plugin_cfg,
            phase_fallback,
            topology: cfg_section(cfg, "topology"),
            namespaces: cfg_section(cfg, "namespaces"),
        }
    }

    fn parse_non_suppressible(cfg: &Value) -> Vec<String> {
        let from_cfg = str_list(
            cfg_section(cfg, "plugins_config")
                .and_then(|p| p.get(PLUGIN_ID))
                .and_then(|p| p.get("non_suppressible_rules"))
                .or_else(|| cfg.get(PLUGIN_ID).and_then(|p| p.get("non_suppressible_rules")))
                .or_else(|| cfg.get("non_suppressible_rules")),
        );
        if from_cfg.is_empty() {
            return default_non_suppressible();
        }
        from_cfg
    }

    fn parse_units(cfg: &Value) -> BTreeMap<String, UnitInfo> {
        let mut out = BTreeMap::new();
        let units_v = cfg.get("units").or_else(|| cfg.get("snapshot").and_then(|s| s.get("units")));
        if let Some(map) = units_v.and_then(Value::as_object) {
            for (key, uv) in map {
                if let Some(unit) = parse_unit_value(key, uv, cfg) {
                    out.insert(unit.id.clone(), unit);
                }
            }
        }
        out
    }

    fn parse_schedule(cfg: &Value) -> (Schedule, bool) {
        let inherit = matches!(
            cfg_section(cfg, "lifecycle").and_then(|l| l.get("inherit_lower_phase_rules")).and_then(Value::as_bool),
            Some(true)
        );
        for key in ["active_rules", "rules"] {
            if let Some(list) = cfg.get(key).and_then(Value::as_array) {
                let rules: Vec<RawRule> = list.iter().filter_map(RawRule::from_value).collect();
                if !rules.is_empty() {
                    return (Schedule::Explicit(rules), inherit);
                }
            }
        }
        if let Some(map) = cfg.get("phase_rules").and_then(Value::as_object) {
            let mut phases: Vec<(u8, Vec<RawRule>)> = Vec::new();
            for (phase, rv) in map {
                if let Some(rank) = schema_phase_rank(cfg, phase) {
                    phases.push((rank, rules_from_value(rv)));
                }
            }
            if !phases.is_empty() {
                phases.sort_by_key(|(rank, _)| *rank);
                return (Schedule::Phases(phases), inherit);
            }
        }
        let mut phases: Vec<(u8, Vec<RawRule>)> = Vec::new();
        let overrides = cfg_section(cfg, "lifecycle").and_then(|l| l.get("phase_overrides"));
        if let Some(map) = overrides.and_then(Value::as_object) {
            for (phase, delta) in map {
                if let Some(rank) = schema_phase_rank(cfg, phase) {
                    let rules = match delta.get("rules") {
                        Some(rv) => rules_from_value(rv),
                        None => Vec::new(),
                    };
                    phases.push((rank, rules));
                }
            }
        }
        if phases.is_empty() {
            let schema = cfg
                .get("lifecycle_schema")
                .or_else(|| cfg.get("snapshot").and_then(|s| s.get("lifecycle_schema")))
                .and_then(|s| s.get("phases"));
            if let Some(list) = schema.and_then(Value::as_array) {
                for phase in list {
                    let rank = phase.get("rank").and_then(Value::as_u64).map(|rank| rank as u8);
                    if let Some(rank) = rank {
                        let rules = match phase.get("rules") {
                            Some(rv) => rules_from_value(rv),
                            None => Vec::new(),
                        };
                        phases.push((rank, rules));
                    }
                }
            }
        }
        if !phases.is_empty() {
            phases.sort_by_key(|(rank, _)| *rank);
            return (Schedule::Phases(phases), inherit);
        }
        (Schedule::Bare, inherit)
    }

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
        self.contract_unit_of(path_str).or_else(|| synthesize_unit(path_str))
    }

    fn contract_unit_of(&self, path_str: &str) -> Option<UnitInfo> {
        let contracts = cfg_section(self.raw, "contracts")?.as_object()?;
        for (cid, cv) in contracts {
            let Some(leaf) = cid.strip_prefix("contracts.") else { continue };
            if leaf.is_empty() || cv.get("owner_domain").is_none() {
                continue;
            }
            let root = format!("contracts/{}", leaf);
            let prefix = format!("{}/", root);
            if path_str != root && !path_str.starts_with(prefix.as_str()) {
                continue;
            }
            let owner = cv.get("owner_domain").and_then(Value::as_str).unwrap_or(leaf).to_string();
            let phase = cv.get("phase").and_then(Value::as_str).map(str::to_string);
            let rank = phase.as_deref().and_then(|id| schema_phase_rank(self.raw, id));
            return Some(UnitInfo {
                id: owner,
                kind: "contract".to_string(),
                root,
                phase,
                rank,
                allowed_layers: Vec::new(),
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
            });
        }
        None
    }

    pub(crate) fn phase_fallback_rank(&self) -> Option<u8> {
        self.phase_fallback.as_deref().and_then(|id| schema_phase_rank(self.raw, id))
    }

    pub(crate) fn topology(&self) -> Option<&'a Value> {
        self.topology
    }

    /// A `namespaces.locks.<key>` gate (e.g. `events`, `routes`, `env`,
    /// `cache_prefix`): on unless the config explicitly disables it.
    pub(crate) fn namespaces_lock(&self, key: &str) -> bool {
        self.namespaces
            .and_then(|n| n.get("locks"))
            .and_then(|l| l.get(key))
            .and_then(Value::as_bool)
            .unwrap_or(true)
    }





    fn scheduled_entry(&self, def: &RuleDef, unit: Option<&UnitInfo>) -> Option<RawRule> {
        if let Some(u) = unit {
            if let Some(r) = u.rules.iter().find(|r| rule_id_matches(&r.rule_id, def)) {
                return Some(r.clone());
            }
        }
        match &self.schedule {
            Schedule::Bare => None,
            Schedule::Explicit(list) => list
                .iter()
                .find(|r| rule_id_matches(&r.rule_id, def))
                .cloned(),
            Schedule::Phases(phases) => {
                let phase = match unit
                    .and_then(|u| u.phase_rank())
                    .or_else(|| self.phase_fallback_rank())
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
            .or_else(|| self.phase_fallback_rank())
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
            _ => false,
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
            .or_else(|| self.phase_fallback_rank());
        if let Some(active) = self.scheduled_active(def, unit) {
            return Some(active);
        }
        match &self.schedule {
            Schedule::Bare => {
                if def.soft || gate_allows(def.gate, rank) {
                    Some(ActiveRule {
                        target: def.target.to_string(),
                        exclude: None,
                        params: Value::Null,
                    })
                } else {
                    None
                }
            }
            Schedule::Explicit(_) | Schedule::Phases(_) => {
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
            .or_else(|| self.phase_fallback_rank());
        m.pragmas.iter().any(|p| {
            if !rule_id_matches(&p.rule_id, def) {
                return false;
            }
            if p.reason.trim().is_empty() {
                return false;
            }
            let until = schema_phase_rank(self.raw, &p.until.0);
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
            .or_else(|| self.phase_fallback_rank());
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
        let until = schema_phase_rank(self.raw, &p.until.0);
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
        if let Some(v) = self.raw.get(key).and_then(Value::as_u64) {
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

fn parse_unit_value(key: &str, uv: &Value, cfg: &Value) -> Option<UnitInfo> {
    let manifest = uv.get("manifest");
    let id = match manifest.and_then(|m| m.get("id")).and_then(Value::as_str) {
        Some(s) => s.to_string(),
        None => key.to_string(),
    };
    let kind = match manifest.and_then(|m| m.get("kind")).and_then(Value::as_str) {
        Some(s) => s.to_string(),
        None => "domain".to_string(),
    };
    let root = match uv.get("root_dir").and_then(Value::as_str) {
        Some(s) => normalize_slashes(s),
        None => String::new(),
    };
    let phase = manifest
        .and_then(|m| m.get("phase"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let rank = phase.as_deref().and_then(|id| schema_phase_rank(cfg, id));
    let mut layers = BTreeMap::new();
    if let Some(map) = uv.get("layers").and_then(Value::as_object) {
        for (layer, files) in map {
            let count = match files.as_array() {
                Some(list) => list.len(),
                None => 0,
            };
            layers.insert(layer.clone(), count);
        }
    }
    let mut rules = Vec::new();
    for key_name in ["active_rules", "rules", "phase_rules"] {
        if let Some(rv) = uv.get(key_name) {
            rules = rules_from_value(rv);
            if !rules.is_empty() {
                break;
            }
        }
    }
    let lexical_bans = uv
        .get("lexical_bans")
        .and_then(Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .filter_map(|entry| {
                    let target = entry.get("target").and_then(Value::as_str)?.to_string();
                    let banned = str_list(entry.get("banned"));
                    Some((target, banned))
                })
                .collect()
        })
        .unwrap_or_default();
    Some(UnitInfo {
        id,
        kind,
        root,
        phase,
        rank,
        allowed_layers: str_list(manifest.and_then(|m| m.get("allowed_layers"))),
        layers,
        owns_tables: str_list(manifest.and_then(|m| m.get("owns_tables"))),
        reads_tables: str_list(manifest.and_then(|m| m.get("reads_tables"))),
        owns_events: str_list(manifest.and_then(|m| m.get("owns_events"))),
        subscribes_events: str_list(manifest.and_then(|m| m.get("subscribes_events"))),
        owns_routes: str_list(manifest.and_then(|m| m.get("owns_routes"))),
        owns_env: str_list(manifest.and_then(|m| m.get("owns_env"))),
        owns_cache_prefixes: str_list(manifest.and_then(|m| m.get("owns_cache_prefixes"))),
        entrypoint: manifest
            .and_then(|m| m.get("reachability"))
            .and_then(|r| r.get("entrypoint"))
            .and_then(Value::as_str)
            .map(str::to_string),
        rules,
        lexical_bans,
    })
}

pub(crate) fn synthesize_unit(path_str: &str) -> Option<UnitInfo> {
    let path_str = normalize_slashes(path_str);
    let mut segs = path_str.split('/');
    let first = segs.next()?;
    let second = segs.next()?;
    let kind = match first {
        "domains" => "domain",
        "plugins" => "plugin",
        "apps" => "app",
        "contracts" => "contract",
        "platform" => "platform",
        "frontend" => "frontend",
        "packages" => "package",
        "infra" => "infra",
        "crates" => "package",
        _ => return None,
    };
    Some(UnitInfo {
        id: second.to_string(),
        kind: kind.to_string(),
        root: format!("{}/{}", first, second),
        phase: None,
        rank: None,
        allowed_layers: Vec::new(),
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

pub(crate) fn target_applies(active: &ActiveRule, path: &Path, unit: Option<&UnitInfo>) -> bool {
    let path_str = match path.to_str() {
        Some(s) => normalize_slashes(s),
        None => return false,
    };
    let path_str = path_str.as_str();
    let (root, id) = match unit {
        Some(u) => (u.root.clone(), u.id.clone()),
        None => match synthesize_unit(path_str) {
            Some(u) => (u.root, u.id),
            None => (String::new(), String::new()),
        },
    };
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
