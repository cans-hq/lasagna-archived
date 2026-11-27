
use std::path::Path;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use serde_json::Value;

use plugin_abi::idl::hooks::glob_match;

use crate::core::spatial_limits::{loc_budget_diagnostics, spatial_limits};
use crate::core::spatial_units::{UnitCtx, KNOWN_LAYERS};
use crate::core::whitelist::{diagnostic, diagnostic_exit, normalize_rel, topology_of, EXIT_TOPOLOGY};

const BARREL_NAMES: [&str; 5] = ["mod.rs", "index.rs", "index.ts", "index.js", "__init__.py"];

const LAYOUT_EXEMPT_LAYERS: [&str; 1] = ["tests"];

struct FlatFile<'a> {
    prefix: String,
    layer: &'a str,
}

fn flat_layer_files<'a>(name: &'a str) -> Option<FlatFile<'a>> {
    let segments: Vec<&str> = name.split('.').collect();
    if segments.len() < 3 {
        return None;
    }
    let layer = segments[segments.len() - 2];
    if !KNOWN_LAYERS.contains(&layer) {
        return None;
    }
    let prefix = segments[..segments.len() - 2].join(".");
    Some(FlatFile { prefix, layer })
}

pub(crate) fn spatial_diagnostics(
    batch: &[ParsedModule],
    cfg: &Value,
    units: &[UnitCtx],
    roots: &[String],
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let limits = spatial_limits(topology_of(cfg));

    for unit in units {
        let allowed = unit.resolved_allowed_layers();
        let unit_domain = kernel_ir::idl::workspace::DomainId(unit.id.0.clone());
        let layer_dir = Path::new(&unit.root);

        for (layer, files) in &unit.layers {
            if let Some(allowed) = allowed {
                if !allowed.contains(layer) {
                    let target = files
                        .first()
                        .map(|f| Path::new(f.as_str()).to_path_buf())
                        .unwrap_or_else(|| layer_dir.join(layer));
                    diags.push(diagnostic(
                        "rule-topology/strict-single-file-dir",
                        "LAYER_NOT_ALLOWED",
                        format!("layer `{}` in unit {} is not declared in allowed_layers", layer, unit.id.0),
                        "move the directory into an allowed layer or extend allowed_layers",
                        &target,
                        Some(&unit_domain),
                    ));
                    continue;
                }
            }
            let layout = unit.layout_of_layer(layer);
            let count = files.len();
            if layout.as_deref() == Some("dir") {
                if count == 0 {
                    diags.push(diagnostic(
                        "rule-topology/strict-single-file-dir",
                        "TOPOLOGY_EMPTY_LAYER",
                        format!("dir layer `{}` in unit {} is empty", layer, unit.id.0),
                        "populate the layer or delete the empty directory",
                        &layer_dir.join(layer),
                        Some(&unit_domain),
                    ));
                } else if limits.dir_min.is_some_and(|min| count < min as usize)
                    && !limits.min_exempt.iter().any(|l| l == layer)
                {
                    let severity = if unit.phase_rank >= 4 {
                        kernel_ir::idl::telemetry::Severity::Error
                    } else {
                        kernel_ir::idl::telemetry::Severity::Warning
                    };
                    let target = files
                        .first()
                        .map(|f| Path::new(f.as_str()).to_path_buf())
                        .unwrap_or_else(|| layer_dir.join(layer));
                    diags.push(diagnostic_exit(
                        "rule-topology/strict-single-file-dir",
                        "TOPOLOGY_SINGLE_FILE_DIR",
                        severity,
                        EXIT_TOPOLOGY,
                        format!("dir layer `{}` in unit {} holds {} file(s); collapse to flat naming", layer, unit.id.0, count),
                        "rename the file to {unit}.{layer}.{ext} at the unit root or add sibling implementation files",
                        &target,
                        Some(&unit_domain),
                        Some(unit.id.0.clone()),
                    ));
                }
                if let Some(max) = limits.dir_max {
                    if count > max as usize {
                        diags.push(diagnostic(
                            "rule-topology/strict-single-file-dir",
                            "DIR_LAYER_FILE_LIMIT",
                            format!("dir layer `{}` in unit {} holds {} files (max {})", layer, unit.id.0, count, max),
                            "split the layer directory into units",
                            &layer_dir.join(layer),
                            Some(&unit_domain),
                        ));
                    }
                }
            } else if layout.as_deref() == Some("flat") && !LAYOUT_EXEMPT_LAYERS.contains(&layer.as_str()) {
                diags.push(diagnostic(
                    "rule-topology/strict-single-file-dir",
                    "MIXED_LAYOUT_FORBIDDEN",
                    format!("flat-configured layer `{}` of unit {} contains a directory", layer, unit.id.0),
                    "flatten the layer into {unit}.{layer}.{ext} files at the unit root",
                    &layer_dir.join(layer),
                    Some(&unit_domain),
                ));
            }
            if layer == "tests" {
                if let Some(max) = limits.tests_max {
                    if count > max as usize {
                        diags.push(diagnostic(
                            "rule-topology/strict-single-file-dir",
                            "TESTS_FILE_LIMIT",
                            format!("tests layer of unit {} holds {} files (max {})", unit.id.0, count, max),
                            "split the test suite across contract suites or tiered files",
                            &layer_dir.join(layer),
                            Some(&unit_domain),
                        ));
                    }
                }
            }
        }

        for file in &unit.root_files {
            let name = file.rsplit('/').next().unwrap_or(file.as_str());
            let Some(flat) = flat_layer_files(name) else { continue };
            if let Some(allowed) = allowed {
                if !allowed.iter().any(|l| l == flat.layer) {
                    diags.push(diagnostic(
                        "rule-topology/strict-single-file-dir",
                        "LAYER_NOT_ALLOWED",
                        format!("file {} lives in layer `{}` which is not allowed for unit {}", file, flat.layer, unit.id.0),
                        "rename the file into an allowed layer or extend allowed_layers",
                        Path::new(file.as_str()),
                        Some(&unit_domain),
                    ));
                    continue;
                }
            }
            let layout = unit.layout_of_layer(flat.layer);
            match layout.as_deref() {
                Some("dir") => {
                    diags.push(diagnostic(
                        "rule-topology/strict-single-file-dir",
                        "MIXED_LAYOUT_FORBIDDEN",
                        format!("dir-configured layer `{}` of unit {} carries flat-named file {}", flat.layer, unit.id.0, name),
                        format!("move the file into the {}/ directory or reconfigure the layer layout", flat.layer).as_str(),
                        Path::new(file.as_str()),
                        Some(&unit_domain),
                    ));
                }
                Some("flat") => {
                    if unit.enforce_flat_pattern && flat.prefix != unit.id.0 {
                        diags.push(diagnostic(
                            "rule-topology/strict-single-file-dir",
                            "FLAT_PATTERN_MISMATCH",
                            format!("file {} violates naming.flat_pattern {{unit}}.{{layer}}.{{ext}} in unit {}", name, unit.id.0),
                            format!("rename the file to {}.{}.{{ext}}", unit.id.0, flat.layer).as_str(),
                            Path::new(file.as_str()),
                            Some(&unit_domain),
                        ));
                    }
                }
                _ => {}
            }
        }

        if unit.root.starts_with("contracts/") || unit.kind.as_deref() == Some("contract") {
            if let Some(max) = limits.contract_max {
                let mut spec_files = 0usize;
                for (layer, files) in &unit.layers {
                    if layer == "tests" || layer == "gen" {
                        continue;
                    }
                    spec_files += files
                        .iter()
                        .filter(|f| !limits.codegen.as_ref().is_some_and(|p| p.iter().any(|g| glob_match(g, f))))
                        .count();
                }
                if spec_files > max as usize {
                    diags.push(diagnostic(
                        "rule-topology/strict-single-file-dir",
                        "CONTRACT_FILE_LIMIT",
                        format!("contract {} holds {} non-generated specification files (max {})", unit.id.0, spec_files, max),
                        "partition the contract or move generated output into gen/",
                        &layer_dir.to_path_buf(),
                        Some(&unit_domain),
                    ));
                }
            }
        }
    }

    for diag in loc_budget_diagnostics(batch, units, &limits) {
        diags.push(diag);
    }

    for unit in units {
        if unit.contract_mode.as_deref() != Some("owned") {
            continue;
        }
        if !matches!(unit.kind.as_deref(), Some("domain") | Some("kernel")) {
            continue;
        }
        let contract_root = format!("contracts/{}", unit.id.0);
        if units.iter().any(|other| other.root == contract_root) {
            let unit_domain = kernel_ir::idl::workspace::DomainId(unit.id.0.clone());
            diags.push(diagnostic(
                "rule-topology/zero-phantom-ownership",
                "OWNED_CONTRACT_MANIFEST_FORBIDDEN",
                format!("unit {} declares contract_mode owned but contracts/{}/manifest.yaml already exists", unit.id.0, unit.id.0),
                "drop the standalone contract manifest or switch the unit to consumer mode",
                &Path::new(&contract_root).join("manifest.yaml"),
                Some(&unit_domain),
            ));
        }
    }

    for m in batch {
        let rel = normalize_rel(&m.path);
        let name = rel.rsplit('/').next().unwrap_or(rel.as_str());
        if limits.banned_filenames.iter().any(|b| b == name) {
            diags.push(diagnostic(
                "rule-topology/strict-single-file-dir",
                "BANNED_FILENAME",
                format!("file {} matches topology.banned_filenames", rel),
                "remove the banned placeholder file",
                &m.path,
                m.domain.as_ref(),
            ));
        }
    }

    if let Some(unmapped) = cfg.get("unmapped_files").and_then(Value::as_array) {
        for file in unmapped {
            let Some(raw) = file.as_str() else { continue };
            let rel = raw.replace('\\', "/").trim_start_matches("./").to_string();
            if limits.root_allowlist.iter().any(|g| glob_match(g, &rel)) {
                continue;
            }
            if roots.iter().any(|r| rel == r.as_str() || rel.starts_with(&format!("{}/", r))) {
                continue;
            }
            diags.push(diagnostic(
                "rule-topology/strict-single-file-dir",
                "UNMAPPED_FILE_ERROR",
                format!("file {} is not mapped to any unit and is not allowlisted", rel),
                "move the file into a declared unit or extend root_allowlist",
                Path::new(&rel),
                None,
            ));
        }
    }

    diags
}

