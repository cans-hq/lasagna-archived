
use std::collections::BTreeMap;
use std::path::Path;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use kernel_ir::idl::workspace::UnitId;
use serde_json::Value;

use crate::core::whitelist::{
    codegen_paths, diagnostic, diagnostic_exit, normalize_rel, str_list, topology_of, u32_of,
    EXIT_TOPOLOGY,
};

pub(crate) const KNOWN_LAYERS: [&str; 15] = [
    "flow", "core", "ports", "adapters", "assets", "tests", "idl", "gen", "routes", "workers",
    "wiring", "components", "hooks", "manifests", "charts",
];

const TOKENS_PER_LOC: u64 = 9;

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

#[derive(Debug, Clone)]
pub(crate) struct UnitCtx {
    pub(crate) id: UnitId,
    pub(crate) root: String,
    pub(crate) kind: Option<String>,
    manifest_layout: Option<LayoutSpec>,
    allowed_layers: Option<Vec<String>>,
    kind_allowed_layers: Option<Vec<String>>,
    kind_layout: Option<LayoutSpec>,
    pub(crate) kind_max_depth: Option<u32>,
    pub(crate) enforce_flat_pattern: bool,
    pub(crate) phase_rank: u32,
    pub(crate) contract_mode: Option<String>,
    pub(crate) layers: BTreeMap<String, Vec<String>>,
    pub(crate) root_files: Vec<String>,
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

    fn uniform_flat(&self) -> bool {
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

    fn hysteresis_kind(&self) -> bool {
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
            .and_then(kernel_ir::idl::lifecycle::phase_rank_of)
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
            });
    }
    let mut out = Vec::new();
    for (_, group) in by_root_len.into_iter().rev() {
        out.extend(group);
    }
    out
}

pub(crate) struct SpatialLimits {
    pub(crate) dir_min: Option<u32>,
    pub(crate) dir_max: Option<u32>,
    pub(crate) min_exempt: Vec<String>,
    pub(crate) contract_max: Option<u32>,
    pub(crate) tests_max: Option<u32>,
    pub(crate) flat_max_loc: Option<u32>,
    pub(crate) dir_required_loc: Option<u32>,
    pub(crate) max_loc_per_unit: Option<u32>,
    pub(crate) banned_filenames: Vec<String>,
    pub(crate) root_allowlist: Vec<String>,
    pub(crate) codegen: Option<Vec<String>>,
    pub(crate) legacy_paths: Vec<String>,
    pub(crate) barrel_policy: String,
}

pub(crate) fn spatial_limits(topo: Option<&Value>) -> SpatialLimits {
    let file_limits = topo.and_then(|t| t.get("file_limits"));
    let dir_layer = file_limits.and_then(|f| f.get("dir_layer"));
    SpatialLimits {
        dir_min: dir_layer.and_then(|d| u32_of(d.get("min"))),
        dir_max: dir_layer.and_then(|d| u32_of(d.get("max"))),
        min_exempt: dir_layer
            .and_then(|d| d.get("min_exempt_layers"))
            .map(|v| str_list(Some(v)))
            .unwrap_or_default(),
        contract_max: file_limits.and_then(|f| u32_of(f.get("contract_max"))),
        tests_max: file_limits.and_then(|f| u32_of(f.get("tests_max"))),
        flat_max_loc: topo.and_then(|t| u32_of(t.get("flat_max_loc"))),
        dir_required_loc: topo.and_then(|t| u32_of(t.get("dir_required_loc"))),
        max_loc_per_unit: topo.and_then(|t| u32_of(t.get("max_loc_per_unit"))),
        banned_filenames: topo
            .and_then(|t| t.get("banned_filenames"))
            .map(|v| str_list(Some(v)))
            .unwrap_or_default(),
        root_allowlist: topo
            .and_then(|t| t.get("root_allowlist"))
            .map(|v| str_list(Some(v)))
            .unwrap_or_default(),
        codegen: codegen_paths(topo),
        legacy_paths: topo
            .and_then(|t| t.get("legacy_paths"))
            .map(|v| str_list(Some(v)))
            .unwrap_or_default(),
        barrel_policy: topo
            .and_then(|t| t.get("barrel_policy"))
            .and_then(Value::as_str)
            .unwrap_or("domain_root_only")
            .to_string(),
    }
}

