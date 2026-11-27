
use std::collections::BTreeMap;
use kernel_ir::idl::workspace::UnitId;
use serde_json::Value;

use crate::core::whitelist::{str_list, topology_of, u32_of};

pub(crate) const KNOWN_LAYERS: [&str; 15] = [
    "flow", "core", "ports", "adapters", "assets", "tests", "idl", "gen", "routes", "workers",
    "wiring", "components", "hooks", "manifests", "charts",
];

#[derive(Debug, Clone)]
pub(crate) enum LayoutSpec {
    Uniform(String),
    PerLayer(BTreeMap<String, String>),
}

fn layout_spec(v: Option<&Value>) -> Option<LayoutSpec> {
    let v = v?;
    if let Some(style) = v.as_str() {
        if style == "flat" || style == "dir" {
            return Some(LayoutSpec::Uniform(style.to_string()));
        }
        return None;
    }
    let map = v.as_object()?;
    let mut per = BTreeMap::new();
    for (layer, style) in map {
        let Some(style) = style.as_str() else { continue };
        if (style == "flat" || style == "dir") && KNOWN_LAYERS.contains(&layer.as_str()) {
            per.insert(layer.clone(), style.to_string());
        }
    }
    if per.is_empty() {
        return None;
    }
    Some(LayoutSpec::PerLayer(per))
}

/// Per-unit LOC/file caps declared on the unit's manifest
/// (`DomainManifest.layer_caps`), enforced monotonically against the
/// global topology caps in `spatial_limits::loc_budget_diagnostics`.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct LayerCaps {
    pub(crate) max_loc_per_unit: Option<u32>,
    pub(crate) max_files_per_layer: Option<u16>,
}

#[derive(Debug, Clone)]
pub(crate) struct UnitCtx {
    pub(crate) id: UnitId,
    pub(crate) root: String,
    pub(crate) kind: Option<String>,
    pub(crate) manifest_layout: Option<LayoutSpec>,
    allowed_layers: Option<Vec<String>>,
    kind_allowed_layers: Option<Vec<String>>,
    kind_layout: Option<LayoutSpec>,
    pub(crate) kind_max_depth: Option<u32>,
    pub(crate) enforce_flat_pattern: bool,
    pub(crate) phase_rank: u32,
    pub(crate) contract_mode: Option<String>,
    pub(crate) layers: BTreeMap<String, Vec<String>>,
    pub(crate) root_files: Vec<String>,
    /// Manifest-declared `layer_caps` (None when the manifest omits them).
    pub(crate) layer_caps: Option<LayerCaps>,
    /// Phantom-ownership claims (owns_tables / owns_events / owns_routes /
    /// owns_env) as (field, claim) pairs, for the zero-phantom-ownership rule.
    pub(crate) phantom_claims: Vec<(String, String)>,
}

impl UnitCtx {
    pub(crate) fn resolved_allowed_layers(&self) -> Option<&Vec<String>> {
        self.allowed_layers.as_ref().or(self.kind_allowed_layers.as_ref())
    }

    pub(crate) fn layout_of_layer(&self, layer: &str) -> Option<String> {
        match &self.manifest_layout {
            Some(LayoutSpec::PerLayer(map)) => {
                if let Some(style) = map.get(layer) {
                    return Some(style.clone());
                }
            }
            Some(LayoutSpec::Uniform(style)) => return Some(style.clone()),
            None => {}
        }
        match &self.kind_layout {
            Some(LayoutSpec::PerLayer(map)) => {
                if let Some(style) = map.get(layer) {
                    return Some(style.clone());
                }
            }
            Some(LayoutSpec::Uniform(style)) => return Some(style.clone()),
            None => {}
        }
        None
    }

    pub(crate) fn uniform_flat(&self) -> bool {
        if let Some(LayoutSpec::Uniform(style)) = &self.manifest_layout {
            return style == "flat";
        }
        if self.manifest_layout.is_none() {
            if let Some(LayoutSpec::Uniform(style)) = &self.kind_layout {
                return style == "flat";
            }
        }
        false
    }

    pub(crate) fn hysteresis_kind(&self) -> bool {
        !matches!(self.kind.as_deref(), Some("app") | Some("frontend"))
    }
}