/// Capture-dependent nested-barrel check: needs exports/imports/stems from
/// the CST pass, so it runs at L3 via `evaluate_cst_batch`.
pub(crate) fn nested_barrel_diagnostics(
    batch: &[ParsedModule],
    units: &[UnitCtx],
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for m in batch {
        let rel = normalize_rel(&m.path);
        let name = rel.rsplit('/').next().unwrap_or(rel.as_str());
        if !BARREL_NAMES.contains(&name) {
            continue;
        }
        let Some(owner) = units
            .iter()
            .find(|u| rel == u.root.as_str() || rel.starts_with(&format!("{}/", u.root)))
        else {
            continue;
        };
        let remainder = rel.strip_prefix(&format!("{}/", owner.root)).unwrap_or(rel.as_str());
        if remainder.split('/').count() >= 2
            && m.exports.is_empty()
            && !m.raw_imports.is_empty()
            && m.captures.get("stems").is_none_or(|hits| hits.is_empty())
        {
            diags.push(diagnostic(
                "rule-topology/strict-single-file-dir",
                "NESTED_BARREL_FORBIDDEN",
                format!("nested barrel {} re-exports symbols inside unit {}", rel, owner.id.0),
                "declare modules in the unit-root lib.rs or import from the owning layer directly",
                &m.path,
                m.domain.as_ref(),
            ));
        }
    }
    diags
}
