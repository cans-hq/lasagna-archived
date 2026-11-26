//! Pure rule-evaluation context for `rule-dag-purity` (P3).
//!
//! Resolves the active rule schedule, per-unit phases, inline-pragma
//! suppressions, and builds `Diagnostic`s. The cfg handed to
//! `RulePlugin::evaluate` is consumed tolerantly: a bare params object
//! (`{"max": 15}`), a full serialized `ResolvedGlobalConfig`, or an embedded
//! `WorkspaceSnapshot` under `snapshot` all resolve. Zero fs/net/env/time and
//! zero panicking APIs — core purity by construction (ARCH §5).

// lasagna:waive ctx-bpe/token-budget until:P4 reason: rule schedule engine; split ctx/glob/emit at P4 approved_by: p3-boot-slice
use std::collections::BTreeMap;
use std::path::Path;

use kernel_ir::idl::module_ir::{AstCaptureHit, InlinePragma, LineColSpan, ParsedModule};
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer, Severity};
use kernel_ir::idl::workspace::{DomainId, LayerKind};
use serde_json::Value;

pub(crate) const PLUGIN_ID: &str = "rule-dag-purity";
pub(crate) const PLUGIN_LAYER: PipelineLayer = PipelineLayer::L3;

/// Exit codes per `docs/lasagna-cli.architecture.md` §9.3.
pub(crate) const EXIT_MANIFEST: u8 = 1;
pub(crate) const EXIT_CONTRACT: u8 = 2;
pub(crate) const EXIT_PURITY: u8 = 3;
pub(crate) const EXIT_SLOP: u8 = 4;
pub(crate) const EXIT_ZOMBIE: u8 = 5;
pub(crate) const EXIT_FAULT: u8 = 7;

const DEFAULT_NON_SUPPRESSIBLE: [&str; 5] = [
    "NO_SILENT_SLOP",
    "DAG_CYCLE_DETECTED",
    "CROSS_DOMAIN_IMPORT",
    "ABI_PIN_MISMATCH",
    "CONTAINMENT_VIOLATION",
];

/// Phase gate for a rule (rank of `P<n>`; `None` = phase unknown).
#[derive(Clone, Copy)]
pub(crate) enum Gate {
    Always,
    AtMost(u8),
    AtLeast(u8),
    Exact(u8),
}

/// Static descriptor for one plugin rule.
pub(crate) struct RuleDef {
    /// Kebab rule id, e.g. `rule-dag-purity/no-silent-slop`.
    pub kebab: &'static str,
    /// SCREAMING_SNAKE diagnostic code used as the message headline.
    pub code: &'static str,
    /// §9.3 exit code family for violations of this rule.
    pub exit: u8,
    /// Default target glob when the schedule carries none.
    pub target: &'static str,
    /// Phase gate applied in addition to the schedule.
    pub gate: Gate,
    /// Hard invariants ignore the schedule entirely (DAG law).
    pub hard: bool,
    /// Soft invariants stay active when no schedule is provided at all.
    pub soft: bool,
    /// Evaluated per module (false = batch-level, handled in `core::dag`).
    pub per_module: bool,
}

pub(crate) const STUBBED_LAYERS: &str = "core/**|adapters/**|routes/**|workers/**|wiring/**";

macro_rules! rule {
    ($kebab:expr, $code:expr, $exit:expr, $target:expr, $gate:expr, $hard:expr, $soft:expr, $per:expr) => {
        RuleDef {
            kebab: $kebab,
            code: $code,
            exit: $exit,
            target: $target,
            gate: $gate,
            hard: $hard,
            soft: $soft,
            per_module: $per,
        }
    };
}