pub(crate) fn collect_units(cfg: &Value) -> Vec<UnitCtx> {
    let topo = topology_of(cfg);
    let defaults = topo.and_then(|t| t.get("defaults"));
    let ranks = super::typed::phase_ranks(cfg);
    let mut by_root_len: BTreeMap<usize, Vec<UnitCtx>> = BTreeMap::new();
    let Some(snap) = super::typed::typed_snapshot(cfg) else { return Vec::new(); };
    for (_uid, us) in &snap.units {
        let root = us
            .root_dir
            .to_string_lossy()
            .replace('\\', "/")
            .trim_start_matches("./")
            .to_string();
        if root.is_empty() {
            continue;
        }
        let manifest = &us.manifest;
        let kind = manifest
            .kind
            .map(|k| unit_kind_str(k).to_string());
        let manifest_layout = manifest.layout.as_ref().map(typed_layout);
        let allowed_layers = manifest
            .allowed_layers
            .as_ref()
            .map(|layers| layers.iter().map(|l| layer_str(*l).to_string()).collect::<Vec<_>>())
            .filter(|v| !v.is_empty());
        let contract_mode = Some(
            match manifest.contract_mode {
                kernel_ir::idl::workspace::ContractMode::Owned => "owned",
                kernel_ir::idl::workspace::ContractMode::Consumer => "consumer",
            }
            .to_string(),
        );
        let phase_rank = u32::from(ranks.get(&manifest.phase.0).copied().unwrap_or(0));
        let mut layers = BTreeMap::new();
        for (layer, files) in &us.layers {
            let file_list = files
                .iter()
                .map(|f| f.to_string_lossy().replace('\\', "/").trim_start_matches("./").to_string())
                .collect::<Vec<_>>();
            layers.insert(layer_str(*layer).to_string(), file_list);
        }
        let root_files = us
            .root_files
            .iter()
            .map(|f| f.to_string_lossy().replace('\\', "/").trim_start_matches("./").to_string())
            .collect::<Vec<_>>();
        let phantom_claims = [
            ("owns_tables", &manifest.owns_tables),
            ("owns_events", &manifest.owns_events),
            ("owns_routes", &manifest.owns_routes),
            ("owns_env", &manifest.owns_env),
            ("owns_cache_prefixes", &manifest.owns_cache_prefixes),
            ("subscribes_events", &manifest.subscribes_events),
        ]
        .into_iter()
        .flat_map(|(field, claims)| {
            claims
                .iter()
                .map(|claim| (field.to_string(), claim.clone()))
                .collect::<Vec<(String, String)>>()
        })
        .collect();
        let kind_defaults = kind
            .as_deref()
            .and_then(|k| defaults.and_then(|d| d.get(k)));
        let kind_allowed_layers = kind_defaults
            .and_then(|d| d.get("allowed_layers"))
            .map(|v| str_list(Some(v)))
            .filter(|v| !v.is_empty());
        let kind_layout = layout_spec(kind_defaults.and_then(|d| d.get("layout")));
        let kind_max_depth = kind_defaults.and_then(|d| u32_of(d.get("max_depth")));
        let enforce_flat_pattern = kind_defaults
            .and_then(|d| d.get("enforce_flat_pattern"))
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let layer_caps = manifest.layer_caps.as_ref().map(|caps| LayerCaps {
            max_loc_per_unit: caps.max_loc_per_unit,
            max_files_per_layer: caps.max_files_per_layer,
        });
        by_root_len
            .entry(root.len())
            .or_default()
            .push(UnitCtx {
                id: kernel_ir::idl::workspace::UnitId(manifest.id.0.clone()),
                root,
                kind,
                manifest_layout,
                allowed_layers,
                kind_allowed_layers,
                kind_layout,
                kind_max_depth,
                enforce_flat_pattern,
                phase_rank,
                contract_mode,
                layers,
                root_files,
                layer_caps,
                phantom_claims,
            });
    }
    let mut out = Vec::new();
    for (_, group) in by_root_len.into_iter().rev() {
        out.extend(group);
    }
    out
}

fn unit_kind_str(kind: kernel_ir::idl::workspace::UnitKind) -> &'static str {
    match kind {
        kernel_ir::idl::workspace::UnitKind::Domain => "domain",
        kernel_ir::idl::workspace::UnitKind::Kernel => "kernel",
        kernel_ir::idl::workspace::UnitKind::Plugin => "plugin",
        kernel_ir::idl::workspace::UnitKind::Contract => "contract",
        kernel_ir::idl::workspace::UnitKind::App => "app",
        kernel_ir::idl::workspace::UnitKind::Frontend => "frontend",
        kernel_ir::idl::workspace::UnitKind::Platform => "platform",
        kernel_ir::idl::workspace::UnitKind::Package => "package",
        kernel_ir::idl::workspace::UnitKind::Infra => "infra",
    }
}

fn layer_str(kind: kernel_ir::idl::workspace::LayerKind) -> &'static str {
    match kind {
        kernel_ir::idl::workspace::LayerKind::Flow => "flow",
        kernel_ir::idl::workspace::LayerKind::Core => "core",
        kernel_ir::idl::workspace::LayerKind::Ports => "ports",
        kernel_ir::idl::workspace::LayerKind::Adapters => "adapters",
        kernel_ir::idl::workspace::LayerKind::Assets => "assets",
        kernel_ir::idl::workspace::LayerKind::Tests => "tests",
        kernel_ir::idl::workspace::LayerKind::Idl => "idl",
        kernel_ir::idl::workspace::LayerKind::Gen => "gen",
        kernel_ir::idl::workspace::LayerKind::Routes => "routes",
        kernel_ir::idl::workspace::LayerKind::Workers => "workers",
        kernel_ir::idl::workspace::LayerKind::Wiring => "wiring",
        kernel_ir::idl::workspace::LayerKind::Components => "components",
        kernel_ir::idl::workspace::LayerKind::Hooks => "hooks",
        kernel_ir::idl::workspace::LayerKind::Manifests => "manifests",
        kernel_ir::idl::workspace::LayerKind::Charts => "charts",
    }
}

/// Typed `LayoutOverride` -> the plugin's layout view (mirrors
/// `layout_spec` on the raw JSON form).
fn typed_layout(override_: &kernel_ir::idl::workspace::LayoutOverride) -> LayoutSpec {
    use kernel_ir::idl::workspace::{LayoutOverride as LO, LayoutStyle as LS};
    match override_ {
        LO::Uniform(LS::Flat) => LayoutSpec::Uniform("flat".to_string()),
        LO::Uniform(LS::Dir) => LayoutSpec::Uniform("dir".to_string()),
        LO::PerLayer(map) => {
            let mut per = BTreeMap::new();
            for (layer, style) in map {
                let style = match style {
                    LS::Flat => "flat",
                    LS::Dir => "dir",
                };
                let key = layer_str(*layer).to_string();
                if KNOWN_LAYERS.contains(&layer_str(*layer)) {
                    per.insert(key, style.to_string());
                }
            }
            LayoutSpec::PerLayer(per)
        }
    }
}

pub(crate) fn reject_phantom_claims(cfg: &Value) -> bool {
    super::whitelist::section(cfg, "namespaces")
        .and_then(|n| n.get("locks"))
        .and_then(|l| l.get("reject_phantom_claims"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

