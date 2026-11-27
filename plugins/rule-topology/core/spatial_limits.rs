//! Spatial limits (file/layer budgets) and LOC budget diagnostics, split out
//! of spatial_units to keep each file within its token budget.

use std::collections::BTreeMap;
use std::path::Path;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use serde_json::Value;

use crate::core::spatial_units::UnitCtx;
use crate::core::whitelist::{codegen_paths, diagnostic, diagnostic_exit, normalize_rel, str_list, u32_of, EXIT_TOPOLOGY};

const TOKENS_PER_LOC: u64 = 9;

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
        barrel_policy: topo
            .and_then(|t| t.get("barrel_policy"))
            .and_then(Value::as_str)
            .unwrap_or("domain_root_only")
            .to_string(),
    }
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
        // DomainManifest.layer_caps overrides (ARCH §4.2): a manifest may
        // tighten the global caps, never loosen them — an override above the
        // global cap is clamped back to the global value and flagged.
        let caps = unit.layer_caps;
        let (loc_cap, loc_clamped) = match (limits.max_loc_per_unit, caps.and_then(|c| c.max_loc_per_unit)) {
            (Some(global), Some(manifest_cap)) => {
                if manifest_cap > global {
                    (Some(global), true)
                } else {
                    (Some(manifest_cap), false)
                }
            }
            (Some(global), None) => (Some(global), false),
            (None, manifest_cap) => (manifest_cap, false),
        };
        if loc_clamped {
            diags.push(diagnostic(
                "rule-topology/strict-single-file-dir",
                "LAYER_CAP_OVERRIDE_DENIED",
                format!(
                    "manifest layer_caps.max_loc_per_unit ({}) exceeds the global cap ({}) for unit {} — overrides only tighten",
                    caps.and_then(|c| c.max_loc_per_unit).unwrap_or_default(),
                    limits.max_loc_per_unit.unwrap_or_default(),
                    unit.id.0
                ),
                "lower the manifest override to the global cap or below",
                &manifest_path,
                Some(&unit_domain),
            ));
        }
        if let Some(cap) = loc_cap {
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
        if let Some(file_cap) = caps.and_then(|c| c.max_files_per_layer) {
            // Per-layer file counts come from the snapshot layer map (the
            // unit's full file inventory, stable across scoped batches).
            for (layer, files) in &unit.layers {
                if files.len() > usize::from(file_cap) {
                    diags.push(diagnostic(
                        "rule-topology/strict-single-file-dir",
                        "MAX_FILES_PER_LAYER",
                        format!(
                            "layer {}/{} in unit {} carries {} file(s) (manifest cap {})",
                            unit.root,
                            layer,
                            unit.id.0,
                            files.len(),
                            file_cap
                        ),
                        "split the layer's files across modules or raise the manifest cap within the global ceiling",
                        &manifest_path,
                        Some(&unit_domain),
                    ));
                }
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