pub(crate) fn rule_defs() -> &'static [RuleDef] {
    &[
        // Batch-level graph laws (evaluated in `core::dag`).
        rule!("rule-dag-purity/zero-cross-domain-imports", "CROSS_DOMAIN_IMPORT", EXIT_PURITY, "**", Gate::Always, false, true, false),
        rule!("rule-dag-purity/dag-cycle-detected", "DAG_CYCLE_DETECTED", EXIT_PURITY, "**", Gate::Always, true, true, false),
        rule!("rule-dag-purity/no-legacy-imports", "LEGACY_IMPORT_CONTAGION", EXIT_PURITY, "flow/**|core/**", Gate::Always, true, true, false),
        rule!("rule-dag-purity/require-reachability-bfs", "RESIDUAL_ZOMBIE_FILE", EXIT_ZOMBIE, "**", Gate::AtLeast(4), false, false, false),
        rule!("rule-dag-purity/zero-dead-exports", "DEAD_EXPORT", EXIT_PURITY, "**", Gate::AtLeast(4), false, false, false),
        rule!("rule-dag-purity/zero-unused-deps", "UNUSED_DEPENDENCY", EXIT_PURITY, "**", Gate::AtLeast(4), false, false, false),
        rule!("rule-dag-purity/require-pinned-dependencies", "UNPINNED_DEPENDENCY_ERROR", EXIT_MANIFEST, "**", Gate::AtLeast(4), false, false, false),
        rule!("rule-dag-purity/no-stale-feature-flags", "STALE_FEATURE_FLAG", EXIT_PURITY, "**", Gate::AtLeast(4), false, false, false),
        rule!("rule-dag-purity/require-behavioral-contract-pass", "BEHAVIORAL_CONTRACT_FAILED", EXIT_ZOMBIE, "**", Gate::AtLeast(3), false, false, false),
        // Per-module rules (evaluated in `core::purity`).
        rule!("rule-dag-purity/no-pre-ship-compat-shims", "PRE_SHIP_COMPAT_SHIM", EXIT_CONTRACT, "**", Gate::Always, false, true, true),
        rule!("rule-dag-purity/no-wire-aliases", "PRE_SHIP_WIRE_ALIAS", EXIT_CONTRACT, "**", Gate::Always, false, true, true),
        rule!("rule-dag-purity/no-silent-slop", "SILENT_SLOP_DETECTED", EXIT_SLOP, "**", Gate::Always, false, true, true),
        rule!("rule-dag-purity/no-proxy-hop", "PROXY_HOP_SLOP", EXIT_SLOP, "**", Gate::Always, true, true, true),
        rule!("rule-dag-purity/no-export-aliasing", "EXPORT_ALIASING_FORBIDDEN", EXIT_PURITY, "**", Gate::Always, true, true, true),
        rule!("rule-dag-purity/no-function-bodies", "CONTRACT_FUNCTION_BODY", EXIT_CONTRACT, "contracts/**", Gate::Exact(1), false, false, true),
        rule!("rule-dag-purity/no-branching-or-defaults", "CONTRACT_BRANCH_FORBIDDEN", EXIT_CONTRACT, "contracts/**", Gate::Exact(1), false, false, true),
        rule!("rule-dag-purity/no-untyped-escape-hatches", "UNTYPED_ESCAPE_HATCH", EXIT_MANIFEST, "contracts/**", Gate::AtLeast(1), false, false, true),
        rule!("rule-dag-purity/max-cognitive-complexity", "COGNITIVE_COMPLEXITY_EXCEEDED", EXIT_PURITY, "flow/**", Gate::Always, false, false, true),
        rule!("rule-dag-purity/no-error-erasure", "ERROR_ERASURE", EXIT_PURITY, "flow/**", Gate::Always, false, false, true),
        rule!("rule-dag-purity/no-io-in-loops", "IO_IN_LOOP_DETECTED", EXIT_PURITY, "flow/**|adapters/**", Gate::Always, false, false, true),
        rule!("rule-dag-purity/stub-only-impl", "IMPL_FORBIDDEN_IN_P2", EXIT_PURITY, STUBBED_LAYERS, Gate::Exact(2), false, false, true),
        rule!("rule-dag-purity/stubs-with-sentinels", "STUB_WITHOUT_SENTINEL", EXIT_SLOP, STUBBED_LAYERS, Gate::AtLeast(2), false, false, true),
        rule!("rule-dag-purity/max-stubs-per-file", "MAX_STUBS_PER_FILE", EXIT_SLOP, STUBBED_LAYERS, Gate::AtLeast(2), false, false, true),
        rule!("rule-dag-purity/zero-stubs", "ZERO_STUBS_VIOLATED", EXIT_PURITY, "flow/**", Gate::AtLeast(2), false, false, true),
        rule!("rule-dag-purity/no-premature-tests", "PREMATURE_TESTS", EXIT_PURITY, "**", Gate::AtMost(2), false, false, true),
        rule!("rule-dag-purity/no-premature-domain-tests", "PREMATURE_DOMAIN_TESTS", EXIT_PURITY, "**", Gate::AtLeast(3), false, false, true),
        rule!("rule-dag-purity/pure-only", "CORE_IMPURE_CALL", EXIT_PURITY, "core/**", Gate::AtLeast(3), false, false, true),
        rule!("rule-dag-purity/require-pure-value-signatures", "CORE_IMPURE_SIGNATURE", EXIT_PURITY, "core/**", Gate::AtLeast(3), false, false, true),
        rule!("rule-dag-purity/no-premature-caching", "PREMATURE_CACHING", EXIT_PURITY, "core/**", Gate::AtLeast(3), false, false, true),
        rule!("rule-dag-purity/no-silent-resilience", "SILENT_RESILIENCE", EXIT_SLOP, "core/**", Gate::AtLeast(3), false, false, true),
        rule!("rule-dag-purity/no-lossy-primitives", "LOSSY_PRIMITIVE_TYPE", EXIT_PURITY, "core/**", Gate::AtLeast(3), false, false, true),
        rule!("rule-dag-purity/require-valid-port-boundaries", "IN_MEMORY_PORT_FORBIDDEN", EXIT_PURITY, "ports/**", Gate::AtLeast(3), false, false, false),
        rule!("rule-dag-purity/enforce-namespace-ownership", "CROSS_DOMAIN_TABLE_ACCESS", EXIT_PURITY, "adapters/**", Gate::AtLeast(3), false, false, true),
        rule!("rule-dag-purity/require-bounded-io", "UNBOUNDED_IO", EXIT_PURITY, "adapters/**", Gate::AtLeast(3), false, false, true),
        rule!("rule-dag-purity/no-unbounded-queries", "UNBOUNDED_QUERY", EXIT_PURITY, "adapters/**", Gate::AtLeast(3), false, false, true),
        rule!("rule-dag-purity/require-idempotent-mutations", "NON_IDEMPOTENT_MUTATION", EXIT_PURITY, "adapters/**", Gate::AtLeast(3), false, false, true),
        rule!("rule-dag-purity/no-high-cardinality-labels", "HIGH_CARDINALITY_TELEMETRY", EXIT_PURITY, "adapters/**", Gate::AtLeast(3), false, false, true),
        rule!("rule-dag-purity/no-debug-noise", "DEBUG_NOISE", EXIT_SLOP, STUBBED_LAYERS, Gate::AtLeast(3), false, false, true),
        rule!("rule-dag-purity/no-insecure-dev-shortcuts", "INSECURE_DEV_SHORTCUT", EXIT_SLOP, "adapters/**", Gate::AtLeast(3), false, false, true),
        rule!("rule-dag-purity/no-shared-mutable-test-state", "SHARED_MUTABLE_TEST_STATE", EXIT_ZOMBIE, "tests/**", Gate::AtLeast(3), false, false, true),
        rule!("rule-dag-purity/enforce-expand-and-contract-ddl", "EXPAND_AND_CONTRACT_DDL", EXIT_CONTRACT, "adapters/**|infra/**", Gate::AtLeast(4), false, false, true),
    ]
}