pub(crate) fn reject_phantom_claims(cfg: &Value) -> bool {
    cfg.get("namespaces")
        .and_then(|n| n.get("locks"))
        .and_then(|l| l.get("reject_phantom_claims"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

pub(crate) fn loc_budget_diagnostics(
    batch: &[ParsedModule],
    units: &[UnitCtx],
    limits: &SpatialLimits,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let mut total_bpe: BTreeMap<String, u64> = BTreeMap::new();
    for m in batch {
        let rel = normalize_rel(&m.path);
        if let Some(unit) = units
            .iter()
            .find(|u| rel == u.root.as_str() || rel.starts_with(&format!("{}/", u.root)))
        {
            *total_bpe.entry(unit.root.clone()).or_insert(0) += u64::from(m.bpe_tokens);
        }
    }
    for unit in units {
        let Some(bpe) = total_bpe.get(&unit.root) else { continue };
        let est_loc = bpe / TOKENS_PER_LOC;
        if !unit.hysteresis_kind() {
            continue;
        }
        let unit_domain = kernel_ir::idl::workspace::DomainId(unit.id.0.clone());
        let manifest_path = Path::new(&unit.root).join("manifest.yaml");
        if let Some(cap) = limits.max_loc_per_unit {
            if est_loc > u64::from(cap) {
                diags.push(diagnostic(
                    "rule-topology/strict-single-file-dir",
                    "MAX_LOC_PER_UNIT",
                    format!("unit {} carries ~{} LOC (max {})", unit.id.0, est_loc, cap),
                    "partition the unit into smaller domains",
                    &manifest_path,
                    Some(&unit_domain),
                ));
            }
        }
        if unit.uniform_flat() {
            if let Some(required) = limits.dir_required_loc {
                if est_loc > u64::from(required) {
                    diags.push(diagnostic(
                        "rule-topology/strict-single-file-dir",
                        "REQUIRES_DIR_LAYOUT",
                        format!("flat unit {} carries ~{} LOC above dir_required_loc ({})", unit.id.0, est_loc, required),
                        "migrate the unit to dir layout",
                        &manifest_path,
                        Some(&unit_domain),
                    ));
                } else if let Some(flat_min) = limits.flat_max_loc {
                    if est_loc >= u64::from(flat_min) {
                        diags.push(diagnostic_exit(
                            "rule-topology/strict-single-file-dir",
                            "RECOMMEND_DIR_LAYOUT",
                            kernel_ir::idl::telemetry::Severity::Warning,
                            EXIT_TOPOLOGY,
                            format!("flat unit {} carries ~{} LOC; consider dir layout", unit.id.0, est_loc),
                            "migrate the unit to dir layout before it exceeds dir_required_loc",
                            &manifest_path,
                            Some(&unit_domain),
                            Some(unit.id.0.clone()),
                        ));
                    }
                }
            }
        } else if unit.manifest_layout.is_none() {
            if let Some(flat_min) = limits.flat_max_loc {
                if est_loc < u64::from(flat_min) && !unit.layers.is_empty() {
                    diags.push(diagnostic(
                        "rule-topology/strict-single-file-dir",
                        "FLAT_LAYOUT_REQUIRED",
                        format!("layout-less unit {} carries ~{} LOC below flat_max_loc ({}) but declares layer directories", unit.id.0, est_loc, flat_min),
                        "resolve the unit to flat layout or declare an explicit layout",
                        &manifest_path,
                        Some(&unit_domain),
                    ));
                }
            }
        }
    }
    diags
}
