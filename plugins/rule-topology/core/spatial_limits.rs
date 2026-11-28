//! Spatial limits (file/layer budgets) and LOC budget diagnostics, split out
//! of spatial_units to keep each file within its token budget.

use std::collections::BTreeMap;
use std::path::Path;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use crate::core::spatial_units::UnitCtx;
use crate::core::whitelist::{diagnostic, diagnostic_exit, normalize_rel, EXIT_TOPOLOGY};

/// BPE-to-LOC conversion: `ParsedModule::bpe_tokens` is estimated as
/// `bytes / 4` (`file_stage::estimate_bpe_tokens` — the workspace-wide
/// staging estimate), and an average source line across the kernel's
/// languages runs ~36 bytes, so ~36/4 = 9 BPE tokens model one LOC.
/// `max_loc_per_unit` (global default 8000) is therefore enforced on the
/// SAME axis every other LOC budget uses (`flat_max_loc`, `dir_required_loc`):
/// `est_loc = bpe_tokens / 9`.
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
    pub(crate) barrel_policy: String,
}

/// Typed topology read (WO A2 task 1): every limit comes straight off
/// `TopologyConfig` — no `cfg.get("file_limits")` Value walking, and the
/// dead `exemptions.codegen` key (rejected by the strict config schema)
/// is gone.
pub(crate) fn spatial_limits(topo: &kernel_ir::idl::config::TopologyConfig) -> SpatialLimits {
    SpatialLimits {
        dir_min: Some(u32::from(topo.file_limits.dir_layer.min)),
        dir_max: Some(u32::from(topo.file_limits.dir_layer.max)),
        min_exempt: topo
            .file_limits
            .dir_layer
            .min_exempt_layers
            .iter()
            .map(|l| crate::core::spatial_units::layer_name(*l).to_string())
            .collect(),
        contract_max: Some(u32::from(topo.file_limits.contract_max)),
        tests_max: Some(u32::from(topo.file_limits.tests_max)),
        flat_max_loc: Some(topo.flat_max_loc),
        dir_required_loc: Some(topo.dir_required_loc),
        max_loc_per_unit: Some(topo.max_loc_per_unit),
        banned_filenames: topo.banned_filenames.clone(),
        root_allowlist: topo.root_allowlist.clone(),
        barrel_policy: topo.barrel_policy.clone(),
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
