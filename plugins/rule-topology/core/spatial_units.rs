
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
    let mut by_root_len: BTreeMap<usize, Vec<UnitCtx>> = BTreeMap::new();
    let Some(units) = cfg.get("units").and_then(Value::as_object) else { return Vec::new() };
    for (_uid, u) in units {
        let Some(root) = u.get("root_dir").and_then(Value::as_str) else { continue };
        let root = root.replace('\\', "/").trim_start_matches("./").to_string();
        if root.is_empty() {
            continue;
        }
        let manifest = u.get("manifest");
        let id = UnitId(
            manifest
                .and_then(|m| m.get("id"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
        );
        let kind = manifest
            .and_then(|m| m.get("kind"))
            .and_then(Value::as_str)
            .map(|k| k.to_string());
        let manifest_layout = layout_spec(manifest.and_then(|m| m.get("layout")));
        let allowed_layers = manifest
            .and_then(|m| m.get("allowed_layers"))
            .map(|v| str_list(Some(v)))
            .filter(|v| !v.is_empty());
        let contract_mode = manifest
            .and_then(|m| m.get("contract_mode"))
            .and_then(Value::as_str)
            .map(|c| c.to_string());
        let phase_rank = manifest
            .and_then(|m| m.get("phase"))
            .and_then(Value::as_str)
            .and_then(|phase| kernel_ir::idl::lifecycle::schema_phase_rank(cfg, phase))
            .map(u32::from)
            .unwrap_or(0);
        let mut layers = BTreeMap::new();
        if let Some(map) = u.get("layers").and_then(Value::as_object) {
            for (layer, files) in map {
                let file_list = files
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(|f| f.replace('\\', "/").trim_start_matches("./").to_string())
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                layers.insert(layer.clone(), file_list);
            }
        }
        let root_files = u
            .get("root_files")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(|f| f.replace('\\', "/").trim_start_matches("./").to_string())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let phantom_claims = [
            "owns_tables",
            "owns_events",
            "owns_routes",
            "owns_env",
            "owns_cache_prefixes",
            "subscribes_events",
        ]
            .iter()
            .flat_map(|field| {
                manifest
                    .and_then(|m| m.get(*field))
                    .and_then(Value::as_array)
                    .map(|claims| {
                        claims
                            .iter()
                            .filter_map(Value::as_str)
                            .map(|claim| ((*field).to_string(), claim.to_string()))
                            .collect::<Vec<(String, String)>>()
                    })
                    .unwrap_or_default()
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
        let layer_caps = manifest.and_then(|m| m.get("layer_caps")).map(|caps| LayerCaps {
            max_loc_per_unit: u32_of(caps.get("max_loc_per_unit")),
            max_files_per_layer: caps
                .get("max_files_per_layer")
                .and_then(Value::as_u64)
                .and_then(|n| u16::try_from(n).ok()),
        });
        by_root_len
            .entry(root.len())
            .or_default()
            .push(UnitCtx {
                id,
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

pub(crate) fn reject_phantom_claims(cfg: &Value) -> bool {
    super::whitelist::section(cfg, "namespaces")
        .and_then(|n| n.get("locks"))
        .and_then(|l| l.get("reject_phantom_claims"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