pub(crate) fn find_def(kebab: &str) -> Option<&'static RuleDef> {
    rule_defs().iter().find(|d| d.kebab == kebab)
}

// ---------------------------------------------------------------------------
// Phase + layer helpers
// ---------------------------------------------------------------------------

pub(crate) fn phase_rank_of(phase: &str) -> Option<u8> {
    let digits = match phase.strip_prefix('P') {
        Some(d) => d,
        None => return None,
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse::<u8>().ok()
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

pub(crate) fn module_layer(m: &ParsedModule) -> Option<&'static str> {
    m.layer.map(layer_str)
}

fn gate_allows(gate: Gate, rank: Option<u8>) -> bool {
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

// ---------------------------------------------------------------------------
// Minimal glob matcher (no external crates; `globset` is topology-only).
// ---------------------------------------------------------------------------

pub(crate) fn glob_match(pattern: &str, path: &str) -> bool {
    let pat: Vec<&str> = pattern.split('/').filter(|s| !s.is_empty()).collect();
    let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    seg_match(&pat, &segs)
}

fn seg_match(pat: &[&str], segs: &[&str]) -> bool {
    match pat.first() {
        None => segs.is_empty(),
        Some(&"**") => {
            if pat.len() == 1 {
                return true;
            }
            let mut skip = 0;
            while skip <= segs.len() {
                if seg_match(&pat[1..], &segs[skip..]) {
                    return true;
                }
                skip += 1;
            }
            false
        }
        Some(p) => match segs.first() {
            Some(s) if seg_lit_match(p, s) => seg_match(&pat[1..], &segs[1..]),
            _ => false,
        },
    }
}

fn seg_lit_match(pat: &str, text: &str) -> bool {
    let p: Vec<char> = pat.chars().collect();
    let t: Vec<char> = text.chars().collect();
    lit_go(&p, &t)
}

fn lit_go(p: &[char], t: &[char]) -> bool {
    match p.first() {
        None => t.is_empty(),
        Some('*') => {
            let mut skip = 0;
            while skip <= t.len() {
                if lit_go(&p[1..], &t[skip..]) {
                    return true;
                }
                skip += 1;
            }
            false
        }
        Some('?') => !t.is_empty() && lit_go(&p[1..], &t[1..]),
        Some(c) => !t.is_empty() && t[0] == *c && lit_go(&p[1..], &t[1..]),
    }
}

// ---------------------------------------------------------------------------
// Unit + schedule model
// ---------------------------------------------------------------------------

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
    pub allowed_layers: Vec<String>,
    pub layers: BTreeMap<String, usize>,
    pub owns_tables: Vec<String>,
    pub reads_tables: Vec<String>,
    pub owns_events: Vec<String>,
    pub owns_routes: Vec<String>,
    pub owns_env: Vec<String>,
    pub entrypoint: Option<String>,
    pub rules: Vec<RawRule>,
}

impl UnitInfo {
    pub(crate) fn phase_rank(&self) -> Option<u8> {
        self.phase.as_deref().and_then(phase_rank_of)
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
            return DEFAULT_NON_SUPPRESSIBLE.iter().map(|s| s.to_string()).collect();
        }
        from_cfg
    }

    fn parse_units(cfg: &Value) -> BTreeMap<String, UnitInfo> {
        let mut out = BTreeMap::new();
        let units_v = cfg.get("units").or_else(|| cfg.get("snapshot").and_then(|s| s.get("units")));
        if let Some(map) = units_v.and_then(Value::as_object) {
            for (key, uv) in map {
                if let Some(unit) = parse_unit_value(key, uv) {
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
                if let Some(rank) = phase_rank_of(phase) {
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
                if let Some(rank) = phase_rank_of(phase) {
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
                    let rank = phase.get("id").and_then(Value::as_str).and_then(phase_rank_of);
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

    /// Resolve the governing unit for a module path (cfg unit or synthesized
    /// from the workspace macro-root convention `domains/*`, `plugins/*`, …).
    pub(crate) fn unit_of(&self, path: &Path) -> Option<UnitInfo> {
        let path_str = match path.to_str() {
            Some(s) => s,
            None => return None,
        };
        for unit in self.units.values() {
            if unit.root.is_empty() {
                if let Some(seg) = path_str.split('/').nth(1) {
                    if seg == unit.id {
                        return Some(unit.clone());
                    }
                }
                continue;
            }
            if path_str == unit.root || path_str.starts_with(&format!("{}/", unit.root)) {
                return Some(unit.clone());
            }
        }
        synthesize_unit(path_str)
    }

    pub(crate) fn phase_fallback_rank(&self) -> Option<u8> {
        self.phase_fallback.as_deref().and_then(phase_rank_of)
    }

    pub(crate) fn topology(&self) -> Option<&'a Value> {
        self.topology
    }

    pub(crate) fn namespaces(&self) -> Option<&'a Value> {
        self.namespaces
    }

    pub(crate) fn plugin_cfg(&self) -> Option<&'a Value> {
        self.plugin_cfg
    }

    /// Resolve the scheduled rule entry (if any) for a rule in a unit.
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
                for (rule_phase, rules) in phases {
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

    /// Decides whether a rule fires for a unit (schedule + gate). The
    /// effective params are returned when active; `None` = rule inactive.
    pub(crate) fn active_for(&self, def: &RuleDef, unit: Option<&UnitInfo>) -> Option<ActiveRule> {
        if def.hard {
            return Some(ActiveRule {
                target: def.target.to_string(),
                exclude: None,
                params: Value::Null,
            });
        }
        let rank = unit
            .and_then(|u| u.phase_rank())
            .or_else(|| self.phase_fallback_rank());
        if let Some(entry) = self.scheduled_entry(def, unit) {
            let target = match entry.target {
                Some(t) => t,
                None => def.target.to_string(),
            };
            return Some(ActiveRule {
                target,
                exclude: entry.exclude,
                params: entry.params,
            });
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
                // The schedule exists but does not schedule this rule for the
                // unit. Phase-invariant laws still fire when the phase is
                // unknowable (defensive); scheduled-only rules stay off.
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

    /// Inline-pragma suppression, honoring `non_suppressible_rules`.
    pub(crate) fn is_suppressed(&self, m: &ParsedModule, def: &RuleDef, unit: Option<&UnitInfo>) -> bool {
        if self.non_suppressible.iter().any(|c| c.eq_ignore_ascii_case(def.code)) {
            return false;
        }
        let cur = unit
            .and_then(|u| u.phase_rank())
            .or_else(|| self.phase_fallback_rank());
        m.pragmas.iter().any(|p| {
            if !rule_id_matches(&p.rule_id, def) {
                return false;
            }
            let until = phase_rank_of(p.until.0.as_str());
            match (cur, until) {
                (Some(c), Some(u)) => c < u,
                _ => true,
            }
        })
    }

    /// Rule param lookup: rule params → plugin config → bare cfg root.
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

    pub(crate) fn param_str_list(&self, active: &ActiveRule, key: &str, default: &[&str]) -> Vec<String> {
        let from_rule = str_list(active.params.get(key));
        if !from_rule.is_empty() {
            return from_rule;
        }
        let from_plugin = str_list(self.plugin_cfg.and_then(|p| p.get(key)));
        if !from_plugin.is_empty() {
            return from_plugin;
        }
        let from_root = str_list(self.raw.get(key));
        if !from_root.is_empty() {
            return from_root;
        }
        default.iter().map(|s| s.to_string()).collect()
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
        || rule_id.eq_ignore_ascii_case(def.code)
}

fn parse_unit_value(key: &str, uv: &Value) -> Option<UnitInfo> {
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
        Some(s) => s.to_string(),
        None => String::new(),
    };
    let phase = manifest
        .and_then(|m| m.get("phase"))
        .and_then(Value::as_str)
        .map(str::to_string);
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
    Some(UnitInfo {
        id,
        kind,
        root,
        phase,
        allowed_layers: str_list(manifest.and_then(|m| m.get("allowed_layers"))),
        layers,
        owns_tables: str_list(manifest.and_then(|m| m.get("owns_tables"))),
        reads_tables: str_list(manifest.and_then(|m| m.get("reads_tables"))),
        owns_events: str_list(manifest.and_then(|m| m.get("owns_events"))),
        owns_routes: str_list(manifest.and_then(|m| m.get("owns_routes"))),
        owns_env: str_list(manifest.and_then(|m| m.get("owns_env"))),
        entrypoint: manifest
            .and_then(|m| m.get("reachability"))
            .and_then(|r| r.get("entrypoint"))
            .and_then(Value::as_str)
            .map(str::to_string),
        rules,
    })
}

/// Synthesize a unit from a workspace path (`<macro-root>/<unit-id>/…`).
pub(crate) fn synthesize_unit(path_str: &str) -> Option<UnitInfo> {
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
        allowed_layers: Vec::new(),
        layers: BTreeMap::new(),
        owns_tables: Vec::new(),
        reads_tables: Vec::new(),
        owns_events: Vec::new(),
        owns_routes: Vec::new(),
        owns_env: Vec::new(),
        entrypoint: None,
        rules: Vec::new(),
    })
}

/// Target/exclude glob applicability for a module path.
pub(crate) fn target_applies(active: &ActiveRule, path: &Path, unit: Option<&UnitInfo>) -> bool {
    let path_str = match path.to_str() {
        Some(s) => s,
        None => return false,
    };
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

// ---------------------------------------------------------------------------
// Capture helpers
// ---------------------------------------------------------------------------

/// Hits whose query id contains any needle (case-insensitive).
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

/// String-literal style captures must never feed identifier/token scanners
/// (FP guard: comments and string literals containing banned words pass).
pub(crate) fn is_text_qid(qid: &str) -> bool {
    let lower = qid.to_lowercase();
    lower.contains("sql")
        || lower.contains("table")
        || lower.contains("string")
        || lower.contains("literal")
        || lower.contains("comment")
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

// ---------------------------------------------------------------------------
// Diagnostic construction (conventions pinned by the P1 wire contract test:
// `rule_id` = `<plugin>/<rule-kebab>`, message headline = SCREAMING code).
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
pub(crate) fn emit(
    def: &RuleDef,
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
        message: format!("{} ({})", def.code, detail),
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

/// Diagnostic for infra faults of the contract-diff hook (no rule def).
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

/// Suppressible check shared by pragma expiry logic elsewhere.
pub(crate) fn pragma_until_rank(p: &InlinePragma) -> Option<u8> {
    phase_rank_of(p.until.0.as_str())
}
